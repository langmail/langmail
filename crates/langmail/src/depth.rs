//! Caps how deeply the elements of an HTML body nest, so that no email can
//! overflow the stack of a later stage (issue #120).
//!
//! `htmd` converts HTML to Markdown with one recursive call per nesting level
//! (its element handlers call `walk_children`; reported upstream as
//! <https://github.com/letmutex/htmd/issues/174>), and so does the HTML walk
//! in `thread.rs`. In a debug build htmd 0.5 aborts with a stack overflow at
//! about 650 nested `<div>`s on a 2 MiB thread stack, the default for spawned
//! threads; release builds at about 2,500. htmd 0.7.0 overflows sooner, at
//! about 540 levels in debug and 1,400 in release, so an htmd upgrade has to
//! re-check that [`MAX_DEPTH`] still fits. scraper's parser and `Html::html()`
//! serializer are iterative and stand far deeper nesting, so [`flatten`] works
//! on scraper's tree.
//!
//! html5ever's tree builder is quadratic in the nesting depth, though: each
//! start tag scans the stack of open elements for a `<p>` to close, so
//! parsing 100,000 nested `<div>`s takes over 30 s in a release build.
//! [`limit_open_tags`] therefore removes plain nesting before the parser
//! sees it.

use std::borrow::Cow;
use std::collections::HashMap;

use ego_tree::NodeId;
use scraper::{Html, Node};

use crate::hidden::UNRENDERED;

/// The deepest an element may nest in the HTML that later stages see; text
/// and elements without element children may sit one level below it.
///
/// Every stage (htmd, thread extraction, CTA detection) has to stay within a
/// 2 MiB stack in a debug build with room to spare for the caller's frames.
/// They need about 3.5 KiB per level there, so 300 levels fit in 1 MiB,
/// half the stack; 400 would take 1.5 MiB. Layouts nest a few dozen levels,
/// and a Gmail reply adds three (`div`, `div.gmail_quote`, `blockquote`), so
/// about 100 nested replies stay whole.
pub(crate) const MAX_DEPTH: usize = 300;

/// How deep [`limit_open_tags`] lets plain start tags nest before it drops
/// them. Far above [`MAX_DEPTH`], because its count of open elements is an
/// approximation of the parser's. It keeps parsing fast for plain nesting;
/// nesting of tags it keeps (see [`limit_open_tags`]) still parses in time
/// quadratic in its depth.
const MAX_PARSE_DEPTH: usize = 2_000;

/// Elements that never have content or an end tag.
const VOID: &[&[u8]] = &[
    b"area",
    b"base",
    b"basefont",
    b"bgsound",
    b"br",
    b"col",
    b"embed",
    b"frame",
    b"hr",
    b"img",
    b"image",
    b"input",
    b"keygen",
    b"link",
    b"meta",
    b"param",
    b"source",
    b"track",
    b"wbr",
];

/// Elements whose content is text up to their end tag.
const RAW_TEXT: &[&[u8]] = &[
    b"script",
    b"style",
    b"textarea",
    b"title",
    b"xmp",
    b"iframe",
    b"noembed",
    b"noframes",
    b"noscript",
];

/// Start tags that close an open `<p>` in scope.
const CLOSES_P: &[&[u8]] = &[
    b"address",
    b"article",
    b"aside",
    b"blockquote",
    b"center",
    b"details",
    b"dialog",
    b"dir",
    b"div",
    b"dl",
    b"fieldset",
    b"figcaption",
    b"figure",
    b"footer",
    b"form",
    b"h1",
    b"h2",
    b"h3",
    b"h4",
    b"h5",
    b"h6",
    b"header",
    b"hgroup",
    b"hr",
    b"li",
    b"main",
    b"menu",
    b"nav",
    b"ol",
    b"p",
    b"pre",
    b"section",
    b"summary",
    b"table",
    b"ul",
    b"dd",
    b"dt",
    b"listing",
];

