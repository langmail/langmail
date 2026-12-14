//! Turns raw email into clean Markdown for LLMs.
//!
//! langmail parses MIME messages (RFC 5322 / EML) or Gmail API responses,
//! converts HTML bodies to Markdown, and strips quoted replies, signatures and
//! excess whitespace. Headers, threading and the signature come back as
//! structured fields of a [`ProcessedEmail`], which
//! [`ProcessedEmail::to_llm_context`] renders into a compact string for a
//! prompt.
//!
//! # Example
//!
//! This raw email loses its quote and its signature on the way to the LLM:
//!
//! ```
//! let raw = b"From: Bob <bob@example.com>
//! To: Alice <alice@example.com>
//! Subject: Re: Launch date
//! Date: Mon, 15 Jan 2024 10:30:00 +0000
//! Content-Type: text/html; charset=utf-8
//!
//! <p>Friday works. I'll send the <b>release notes</b> tonight.</p>
//! <p>-- <br>Bob</p>
//! <div class=\"gmail_quote\">On Mon, Jan 15, 2024, Alice wrote:
//! <blockquote>Can we ship this week?</blockquote></div>
//! ";
//!
//! let email = langmail::preprocess(raw).unwrap();
//!
//! assert_eq!(
//!     email.to_llm_context(),
//!     "FROM: Bob <bob@example.com>
//! TO: Alice <alice@example.com>
//! SUBJECT: Re: Launch date
//! DATE: 2024-01-15T10:30:00Z
//! CONTENT:
//! Friday works. I'll send the **release notes** tonight."
//! );
//! ```
//!
//! # Entry points
//!
//! - [`preprocess`] takes raw email bytes; [`preprocess_with_options`] takes
//!   [`PreprocessOptions`] as well: what to strip, a length limit, and a
//!   [`LinkMode`] that keeps link targets as `[text](url)`.
//! - [`adapters::preprocess_gmail`] takes a Gmail API `users.messages.get`
//!   response (`format: "full"`) as JSON and returns the same
//!   [`ProcessedEmail`]; [`adapters::preprocess_gmail_with_options`] takes
//!   options too.
//! - [`ProcessedEmail::to_llm_context`] renders the result for a prompt;
//!   [`ProcessedEmail::to_llm_context_with_options`] picks a
//!   [`RenderMode`].
//!
//! The same pipeline ships for Node.js (`npm install langmail`) and Python
//! (`pip install langmail`). Guides and the API in all three languages:
//! <https://docs.langmail.me/library>.

#![warn(missing_docs)]

pub mod adapters;
mod cta;
mod depth;
mod footer;
mod hidden;
mod html;
mod newsletter;
mod quotes;
mod signature;
mod stylesheet;
mod thread;
mod types;

pub use types::*;

use mail_parser::{HeaderName, HeaderValue, MessageParser, MimeHeaders};

/// Preprocess a raw email (RFC 5322 / EML format) into an LLM-ready structure.
///
/// This is the primary entry point for langmail. It takes raw email bytes and
/// returns a structured [`ProcessedEmail`] with clean body text, metadata, and
/// thread information — optimized for feeding into language models.
///
/// HTML text that a reader of the rendered email cannot see (`display:none`,
/// `visibility:hidden`, the `hidden` attribute, `opacity:0`, a zero font size
/// or height, white text on a white or unset background) is dropped from the
/// body, the call to action and the thread messages. Inline styles,
/// attributes and the rules of the email's `<style>` blocks count, combined
/// by the CSS cascade. A rule that may or may not apply never hides text, and
/// where it would show text that other rules hide, the text stays: one inside
/// an at-rule such as `@media (max-width:600px)` (but not `@media screen`), in
/// a `<style media>` for some devices, or written for a mail client's markup
/// or a state such as `:checked`. A `<style>` inside a `<blockquote>` applies
/// only to the quote.
///
/// # Example
/// ```
/// let raw = b"From: alice@example.com\r\nTo: bob@example.com\r\nSubject: Hello\r\n\r\nHi Bob!";
/// let output = langmail::preprocess(raw).unwrap();
/// assert!(output.body.contains("Hi Bob!"));
/// ```
pub fn preprocess(raw: &[u8]) -> Result<ProcessedEmail, LangmailError> {
    preprocess_with_options(raw, &PreprocessOptions::default())
}

