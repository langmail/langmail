use once_cell::sync::Lazy;
use regex::Regex;
use scraper::{Html, Node, Selector};

use crate::html::html_to_linked_markdown;
use crate::quotes::strip_trailing_rule;
use crate::signature;
use crate::types::ThreadMessage;
use crate::LinkMode;
use crate::{collapse_empty_lines, trim_whitespace_lines};

/// Patterns matching quote attribution lines, capturing timestamp and sender.
static ATTRIBUTION_PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        // German: "Am <date> um <time> Uhr schrieb <sender>:"
        r"Am\s+.+?(\d{1,2})\.\s*(\w+)\.?\s+(\d{4})\s+um\s+(\d{1,2}):(\d{2})\s*Uhr\s+schrieb\s+(.+?):",
        // English: "On <day>, <date> at <time>, <sender> wrote:"
        r"On\s+\w+,\s+(\d{1,2})\s+(\w+)\s+(\d{4})\s+at\s+(\d{1,2}):(\d{2}),\s*(.+?)\s+wrote:",
        // French: "Le <date> à <time>, <sender> a écrit :"
        r"Le\s+.+?(\d{1,2})\s+(\w+)\.?\s+(\d{4})\s+à\s+(\d{1,2}):(\d{2}),?\s*(.+?)\s+a\s+écrit\s*:",
        // Spanish: "El <date> a las <time>, <sender> escribió:"
        r"El\s+.+?(\d{1,2})\s+de\s+(\w+)\.?\s+de\s+(\d{4})\s+a\s+las\s+(\d{1,2}):(\d{2}),?\s*(.+?)\s+escribió\s*:",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

/// US-English Gmail attribution, month first with a 12-hour clock:
/// "On Thu, Nov 5, 2026 at 9:40 AM <sender> wrote:". Captures month, day,
/// year, hour, minute, AM/PM and sender. `\s` also matches the no-break and
/// narrow no-break spaces Gmail puts before AM/PM.
static US_ATTRIBUTION_PATTERN: Lazy<Option<Regex>> = Lazy::new(|| {
    Regex::new(
        r"On\s+\w+,\s+(\p{L}+)\.?\s+(\d{1,2}),\s+(\d{4})\s+at\s+(\d{1,2}):(\d{2})\s*([AaPp])\.?[Mm]\b\.?,?\s*(.+?)\s+wrote:",
    )
    .ok()
});

fn month_to_number(month: &str) -> Option<u32> {
    let m = month.to_lowercase();
    match m.as_str() {
        "jan" | "january" | "janv" | "ene" | "januar" | "janvier" | "enero" => Some(1),
        "feb" | "february" | "februar" | "février" | "févr" | "fév" | "febrero" => Some(2),
        "mar" | "march" | "märz" | "mär" | "mars" | "marzo" => Some(3),
        "apr" | "april" | "avr" | "abr" | "avril" | "abril" => Some(4),
        "may" | "mai" | "mayo" => Some(5),
        "jun" | "june" | "juni" | "juin" | "junio" => Some(6),
        "jul" | "july" | "juil" | "juli" | "juillet" | "julio" => Some(7),
        "aug" | "august" | "ago" | "août" | "agosto" => Some(8),
        "sep" | "sept" | "september" | "septembre" | "septiembre" => Some(9),
        "oct" | "october" | "okt" | "oktober" | "octobre" | "octubre" => Some(10),
        "nov" | "november" | "novembre" | "noviembre" => Some(11),
        "dec" | "december" | "déc" | "dic" | "dez" | "dezember" | "décembre" | "diciembre" => {
            Some(12)
        }
        _ => None,
    }
}