struct Open {
    name: Vec<u8>,
    dropped: bool,
}

/// Removes start tags without attributes, with their end tags, that nest
/// deeper than [`MAX_PARSE_DEPTH`] by a linear count of open elements that
/// approximates the parser's. Returns `html` unchanged otherwise.
///
/// Tags with attributes stay, so a `style`, `hidden` or colour attribute
/// that hides text still reaches hidden-text detection, and so do unrendered elements
/// such as `<template>`, whose content is never shown. Only the parse time
/// depends on the count being right: [`flatten`] caps the parsed tree
/// exactly.
pub(crate) fn limit_open_tags(html: &str) -> Cow<'_, str> {
    let bytes = html.as_bytes();
    let mut stack: Vec<Open> = Vec::new();
    // How many elements of each name are open, so an end tag without a
    // matching start tag costs no scan of the stack.
    let mut open: HashMap<Vec<u8>, usize> = HashMap::new();
    let mut foreign = 0usize;
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;

    while let Some(offset) = memchr(b'<', &bytes[i..]) {
        let start = i + offset;
        let rest = &bytes[start..];
        if rest.starts_with(b"<!--") {
            match comment_end(&bytes[start + 4..]) {
                Some(end) => i = start + 4 + end,
                None => break,
            }
            continue;
        }
        let is_end = rest.get(1) == Some(&b'/');
        let name_start = start + 1 + usize::from(is_end);
        if !bytes.get(name_start).is_some_and(u8::is_ascii_alphabetic) {
            if matches!(rest.get(1), Some(b'!' | b'?' | b'/')) {
                // A doctype, processing instruction or bogus comment.
                match memchr(b'>', &bytes[start..]) {
                    Some(end) => i = start + end + 1,
                    None => break,
                }
            } else {
                i = start + 1;
            }
            continue;
        }
        let Some(tag) = scan_tag(bytes, name_start) else {
            break;
        };
        let name = bytes[name_start..tag.name_end].to_ascii_lowercase();
        i = tag.end;

        if is_end {
            if open.get(&name).copied().unwrap_or(0) == 0 {
                continue;
            }
            while let Some(top) = stack.pop() {
                close(&mut open, &mut foreign, &top.name);
                if top.name == name {
                    if top.dropped {
                        removed.push((start, tag.end));
                    }
                    break;
                }
            }
            continue;
        }

        // In `<svg>` and `<math>`, these are ordinary elements.
        if name == b"plaintext" && foreign == 0 {
            break;
        }
        if RAW_TEXT.contains(&name.as_slice()) && foreign == 0 {
            match find_end_tag(bytes, tag.end, &name) {
                Some(end) => i = end,
                None => break,
            }
            continue;
        }
        if VOID.contains(&name.as_slice()) || (tag.self_closing && foreign > 0) {
            continue;
        }
        let is_open = open.get(&name).copied().unwrap_or(0) > 0;
        if is_open && matches!(name.as_slice(), b"html" | b"head" | b"body" | b"form") {
            // The parser ignores a second one.
            continue;
        }
        close_implied(&mut stack, &mut open, &mut foreign, &name);
        let dropped = stack.len() >= MAX_PARSE_DEPTH
            && !tag.has_attributes
            && !UNRENDERED.iter().any(|u| u.as_bytes() == name);
        if dropped {
            removed.push((start, tag.end));
        }
        if name == b"svg" || name == b"math" {
            foreign += 1;
        }
        *open.entry(name.clone()).or_insert(0) += 1;
        stack.push(Open { name, dropped });
    }

    if removed.is_empty() {
        return Cow::Borrowed(html);
    }
    let mut out = String::with_capacity(html.len());
    let mut copied = 0;
    for (start, end) in removed {
        out.push_str(&html[copied..start]);
        copied = end;
    }
    out.push_str(&html[copied..]);
    Cow::Owned(out)
}