/// Preprocess with custom options.
pub fn preprocess_with_options(
    raw: &[u8],
    options: &PreprocessOptions,
) -> Result<ProcessedEmail, LangmailError> {
    let message = MessageParser::default()
        .parse(raw)
        .ok_or(LangmailError::ParseFailed)?;

    let subject = message.subject().map(|s| s.to_string());

    let from = message
        .from()
        .and_then(|addrs| addrs.first())
        .map(|addr| Address {
            name: addr.name().map(|n| n.to_string()),
            email: addr.address().map(|a| a.to_string()).unwrap_or_default(),
        });

    let to = extract_addresses(message.to());
    let cc = extract_addresses(message.cc());

    let date = extract_date(&message);

    let rfc_message_id = message.message_id().map(|id| id.to_string());

    let in_reply_to = message
        .in_reply_to()
        .as_text_list()
        .map(|list| list.iter().map(|s| s.to_string()).collect());

    let references = message
        .references()
        .as_text_list()
        .map(|list| list.iter().map(|s| s.to_string()).collect());

    let (raw_html, raw_body) = message_body(&message, options.links);
    let attached = attached_messages(&message, options.links, MAX_ATTACHED_DEPTH);

    let is_newsletter = newsletter::is_newsletter(message.headers());

    Ok(process_post_parse(
        raw_html,
        raw_body,
        subject,
        from,
        to,
        cc,
        date,
        rfc_message_id,
        in_reply_to,
        references,
        is_newsletter,
        attached,
        options,
    ))
}

/// Whether a thread message is the forwarded email the body already holds,
/// judged by its first line without a link target.
fn is_in_forward(message: &str, forwarded: &str) -> bool {
    !forwarded.is_empty()
        && message
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.contains("]("))
            .is_some_and(|line| forwarded.contains(line))
}

/// How deep [`attached_messages`] follows an email attached to an attached
/// email.
const MAX_ATTACHED_DEPTH: usize = 3;

/// The cleaned HTML of a message, if it has an HTML part, and its body as
/// Markdown: the HTML converted, or else the plain text.
fn message_body(
    message: &mail_parser::Message,
    links: LinkMode,
) -> (Option<String>, html::LinkedMarkdown) {
    // Clean the HTML once: body conversion, CTA and thread extraction all
    // read the same copy.
    let raw_html: Option<String> = if has_html_part(message) {
        message.body_html(0).map(|h| clean_html(&h))
    } else {
        None
    };

    // Extract body: prefer HTML (richer content), fall back to plain text
    let raw_body = match raw_html.as_deref() {
        Some(html) => html::html_to_linked_markdown(html, links),
        None => html::LinkedMarkdown::text(
            message
                .body_text(0)
                .map(|t| t.to_string())
                .unwrap_or_default(),
        ),
    };
    (raw_html, raw_body.map(clean_invisible_characters))
}

