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
//! [`limit_open_tags`] therefore removes nesting past a limit before the
//! parser sees it.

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

/// How deep [`limit_open_tags`] lets start tags without attributes nest
/// before it drops them. Far above [`MAX_DEPTH`], because its count of open
/// elements is an approximation of the parser's.
const MAX_PARSE_DEPTH: usize = 2_000;

/// How deep [`limit_open_tags`] lets start tags with attributes (and the
/// others it never drops alone) nest before it drops them with their
/// content. The depth counts only the elements the parser sees. Above [`MAX_PARSE_DEPTH`], so that a
/// link or a styled paragraph inside plain nesting cut at that limit stays.
/// Parse time grows with the square of this depth, which stays well under
/// 100 ms.
const MAX_ATTRIBUTED_DEPTH: usize = MAX_PARSE_DEPTH + 500;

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

/// Elements that change how the parser reads the tags after them: they bound
/// the scope in which an end tag finds its element (a `</div>` inside a
/// `<td>` does not close the `<div>` around the table), or switch to another
/// insertion mode or namespace. Dropping one alone could end an element that
/// hides text before the text, so they go with their content, like tags with
/// attributes.
const STRUCTURAL: &[&[u8]] = &[
    b"applet",
    b"caption",
    b"html",
    b"marquee",
    b"object",
    b"table",
    b"td",
    b"th",
    b"select",
    b"svg",
    b"math",
    b"mi",
    b"mo",
    b"mn",
    b"ms",
    b"mtext",
    b"annotation-xml",
    b"foreignobject",
    b"desc",
    b"title",
];

/// What an end tag does to the stack of open elements.
enum EndTag {
    /// The parser ignores it.
    Ignored,
    /// It closes the element at this index and everything above it.
    Closes(usize),
    /// Not found among the innermost [`IMPLIED_WINDOW`] elements.
    Unknown,
}

/// Elements the parser treats as special: an end tag of any other name
/// (`</span>`) is ignored once its search for an element of that name
/// reaches one of them.
const SPECIAL: &[&[u8]] = &[
    b"address",
    b"applet",
    b"area",
    b"article",
    b"aside",
    b"base",
    b"basefont",
    b"bgsound",
    b"blockquote",
    b"body",
    b"br",
    b"button",
    b"caption",
    b"center",
    b"col",
    b"colgroup",
    b"dd",
    b"details",
    b"dir",
    b"div",
    b"dl",
    b"dt",
    b"embed",
    b"fieldset",
    b"figcaption",
    b"figure",
    b"footer",
    b"form",
    b"frame",
    b"frameset",
    b"h1",
    b"h2",
    b"h3",
    b"h4",
    b"h5",
    b"h6",
    b"head",
    b"header",
    b"hgroup",
    b"hr",
    b"html",
    b"iframe",
    b"img",
    b"input",
    b"keygen",
    b"li",
    b"link",
    b"listing",
    b"main",
    b"marquee",
    b"menu",
    b"meta",
    b"nav",
    b"noembed",
    b"noframes",
    b"noscript",
    b"object",
    b"ol",
    b"p",
    b"param",
    b"plaintext",
    b"pre",
    b"script",
    b"search",
    b"section",
    b"select",
    b"source",
    b"style",
    b"summary",
    b"table",
    b"tbody",
    b"td",
    b"template",
    b"textarea",
    b"tfoot",
    b"th",
    b"thead",
    b"title",
    b"tr",
    b"track",
    b"ul",
    b"wbr",
    b"xmp",
];