fn close(open: &mut HashMap<Vec<u8>, usize>, foreign: &mut usize, name: &[u8]) {
    if let Some(count) = open.get_mut(name) {
        *count = count.saturating_sub(1);
    }
    if name == b"svg" || name == b"math" {
        *foreign = foreign.saturating_sub(1);
    }
}

/// Pops the elements that the start tag `name` implicitly closes, as the
/// parser does for an unclosed `<p>`, `<li>` or `<td>`: up to the nearest of
/// them, unless an element that bounds its scope comes first.
fn close_implied(
    stack: &mut Vec<Open>,
    open: &mut HashMap<Vec<u8>, usize>,
    foreign: &mut usize,
    name: &[u8],
) {
    let (closes, bounds): (&[&[u8]], &[&[u8]]) = match name {
        b"li" => (&[b"li"], &[b"ol", b"ul", b"table", b"td", b"th"]),
        b"dd" | b"dt" => (&[b"dd", b"dt"], &[b"dl", b"table", b"td", b"th"]),
        b"option" => (&[b"option"], &[b"select", b"table"]),
        b"td" | b"th" => (&[b"td", b"th"], &[b"table"]),
        b"tr" => (&[b"tr"], &[b"table"]),
        // A new link or `<nobr>` closes the open one.
        b"a" => (&[b"a"], &[b"table", b"td", b"th"]),
        b"nobr" => (&[b"nobr"], &[b"table", b"td", b"th"]),
        _ => (&[], &[]),
    };
    pop_to_nearest(stack, open, foreign, closes, bounds);
    if name == b"tr" {
        // The row's cell was closed with the row.
        return;
    }
    if CLOSES_P.contains(&name) {
        pop_to_nearest(stack, open, foreign, &[b"p"], P_SCOPE);
    }
}

/// Elements that end the scope in which a start tag closes an open `<p>`.
const P_SCOPE: &[&[u8]] = &[
    b"applet",
    b"button",
    b"caption",
    b"html",
    b"marquee",
    b"object",
    b"table",
    b"td",
    b"template",
    b"th",
];

/// How many of the innermost open elements an implied end tag looks at.
const IMPLIED_WINDOW: usize = 64;

fn pop_to_nearest(
    stack: &mut Vec<Open>,
    open: &mut HashMap<Vec<u8>, usize>,
    foreign: &mut usize,
    names: &[&[u8]],
    bounds: &[&[u8]],
) {
    if !names.iter().any(|n| open.get(*n).copied().unwrap_or(0) > 0) {
        return;
    }
    // Looks only at the innermost elements, so the pass stays linear.
    let window = stack.len().saturating_sub(IMPLIED_WINDOW);
    let Some(at) = stack[window..]
        .iter()
        .rposition(|o| names.contains(&o.name.as_slice()) || bounds.contains(&o.name.as_slice()))
        .map(|at| window + at)
    else {
        return;
    };
    if !names.contains(&stack[at].name.as_slice()) {
        return;
    }
    for o in stack.drain(at..) {
        close(open, foreign, &o.name);
    }
}

struct Tag {
    name_end: usize,
    /// Index just past the closing `>`.
    end: usize,
    has_attributes: bool,
    self_closing: bool,
}

/// Reads a tag whose name starts at `name_start`, up to its `>`, skipping
/// quoted attribute values. `None` when the input ends inside the tag.
fn scan_tag(bytes: &[u8], name_start: usize) -> Option<Tag> {
    let mut j = name_start;
    while j < bytes.len() && !matches!(bytes[j], b'>' | b'/') && !bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    let name_end = j;
    let mut has_attributes = false;
    let mut last = 0u8;
    while j < bytes.len() {
        let c = bytes[j];
        match c {
            b'>' => {
                return Some(Tag {
                    name_end,
                    end: j + 1,
                    has_attributes,
                    self_closing: last == b'/',
                })
            }
            b'"' | b'\'' if last == b'=' => {
                j += 1 + memchr(c, &bytes[j + 1..])?;
            }
            _ if c.is_ascii_whitespace() => {}
            b'/' => {}
            _ => has_attributes = true,
        }
        if !c.is_ascii_whitespace() {
            last = c;
        }
        j += 1;
    }
    None
}