fn parse_timestamp(day: &str, month: &str, year: &str, hour: &str, minute: &str) -> Option<String> {
    let d: u32 = day.parse().ok()?;
    let m = month_to_number(month)?;
    let y: u32 = year.parse().ok()?;
    let h: u32 = hour.parse().ok()?;
    let min: u32 = minute.parse().ok()?;
    Some(format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:00"))
}

fn parse_sender(raw: &str) -> String {
    raw.trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Convert a 12-hour clock hour to 24 hours; `None` outside 1–12.
fn to_24_hour(hour: &str, meridiem: &str) -> Option<String> {
    let h: u32 = hour.parse().ok()?;
    if !(1..=12).contains(&h) {
        return None;
    }
    let pm = meridiem.eq_ignore_ascii_case("p");
    Some((h % 12 + if pm { 12 } else { 0 }).to_string())
}

/// Parse attribution text to extract sender and timestamp.
fn parse_attribution(text: &str) -> (String, Option<String>) {
    if let Some(caps) = US_ATTRIBUTION_PATTERN
        .as_ref()
        .and_then(|pattern| pattern.captures(text))
    {
        let group = |i| caps.get(i).map(|m| m.as_str()).unwrap_or("");
        let timestamp = to_24_hour(group(4), group(6))
            .and_then(|hour| parse_timestamp(group(2), group(1), group(3), &hour, group(5)));
        return (parse_sender(group(7)), timestamp);
    }

    for pattern in ATTRIBUTION_PATTERNS.iter() {
        if let Some(caps) = pattern.captures(text) {
            let day = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let month = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let year = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let hour = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let minute = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            let sender_raw = caps.get(6).map(|m| m.as_str()).unwrap_or("");

            let timestamp = parse_timestamp(day, month, year, hour, minute);
            let sender = parse_sender(sender_raw);

            return (sender, timestamp);
        }
    }

    (parse_sender(text.trim().trim_end_matches(':')), None)
}

static BLOCKQUOTE_SEL: Lazy<Selector> = Lazy::new(|| Selector::parse("blockquote").unwrap());
static GMAIL_QUOTE_SEL: Lazy<Selector> =
    Lazy::new(|| Selector::parse("div.gmail_quote, div.gmail_quote_container").unwrap());
static SIGNATURE_SEL: Lazy<Selector> =
    Lazy::new(|| Selector::parse("div.gmail_signature").unwrap());

/// Extract the inner HTML of an element, excluding nested blockquotes,
/// gmail_quote containers, and gmail_signature divs.
fn extract_direct_html(element: &scraper::ElementRef) -> String {
    // Collect node IDs to exclude
    let mut exclude_ids = std::collections::HashSet::new();
    for el in element.select(&BLOCKQUOTE_SEL) {
        exclude_ids.insert(el.id());
    }
    for el in element.select(&GMAIL_QUOTE_SEL) {
        exclude_ids.insert(el.id());
    }
    for el in element.select(&SIGNATURE_SEL) {
        exclude_ids.insert(el.id());
    }

    let mut html = String::new();
    collect_html_excluding(*element, &exclude_ids, &mut html);
    html
}

fn collect_html_excluding(
    node_ref: scraper::ElementRef,
    exclude_ids: &std::collections::HashSet<ego_tree::NodeId>,
    out: &mut String,
) {
    // Iterate over direct children of this element
    for child in node_ref.children() {
        write_node_html(child, exclude_ids, out);
    }
}

fn write_node_html(
    node: ego_tree::NodeRef<Node>,
    exclude_ids: &std::collections::HashSet<ego_tree::NodeId>,
    out: &mut String,
) {
    match node.value() {
        // Escaped, or text such as `&lt;div&gt;` would come back as markup:
        // a mangled quote at best, nesting deep enough to overflow htmd at
        // worst (#120). Raw-text elements hold their text unescaped.
        Node::Text(text) => {
            // Only in the HTML namespace: inside `<svg>` or `<math>`, a
            // `<style>`'s text was decoded like any other.
            let raw = node
                .parent()
                .and_then(|p| {
                    p.value().as_element().map(|el| {
                        &*el.name.ns == "http://www.w3.org/1999/xhtml"
                            && UNESCAPED_TEXT.contains(&el.name())
                    })
                })
                .unwrap_or(false);
            if raw {
                out.push_str(text);
            } else {
                escape_into(text, false, out);
            }
        }
        Node::Element(el) => {
            // Check if this element should be excluded
            if let Some(element_ref) = scraper::ElementRef::wrap(node) {
                if exclude_ids.contains(&element_ref.id()) {
                    return;
                }
            }
            out.push('<');
            out.push_str(&el.name.local);
            for (key, val) in el.attrs() {
                out.push(' ');
                out.push_str(key);
                out.push_str("=\"");
                escape_into(val, true, out);
                out.push('"');
            }
            out.push('>');
            for child in node.children() {
                write_node_html(child, exclude_ids, out);
            }
            out.push_str("</");
            out.push_str(&el.name.local);
            out.push('>');
        }
        _ => {
            for child in node.children() {
                write_node_html(child, exclude_ids, out);
            }
        }
    }
}

/// Elements whose text the HTML parser reads without entities or tags.
const UNESCAPED_TEXT: &[&str] = &[
    "script",
    "style",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "noscript",
    "plaintext",
];

fn escape_into(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' if attribute => out.push_str("&quot;"),
            '<' if !attribute => out.push_str("&lt;"),
            '>' if !attribute => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// Extract the earlier messages an HTML email quotes.
///
/// Walks the `<blockquote>` nesting, extracting each quoted message's
/// content and attribution, then splits the HTML at Outlook's reply headers,
/// which stack earlier messages instead of nesting them, both outside the
/// blockquotes and inside each one, where a Gmail reply quotes an Outlook
/// chain. Returns messages in chronological order (oldest first).
pub fn extract_thread_messages(html: &str, links: LinkMode) -> Vec<ThreadMessage> {
    let document = Html::parse_document(html);

    let mut messages: Vec<ThreadMessage> = Vec::new();
    let mut seen_bodies: std::collections::HashSet<String> = std::collections::HashSet::new();

    for bq in document.select(&BLOCKQUOTE_SEL) {
        let attribution_text = find_attribution_for_blockquote(&document, &bq);

        let (sender, timestamp) = if let Some(attr_text) = &attribution_text {
            parse_attribution(attr_text)
        } else {
            continue;
        };

        // A quoted Outlook chain stacks its earlier messages under reply
        // headers inside this blockquote. The Gmail attribution belongs to
        // the message above the first header.
        let split = split_at_outlook_headers(&document, *bq);
        if !split.segments.is_empty() {
            let body = split_message_body(&split.lead, links);
            if !body.is_empty() && seen_bodies.insert(body.clone()) {
                messages.push(ThreadMessage {
                    sender,
                    timestamp,
                    body,
                });
            }
            // Most recent first, like the blockquotes, until the reverse
            // below. Not deduplicated, as in the Outlook path below.
            messages.extend(segment_messages(split.segments, links));
            continue;
        }

        let direct_html = extract_direct_html(&bq);
        if direct_html.trim().is_empty() {
            continue;
        }

        let linked = html_to_linked_markdown(&direct_html, links);
        let (body, _sig) = signature::extract_signature(&linked.markdown());
        let body = collapse_empty_lines(&trim_whitespace_lines(body.trim()));
        let body = linked.with_targets(body.trim(), 0);

        if body.is_empty() {
            continue;
        }

        // Deduplication
        if !seen_bodies.insert(body.clone()) {
            continue;
        }

        messages.push(ThreadMessage {
            sender,
            timestamp,
            body,
        });
    }

    // Reverse: outermost blockquote = most recent, innermost = oldest
    messages.reverse();

    // Outlook stacks earlier messages under reply headers instead of nesting
    // them in blockquotes. A quoted blockquote below one of them is older
    // still, so the Outlook messages come after the blockquote ones. They are
    // not deduplicated: the split already keeps each text in one message, and
    // two people may well both have written "Thanks!".
    messages.extend(outlook_thread_messages(&document, links));
    messages
}

// ---------------------------------------------------------------------------
// Outlook reply headers
// ---------------------------------------------------------------------------

/// The "From:" line of an Outlook reply header, in English, German, French
/// and Spanish, capturing the sender.
static OUTLOOK_FROM_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[\s\u{A0}\u{202F}]*(?:From|Von|De)[ \t\u{A0}\u{202F}]*:[\s\u{A0}\u{202F}]*(.+)$")
        .expect("valid regex")
});

/// The time line of an Outlook reply header, capturing its label and the
/// time: "Sent:" in classic Outlook, "Date:" in New Outlook and Outlook for
/// Mac.
static OUTLOOK_TIME_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"^[\s\u{A0}\u{202F}]*(Sent|Gesendet|Envoyé|Enviado(?: el)?|Date|Datum|Fecha)",
        r"[ \t\u{A0}\u{202F}]*:[\s\u{A0}\u{202F}]*(.*)$",
    ))
    .expect("valid regex")
});