/// Finds the element the end tag `name` closes as the parser does: special
/// and formatting elements only within their scope, which [`STRUCTURAL`]
/// elements bound (and `<ul>`/`<ol>` for `</li>`, `<button>` for `</p>`),
/// any other element only up to the first [`SPECIAL`] one.
fn end_tag_target(stack: &[Open], name: &[u8]) -> EndTag {
    let scoped = SPECIAL.contains(&name) || FORMATTING.contains(&name);
    let window = stack.len().saturating_sub(IMPLIED_WINDOW);
    for (at, o) in stack.iter().enumerate().skip(window).rev() {
        let n = o.name.as_slice();
        if n == name {
            return EndTag::Closes(at);
        }
        let stops = STRUCTURAL.contains(&n)
            || if scoped {
                (name == b"li" && matches!(n, b"ul" | b"ol")) || (name == b"p" && n == b"button")
            } else {
                SPECIAL.contains(&n)
            };
        if stops {
            return EndTag::Ignored;
        }
    }
    EndTag::Unknown
}

/// Formatting elements: the parser reopens one left open around later text,
/// and rearranges misnested ones (the adoption agency algorithm), so it may
/// end an element at another place than its end tag. Dropping one alone
/// could end an element that hides text before the text, so they go with
/// their content too.
const FORMATTING: &[&[u8]] = &[
    b"a", b"b", b"big", b"code", b"em", b"font", b"i", b"nobr", b"s", b"small", b"strike",
    b"strong", b"tt", b"u",
];

/// Elements the parser closes without their end tag when an ancestor's end
/// tag comes ("generate implied end tags"). None of them is a formatting
/// element, which the parser could reopen around later text.
const IMPLIED_END: &[&[u8]] = &[
    b"dd",
    b"dt",
    b"li",
    b"optgroup",
    b"option",
    b"p",
    b"rb",
    b"rp",
    b"rt",
    b"rtc",
];

/// An element [`limit_open_tags`] drops with everything inside it.
struct Skip {
    /// Where its start tag begins.
    start: usize,
    /// Its index in the stack of open elements.
    index: usize,
}

/// A `<style>` block [`limit_open_tags`] found.
struct Style {
    /// Where its start tag begins.
    start: usize,
    /// Where its start tag ends.
    content: usize,
    /// Where its end tag ends, if it has one.
    end: Option<usize>,
    /// Met while an `<svg>` or `<math>` was open, where the parser may read
    /// its content as markup.
    foreign: bool,
}

impl Style {
    /// Whether anything in it may be read as markup in place, so that
    /// moving it could take away tags that apply to the text after it.
    fn may_hold_markup(&self, bytes: &[u8]) -> bool {
        if !self.foreign {
            return false;
        }
        memchr(b'<', &bytes[self.content..self.content_end(bytes)]).is_some()
    }

    /// Where its content ends: at its end tag, or at the end of the input.
    fn content_end(&self, bytes: &[u8]) -> usize {
        match self.end {
            // The last `<` of a terminated block starts its end tag.
            Some(end) => bytes[self.content..end]
                .iter()
                .rposition(|&b| b == b'<')
                .map_or(end, |at| self.content + at),
            None => bytes.len(),
        }
    }
}

/// The end tag of a `<style>` read as markup, remembered for the next one,
/// so that many unterminated blocks don't each search the rest of the input.
#[derive(Default)]
struct StyleEnds {
    /// Where the last search started, and the end tag it found.
    last: Option<(usize, Option<(usize, usize)>)>,
}

impl StyleEnds {
    fn find(&mut self, bytes: &[u8], from: usize) -> Option<usize> {
        if let Some((searched, found)) = self.last {
            if searched <= from && found.is_none_or(|(start, _)| from <= start) {
                return found.map(|(_, end)| end);
            }
        }
        let found = find_end_tag_at(bytes, from, b"style");
        self.last = Some((from, found));
        found.map(|(_, end)| end)
    }
}

struct Open {
    name: Vec<u8>,
    /// Where its start tag begins.
    start: usize,
    /// Dropped alone: its start tag goes, its content stays.
    dropped: bool,
    /// Whether the parser sees it: neither dropped nor inside a [`Skip`].
    seen: bool,
}