/// Index just past the end tag `</name …>` at or after `from`, matched
/// without regard to case.
fn find_end_tag(bytes: &[u8], from: usize, name: &[u8]) -> Option<usize> {
    let mut i = from;
    while let Some(offset) = find(&bytes[i..], b"</") {
        let at = i + offset + 2;
        let candidate = bytes.get(at..at + name.len());
        let after = bytes.get(at + name.len()).copied();
        if candidate.is_some_and(|c| c.eq_ignore_ascii_case(name))
            && after.is_some_and(|c| c == b'>' || c == b'/' || c.is_ascii_whitespace())
        {
            return Some(at + name.len() + memchr(b'>', &bytes[at + name.len()..])? + 1);
        }
        i = at;
    }
    None
}

/// Length of a comment's rest after `<!--`, through its end: `-->`, `--!>`,
/// or an abrupt `>` or `->` right at the start.
fn comment_end(rest: &[u8]) -> Option<usize> {
    if rest.starts_with(b">") {
        return Some(1);
    }
    if rest.starts_with(b"->") {
        return Some(2);
    }
    let mut i = 0;
    while let Some(offset) = find(&rest[i..], b"--") {
        let at = i + offset + 2;
        if rest.get(at) == Some(&b'>') {
            return Some(at + 1);
        }
        if rest.get(at..at + 2) == Some(b"!>") {
            return Some(at + 2);
        }
        i = at - 1;
    }
    None
}

fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
    haystack.iter().position(|&b| b == needle)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Unwraps every element nested deeper than [`MAX_DEPTH`] that has element