/// Whether an element is where Outlook puts a reply header: the bordered
/// `<div>` of Outlook desktop (`#E1E1E1`) and Outlook for Mac (`#B5C4DF`), or
/// the `divRplyFwdMsg` of Outlook on the web (`x_divRplyFwdMsg` once quoted
/// again).
fn is_outlook_header_container(el: &scraper::node::Element) -> bool {
    if el.id().is_some_and(|id| id.ends_with("divRplyFwdMsg")) {
        return true;
    }
    el.attr("style").is_some_and(|style| {
        let style: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect();
        style.contains("border-top:solid#e1e1e1") || style.contains("border-top:solid#b5c4df")
    })
}

/// The sender and time of the Outlook reply header an element holds.
///
/// In a header container, a "From:" line with a "Sent:" or "Date:" line after
/// it. Any other `<p>` counts only when it starts with a "From:" line directly
/// followed by a "Sent:" line, as below the `<hr>` older Outlook desktop
/// versions write: the same pair `strip_quotes` cuts the body at.
fn outlook_header(node: ego_tree::NodeRef<Node>) -> Option<(String, Option<String>)> {
    let Node::Element(el) = node.value() else {
        return None;
    };
    let in_container = is_outlook_header_container(el);
    if !in_container && el.name() != "p" {
        return None;
    }
    let text = header_text(node);
    let mut lines = text
        .lines()
        .filter(|line| !line.trim_matches(is_space).is_empty());
    let from_line = |line: &str| {
        OUTLOOK_FROM_LINE
            .captures(line)
            .map(|caps| caps[1].trim_matches(is_space).to_string())
    };
    let sender = if in_container {
        lines.by_ref().find_map(from_line)?
    } else {
        lines.next().and_then(from_line)?
    };
    let time_line = |line: &str| {
        OUTLOOK_TIME_LINE.captures(line).and_then(|caps| {
            let is_sent = !matches!(&caps[1], "Date" | "Datum" | "Fecha");
            (in_container || is_sent).then(|| caps[2].trim_matches(is_space).to_string())
        })
    };
    let sent = if in_container {
        lines.find_map(time_line)?
    } else {
        lines.next().and_then(time_line)?
    };
    if sender.is_empty() {
        return None;
    }
    Some((sender, parse_outlook_time(&sent)))
}