/// Removes the start tags that nest deeper than [`MAX_PARSE_DEPTH`] by a
/// linear count of open elements that approximates the parser's, so that
/// parsing stays linear (issues #120, #126). Returns `html` unchanged
/// otherwise.
///
/// A start tag without attributes goes with its end tag, and its content
/// stays. A start tag with attributes, of an unrendered element such as
/// `<template>`, or of a [`STRUCTURAL`] or [`FORMATTING`] element goes with
/// everything inside it, text included, once it nests deeper than
/// [`MAX_ATTRIBUTED_DEPTH`]: a `style`, `hidden`, `class` or colour
/// attribute may hide that text, and dropping it can never show what was
/// hidden.
///
/// Where the count cannot tell for sure where the parser ends a dropped
/// element, everything from its start tag to the end of the input goes, so
/// that no element that hides text can end before the text: when an end tag
/// closes other elements than its own and the parser might rearrange or
/// ignore it, or when an element dropped with its content is closed by
/// another tag than its own end tag.
///
/// Only the parse time depends on the count being right: [`flatten`] caps
/// the parsed tree exactly.
pub(crate) fn limit_open_tags(html: &str) -> Cow<'_, str> {
    let bytes = html.as_bytes();
    let mut stack: Vec<Open> = Vec::new();
    let mut counts = Counts {
        open: HashMap::new(),
        foreign: 0,
        depth: 0,
    };
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut skip: Option<Skip> = None;
    // Everything from here to the end of the input goes.
    let mut cut: Option<usize> = None;
    // Every `<style>` block: their rules apply to the whole document, so
    // dropping one could show text it hides elsewhere. Those inside what
    // goes are kept.
    let mut styles: Vec<Style> = Vec::new();
    let mut style_ends = StyleEnds::default();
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

        if cut.is_some() {
            // Everything from here goes, except `<style>` blocks, which the
            // rest of the document still needs.
            if !is_end && name == b"plaintext" && counts.foreign == 0 {
                break;
            }
            if name == b"svg" || name == b"math" {
                if is_end {
                    counts.foreign = counts.foreign.saturating_sub(1);
                } else if !tag.self_closing {
                    counts.foreign += 1;
                }
            }
            if !is_end && name == b"style" && counts.foreign > 0 {
                // The parser may have left the `<svg>` at an HTML tag the
                // count does not follow; kept at the top, it can only hide
                // more.
                styles.push(Style {
                    start,
                    content: tag.end,
                    end: style_ends.find(bytes, tag.end),
                    foreign: true,
                });
            }
            if !is_end && RAW_TEXT.contains(&name.as_slice()) && counts.foreign == 0 {
                let end = find_end_tag(bytes, tag.end, &name);
                if name == b"style" {
                    styles.push(Style {
                        start,
                        content: tag.end,
                        end,
                        foreign: false,
                    });
                }
                match end {
                    Some(end) => i = end,
                    None => break,
                }
            }
            continue;
        }

        if is_end {
            if !counts.is_open(&name) {
                continue;
            }
            let (at, certain) = match end_tag_target(&stack, &name) {
                EndTag::Ignored => continue,
                EndTag::Closes(at) => (at, true),
                // Past the window: pop to the innermost element of that name.
                EndTag::Unknown => match stack.iter().rposition(|o| o.name == name) {
                    Some(at) => (at, false),
                    None => continue,
                },
            };
            let popped: Vec<Open> = stack.drain(at..).collect();
            for o in &popped {
                counts.close(o);
            }
            let (matched, above) = popped.split_first().expect("at < len");
            // The parser rearranges misnested formatting elements (the
            // adoption agency algorithm).
            let rearranged = !certain
                || (FORMATTING.contains(&name.as_slice())
                    && above
                        .iter()
                        .any(|o| !IMPLIED_END.contains(&o.name.as_slice())));
            if let Some(s) = &skip {
                // A formatting element left open inside would be reopened
                // around the text after it.
                if rearranged
                    || above
                        .iter()
                        .any(|o| FORMATTING.contains(&o.name.as_slice()))
                {
                    cut = Some(s.start);
                    continue;
                }
                if s.index == stack.len() {
                    removed.push((s.start, tag.end));
                    skip = None;
                } else if s.index > stack.len() {
                    // Closed by an ancestor's end tag.
                    cut = Some(s.start);
                    continue;
                }
                continue;
            }
            if rearranged {
                if let Some(o) = popped.iter().find(|o| o.dropped) {
                    // The parser may end it elsewhere, so its end tag may
                    // still come.
                    cut = Some(o.start);
                    continue;
                }
            }
            if matched.dropped {
                removed.push((start, tag.end));
            }
            continue;
        }

        // In `<svg>` and `<math>`, these are ordinary elements.
        if name == b"plaintext" && counts.foreign == 0 {
            break;
        }
        if name == b"style" && counts.foreign > 0 {
            // As in cut mode above. Recorded wherever it is, so that it
            // keeps its place in the cascade when the others move.
            styles.push(Style {
                start,
                content: tag.end,
                end: style_ends.find(bytes, tag.end),
                foreign: true,
            });
        }
        if RAW_TEXT.contains(&name.as_slice()) && counts.foreign == 0 {
            let end = find_end_tag(bytes, tag.end, &name);
            if name == b"style" {
                styles.push(Style {
                    start,
                    content: tag.end,
                    end,
                    foreign: false,
                });
            }
            match end {
                Some(end) => i = end,
                None => break,
            }
            continue;
        }
        if VOID.contains(&name.as_slice()) || (tag.self_closing && counts.foreign > 0) {
            continue;
        }
        if counts.is_open(&name) && matches!(name.as_slice(), b"html" | b"head" | b"body" | b"form")
        {
            // The parser ignores a second one.
            continue;
        }
        let implied = close_implied(&mut stack, &mut counts, &name);
        if let Some(s) = skip.as_ref().filter(|s| s.index >= stack.len()) {
            // Closed by this start tag, as a `<p>` by a `<div>`.
            if !implied {
                cut = Some(s.start);
                continue;
            }
            removed.push((s.start, start));
            skip = None;
        }
        let mut dropped = false;
        if skip.is_none() {
            if tag.has_attributes
                || STRUCTURAL.contains(&name.as_slice())
                || FORMATTING.contains(&name.as_slice())
                || UNRENDERED.iter().any(|u| u.as_bytes() == name)
            {
                if counts.depth >= MAX_ATTRIBUTED_DEPTH {
                    skip = Some(Skip {
                        start,
                        index: stack.len(),
                    });
                }
            } else if counts.depth >= MAX_PARSE_DEPTH {
                dropped = true;
                removed.push((start, tag.end));
            }
        }
        let o = Open {
            name,
            start,
            dropped,
            seen: !dropped && skip.is_none(),
        };
        counts.push(&o);
        stack.push(o);
    }

    if let Some(s) = skip {
        cut = Some(cut.map_or(s.start, |c| c.min(s.start)));
    }
    if let Some(cut) = cut {
        cut_from(&mut removed, cut, html.len());
    }
    if removed.is_empty() {
        return Cow::Borrowed(html);
    }
    // The kept `<style>` blocks go first, after a leading doctype, where the
    // parser always reads them as style sheets: where they were dropped, an
    // `<svg>` may be open, which would read their content as markup. The
    // others move with them, so that their rules keep their order in the
    // cascade.
    let mut kept = String::new();
    if any_kept(&styles, &removed) {
        // Moving a block the parser may read as markup could take away an
        // element that hides the text after it, so the rest goes from there.
        if let Some(s) = styles
            .iter()
            .find(|s| !is_removed(&removed, s.start) && s.may_hold_markup(bytes))
        {
            cut_from(&mut removed, s.start, html.len());
        }
        let mut moved = Vec::new();
        let mut ranges = removed.iter().peekable();
        for s in &styles {
            if s.foreign {
                // Where it was, the parser read its tags as markup and its
                // text as the rules; at the top, it reads both as rules, and
                // a tag would break the selector after it.
                kept.push_str("<style>");
                push_text(&mut kept, html, s.content, s.content_end(bytes));
                kept.push_str("</style>");
            } else {
                match s.end {
                    Some(end) => kept.push_str(&html[s.start..end]),
                    // Closed, so it does not take in the rest of the document.
                    None => {
                        kept.push_str(&html[s.start..]);
                        kept.push_str("\n</style>");
                    }
                }
            }
            while ranges.next_if(|&&(_, e)| e <= s.start).is_some() {}
            if !ranges.peek().is_some_and(|&&(start, _)| start <= s.start) {
                moved.push((s.start, s.end.unwrap_or(html.len())));
            }
        }
        removed.extend(moved);
        removed.sort_unstable();
    }
    let mut out = String::with_capacity(html.len() + kept.len());
    let mut copied = doctype_end(html);
    out.push_str(&html[..copied]);
    out.push_str(&kept);
    for (start, end) in removed {
        if start > copied {
            out.push_str(&html[copied..start]);
        }
        copied = copied.max(end);
    }
    out.push_str(&html[copied..]);
    Cow::Owned(out)
}