/// children, moving its children up to its ancestor at that depth in
/// document order. Elements holding only text (`<p>x</p>`, a link) stay.
/// An unrendered element (`<template>`, `<noscript>`, …) with element
/// children is dropped instead, so its content stays unseen.
/// Returns whether the tree changed.
pub(crate) fn flatten(doc: &mut Html) -> bool {
    let mut at_limit = Vec::new();
    let mut stack = vec![(doc.tree.root().id(), 0usize)];
    while let Some((id, depth)) = stack.pop() {
        let Some(node) = doc.tree.get(id) else {
            continue;
        };
        if depth == MAX_DEPTH {
            at_limit.push(id);
            continue;
        }
        stack.extend(node.children().map(|c| (c.id(), depth + 1)));
    }

    let mut changed = false;
    for limit in at_limit {
        let Some(node) = doc.tree.get(limit) else {
            continue;
        };
        let children: Vec<NodeId> = node.children().map(|c| c.id()).collect();
        let mut kept = Vec::new();
        let mut unwrapped = false;
        let mut work: Vec<NodeId> = children.iter().rev().copied().collect();
        while let Some(id) = work.pop() {
            let Some(n) = doc.tree.get(id) else {
                continue;
            };
            let unrendered = n
                .value()
                .as_element()
                .is_some_and(|el| UNRENDERED.contains(&el.name()));
            // A `<template>`'s content sits in a fragment node below it.
            if n.children()
                .any(|c| !matches!(c.value(), Node::Text(_) | Node::Comment(_)))
            {
                unwrapped = true;
                if unrendered {
                    // Its content was never shown; unwrapped, it would be.
                    continue;
                }
                let len = work.len();
                work.extend(n.children().map(|c| c.id()));
                work[len..].reverse();
            } else {
                kept.push(id);
            }
        }
        if !unwrapped {
            continue;
        }
        changed = true;
        for id in children.iter().chain(&kept) {
            if let Some(mut n) = doc.tree.get_mut(*id) {
                n.detach();
            }
        }
        if let Some(mut parent) = doc.tree.get_mut(limit) {
            for id in kept {
                parent.append_id(id);
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: usize, inner: &str) -> String {
        format!("{}{inner}{}", "<div>".repeat(depth), "</div>".repeat(depth))
    }

    fn tree_depth(doc: &Html) -> usize {
        let mut max = 0;
        let mut stack = vec![(doc.tree.root(), 0)];
        while let Some((node, depth)) = stack.pop() {
            max = max.max(depth);
            stack.extend(node.children().map(|c| (c, depth + 1)));
        }
        max
    }

    #[test]
    fn ordinary_html_is_borrowed_unchanged() {
        let html = "<!DOCTYPE html><html><head><style>p>a{}</style></head><body>\
                    <p>a<p>b<ul><li>x<li>y</ul><table><tr><td>1<td>2<tr><td>3</table>\
                    <!-- <div> --><svg><path d=\"M0\"/></svg><br>é</body></html>";
        assert!(matches!(limit_open_tags(html), Cow::Borrowed(_)));
    }

    #[test]
    fn comment_ends() {
        assert_eq!(comment_end(b">x"), Some(1));
        assert_eq!(comment_end(b"->x"), Some(2));
        assert_eq!(comment_end(b" a -->x"), Some(6));
        assert_eq!(comment_end(b" a --->x"), Some(7));
        assert_eq!(comment_end(b" a --!>x"), Some(7));
        assert_eq!(comment_end(b" a -- >"), None);
        assert_eq!(comment_end(b"-"), None);
    }

    #[test]
    fn repeated_documents_do_not_count_as_nesting() {
        let html = "<html><body><form><a href=\"#\"><div><b>hi</b></div>".repeat(3_000);
        assert!(matches!(limit_open_tags(&html), Cow::Borrowed(_)));
    }

    #[test]
    fn plain_tags_past_the_parse_depth_are_dropped() {
        let html = nested(MAX_PARSE_DEPTH + 10, "x");
        let out = limit_open_tags(&html);
        assert_eq!(out, nested(MAX_PARSE_DEPTH, "x"));
    }

    #[test]
    fn tags_with_attributes_are_kept() {
        let inner = "<span style=\"display:none\">secret</span>";
        let html = nested(MAX_PARSE_DEPTH + 10, inner);
        assert!(limit_open_tags(&html).contains(inner));
    }

    #[test]
    fn raw_text_is_not_read_as_tags() {
        let html = nested(
            MAX_PARSE_DEPTH + 1,
            "<script>if (a<b) document.write('<div>')</script></div>",
        );
        let out = limit_open_tags(&html);
        assert!(out.contains("<script>if (a<b) document.write('<div>')</script>"));
    }

    #[test]
    fn unterminated_input_never_panics() {
        for html in [
            "<",
            "<a",
            "<a href=\"",
            "</",
            "<!--",
            "<!",
            "<script>",
            "é<é",
            "<a b='>",
            "<p/",
            "<div><div",
        ] {
            let deep = format!("{}{html}", "<div>".repeat(MAX_PARSE_DEPTH + 1));
            let _ = limit_open_tags(&deep);
        }
    }

    #[test]
    fn flatten_caps_the_tree() {
        let mut doc = Html::parse_document(&nested(1_000, "<p>a</p><p>b</p>"));
        assert!(flatten(&mut doc));
        // Document, html, body, MAX_DEPTH - 2 `<div>`s, then `<p>` and text.
        assert_eq!(tree_depth(&doc), MAX_DEPTH + 2);
        let html = doc.html();
        assert!(html.contains("<p>a</p><p>b</p>"), "{html}");
    }

    #[test]
    fn flatten_leaves_shallow_trees_alone() {
        let mut doc = Html::parse_document(&nested(50, "<p>a</p>"));
        let before = doc.html();
        assert!(!flatten(&mut doc));
        assert_eq!(doc.html(), before);
    }
}