fn is_space(c: char) -> bool {
    c.is_whitespace()
}

static CLOCK_TIME: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(\d{1,2}):(\d{2})(?::\d{2})?(?:[\s\u{A0}\u{202F}]*([ap])\.?[\s\u{A0}\u{202F}]*m\b\.?)?")
        .expect("valid regex")
});
static YEAR: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(\d{4})\b").expect("valid regex"));
static DAY: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(\d{1,2})\b").expect("valid regex"));
static WORD: Lazy<Regex> = Lazy::new(|| Regex::new(r"\p{L}+").expect("valid regex"));

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The time of an Outlook "Sent:" line in ISO 8601, such as
/// "Friday, November 6, 2026 2:05 PM", "Montag, 2. Dezember 2026 10:15",
/// "lundi 2 décembre 2026 10:15" or "lunes, 2 de diciembre de 2026 10:15".
/// The month is the last month name in the line, since a weekday may look
/// like one ("mar." is Tuesday in French and Spanish). A date written only in
/// digits is ambiguous and gives `None`, as does one that doesn't exist.
fn parse_outlook_time(sent: &str) -> Option<String> {
    let clock = CLOCK_TIME.captures(sent)?;
    let mut hour: u32 = clock[1].parse().ok()?;
    let minute: u32 = clock[2].parse().ok()?;
    if let Some(half) = clock.get(3) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour %= 12;
        if half.as_str().eq_ignore_ascii_case("p") {
            hour += 12;
        }
    }
    let clock_range = clock.get(0)?.range();
    let date = format!(
        "{} {}",
        &sent[..clock_range.start],
        &sent[clock_range.end..]
    );

    let year_match = YEAR.captures(&date)?;
    let year: u32 = year_match[1].parse().ok()?;
    let year_range = year_match.get(0)?.range();
    let date = format!("{} {}", &date[..year_range.start], &date[year_range.end..]);

    let month = WORD
        .find_iter(&date)
        .filter_map(|word| month_to_number(word.as_str()))
        .last()?;
    let day: u32 = DAY.captures(&date)?[1].parse().ok()?;

    if !(1..=days_in_month(year, month)).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:00"
    ))
}