/// The emails attached to `message` (`message/rfc822` parts, as Outlook's and
/// Thunderbird's "forward as attachment" send them), each as a header block
/// and its body, followed by the emails attached to it, down to `depth`
/// levels. They are forwarded content, so nothing is stripped from them.
fn attached_messages(
    message: &mail_parser::Message,
    links: LinkMode,
    depth: usize,
) -> Vec<html::LinkedMarkdown> {
    if depth == 0 {
        return Vec::new();
    }
    message
        .attachments()
        .filter_map(|part| part.message())
        .flat_map(|attached| {
            let mut header = String::from("---------- Attached message ---------\n");
            let to = extract_addresses(attached.to())
                .iter()
                .map(display_address)
                .collect::<Vec<_>>()
                .join(", ");
            let lines = [
                (
                    "From",
                    extract_addresses(attached.from())
                        .first()
                        .map(display_address),
                ),
                ("Date", extract_date(attached)),
                ("Subject", attached.subject().map(str::to_string)),
                ("To", Some(to).filter(|to| !to.is_empty())),
            ];
            for (label, value) in lines {
                if let Some(value) = value {
                    let value = clean_invisible_characters(&value.replace(['\r', '\n'], " "));
                    header.push_str(&format!("{label}: {value}\n"));
                }
            }
            header.push('\n');
            let (_, body) = message_body(attached, links);
            std::iter::once(html::LinkedMarkdown::text(header).append(body))
                .chain(attached_messages(attached, links, depth - 1))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn display_address(addr: &Address) -> String {
    match addr.name.as_deref().filter(|n| !n.is_empty()) {
        Some(name) if addr.email.is_empty() => name.to_string(),
        Some(name) => format!("{name} <{}>", addr.email),
        None => addr.email.clone(),
    }
}

/// Preprocess an already-parsed email, bypassing the MIME parser.
///
/// Accepts decoded HTML/text and pre-parsed headers (as returned by provider
/// APIs like Gmail, Microsoft Graph, Postmark, …) and runs them through the
/// same cleaning pipeline as [`preprocess`].  When `html` is provided it is
/// preferred over `text`; the HTML is converted to Markdown before
/// quote/signature stripping.
///
/// Infallible — the MIME parse step is already done by the caller, and the
/// downstream cleaning steps cannot fail.
///
/// **Note on `is_newsletter`**: [`ParsedInput`] does not carry raw email
/// headers, so newsletter detection cannot run on this path.  The returned
/// [`ProcessedEmail::is_newsletter`] is always `false`.  Use [`preprocess`]
/// with raw EML bytes when newsletter detection is required.
pub fn preprocess_parsed(input: ParsedInput, options: &PreprocessOptions) -> ProcessedEmail {
    // Clean the HTML once, up front — the cleaned copy is used for both
    // CTA/thread extraction and markdown conversion, matching the behavior of
    // `preprocess_with_options`.
    let raw_html: Option<String> = input.html.as_deref().map(clean_html);

    // Body source: prefer HTML→Markdown, then plain text, then empty.
    let raw_body = if let Some(html) = raw_html.as_deref() {
        html::html_to_linked_markdown(html, options.links)
    } else {
        html::LinkedMarkdown::text(input.text.unwrap_or_default())
    };
    let raw_body = raw_body.map(clean_invisible_characters);

    process_post_parse(
        raw_html,
        raw_body,
        input.subject,
        input.from,
        input.to,
        input.cc,
        input.date,
        input.rfc_message_id,
        input.in_reply_to,
        input.references,
        false,
        Vec::new(),
        options,
    )
}

/// Shared post-parse cleaning pipeline.
///
/// Both [`preprocess_with_options`] (MIME path) and [`preprocess_parsed`]
/// (adapter path) converge here once they have extracted the body and
/// headers.  Keeping this logic in one place guarantees identical output
/// regardless of input shape.
///
/// `raw_html` — HTML already passed through [`clean_html`], or `None` if the source
/// had no HTML part.  Used for CTA detection and thread extraction.
/// `raw_body` — already invisible-char-cleaned body (HTML→Markdown or text),
/// with the places of its link targets marked. Quotes, footer and signature
/// are found in the body without targets, so every [`LinkMode`] strips the
/// same content; the targets go back in before truncation.
#[allow(clippy::too_many_arguments)]
fn process_post_parse(
    raw_html: Option<String>,
    raw_body: html::LinkedMarkdown,
    subject: Option<String>,
    from: Option<Address>,
    to: Vec<Address>,
    cc: Vec<Address>,
    date: Option<String>,
    rfc_message_id: Option<String>,
    in_reply_to: Option<Vec<String>>,
    references: Option<Vec<String>>,
    is_newsletter: bool,
    attached: Vec<html::LinkedMarkdown>,
    options: &PreprocessOptions,
) -> ProcessedEmail {
    let primary_cta = raw_html.as_deref().and_then(cta::extract_cta);
    let linked_body = raw_body;
    let raw_body = linked_body.markdown();

    // Conditionally strip quoted replies
    let body = if options.strip_quotes {
        quotes::strip_quotes_with_subject(&raw_body, subject.as_deref())
    } else {
        raw_body.clone()
    };

    // A forwarded message stays whole: its signature and footer are part of
    // what was forwarded. Only the forwarder's own text above it loses them.
    let forward_at = quotes::forward_start(&body, subject.as_deref()).unwrap_or(body.len());
    let (own, forwarded) = body.split_at(forward_at);

    // Conditionally strip the trailing footer, then the signature above it
    let (clean_own, signature) = if options.strip_signature {
        signature::extract_signature(&footer::strip_footer(own))
    } else {
        (own.to_string(), None)
    };

    // Each part keeps its own link targets. Attached emails come last. The
    // body is a prefix of the Markdown unless only a bottom-posted reply was
    // kept, which holds no forward.
    let (own_linked, forwarded_linked) = if raw_body.starts_with(body.as_str()) {
        linked_body.split_at(forward_at)
    } else {
        (linked_body.clone(), linked_body.clone())
    };
    let attached_texts: Vec<String> = attached.iter().map(|a| a.markdown()).collect();
    let parts = [
        (&own_linked, clean_own),
        (&forwarded_linked, forwarded.to_string()),
    ]
    .into_iter()
    .chain(attached.iter().zip(attached_texts.iter().cloned()));
    let limit = options.max_body_length;
    let mut body = String::new();
    let mut used = 0usize;
    for (linked, text) in parts {
        let cleaned = collapse_empty_lines(&trim_whitespace_lines(text.trim()));
        if cleaned.is_empty() {
            continue;
        }
        if !body.is_empty() {
            if limit > 0 && used + 2 >= limit {
                break;
            }
            body.push_str("\n\n");
            used += 2;
        }
        let part = linked.with_targets(&cleaned, limit.saturating_sub(used));
        used += part.chars().count();
        body.push_str(&part);
        if limit > 0 && used >= limit {
            break;
        }
    }

    // Truncate to max_body_length characters (not bytes) on a char boundary
    if options.max_body_length > 0 {
        let char_count = body.chars().count();
        if char_count > options.max_body_length {
            let byte_end = body
                .char_indices()
                .nth(options.max_body_length)
                .map(|(idx, _)| idx)
                .unwrap_or(body.len());
            body.truncate(byte_end);
        }
    }

    // Extract the earlier messages the HTML quotes (for ThreadHistory render mode)
    let thread_messages = raw_html
        .as_deref()
        .map(|html| thread::extract_thread_messages(html, options.links))
        .unwrap_or_default()
        .into_iter()
        .filter(|message| !is_in_forward(&message.body, forwarded))
        .collect();

    ProcessedEmail {
        clean_body_length: body.len(),
        body,
        subject,
        from,
        to,
        cc,
        date,
        rfc_message_id,
        in_reply_to,
        references,
        signature,
        raw_body_length: raw_body.len()
            + attached.iter().map(|a| a.markdown().len()).sum::<usize>(),
        primary_cta,
        thread_messages,
        is_newsletter,
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn has_html_part(message: &mail_parser::Message) -> bool {
    message
        .parts
        .iter()
        .any(|p| p.is_content_type("text", "html"))
}

/// Removes invisible characters and the content a reader cannot see from an
/// HTML body. Invisible characters are removed again after hidden content,
/// because re-serializing decodes entities such as `&shy;` into characters.
///
/// The second pass leaves entities alone: after parsing, an entity survives
/// only in a comment or raw text, where removing one can rejoin the text
/// around it into markup, such as `--&#8204;>` into a comment's end (#120).
fn clean_html(html: &str) -> String {
    clean_invisible_chars(&hidden::strip_hidden(&clean_invisible_characters(html)))
}

/// Invisible characters to remove entirely
const INVISIBLE_CHARS: &[char] = &[
    '\u{034F}', // COMBINING GRAPHEME JOINER
    '\u{200B}', // ZERO WIDTH SPACE
    '\u{200C}', // ZERO WIDTH NON-JOINER
    '\u{200D}', // ZERO WIDTH JOINER
    '\u{FEFF}', // ZERO WIDTH NO-BREAK SPACE (BOM)
    '\u{00AD}', // SOFT HYPHEN
    '\u{2007}', // FIGURE SPACE
];

const ZERO_WIDTH_ENTITIES: &[&str] = &["&zwnj;", "&#x200c;", "&#8204;"];

/// Removes invisible Unicode characters commonly used as email spacers,
/// converts non-breaking spaces to regular spaces, and collapses excessive
/// empty lines.
fn clean_invisible_characters(s: &str) -> String {
    let mut result = s.to_string();
    for entity in ZERO_WIDTH_ENTITIES {
        result = result.replace(entity, "");
    }
    clean_invisible_chars(&result)
}

/// [`clean_invisible_characters`] without the entities.
fn clean_invisible_chars(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\u{00A0}' { ' ' } else { c })
        .filter(|c| !INVISIBLE_CHARS.contains(c))
        .collect()
}

/// Trims trailing whitespace from every line, collapsing whitespace-only lines to empty.
pub(crate) fn trim_whitespace_lines(s: &str) -> String {
    s.lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Collapses 3+ consecutive newlines to maximum 2 newlines.
/// Preserves paragraph breaks (2 newlines) but removes excessive spacing.
pub(crate) fn collapse_empty_lines(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut newline_count = 0u32;
    for c in s.chars() {
        if c == '\n' {
            newline_count += 1;
            if newline_count <= 2 {
                result.push(c);
            }
        } else {
            newline_count = 0;
            result.push(c);
        }
    }
    result
}

/// Converts a Unix timestamp (seconds since 1970-01-01 UTC) to an ISO 8601
/// UTC string with no fractional seconds (e.g. `2026-02-05T10:00:00Z`).
///
/// Shared between the MIME path (via `datetime_to_utc_iso8601`) and the
/// Gmail adapter's RFC 2822 date parser so both entry points emit a
/// byte-identical `date` field.
pub(crate) fn timestamp_to_iso8601_utc(ts: i64) -> String {
    // Decompose Unix timestamp into calendar fields (no external crate needed)
    let secs_per_day = 86400i64;
    let mut days = ts / secs_per_day;
    let mut time = ts % secs_per_day;
    if time < 0 {
        days -= 1;
        time += secs_per_day;
    }
    let hour = time / 3600;
    let minute = (time % 3600) / 60;
    let second = time % 60;

    // Civil date from days since Unix epoch (algorithm from http://howardhinnant.github.io/date_algorithms.html)
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Converts a mail-parser `DateTime` to a UTC ISO 8601 string using its Unix timestamp.
fn datetime_to_utc_iso8601(d: &mail_parser::DateTime) -> String {
    timestamp_to_iso8601_utc(d.to_timestamp())
}

/// Plausible calendar-year window for an email send date. Anything outside
/// this range is treated as a malformed `Date:` header (we've seen real
/// senders emit years like 2612 due to encoder bugs).
const MIN_PLAUSIBLE_YEAR: u16 = 1990;
const MAX_PLAUSIBLE_YEAR: u16 = 2100;

fn is_plausible(d: &mail_parser::DateTime) -> bool {
    d.year >= MIN_PLAUSIBLE_YEAR && d.year <= MAX_PLAUSIBLE_YEAR
}

/// Resolve the message's send date.
///
/// Prefers the `Date:` header, but if it parses to an implausible year
/// (a known failure mode for some senders), falls back to the most recent
/// `Received:` header with a plausible date.
fn extract_date(message: &mail_parser::Message) -> Option<String> {
    if let Some(d) = message.date() {
        if is_plausible(d) {
            return Some(datetime_to_utc_iso8601(d));
        }
    }

    for header in message.headers() {
        if !matches!(header.name, HeaderName::Received) {
            continue;
        }
        if let HeaderValue::Received(received) = &header.value {
            if let Some(d) = &received.date {
                if is_plausible(d) {
                    return Some(datetime_to_utc_iso8601(d));
                }
            }
        }
    }

    None
}

fn extract_addresses(address_opt: Option<&mail_parser::Address>) -> Vec<Address> {
    match address_opt {
        Some(addresses) => addresses
            .iter()
            .map(|addr| Address {
                name: addr.name().map(|n| n.to_string()),
                email: addr.address().map(|a| a.to_string()).unwrap_or_default(),
            })
            .collect(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple_email() -> Vec<u8> {
        concat!(
            "From: Alice <alice@example.com>\r\n",
            "To: Bob <bob@example.com>\r\n",
            "Subject: Hello Bob\r\n",
            "Date: Thu, 05 Feb 2026 10:00:00 +0000\r\n",
            "Message-ID: <abc123@example.com>\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Hey Bob,\r\n",
            "\r\n",
            "Just wanted to say hi!\r\n",
            "\r\n",
            "Best,\r\n",
            "Alice\r\n",
        )
        .as_bytes()
        .to_vec()
    }

    fn reply_email() -> Vec<u8> {
        concat!(
            "From: Bob <bob@example.com>\r\n",
            "To: Alice <alice@example.com>\r\n",
            "Subject: Re: Hello Bob\r\n",
            "Date: Thu, 05 Feb 2026 11:00:00 +0000\r\n",
            "Message-ID: <def456@example.com>\r\n",
            "In-Reply-To: <abc123@example.com>\r\n",
            "References: <abc123@example.com>\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Hi Alice!\r\n",
            "\r\n",
            "Great to hear from you.\r\n",
            "\r\n",
            "On Thu, 05 Feb 2026 at 10:00, Alice <alice@example.com> wrote:\r\n",
            "> Hey Bob,\r\n",
            ">\r\n",
            "> Just wanted to say hi!\r\n",
            ">\r\n",
            "> Best,\r\n",
            "> Alice\r\n",
        )
        .as_bytes()
        .to_vec()
    }

    #[test]
    fn test_simple_email() {
        let output = preprocess(&simple_email()).unwrap();
        assert_eq!(output.subject.as_deref(), Some("Hello Bob"));
        assert_eq!(output.from.as_ref().unwrap().email, "alice@example.com");
        assert_eq!(output.from.as_ref().unwrap().name.as_deref(), Some("Alice"));
        assert_eq!(output.to.len(), 1);
        assert_eq!(output.to[0].email, "bob@example.com");
        assert!(output.body.contains("Just wanted to say hi!"));
    }

    #[test]
    fn test_reply_strips_quotes() {
        let output = preprocess(&reply_email()).unwrap();
        assert!(output.body.contains("Great to hear from you."));
        assert!(!output.body.contains("Just wanted to say hi!"));
        assert_eq!(
            output.in_reply_to.as_ref().unwrap(),
            &["abc123@example.com"]
        );
    }

    #[test]
    fn test_clean_body_shorter_than_raw() {
        let output = preprocess(&reply_email()).unwrap();
        assert!(output.clean_body_length < output.raw_body_length);
    }

    #[test]
    fn test_clean_invisible_removes_all_types() {
        let input = "he\u{200B}ll\u{200C}o \u{200D}wo\u{FEFF}rld";
        assert_eq!(clean_invisible_characters(input), "hello world");
    }

    #[test]
    fn test_clean_invisible_extra_chars() {
        let input = "he\u{034F}llo\u{00AD} wo\u{2007}rld";
        assert_eq!(clean_invisible_characters(input), "hello world");
    }

    #[test]
    fn test_clean_invisible_nbsp_to_space() {
        let input = "hello\u{00A0}world";
        assert_eq!(clean_invisible_characters(input), "hello world");
    }

    #[test]
    fn test_clean_invisible_normal_text_unchanged() {
        let input = "Hello, world! 🎉 Ümlauts and ñ are fine.";
        assert_eq!(clean_invisible_characters(input), input);
    }

    #[test]
    fn test_trim_whitespace_lines() {
        assert_eq!(trim_whitespace_lines("a\n   \nb"), "a\n\nb");
        assert_eq!(trim_whitespace_lines("a\n \t \nb"), "a\n\nb");
        assert_eq!(trim_whitespace_lines("a\n\nb"), "a\n\nb");
        assert_eq!(trim_whitespace_lines("hello\nworld"), "hello\nworld");
    }

    #[test]
    fn test_collapse_empty_lines() {
        assert_eq!(collapse_empty_lines("a\n\n\nb"), "a\n\nb");
        assert_eq!(collapse_empty_lines("a\n\n\n\n\nb"), "a\n\nb");
        assert_eq!(collapse_empty_lines("a\n\nb"), "a\n\nb");
        assert_eq!(collapse_empty_lines("a\nb"), "a\nb");
    }

    #[test]
    fn test_email_with_invisible_chars_cleaned() {
        let raw = concat!(
            "From: Alice <alice@example.com>\r\n",
            "To: Bob <bob@example.com>\r\n",
            "Subject: Test\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Hello\u{200B} world\u{FEFF}!\r\n",
        )
        .as_bytes();
        let output = preprocess(raw).unwrap();
        assert_eq!(output.body, "Hello world!");
    }

    // --- Tests for preprocess_with_options ---

    fn make_email(body: &str) -> Vec<u8> {
        format!(
            "From: Alice <alice@example.com>\r\n\
             To: Bob <bob@example.com>\r\n\
             Subject: Test\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             \r\n\
             {body}\r\n"
        )
        .into_bytes()
    }

    #[test]
    fn test_options_no_strip_quotes() {
        let raw = reply_email();
        let options = PreprocessOptions {
            strip_quotes: false,
            strip_signature: true,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        // Quotes should be preserved
        assert!(output.body.contains("Just wanted to say hi!"));
        assert!(output.body.contains("Great to hear from you."));
    }

    #[test]
    fn test_options_no_strip_signature() {
        let raw = make_email("Hello there.\n\n-- \nAlice\nCEO, Acme Corp");
        let options = PreprocessOptions {
            strip_quotes: true,
            strip_signature: false,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert!(output.body.contains("Hello there."));
        assert!(output.body.contains("Alice"));
        assert!(output.body.contains("CEO, Acme Corp"));
        assert!(output.signature.is_none());
    }

    #[test]
    fn test_options_max_body_length_ascii() {
        let raw = make_email("Hello world, this is a test message.");
        let options = PreprocessOptions {
            max_body_length: 5,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert_eq!(output.body, "Hello");
        assert_eq!(output.body.chars().count(), 5);
    }

    #[test]
    fn test_options_max_body_length_multibyte_no_panic() {
        // "Héllo 🌍 wörld" — contains 2-byte (é, ö) and 4-byte (🌍) chars.
        // Truncating at character boundaries must not panic.
        let raw = make_email("Héllo 🌍 wörld");
        let options = PreprocessOptions {
            max_body_length: 7,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert_eq!(output.body.chars().count(), 7);
        assert_eq!(output.body, "Héllo 🌍");
    }

    #[test]
    fn test_options_max_body_length_emoji_boundary() {
        // Each emoji is one char but 4 bytes. Truncate at 2 chars.
        let raw = make_email("🎉🎊🎈");
        let options = PreprocessOptions {
            max_body_length: 2,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert_eq!(output.body, "🎉🎊");
        assert_eq!(output.body.chars().count(), 2);
    }

    #[test]
    fn test_options_max_body_length_zero_means_no_limit() {
        let raw = make_email("Hello world");
        let options = PreprocessOptions {
            max_body_length: 0,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert_eq!(output.body, "Hello world");
    }

    #[test]
    fn test_options_max_body_length_larger_than_body() {
        let raw = make_email("Short");
        let options = PreprocessOptions {
            max_body_length: 1000,
            ..Default::default()
        };
        let output = preprocess_with_options(&raw, &options).unwrap();
        assert_eq!(output.body, "Short");
    }

    #[test]
    fn test_options_default_matches_preprocess() {
        let raw = reply_email();
        let a = preprocess(&raw).unwrap();
        let b = preprocess_with_options(&raw, &PreprocessOptions::default()).unwrap();
        assert_eq!(a.body, b.body);
        assert_eq!(a.signature, b.signature);
        assert_eq!(a.clean_body_length, b.clean_body_length);
        assert_eq!(a.raw_body_length, b.raw_body_length);
    }

    // --- Tests for preprocess_parsed ---

    #[test]
    fn test_preprocess_parsed_text_only() {
        let input = ParsedInput {
            text: Some("Hey Bob,\n\nJust wanted to say hi!\n\nBest,\nAlice".to_string()),
            subject: Some("Hello Bob".to_string()),
            from: Some(Address {
                name: Some("Alice".to_string()),
                email: "alice@example.com".to_string(),
            }),
            to: vec![Address {
                name: Some("Bob".to_string()),
                email: "bob@example.com".to_string(),
            }],
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert_eq!(out.subject.as_deref(), Some("Hello Bob"));
        assert_eq!(out.from.as_ref().unwrap().email, "alice@example.com");
        assert!(out.body.contains("Just wanted to say hi!"));
        assert!(out.thread_messages.is_empty());
    }

    #[test]
    fn test_preprocess_parsed_html_only() {
        let input = ParsedInput {
            html: Some("<p>Hello <strong>world</strong>!</p>".to_string()),
            subject: Some("Test".to_string()),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert!(out.body.contains("Hello"));
        assert!(out.body.contains("world"));
        // HTML tags should not appear in the body after markdown conversion
        assert!(!out.body.contains("<p>"));
        assert!(!out.body.contains("<strong>"));
    }

    #[test]
    fn test_preprocess_parsed_prefers_html_over_text() {
        let input = ParsedInput {
            html: Some("<p>From HTML</p>".to_string()),
            text: Some("From text".to_string()),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert!(out.body.contains("From HTML"));
        assert!(!out.body.contains("From text"));
    }

    #[test]
    fn test_preprocess_parsed_empty_bodies() {
        let input = ParsedInput {
            subject: Some("Empty".to_string()),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert_eq!(out.body, "");
        assert_eq!(out.subject.as_deref(), Some("Empty"));
    }

    #[test]
    fn test_preprocess_parsed_strips_quotes() {
        let input = ParsedInput {
            text: Some(
                concat!(
                    "Hi Alice!\n\n",
                    "Great to hear from you.\n\n",
                    "On Thu, 05 Feb 2026 at 10:00, Alice <alice@example.com> wrote:\n",
                    "> Hey Bob,\n",
                    "> Just wanted to say hi!\n",
                )
                .to_string(),
            ),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert!(out.body.contains("Great to hear from you."));
        assert!(!out.body.contains("Just wanted to say hi!"));
    }

    #[test]
    fn test_preprocess_parsed_respects_strip_quotes_option() {
        let input = ParsedInput {
            text: Some(
                concat!(
                    "Hi Alice!\n\n",
                    "Great to hear from you.\n\n",
                    "On Thu, 05 Feb 2026 at 10:00, Alice <alice@example.com> wrote:\n",
                    "> Hey Bob,\n",
                    "> Just wanted to say hi!\n",
                )
                .to_string(),
            ),
            ..Default::default()
        };
        let options = PreprocessOptions {
            strip_quotes: false,
            ..Default::default()
        };
        let out = preprocess_parsed(input, &options);
        assert!(out.body.contains("Great to hear from you."));
        assert!(out.body.contains("Just wanted to say hi!"));
    }

    #[test]
    fn test_preprocess_parsed_passes_through_threading_headers() {
        let input = ParsedInput {
            text: Some("Hi".to_string()),
            rfc_message_id: Some("msg-42@example.com".to_string()),
            in_reply_to: Some(vec!["parent-1@example.com".to_string()]),
            references: Some(vec![
                "root@example.com".to_string(),
                "parent-1@example.com".to_string(),
            ]),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert_eq!(out.rfc_message_id.as_deref(), Some("msg-42@example.com"));
        assert_eq!(out.in_reply_to.as_ref().unwrap(), &["parent-1@example.com"]);
        assert_eq!(
            out.references.as_ref().unwrap(),
            &["root@example.com", "parent-1@example.com"]
        );
    }

    #[test]
    fn test_preprocess_parsed_cleans_invisible_chars() {
        let input = ParsedInput {
            text: Some("Hello\u{200B} world\u{FEFF}!".to_string()),
            ..Default::default()
        };
        let out = preprocess_parsed(input, &PreprocessOptions::default());
        assert_eq!(out.body, "Hello world!");
    }
}