/// Appends the rules of a `<style>` in `<svg>` whose content is
/// `html[from..to]`: the text the parser puts right inside it, with the
/// content of its CDATA sections, up to a `<style>` nested in it, which is
/// copied on its own. Text after the parser ended it (at `</svg>` or at an
/// HTML tag) can only come after its rules there.
fn push_text(out: &mut String, html: &str, from: usize, to: usize) {
    // Also where a CDATA section holds one, so that no two blocks read the
    // same input.
    let to = next_style_tag(&html.as_bytes()[..to], from).unwrap_or(to);
    let bytes = &html.as_bytes()[..to];
    // Elements open inside it, whose text is not its own.
    let mut depth = 0usize;
    let mut i = from;
    while let Some(offset) = memchr(b'<', &bytes[i..]) {
        let at = i + offset;
        if depth == 0 {
            out.push_str(&html[i..at]);
        }
        let rest = &bytes[at..];
        let is_end = rest.get(1) == Some(&b'/');
        let name_start = at + 1 + usize::from(is_end);
        i = if rest.starts_with(b"<![CDATA[") {
            let text = at + 9;
            let end = find(&bytes[text..], b"]]>").map_or(to, |end| text + end);
            if depth == 0 {
                out.push_str(&html[text..end]);
            }
            (end + 3).min(to)
        } else if rest.starts_with(b"<!--") {
            comment_end(&bytes[at + 4..]).map_or(to, |end| at + 4 + end)
        } else if bytes.get(name_start).is_some_and(u8::is_ascii_alphabetic) {
            let Some(tag) = scan_tag(bytes, name_start) else {
                break;
            };
            if is_end {
                depth = depth.saturating_sub(1);
            } else if !tag.self_closing {
                depth += 1;
            }
            tag.end
        } else if matches!(rest.get(1), Some(b'!' | b'?' | b'/')) {
            memchr(b'>', rest).map_or(to, |end| at + end + 1)
        } else {
            if depth == 0 {
                out.push('<');
            }
            at + 1
        };
    }
    if depth == 0 {
        out.push_str(&html[i..to]);
    }
}