/// The text of an element, with a line break for each `<br>` and around each
/// block, so the lines of a reply header stay apart.
fn header_text(node: ego_tree::NodeRef<Node>) -> String {
    let mut text = String::new();
    for edge in node.traverse() {
        match edge {
            ego_tree::iter::Edge::Open(n) => match n.value() {
                Node::Text(t) => text.push_str(t),
                Node::Element(el) if el.name() == "br" => text.push('\n'),
                Node::Element(el) if !is_inline(el.name()) => text.push('\n'),
                _ => {}
            },
            ego_tree::iter::Edge::Close(n) => {
                if let Node::Element(el) = n.value() {
                    if !is_inline(el.name()) && el.name() != "br" {
                        text.push('\n');
                    }
                }
            }
        }
    }
    text
}

fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "strong"
            | "i"
            | "em"
            | "u"
            | "span"
            | "font"
            | "small"
            | "big"
            | "sub"
            | "sup"
            | "o:p"
            | "abbr"
            | "code"
            | "s"
            | "strike"
            | "mark"
            | "label"
    )
}

/// HTML void elements, which have no closing tag.
fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "source"
            | "track"
            | "wbr"
    )
}

fn escape_html(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

fn push_open_tag(el: &scraper::node::Element, out: &mut String) {
    out.push('<');
    out.push_str(el.name());
    for (key, val) in el.attrs() {
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        escape_html(val, out);
        out.push('"');
    }
    out.push('>');
}

/// One message of an Outlook thread: its header and its HTML.
struct OutlookSegment {
    sender: String,
    timestamp: Option<String>,
    html: String,
}

/// A stretch of HTML cut at Outlook's reply headers: the HTML above the
/// first header, and the message below each header, most recent first.
struct OutlookSplit {
    lead: String,
    segments: Vec<OutlookSegment>,
}

enum WalkStep<'a> {
    Open(ego_tree::NodeRef<'a, Node>),
    /// An element's end, with the index of the part its open tag went to.
    Close(ego_tree::NodeRef<'a, Node>, usize),
}

/// Split the content of `root` (the document, or a quoted blockquote) at
/// each Outlook reply header that is not inside a blockquote below `root`.
///
/// Quotes the blockquote path reads on their own (an attributed blockquote,
/// a Gmail attribution line) are left out. The walk is iterative, so deep
/// HTML cannot overflow its stack, it does not enter the subtrees it leaves
/// out, and each node is written once: an element open when a header splits
/// it is not reopened in the next part, so deep nesting stays linear.
fn split_at_outlook_headers(document: &Html, root: ego_tree::NodeRef<Node>) -> OutlookSplit {
    // parts[0] is the lead; parts[i] belongs to headers[i - 1].
    let mut parts: Vec<String> = vec![String::new()];
    let mut headers: Vec<(String, Option<String>)> = Vec::new();
    let mut inside_blockquote = 0usize;

    let mut stack: Vec<WalkStep> = root.children().rev().map(WalkStep::Open).collect();
    while let Some(step) = stack.pop() {
        let current = parts.len() - 1;
        match step {
            WalkStep::Open(node) => match node.value() {
                Node::Text(text) => escape_html(text, &mut parts[current]),
                Node::Element(el) => {
                    let is_blockquote = el.name() == "blockquote";
                    // The lead is a blockquote's own message, which keeps
                    // what the blockquote path always left out of it: the
                    // quoter's Gmail signature.
                    let read_elsewhere = el.classes().any(|c| c == "gmail_attr")
                        || (current == 0 && el.classes().any(|c| c == "gmail_signature"))
                        || (is_blockquote
                            && scraper::ElementRef::wrap(node).is_some_and(|bq| {
                                find_attribution_for_blockquote(document, &bq).is_some()
                            }));
                    if read_elsewhere {
                        continue;
                    }
                    if inside_blockquote == 0 && !is_blockquote {
                        if let Some(header) = outlook_header(node) {
                            headers.push(header);
                            parts.push(String::new());
                            continue;
                        }
                    }
                    push_open_tag(el, &mut parts[current]);
                    if is_void(el.name()) {
                        continue;
                    }
                    if is_blockquote {
                        inside_blockquote += 1;
                    }
                    stack.push(WalkStep::Close(node, current));
                    stack.extend(node.children().rev().map(WalkStep::Open));
                }
                _ => stack.extend(node.children().rev().map(WalkStep::Open)),
            },
            WalkStep::Close(node, opened_in) => {
                if let Node::Element(el) = node.value() {
                    if el.name() == "blockquote" {
                        inside_blockquote = inside_blockquote.saturating_sub(1);
                    }
                    if opened_in == current {
                        let part = &mut parts[current];
                        part.push_str("</");
                        part.push_str(el.name());
                        part.push('>');
                    }
                }
            }
        }
    }

    let mut parts = parts.into_iter();
    let lead = parts.next().unwrap_or_default();
    let segments = headers
        .into_iter()
        .zip(parts)
        .map(|((sender, timestamp), html)| OutlookSegment {
            sender,
            timestamp,
            html,
        })
        .collect();
    OutlookSplit { lead, segments }
}

/// The body of a message the Outlook split cut out. Its text ends where the
/// next header starts, so a rule left above that header (Outlook on the
/// web's `<hr>`) is cut with it.
fn split_message_body(html: &str, links: LinkMode) -> String {
    let linked = html_to_linked_markdown(html, links);
    let markdown = linked.markdown();
    let (body, _sig) = signature::extract_signature(strip_trailing_rule(&markdown));
    let body = collapse_empty_lines(&trim_whitespace_lines(body.trim()));
    linked.with_targets(body.trim(), 0)
}

/// The thread messages of Outlook segments, in the order given.
fn segment_messages(segments: Vec<OutlookSegment>, links: LinkMode) -> Vec<ThreadMessage> {
    segments
        .into_iter()
        .filter_map(|segment| {
            let body = split_message_body(&segment.html, links);
            (!body.is_empty()).then_some(ThreadMessage {
                sender: segment.sender,
                timestamp: segment.timestamp,
                body,
            })
        })
        .collect()
}

/// The messages stacked under Outlook reply headers outside any blockquote,
/// oldest first.
fn outlook_thread_messages(document: &Html, links: LinkMode) -> Vec<ThreadMessage> {
    let split = split_at_outlook_headers(document, document.tree.root());
    let mut messages = segment_messages(split.segments, links);
    // The first header quotes the most recent message.
    messages.reverse();
    messages
}

/// Find the attribution text for a blockquote by looking at preceding siblings.
fn find_attribution_for_blockquote(
    document: &Html,
    blockquote: &scraper::ElementRef,
) -> Option<String> {
    let tree_node = document.tree.get(blockquote.id())?;

    // Walk previous siblings looking for a gmail_attr div
    let mut sibling = tree_node.prev_sibling();
    while let Some(sib) = sibling {
        if let Node::Element(el) = sib.value() {
            let classes: Vec<&str> = el.classes().collect();
            if classes.contains(&"gmail_attr") {
                return Some(collect_text_content(sib));
            }
        }
        sibling = sib.prev_sibling();
    }

    // Check parent gmail_quote container for gmail_attr child
    let parent = tree_node.parent()?;
    if let Node::Element(parent_el) = parent.value() {
        let classes: Vec<&str> = parent_el.classes().collect();
        if classes.contains(&"gmail_quote") || classes.contains(&"gmail_quote_container") {
            for child in parent.children() {
                if let Node::Element(el) = child.value() {
                    let child_classes: Vec<&str> = el.classes().collect();
                    if child_classes.contains(&"gmail_attr") {
                        return Some(collect_text_content(child));
                    }
                }
            }
        }
    }

    None
}

fn collect_text_content(node: ego_tree::NodeRef<Node>) -> String {
    let mut text = String::new();
    for desc in node.descendants() {
        if let Node::Text(t) = desc.value() {
            text.push_str(t);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_german_attribution() {
        let text =
            "Am Fr., 27. Feb. 2026 um 11:53\u{a0}Uhr schrieb Max Mustermann <test@example.com>:";
        let (sender, ts) = parse_attribution(text);
        assert_eq!(sender, "Max Mustermann <test@example.com>");
        assert_eq!(ts, Some("2026-02-27T11:53:00".to_string()));
    }

    #[test]
    fn test_parse_english_attribution() {
        let text = "On Fri, 27 Feb 2026 at 09:16, Max Mustermann <test@example.com> wrote:";
        let (sender, ts) = parse_attribution(text);
        assert_eq!(sender, "Max Mustermann <test@example.com>");
        assert_eq!(ts, Some("2026-02-27T09:16:00".to_string()));
    }

    #[test]
    fn test_parse_us_english_attribution() {
        let text = "On Thu, Nov 5, 2026 at 9:40 AM Alice Example <alice@example.com> wrote:";
        let (sender, ts) = parse_attribution(text);
        assert_eq!(sender, "Alice Example <alice@example.com>");
        assert_eq!(ts, Some("2026-11-05T09:40:00".to_string()));
    }

    #[test]
    fn test_us_attribution_converts_to_24_hours() {
        for (time, expected) in [
            ("9:40 PM", "T21:40:00"),
            ("12:05 AM", "T00:05:00"),
            ("12:05 PM", "T12:05:00"),
            ("9:40\u{202f}AM", "T09:40:00"),
            ("9:40\u{a0}PM", "T21:40:00"),
        ] {
            let text =
                format!("On Thu, Nov 5, 2026 at {time} Alice Example <alice@example.com> wrote:");
            let (sender, ts) = parse_attribution(&text);
            assert_eq!(sender, "Alice Example <alice@example.com>", "{time}");
            assert_eq!(ts, Some(format!("2026-11-05{expected}")), "{time}");
        }
    }

    #[test]
    fn test_us_attribution_with_impossible_hour_keeps_sender() {
        let text = "On Thu, Nov 5, 2026 at 13:40 PM Alice Example <alice@example.com> wrote:";
        let (sender, ts) = parse_attribution(text);
        assert_eq!(sender, "Alice Example <alice@example.com>");
        assert_eq!(ts, None);
    }

    #[test]
    fn test_month_first_24_hour_attribution_keeps_sender_whole() {
        let text = "On Thu, Nov 5, 2026 at 09:40 Amy Example <amy@example.com> wrote:";
        let (sender, ts) = parse_attribution(text);
        assert_eq!(sender, text.trim_end_matches(':'));
        assert_eq!(ts, None);
    }

    #[test]
    fn test_parse_day_first_attributions_unchanged() {
        for (text, expected) in [
            (
                "On Thu, 5 Nov 2026 at 09:40, Alice Example <alice@example.com> wrote:",
                "2026-11-05T09:40:00",
            ),
            (
                "Le jeu. 5 nov. 2026 à 09:40, Alice Example <alice@example.com> a écrit :",
                "2026-11-05T09:40:00",
            ),
            (
                "El jue, 5 de nov de 2026 a las 09:40, Alice Example <alice@example.com> escribió:",
                "2026-11-05T09:40:00",
            ),
        ] {
            let (sender, ts) = parse_attribution(text);
            assert_eq!(sender, "Alice Example <alice@example.com>", "{text}");
            assert_eq!(ts, Some(expected.to_string()), "{text}");
        }
    }

    #[test]
    fn test_parse_outlook_time() {
        for (sent, expected) in [
            (
                "Friday, November 6, 2026 2:05 PM",
                Some("2026-11-06T14:05:00"),
            ),
            (
                "Thursday, November 5, 2026 12:40 AM",
                Some("2026-11-05T00:40:00"),
            ),
            (
                "Thursday, November 5, 2026 12:40 PM",
                Some("2026-11-05T12:40:00"),
            ),
            ("06 November 2026 14:05", Some("2026-11-06T14:05:00")),
            (
                "Montag, 2. Dezember 2026 10:15",
                Some("2026-12-02T10:15:00"),
            ),
            ("lundi 2 décembre 2026 10:15", Some("2026-12-02T10:15:00")),
            (
                "lunes, 2 de diciembre de 2026 10:15",
                Some("2026-12-02T10:15:00"),
            ),
            ("mar., 2 de dic. de 2026 10:15", Some("2026-12-02T10:15:00")),
            ("mar. 2 déc. 2026 10:15", Some("2026-12-02T10:15:00")),
            (
                "Monday, December 2, 2026 at 10:15",
                Some("2026-12-02T10:15:00"),
            ),
            (
                "Saturday, February 29, 2028 10:00",
                Some("2028-02-29T10:00:00"),
            ),
            ("Friday, February 31, 2026 10:00", None),
            ("12/02/2026 10:15", None),
            ("Monday, December 2, 2026", None),
            ("Monday, December 2, 2026 13:15 PM", None),
            ("Monday, December 40, 2026 10:15", None),
            ("", None),
        ] {
            assert_eq!(parse_outlook_time(sent).as_deref(), expected, "{sent}");
        }
    }

    #[test]
    fn test_month_to_number() {
        assert_eq!(month_to_number("Feb"), Some(2));
        assert_eq!(month_to_number("März"), Some(3));
        assert_eq!(month_to_number("Dez"), Some(12));
    }
}
