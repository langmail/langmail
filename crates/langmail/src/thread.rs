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

fn month_to_number(month: &str) -> Option<u32> {
    let m = month.to_lowercase();
    match m.as_str() {
        "jan" | "january" | "januar" | "janvier" | "enero" => Some(1),
        "feb" | "february" | "februar" | "février" | "febrero" => Some(2),
        "mar" | "march" | "märz" | "mär" | "mars" | "marzo" => Some(3),
        "apr" | "april" | "avril" | "abril" => Some(4),
        "may" | "mai" | "mayo" => Some(5),
        "jun" | "june" | "juni" | "juin" | "junio" => Some(6),
        "jul" | "july" | "juli" | "juillet" | "julio" => Some(7),
        "aug" | "august" | "août" | "agosto" => Some(8),
        "sep" | "september" | "septembre" | "septiembre" => Some(9),
        "oct" | "october" | "okt" | "oktober" | "octobre" | "octubre" => Some(10),
        "nov" | "november" | "novembre" | "noviembre" => Some(11),
        "dec" | "december" | "dez" | "dezember" | "décembre" | "diciembre" => Some(12),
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

/// Parse attribution text to extract sender and timestamp.
fn parse_attribution(text: &str) -> (String, Option<String>) {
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
        Node::Text(text) => out.push_str(text),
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
                out.push_str(val);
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

/// Extract thread messages from HTML blockquotes.
///
/// Walks the `<blockquote>` nesting, extracting each quoted message's
/// content and attribution. Returns messages in chronological order (oldest first).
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
    // them in blockquotes. A blockquote inside one of them is older still, so
    // the Outlook messages come after the blockquote ones.
    for message in outlook_thread_messages(&document, links) {
        if seen_bodies.insert(message.body.clone()) {
            messages.push(message);
        }
    }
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

/// The "Sent:" line of an Outlook reply header, capturing the time.
static OUTLOOK_SENT_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"^[\s\u{A0}\u{202F}]*(?:Sent|Gesendet|Envoyé|Enviado(?: el)?)",
        r"[ \t\u{A0}\u{202F}]*:[\s\u{A0}\u{202F}]*(.*)$",
    ))
    .expect("valid regex")
});

/// Elements whose content is a quote the blockquote path reads, or its
/// attribution, and so is left out of an Outlook message.
fn is_blockquote_part(el: &scraper::node::Element) -> bool {
    el.name() == "blockquote"
        || el
            .classes()
            .any(|c| matches!(c, "gmail_quote" | "gmail_quote_container" | "gmail_attr"))
}

/// Whether an element is where Outlook puts a reply header: the bordered
/// `<div>` of Outlook desktop or the `divRplyFwdMsg` of Outlook on the web
/// (`x_divRplyFwdMsg` once quoted again).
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
        style.contains("border-top:solid#e1e1e1")
    })
}