/// Where the next `<style` start tag begins at or after `from`.
fn next_style_tag(bytes: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while let Some(offset) = memchr(b'<', &bytes[i..]) {
        let at = i + offset;
        let name = bytes.get(at + 1..at + 6);
        let after = bytes.get(at + 6).copied();
        if name.is_some_and(|n| n.eq_ignore_ascii_case(b"style"))
            && after.is_none_or(|c| c == b'>' || c == b'/' || c.is_ascii_whitespace())
        {
            return Some(at);
        }
        i = at + 1;
    }
    None
}

/// Removes everything from `cut` to `len`, past what `removed` already holds.
fn cut_from(removed: &mut Vec<(usize, usize)>, cut: usize, len: usize) {
    removed.retain(|&(start, _)| start < cut);
    removed.push((cut, len));
}

/// Whether any `<style>` block starts inside a removed range. Both are in
/// order.
fn any_kept(styles: &[Style], removed: &[(usize, usize)]) -> bool {
    let mut ranges = removed.iter().peekable();
    styles.iter().any(|s| {
        while ranges.next_if(|&&(_, e)| e <= s.start).is_some() {}
        ranges.peek().is_some_and(|&&(start, _)| start <= s.start)
    })
}

/// Whether `at` lies inside a removed range. They are in order.
fn is_removed(removed: &[(usize, usize)], at: usize) -> bool {
    let after = removed.partition_point(|&(start, _)| start <= at);
    after > 0 && at < removed[after - 1].1
}

