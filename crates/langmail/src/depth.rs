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
    b"template",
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

/// Finds the index of the element the end tag `name` closes as the parser
/// does, or `None` when the parser ignores it: special and formatting
/// elements only within their scope, which [`STRUCTURAL`] elements bound
/// (and `<ul>`/`<ol>` for `</li>`, `<button>` for `</p>`), any other element
/// only up to the first [`SPECIAL`] one. Takes constant time at any depth,
/// so the pass stays linear (issue #141).
fn end_tag_target(stack: &[Open], counts: &Counts, name: &[u8]) -> Option<usize> {
    let target = counts.nearest(name)?;
    let top = stack.last()?;
    let stop = if SPECIAL.contains(&name) || FORMATTING.contains(&name) {
        let extra = match name {
            b"li" => counts.nearest_of(&[b"ul", b"ol"]),
            b"p" => counts.nearest(b"button"),
            _ => None,
        };
        top.structural.max(extra)
    } else {
        top.special
    };
    // A target that bounds its own scope (`</td>`) is its own stop.
    (stop <= Some(target)).then_some(target)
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

struct Open {
    name: Vec<u8>,
    /// The index of the nearest [`STRUCTURAL`] element at or below this one
    /// in the stack of open elements.
    structural: Option<usize>,
    /// The same for [`SPECIAL`] and [`STRUCTURAL`] elements.
    special: Option<usize>,
    /// The same for the elements at which a `<li>`, `<dd>` or `<dt>` start
    /// tag stops looking for one to close: [`SPECIAL`] and [`STRUCTURAL`]
    /// ones other than [`LIST_ITEM_PASSES`].
    list_item_stop: Option<usize>,
    /// The index of the nearest element at or below this one that is
    /// neither [`SPECIAL`] nor [`STRUCTURAL`], as it was when this one was
    /// pushed.
    plain: Option<usize>,
    /// Where its start tag begins.
    start: usize,
    /// Dropped alone: its start tag goes, its content stays.
    dropped: bool,
    /// Whether the parser sees it: neither dropped nor inside a [`Skip`].
    seen: bool,
    /// Taken off the parser's stack by the adoption agency algorithm
    /// ([`adopt`]) while the elements above it stay open. It keeps its slot,
    /// so that no index above it shifts, but no longer counts as open.
    gone: bool,
}

/// Removes the start tags that nest deeper than [`MAX_PARSE_DEPTH`] by a
/// linear count of open elements that approximates the parser's, so that
/// parsing stays linear (issues #120, #126, #141). Returns `html` unchanged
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
/// another tag than its own end tag, or when the parser takes a misnested
/// formatting element off its stack while keeping a dropped element above
/// it open ([`adopt`]).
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
        dropped: 0,
        first_dropped: None,
        unsure: None,
    };
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut skip: Option<Skip> = None;
    // Everything from here to the end of the input goes.
    let mut cut: Option<usize> = None;
    // Every `<style>` block, with where its end tag ends if it has one:
    // their rules apply to the whole document, so dropping one could show
    // text it hides elsewhere. Those inside what goes are kept.
    let mut styles: Vec<(usize, Option<usize>)> = Vec::new();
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
                styles.push((start, find_end_tag(bytes, tag.end, &name)));
            }
            if !is_end && RAW_TEXT.contains(&name.as_slice()) && counts.foreign == 0 {
                let end = find_end_tag(bytes, tag.end, &name);
                if name == b"style" {
                    styles.push((start, end));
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
            let Some(at) = end_tag_target(&stack, &counts, &name) else {
                continue;
            };
            if FORMATTING.contains(&name.as_slice())
                && stack.last().and_then(|o| o.special) > Some(at)
            {
                // The parser takes the element off its stack and leaves the
                // special element above it open (the adoption agency
                // algorithm).
                if let Some(s) = &skip {
                    cut = Some(s.start);
                } else if let Err(start) = adopt(&mut stack, &mut counts, at, None) {
                    cut = Some(start);
                }
                continue;
            }
            let unsure = counts.unsure_at(at);
            let popped: Vec<Open> = stack.drain(at..).collect();
            for o in &popped {
                counts.close(o);
            }
            counts.trim(stack.len());
            if unsure {
                if let Some(o) = popped.iter().find(|o| o.dropped) {
                    // The parser may have removed the element (`adopt`), so
                    // the end tags of the dropped ones may still come.
                    cut = Some(o.start);
                    continue;
                }
            }
            let (matched, above) = popped.split_first().expect("at < len");
            // The parser rearranges misnested formatting elements (the
            // adoption agency algorithm).
            let rearranged = FORMATTING.contains(&name.as_slice())
                && above
                    .iter()
                    .any(|o| !o.gone && !IMPLIED_END.contains(&o.name.as_slice()));
            if let Some(s) = &skip {
                // A formatting element left open inside would be reopened
                // around the text after it.
                if rearranged
                    || above
                        .iter()
                        .any(|o| !o.gone && FORMATTING.contains(&o.name.as_slice()))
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
        if name == b"style" && counts.foreign > 0 && skip.is_some() {
            // As in cut mode above.
            styles.push((start, find_end_tag(bytes, tag.end, &name)));
        }
        if RAW_TEXT.contains(&name.as_slice()) && counts.foreign == 0 {
            let end = find_end_tag(bytes, tag.end, &name);
            if name == b"style" {
                styles.push((start, end));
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
        if TABLE_PARTS.contains(&name.as_slice())
            && counts.foreign == 0
            && !counts.is_open(b"table")
            && !counts.is_open(b"template")
        {
            // The parser ignores them outside a table.
            continue;
        }
        let (changed, implied) = match close_implied(
            &mut stack,
            &mut counts,
            &name,
            skip.as_ref().map(|s| s.start),
        ) {
            Ok(closed) => closed,
            Err(start) => {
                cut = Some(start);
                continue;
            }
        };
        if let Some(s) = skip.as_ref().filter(|s| s.index >= changed) {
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
        let below = stack.last();
        let at = stack.len();
        let structural = STRUCTURAL.contains(&name.as_slice());
        let special = structural || SPECIAL.contains(&name.as_slice());
        let inherit = |is: bool, of: fn(&Open) -> Option<usize>| {
            if is {
                Some(at)
            } else {
                below.and_then(of)
            }
        };
        let o = Open {
            plain: inherit(!special, |b| b.plain),
            structural: inherit(structural, |b| b.structural),
            special: inherit(special, |b| b.special),
            list_item_stop: inherit(
                special && !LIST_ITEM_PASSES.contains(&name.as_slice()),
                |b| b.list_item_stop,
            ),
            name,
            start,
            dropped,
            seen: !dropped && skip.is_none(),
            gone: false,
        };
        counts.push(&o, at);
        stack.push(o);
    }

    if let Some(s) = skip {
        cut = Some(cut.map_or(s.start, |c| c.min(s.start)));
    }
    if let Some(cut) = cut {
        removed.retain(|&(start, _)| start < cut);
        removed.push((cut, html.len()));
    }
    if removed.is_empty() {
        return Cow::Borrowed(html);
    }
    // The kept `<style>` blocks go first, after a leading doctype, where the
    // parser always reads them as style sheets: where they were dropped, an
    // `<svg>` may be open, which would read their content as markup. The
    // others move with them, so that their rules keep their order in the
    // cascade.
    let mut ranges = removed.iter().peekable();
    let any_kept = styles.iter().any(|&(start, _)| {
        while ranges.next_if(|&&(_, e)| e <= start).is_some() {}
        ranges.peek().is_some_and(|&&(s, _)| s <= start)
    });
    let mut kept = String::new();
    if any_kept {
        let mut moved = Vec::new();
        let mut ranges = removed.iter().peekable();
        for &(start, end) in &styles {
            match end {
                Some(end) => kept.push_str(&html[start..end]),
                // Closed, so it does not take in the rest of the document.
                None => {
                    kept.push_str(&html[start..]);
                    kept.push_str("\n</style>");
                }
            }
            while ranges.next_if(|&&(_, e)| e <= start).is_some() {}
            if !ranges.peek().is_some_and(|&&(s, _)| s <= start) {
                moved.push((start, end.unwrap_or(html.len())));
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
        out.push_str(&html[copied..start]);
        copied = end;
    }
    out.push_str(&html[copied..]);
    Cow::Owned(out)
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
    /// The indices in the stack of the open elements of each name, innermost
    /// last, so that finding the nearest one costs no scan of the stack.
    open: HashMap<Vec<u8>, Vec<usize>>,
    /// How many `<svg>` and `<math>` elements are open.
    foreign: usize,
    /// How many open elements the parser sees ([`Open::seen`]).
    depth: usize,
    /// How many open elements are [`Open::dropped`].
    dropped: usize,
    /// Where the start tag of the outermost of them begins.
    first_dropped: Option<usize>,
    /// The indices, from and to, of open elements that the parser may have
    /// removed from its stack while the count keeps them ([`adopt`]).
    unsure: Option<(usize, usize)>,
}

impl Counts {
    fn is_open(&self, name: &[u8]) -> bool {
        self.nearest(name).is_some()
    }

    /// The index of the innermost open element named `name`.
    fn nearest(&self, name: &[u8]) -> Option<usize> {
        self.open.get(name).and_then(|at| at.last().copied())
    }

    /// The index of the innermost open element with one of `names`.
    fn nearest_of(&self, names: &[&[u8]]) -> Option<usize> {
        names.iter().filter_map(|n| self.nearest(n)).max()
    }

    fn unsure_at(&self, at: usize) -> bool {
        self.unsure
            .is_some_and(|(from, to)| (from..to).contains(&at))
    }

    /// Forgets the unsure elements at `len` and above, which were popped.
    fn trim(&mut self, len: usize) {
        self.unsure = self
            .unsure
            .map(|(from, to)| (from, to.min(len)))
            .filter(|(from, to)| from < to);
    }

    fn push(&mut self, o: &Open, at: usize) {
        self.open.entry(o.name.clone()).or_default().push(at);
        if o.name == b"svg" || o.name == b"math" {
            self.foreign += 1;
        }
        self.depth += usize::from(o.seen);
        if o.dropped && self.dropped == 0 {
            self.first_dropped = Some(o.start);
        }
        self.dropped += usize::from(o.dropped);
    }

    fn close(&mut self, o: &Open) {
        if o.gone {
            // Its index left the list when it went.
            return;
        }
        // A drain closes the innermost elements, so each name's closed
        // indices are the last ones of its list.
        if let Some(at) = self.open.get_mut(&o.name) {
            at.pop();
        }
        if o.name == b"svg" || o.name == b"math" {
            self.foreign = self.foreign.saturating_sub(1);
        }
        self.depth -= usize::from(o.seen);
        self.dropped -= usize::from(o.dropped);
        if self.dropped == 0 {
            self.first_dropped = None;
        }
    }
}

/// Start tags of table parts, which the parser ignores outside a table.
const TABLE_PARTS: &[&[u8]] = &[
    b"caption",
    b"colgroup",
    b"tbody",
    b"td",
    b"tfoot",
    b"th",
    b"thead",
    b"tr",
];

/// Special elements that a `<li>`, `<dd>` or `<dt>` start tag looks past
/// for one to close, and those it closes.
const LIST_ITEM_PASSES: &[&[u8]] = &[b"address", b"div", b"p", b"li", b"dd", b"dt"];

/// Pops the elements that the start tag `name` implicitly closes, as the
/// parser does for an unclosed `<p>`, `<li>` or `<td>`: up to the nearest of
/// them, unless an element that bounds its scope comes first. Returns
/// the lowest index it changed and whether every popped element is one of
/// [`IMPLIED_END`], or where to cut as [`adopt`] says. Takes constant time
/// at any depth, besides the elements it pops, so the pass stays linear
/// (issue #141).
fn close_implied(
    stack: &mut Vec<Open>,
    counts: &mut Counts,
    name: &[u8],
    skipping: Option<usize>,
) -> Result<(usize, bool), usize> {
    let target = match name {
        b"li" | b"dd" | b"dt" => {
            // Up to the nearest special element but `<address>`, `<div>`
            // and `<p>`, which includes the other kind of list item.
            let (closes, other): (&[&[u8]], &[&[u8]]) = if name == b"li" {
                (&[b"li"], &[b"dd", b"dt"])
            } else {
                (&[b"dd", b"dt"], &[b"li"])
            };
            let stop = stack
                .last()
                .and_then(|o| o.list_item_stop)
                .max(counts.nearest_of(other));
            counts.nearest_of(closes).filter(|&at| Some(at) > stop)
        }
        // Only when it is the current node.
        b"option" => stack
            .last()
            .filter(|o| o.name == b"option")
            .map(|_| stack.len() - 1),
        b"td" | b"th" => nearest_in_scope(counts, &[b"td", b"th"], &[b"table"]),
        b"tr" => nearest_in_scope(counts, &[b"tr"], &[b"table"]),
        // A new link or `<nobr>` closes the open one, with what is above it
        // unless a special element is (issue #153).
        b"a" | b"nobr" => {
            let at = nearest_in_scope(counts, &[name], &[b"table", b"td", b"th"]);
            if let Some(at) = at.filter(|&at| stack.last().and_then(|o| o.special) > Some(at)) {
                adopt(stack, counts, at, skipping)?;
                return Ok((at, false));
            }
            at
        }
        _ => None,
    };
    let mut implied = match target {
        Some(at) => pop_from(stack, counts, at)?,
        None => true,
    };
    if name == b"tr" {
        // The row's cell was closed with the row.
        return Ok((stack.len(), implied));
    }
    if CLOSES_P.contains(&name) {
        if let Some(at) = nearest_in_scope(counts, &[b"p"], P_SCOPE) {
            implied &= pop_from(stack, counts, at)?;
        }
    }
    Ok((stack.len(), implied))
}

/// Takes the formatting element at `at`, below a special element, off the
/// count as the parser's adoption agency algorithm takes it off its stack,
/// leaving the elements above it open (issue #153). Where every element
/// above it is special, that is all the parser does, unless more than eight
/// are: it then gives up and leaves a copy of the element open, so the
/// count is one short per such element, which never grows past the limit,
/// since the pass then drops the special elements.
///
/// Otherwise the parser also removes the elements above it that are neither
/// special nor formatting, and pops those above the last special one. The
/// count keeps them, so it counts more, never less, but an end tag may then
/// close one of them in the count that the parser ignores. Where it pops
/// dropped elements with it, their end tags would stay in the output and
/// close other elements than in the parser, so those elements are marked
/// unsure ([`Counts::unsure`]) and such an end tag cuts the rest. So
/// besides the case above, the count is never short. Where a
/// dropped element or a [`Skip`] (`skipping`, where it starts) is already
/// open, this returns `Err` with where to cut right away: the first of their
/// start tags, since what comes before it parses as it did.
fn adopt(
    stack: &mut [Open],
    counts: &mut Counts,
    at: usize,
    skipping: Option<usize>,
) -> Result<(), usize> {
    if stack.last().and_then(|o| o.plain) > Some(at) {
        // What comes before the first dropped tag parses as it did.
        let first = match (counts.first_dropped, skipping) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if let Some(first) = first {
            return Err(first);
        }
        let (from, to) = (at + 1, stack.len());
        counts.unsure = Some(
            counts
                .unsure
                .map_or((from, to), |(f, t)| (f.min(from), t.max(to))),
        );
    }
    let o = &mut stack[at];
    // Found as the innermost element of its name, so it is the last one of
    // its list.
    if let Some(open) = counts.open.get_mut(&o.name) {
        open.pop();
    }
    counts.depth -= usize::from(o.seen);
    o.seen = false;
    o.gone = true;
    Ok(())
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

/// The index of the innermost open element with one of `names`, unless an
/// element with one of `bounds` is open inside it.
fn nearest_in_scope(counts: &Counts, names: &[&[u8]], bounds: &[&[u8]]) -> Option<usize> {
    let at = counts.nearest_of(names)?;
    (counts.nearest_of(bounds) < Some(at)).then_some(at)
}

/// Pops the element at `at` and everything above it. Returns whether every
/// popped element is one of [`IMPLIED_END`], or where to cut when the
/// element is unsure and a dropped one goes with it, as for an end tag.
fn pop_from(stack: &mut Vec<Open>, counts: &mut Counts, at: usize) -> Result<bool, usize> {
    let unsure = counts.unsure_at(at);
    let mut implied = true;
    let mut cut = None;
    for o in stack.drain(at..) {
        implied &= o.gone || IMPLIED_END.contains(&o.name.as_slice());
        if unsure && o.dropped {
            cut = cut.or(Some(o.start));
        }
        counts.close(&o);
    }
    counts.trim(stack.len());
    cut.map_or(Ok(implied), Err)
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
    fn elements_closed_implicitly_far_below_are_counted() {
        // The parser nests 70 levels per repetition (issue #141).
        let s = "<span>".repeat(70);
        let html = format!("<p>{s}<p>{s}</p>{s}</p>").repeat(40);
        assert!(matches!(limit_open_tags(&html), Cow::Owned(_)));
    }

    #[test]
    fn formatting_elements_the_adoption_agency_leaves_blocks_open_in_count() {
        // The parser keeps each `<div>` open, so this nests 3,000 levels
        // deep (issue #153).
        for html in ["<a><div>", "<nobr><div>", "<b><div>x</b>"] {
            let html = html.repeat(3_000);
            assert!(matches!(limit_open_tags(&html), Cow::Owned(_)), "{html}");
        }
        // Each `<a>` closes the last, with the `<div>`s closed inside it.
        let html = "<a><div></div>x".repeat(3_000);
        assert!(matches!(limit_open_tags(&html), Cow::Borrowed(_)));
    }

    #[test]
    fn misnested_formatting_elements_never_panic() {
        let deep = "<div class=\"a\">".repeat(MAX_ATTRIBUTED_DEPTH);
        for html in [
            "<a><div><a></a></a></div>",
            "<nobr><div><nobr><a><div></nobr><a>",
            "<a><b><div></b><a></a>",
            "<a class=\"x\"><div><a><span></a>",
            "<b><div></b",
            "<a><table><a><td><a><div></a>",
        ] {
            for prefix in ["", &deep[..deep.len() - 200], &deep] {
                let _ = limit_open_tags(&format!("{prefix}{}", html.repeat(3)));
                let _ = limit_open_tags(&format!("{prefix}{}", "<div>".repeat(2_100) + html));
            }
        }
    }

    #[test]
    fn an_option_closes_only_the_current_option() {
        // The parser never closes the first `<option>` early, so this nests
        // no deeper than one repetition.
        let s = "<span>".repeat(70);
        let html = format!("<option>{s}<option>{s}</option>{s}</option>").repeat(40);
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
        for tag in ["b", "font", "table", "td", "object", "svg", "template"] {
            // The parser ignores a `<td>` outside a table.
            let (table, open) = if tag == "td" {
                ("<table><tr>", 2)
            } else {
                ("", 0)
            };
            let html = format!(
                "{table}{}<{tag}>x</{tag}>after",
                "<div class=\"a\">".repeat(MAX_ATTRIBUTED_DEPTH - open)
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
        // The adoption agency keeps the `<div>` open past `</font>` and
        // takes the `<span>` off the stack, which the count does not
        // follow (issue #153).
        let prefix = "<div>".repeat(MAX_PARSE_DEPTH);
        let html = format!("{prefix}<font><div><span></font></span></div>after");
        assert_eq!(limit_open_tags(&html), format!("{prefix}<font>"));
    }

    #[test]
    fn a_misnested_formatting_element_far_above_the_nesting_keeps_what_comes_first() {
        // The cut starts at the first dropped `<div>`, not at the formatting
        // element, so the text between them stays. The formatting element
        // and the `<span>` count as two levels.
        let deep = "<div>".repeat(MAX_PARSE_DEPTH);
        let kept = "<div>".repeat(MAX_PARSE_DEPTH - 2);
        for (start, end) in [
            ("<font face=\"Arial\"><span>Hello.", "<div>x</font>"),
            ("<a href=\"#\"><span>Hello.", "<div><a>x"),
        ] {
            let html = format!("{start}{deep}{end}");
            assert_eq!(limit_open_tags(&html), format!("{start}{kept}"));
        }
    }

    #[test]
    fn a_misnested_end_tag_below_only_special_elements_is_followed() {
        // The adoption agency takes the `<font>` off the stack and keeps
        // the `<div>` open past `</font>`, as the count does, so the
        // dropped `<div>` goes with its end tag (issue #153).
        let prefix = "<div>".repeat(MAX_PARSE_DEPTH);
        let html = format!("{prefix}<font><div></font></div>after");
        assert_eq!(
            limit_open_tags(&html),
            format!("{prefix}<font></font>after")
        );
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