/// The sender and time of an Outlook reply header, from its text: a "From:"
/// line with a "Sent:" line after it.
fn parse_outlook_header(text: &str) -> Option<(String, Option<String>)> {
    let mut lines = text.lines();
    let sender = lines.by_ref().find_map(|line| {
        OUTLOOK_FROM_LINE
            .captures(line)
            .map(|caps| caps[1].trim_matches(is_space).to_string())
    })?;
    let sent = lines.find_map(|line| {
        OUTLOOK_SENT_LINE
            .captures(line)
            .map(|caps| caps[1].trim_matches(is_space).to_string())
    })?;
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

/// The time of an Outlook "Sent:" line in ISO 8601, such as
/// "Friday, November 6, 2026 2:05 PM", "Montag, 2. Dezember 2026 10:15",
/// "lundi 2 décembre 2026 10:15" or "lunes, 2 de diciembre de 2026 10:15".
/// A date written only in digits is ambiguous and gives `None`.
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
        .find_map(|word| month_to_number(word.as_str()))?;
    let day: u32 = DAY.captures(&date)?[1].parse().ok()?;

    if !(1..=31).contains(&day) || hour > 23 || minute > 59 {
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

fn open_tag(el: &scraper::node::Element) -> String {
    let mut tag = format!("<{}", el.name());
    for (key, val) in el.attrs() {
        tag.push(' ');
        tag.push_str(key);
        tag.push_str("=\"");
        escape_html(val, &mut tag);
        tag.push('"');
    }
    tag.push('>');
    tag
}

/// One message of an Outlook thread: its header and its HTML.
struct OutlookSegment {
    sender: String,
    timestamp: Option<String>,
    html: String,
}

/// Split the document at each Outlook reply header outside a blockquote,
/// and turn the HTML below each header, up to the next one, into a thread
/// message, oldest first. The walk is iterative, so deep HTML cannot
/// overflow the stack.
fn outlook_thread_messages(document: &Html, links: LinkMode) -> Vec<ThreadMessage> {
    let mut segments: Vec<OutlookSegment> = Vec::new();
    // Open tags of the elements the walk is inside, to close them at the end
    // of one segment and reopen them at the start of the next.
    let mut open: Vec<(ego_tree::NodeId, String, String)> = Vec::new();
    // The subtree being skipped: a header, or a quote the blockquote path reads.
    let mut skipping: Option<ego_tree::NodeId> = None;
    let mut inside_blockquote = 0usize;

    for edge in document.tree.root().traverse() {
        match edge {
            ego_tree::iter::Edge::Open(node) => {
                if skipping.is_some() {
                    continue;
                }
                match node.value() {
                    Node::Text(text) => {
                        if let Some(segment) = segments.last_mut() {
                            escape_html(text, &mut segment.html);
                        }
                    }
                    Node::Element(el) => {
                        if is_blockquote_part(el) {
                            inside_blockquote += 1;
                            if !segments.is_empty() {
                                skipping = Some(node.id());
                                continue;
                            }
                        }
                        if inside_blockquote == 0 && is_outlook_header_container(el) {
                            if let Some((sender, timestamp)) =
                                parse_outlook_header(&header_text(node))
                            {
                                if let Some(segment) = segments.last_mut() {
                                    for (_, _, close) in open.iter().rev() {
                                        segment.html.push_str(close);
                                    }
                                }
                                let mut html = String::new();
                                for (_, tag, _) in &open {
                                    html.push_str(tag);
                                }
                                segments.push(OutlookSegment {
                                    sender,
                                    timestamp,
                                    html,
                                });
                                skipping = Some(node.id());
                                continue;
                            }
                        }
                        let tag = open_tag(el);
                        if let Some(segment) = segments.last_mut() {
                            segment.html.push_str(&tag);
                        }
                        if !is_void(el.name()) {
                            open.push((node.id(), tag, format!("</{}>", el.name())));
                        }
                    }
                    _ => {}
                }
            }
            ego_tree::iter::Edge::Close(node) => {
                if skipping == Some(node.id()) {
                    skipping = None;
                    if let Node::Element(el) = node.value() {
                        if is_blockquote_part(el) {
                            inside_blockquote -= 1;
                        }
                    }
                    continue;
                }
                if skipping.is_some() {
                    continue;
                }
                if let Node::Element(el) = node.value() {
                    if is_blockquote_part(el) {
                        inside_blockquote = inside_blockquote.saturating_sub(1);
                    }
                }
                if open.last().is_some_and(|(id, _, _)| *id == node.id()) {
                    if let Some((_, _, close)) = open.pop() {
                        if let Some(segment) = segments.last_mut() {
                            segment.html.push_str(&close);
                        }
                    }
                }
            }
        }
    }

    // Each segment's text ends where the next header starts, so a rule left
    // above that header (Outlook on the web's <hr>) is cut with it.
    let mut messages: Vec<ThreadMessage> = segments
        .into_iter()
        .filter_map(|segment| {
            let linked = html_to_linked_markdown(&segment.html, links);
            let markdown = linked.markdown();
            let (body, _sig) = signature::extract_signature(strip_trailing_rule(&markdown));
            let body = collapse_empty_lines(&trim_whitespace_lines(body.trim()));
            let body = linked.with_targets(body.trim(), 0);
            (!body.is_empty()).then_some(ThreadMessage {
                sender: segment.sender,
                timestamp: segment.timestamp,
                body,
            })
        })
        .collect();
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