/// Index just past a doctype that starts `html` after whitespace, or 0.
fn doctype_end(html: &str) -> usize {
    let trimmed = html.trim_start();
    let at = html.len() - trimmed.len();
    if trimmed
        .get(..9)
        .is_some_and(|d| d.eq_ignore_ascii_case("<!doctype"))
    {
        if let Some(end) = memchr(b'>', &trimmed.as_bytes()[9..]) {
            return at + 9 + end + 1;
        }
    }
    0
}

/// The counts kept alongside the stack of open elements.
struct Counts {
    /// How many elements of each name are open, so an end tag without a
    /// matching start tag costs no scan of the stack.
    open: HashMap<Vec<u8>, usize>,
    /// How many `<svg>` and `<math>` elements are open.
    foreign: usize,
    /// How many open elements the parser sees ([`Open::seen`]).
    depth: usize,
}

impl Counts {
    fn is_open(&self, name: &[u8]) -> bool {
        self.open.get(name).copied().unwrap_or(0) > 0
    }

    fn push(&mut self, o: &Open) {
        *self.open.entry(o.name.clone()).or_insert(0) += 1;
        if o.name == b"svg" || o.name == b"math" {
            self.foreign += 1;
        }
        self.depth += usize::from(o.seen);
    }

    fn close(&mut self, o: &Open) {
        if let Some(count) = self.open.get_mut(&o.name) {
            *count = count.saturating_sub(1);
        }
        if o.name == b"svg" || o.name == b"math" {
            self.foreign = self.foreign.saturating_sub(1);
        }
        self.depth -= usize::from(o.seen);
    }
}

/// Pops the elements that the start tag `name` implicitly closes, as the
/// parser does for an unclosed `<p>`, `<li>` or `<td>`: up to the nearest of
/// them, unless an element that bounds its scope comes first. Returns
/// whether every popped element is one of [`IMPLIED_END`].
fn close_implied(stack: &mut Vec<Open>, counts: &mut Counts, name: &[u8]) -> bool {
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
    let mut implied = pop_to_nearest(stack, counts, closes, bounds);
    if name == b"tr" {
        // The row's cell was closed with the row.
        return implied;
    }
    if CLOSES_P.contains(&name) {
        implied &= pop_to_nearest(stack, counts, &[b"p"], P_SCOPE);
    }
    implied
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
    counts: &mut Counts,
    names: &[&[u8]],
    bounds: &[&[u8]],
) -> bool {
    if !names.iter().any(|n| counts.is_open(n)) {
        return true;
    }
    // Looks only at the innermost elements, so the pass stays linear.
    let window = stack.len().saturating_sub(IMPLIED_WINDOW);
    let Some(at) = stack[window..]
        .iter()
        .rposition(|o| names.contains(&o.name.as_slice()) || bounds.contains(&o.name.as_slice()))
        .map(|at| window + at)
    else {
        return true;
    };
    if !names.contains(&stack[at].name.as_slice()) {
        return true;
    }
    let mut implied = true;
    for o in stack.drain(at..) {
        implied &= IMPLIED_END.contains(&o.name.as_slice());
        counts.close(&o);
    }
    implied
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
    find_end_tag_at(bytes, from, name).map(|(_, end)| end)
}

/// Where the end tag [`find_end_tag`] finds starts, and where it ends.
fn find_end_tag_at(bytes: &[u8], from: usize, name: &[u8]) -> Option<(usize, usize)> {
    let mut i = from;
    while let Some(offset) = find(&bytes[i..], b"</") {
        let at = i + offset + 2;
        let candidate = bytes.get(at..at + name.len());
        let after = bytes.get(at + name.len()).copied();
        if candidate.is_some_and(|c| c.eq_ignore_ascii_case(name))
            && after.is_some_and(|c| c == b'>' || c == b'/' || c.is_ascii_whitespace())
        {
            let end = at + name.len() + memchr(b'>', &bytes[at + name.len()..])? + 1;
            return Some((at - 2, end));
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
    fn tags_with_attributes_go_with_their_content_past_their_depth() {
        let open = "<div class=\"a\">";
        let html = format!(
            "{}x{}after",
            open.repeat(MAX_ATTRIBUTED_DEPTH + 10),
            "</div>".repeat(MAX_ATTRIBUTED_DEPTH + 10)
        );
        let expected = format!(
            "{}{}after",
            open.repeat(MAX_ATTRIBUTED_DEPTH),
            "</div>".repeat(MAX_ATTRIBUTED_DEPTH)
        );
        assert_eq!(limit_open_tags(&html), expected);
    }

    #[test]
    fn formatting_and_structural_tags_go_with_their_content() {
        for tag in ["b", "font", "table", "td", "object", "svg"] {
            let html = format!(
                "{}<{tag}>x</{tag}>after",
                "<div class=\"a\">".repeat(MAX_ATTRIBUTED_DEPTH)
            );
            let out = limit_open_tags(&html);
            assert!(!out.contains('x'), "{tag}");
            assert!(out.ends_with("after"), "{tag}");
        }
    }

    #[test]
    fn an_unclosed_element_inside_a_dropped_one_cuts_the_rest() {
        // The parser reopens the `<font>` around `after`.
        let prefix = "<div class=\"a\">".repeat(MAX_ATTRIBUTED_DEPTH);
        let html = format!("{prefix}<div class=\"h\"><font>x</div>after");
        assert_eq!(limit_open_tags(&html), prefix);
    }

    #[test]
    fn a_dropped_element_closed_by_an_ancestor_cuts_the_rest() {
        let prefix = "<div class=\"a\">".repeat(MAX_ATTRIBUTED_DEPTH - 1);
        let html = format!("<section>{prefix}<div class=\"h\">x</section>after");
        assert_eq!(limit_open_tags(&html), format!("<section>{prefix}"));
    }

    #[test]
    fn sloppy_plain_nesting_keeps_the_text_after_it() {
        let html = format!(
            "{}<span>x{}after",
            "<div>".repeat(MAX_PARSE_DEPTH + 10),
            "</div>".repeat(MAX_PARSE_DEPTH + 10)
        );
        let out = limit_open_tags(&html);
        assert!(out.contains('x'));
        assert!(out.ends_with("after"));
    }

    #[test]
    fn a_misnested_end_tag_past_a_dropped_tag_cuts_the_rest() {
        // The adoption agency keeps the `<div>` open past `</font>`.
        let prefix = "<div>".repeat(MAX_PARSE_DEPTH);
        let html = format!("{prefix}<font><div></font></div>after");
        assert_eq!(limit_open_tags(&html), format!("{prefix}<font>"));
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
