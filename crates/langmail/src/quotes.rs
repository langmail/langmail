use once_cell::sync::Lazy;
use regex::Regex;

/// Patterns that indicate the start of a quoted reply section.
///
/// These cover the most common email clients:
/// - Gmail: "On <date>, <name> <email> wrote:"
/// - Outlook: "-----Original Message-----" or a "From: ... Sent: ..." header
///   block, in English, German, French and Spanish, as plain text or as the
///   Markdown that `html_to_markdown` makes of Outlook's HTML reply header
///   (the "From: ... Date: ..." block of New Outlook and Outlook for Mac is
///   in [`DATE_REPLY_HEADERS`])
/// - Apple Mail: "On <date>, at <time>, <name> wrote:"
/// - Generic: "> " prefixed lines
/// - Various localized patterns (German, French, Spanish)
///
/// Outlook writes the same header above a forwarded message, so a match only
/// cuts when [`is_forward`] says it is not one. Unlike quoted replies (which
/// repeat already-seen content), a forwarded message carries new information
/// and must be preserved for LLM consumption.
static QUOTE_HEADERS: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        // Gmail / generic: "On <date>, <name> wrote:"
        r"(?m)^On .{10,80} wrote:\s*$",
        // Outlook: "-----Original Message-----" and its German, French and
        // Spanish translations
        r"(?mi)^-{2,}\s*(?:Original Message|Ursprüngliche Nachricht|Message d['’]origine|Mensaje original)\s*-{2,}\s*$",
        // Outlook header block: a "from" line directly followed by a "sent"
        // line ("Von:"/"Gesendet:", "De :"/"Envoyé :", "De:"/"Enviado el:")
        concat!(
            r"(?m)^[ \t]*(?:From|Von|De)[ \t\u{A0}\u{202F}]*:[ \t\u{A0}\u{202F}]+.+\n",
            r"[ \t]*(?:Sent|Gesendet|Envoyé|Enviado(?: el)?)[ \t\u{A0}\u{202F}]*:\s+",
        ),
        // The same block from Outlook HTML, labels in bold. Header lines that
        // sit in separate <div>s come out with a blank line between them.
        concat!(
            r"(?m)^[ \t]*\*\*(?:From|Von|De)[ \t\u{A0}\u{202F}]*:\*\*[ \t\u{A0}\u{202F}]+.+\n(?:[ \t\r]*\n)?",
            r"[ \t]*\*\*(?:Sent|Gesendet|Envoyé|Enviado(?: el)?)[ \t\u{A0}\u{202F}]*:\*\*\s+",
        ),
        // Apple Mail: "On <date>, at <time>,"
        r"(?m)^On .{10,80}, at .{4,20}, .{1,60} wrote:\s*$",
        // German: "Am <date> schrieb <name>:"
        r"(?m)^Am .{10,80} schrieb .{1,60}:\s*$",
        // French: "Le <date>, <name> a écrit :"
        r"(?m)^Le .{10,80} a écrit\s*:\s*$",
        // Spanish: "El <date>, <name> escribió:"
        r"(?m)^El .{10,80} escribi[óo]\s*:\s*$",
        // Generic "wrote:" at end of line
        r"(?m)^.{10,120} wrote:\s*$",
        // Line of ">" quoted text after a blank line
        r"(?m)^\s*\n(>{1}\s?.+\n){2,}",
    ]
    .iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
});

/// The reply header of New Outlook and Outlook for Mac: a "from" line directly
/// followed by a "date" line ("Von:"/"Datum:", "De :"/"Date :", "De:"/"Fecha:"),
/// as plain text or in bold from HTML. A match counts only when a "subject"
/// line follows within the header ([`SUBJECT_LINE`]), which booking or travel
/// text with "From:"/"Date:" lines lacks, and when the nearest non-blank line
/// above it is not a forward separator ([`FORWARD_SEPARATOR`]), since Gmail and
/// Apple Mail write the same pair below one.
static DATE_REPLY_HEADERS: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        concat!(
            r"(?m)^[ \t]*(?:From|Von|De)[ \t\u{A0}\u{202F}]*:[ \t\u{A0}\u{202F}]+.+\n",
            r"[ \t]*(?:Date|Datum|Fecha)[ \t\u{A0}\u{202F}]*:[ \t\u{A0}\u{202F}]+\S",
        ),
        concat!(
            r"(?m)^[ \t]*\*\*(?:From|Von|De)[ \t\u{A0}\u{202F}]*:\*\*[ \t\u{A0}\u{202F}]+.+\n(?:[ \t\r]*\n)?",
            r"[ \t]*\*\*(?:Date|Datum|Fecha)[ \t\u{A0}\u{202F}]*:\*\*[ \t\u{A0}\u{202F}]+\S",
        ),
    ]
    .iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
});

/// The "subject" line of a reply header, plain or bold.
static SUBJECT_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[ \t]*(?:\*\*)?(?:Subject|Betreff|Objet|Asunto)[ \t\u{A0}\u{202F}]*:")
        .expect("valid regex")
});

/// The non-blank lines after "From:" and "Date:" that may hold the subject
/// (Outlook writes "To:", "Cc:" and "Subject:", each possibly wrapped).
const SUBJECT_LOOKAHEAD_LINES: usize = 8;

/// A line that only introduces a forwarded message, in English, German, French
/// and Spanish: Gmail's "---------- Forwarded message ---------" and Apple
/// Mail's "Begin forwarded message:", as plain text or Markdown.
static FORWARD_SEPARATOR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)^[\s\\*_-]*(?:Begin forwarded message|Forwarded message|",
        r"Anfang der weitergeleiteten Nachricht|Weitergeleitete Nachricht|",
        r"Début du message réexpédié|Message transféré|",
        r"Inicio del mensaje reenviado|Mensaje reenviado)[\s\\*_:-]*$",
    ))
    .expect("valid regex")
});

/// Subject prefixes of a forwarded message: "Fwd:", "FW:", German "WG:",
/// French "TR:" and Spanish "RV:".
static FORWARD_PREFIX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\s*(?:fwd?|wg|tr|rv)\s*:").expect("valid regex"));

/// Subject prefixes of a reply: "Re:" and German "AW:" and "Antw:".
static REPLY_PREFIX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\s*(?:re|aw|antw)\s*:").expect("valid regex"));

/// Every reply and forward prefix at the start of a subject, such as the
/// "Fwd: RE: " of "Fwd: RE: Invoice".
static SUBJECT_PREFIXES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:\s*(?:fwd?|wg|tr|rv|re|aw|antw)\s*:)+").expect("valid regex")
});

/// Where a message starts that `strip_quotes` cuts at unless it is forwarded:
/// each match of [`QUOTE_HEADERS`] and each "From:"/"Date:" header with a
/// subject line, in order.
fn quote_candidates(body: &str) -> Vec<usize> {
    let mut starts: Vec<usize> = QUOTE_HEADERS
        .iter()
        .flat_map(|pattern| pattern.find_iter(body).map(|m| m.start()))
        .chain(DATE_REPLY_HEADERS.iter().flat_map(|pattern| {
            pattern
                .find_iter(body)
                .map(|m| m.start())
                .filter(|&start| has_subject_line(&body[start..]))
        }))
        .collect();
    starts.sort_unstable();
    starts.dedup();
    starts
}

/// Whether the message whose header starts at `start` was forwarded rather
/// than quoted in a reply. A forward separator (Gmail, Apple Mail,
/// Thunderbird) above or on the header's first line says so. Outlook writes
/// the same header for both, so there the subject decides: the header's own
/// subject starts with a forward prefix, or the email's `subject` does and
/// names the same message. An email whose subject is a reply quotes, so only
/// a separator makes its header a forward.
fn is_forward(body: &str, start: usize, subject: Option<&str>) -> bool {
    let mut header = body[start..]
        .lines()
        .map(unquote)
        .filter(|line| !line.trim().is_empty());
    if follows_forward_separator(&body[..start])
        || header
            .next()
            .is_some_and(|line| FORWARD_SEPARATOR.is_match(line))
    {
        return true;
    }
    if subject.is_some_and(|s| REPLY_PREFIX.is_match(s)) {
        return false;
    }
    let Some(own) = header
        .take(SUBJECT_LOOKAHEAD_LINES + 1)
        .find_map(subject_value)
    else {
        return false;
    };
    FORWARD_PREFIX.is_match(own)
        || subject.is_some_and(|s| FORWARD_PREFIX.is_match(s) && same_subject(s, own))
}

/// The value of a subject line, without the bold marks around its label.
fn subject_value(line: &str) -> Option<&str> {
    SUBJECT_LINE
        .find(line)
        .map(|m| line[m.end()..].trim_start_matches(['*', ' ', '\t', '\u{A0}', '\u{202F}']))
}

fn same_subject(a: &str, b: &str) -> bool {
    let normalize = |s: &str| {
        SUBJECT_PREFIXES
            .replace(s, "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let a = normalize(a);
    !a.is_empty() && a == normalize(b)
}

/// Whether the `>` quote starting at `start` goes on from a `>` quote above,
/// with only blank lines between them.
fn continues_quote(body: &str, start: usize) -> bool {
    let is_quoted = |line: Option<&str>| line.is_some_and(|l| l.trim_start().starts_with('>'));
    is_quoted(body[start..].lines().find(|l| !l.trim().is_empty()))
        && is_quoted(body[..start].lines().rev().find(|l| !l.trim().is_empty()))
}

/// A line without the `>` marks and spaces that quote it.
fn unquote(line: &str) -> &str {
    line.trim_start_matches(['>', ' ', '\t'])
}

fn has_subject_line(header: &str) -> bool {
    header
        .lines()
        .filter(|line| !line.trim().is_empty())
        .skip(2)
        .take(SUBJECT_LOOKAHEAD_LINES)
        .any(|line| SUBJECT_LINE.is_match(line))
}

fn follows_forward_separator(before: &str) -> bool {
    before
        .lines()
        .rev()
        .map(unquote)
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| FORWARD_SEPARATOR.is_match(line))
}

/// Strip quoted reply content from an email body.
///
/// Returns just the new/original content from the most recent message,
/// removing quoted text from previous messages in the thread. A forwarded
/// message is new content and stays (see [`strip_quotes_with_subject`]).
#[cfg(test)]
pub fn strip_quotes(body: &str) -> String {
    strip_quotes_with_subject(body, None)
}

/// [`strip_quotes`], told the email's subject, which tells an Outlook
/// forward from an Outlook reply when the header below does not.
pub fn strip_quotes_with_subject(body: &str, subject: Option<&str>) -> String {
    // Apple Mail quotes a forward in several `>` blocks; one that goes on
    // from a forward above is part of it.
    let mut previous_forward = false;
    let earliest_quote_start = quote_candidates(body)
        .into_iter()
        .find(|&start| {
            previous_forward = is_forward(body, start, subject)
                || (previous_forward && continues_quote(body, start));
            !previous_forward
        })
        .unwrap_or(body.len());

    if earliest_quote_start == body.len() {
        return body.to_string();
    }

    // Also handle the case where the entire email is ">" quoted lines
    // from the very beginning (bottom-posting). In that case, try to
    // find the non-quoted portion.
    if earliest_quote_start == 0 {
        // Check if there's any non-quoted content
        let lines: Vec<&str> = body.lines().collect();
        let first_non_quoted = lines
            .iter()
            .position(|line| !line.starts_with('>') && !line.trim().is_empty());

        if let Some(idx) = first_non_quoted {
            // Find the end of the non-quoted section
            let end = lines[idx..]
                .iter()
                .position(|line| line.starts_with('>'))
                .map(|e| e + idx)
                .unwrap_or(lines.len());

            return lines[idx..end].join("\n");
        }
    }

    strip_trailing_rule(&body[..earliest_quote_start]).to_string()
}

/// Where the first forwarded message in `body` starts: at a forward separator
/// line, or at a header [`is_forward`] takes for a forward. Everything from
/// there on is the forwarded message, which signature and footer stripping
/// leave alone: its signature and footer are part of what was forwarded.
pub fn forward_start(body: &str, subject: Option<&str>) -> Option<usize> {
    let mut offset = 0;
    let separator = body.split_inclusive('\n').find_map(|line| {
        let start = offset;
        offset += line.len();
        FORWARD_SEPARATOR.is_match(unquote(line)).then_some(start)
    });
    let header = quote_candidates(body)
        .into_iter()
        .take_while(|&start| separator.is_none_or(|s| start < s))
        .find(|&start| is_forward(body, start, subject));
    header.or(separator)
}

/// Drop a horizontal rule left at the end of the text once the quote below it
/// is cut, such as the `<hr>` Outlook on the web puts above its reply header.
pub(crate) fn strip_trailing_rule(text: &str) -> &str {
    let trimmed = text.trim_end();
    let last_line_start = trimmed.rfind('\n').map_or(0, |i| i + 1);
    let last_line: String = trimmed[last_line_start..]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let is_rule = last_line.len() >= 3
        && ["*", "-", "_"]
            .iter()
            .any(|mark| last_line.chars().all(|c| c.to_string() == *mark));
    if is_rule {
        &trimmed[..last_line_start]
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gmail_quote() {
        let body = "Thanks for the update!\n\nOn Thu, Feb 5, 2026 at 10:00 AM Alice <alice@example.com> wrote:\n> Original message here\n> More text\n";
        let result = strip_quotes(body);
        assert!(result.contains("Thanks for the update!"));
        assert!(!result.contains("Original message here"));
    }

    #[test]
    fn test_outlook_quote() {
        let body = "Sounds good to me.\n\n-----Original Message-----\nFrom: Alice\nSent: Thursday\nSubject: Hello\n\nOriginal text\n";
        let result = strip_quotes(body);
        assert!(result.contains("Sounds good to me."));
        assert!(!result.contains("Original text"));
    }

    #[test]
    fn test_no_quotes() {
        let body = "Just a plain email with no quoted content.\n\nSecond paragraph.\n";
        let result = strip_quotes(body);
        assert_eq!(result, body);
    }

    #[test]
    fn test_german_quote_header() {
        let body = "Danke für die Info!\n\nAm 05.02.2026 um 10:00 schrieb Alice Müller:\n> Originalnachricht\n";
        let result = strip_quotes(body);
        assert!(result.contains("Danke"));
        assert!(!result.contains("Originalnachricht"));
    }

    #[test]
    fn test_forwarded_message_preserved() {
        // Forwarded messages are NOT stripped — they carry new information.
        let body = "FYI, see below.\n\n-------- Forwarded Message --------\nFrom: Alice\nSubject: Hello\n\nForwarded content\n";
        let result = strip_quotes(body);
        assert!(result.contains("FYI"), "intro should be present");
        assert!(
            result.contains("Forwarded content"),
            "forwarded body should not be stripped"
        );
    }

    fn assert_stripped(body: &str, kept: &str, cut: &str) {
        let result = strip_quotes(body);
        assert!(result.contains(kept), "{kept:?} missing from {result:?}");
        assert!(!result.contains(cut), "{cut:?} left in {result:?}");
    }

    #[test]
    fn test_outlook_header_block_german() {
        assert_stripped(
            "Bitte nach Berlin.\n\nVon: Max Mustermann <max@example.com>\nGesendet: Montag, 2. Dezember 2026 10:15\nAn: Erika\nBetreff: Lieferung\n\nBitte nach München.\n",
            "Bitte nach Berlin.",
            "München",
        );
    }

    #[test]
    fn test_outlook_header_block_french() {
        for space in [" ", "\u{A0}", "\u{202F}"] {
            assert_stripped(
                &format!("Merci.\n\nDe{space}: Max <max@example.com>\r\nEnvoyé{space}: lundi 2 décembre 2026\r\nÀ{space}: Erika\r\nObjet{space}: Livraison\r\n\r\nAncien texte\r\n"),
                "Merci.",
                "Ancien texte",
            );
        }
    }

    #[test]
    fn test_outlook_header_block_spanish() {
        for sent in ["Enviado el:", "Enviado:"] {
            assert_stripped(
                &format!("Gracias.\n\nDe: Max <max@example.com>\n{sent} lunes, 2 de diciembre de 2026\nPara: Erika\nAsunto: Entrega\n\nTexto anterior\n"),
                "Gracias.",
                "Texto anterior",
            );
        }
    }

    #[test]
    fn test_outlook_header_block_markdown_bold() {
        for (from, sent) in [
            ("From", "Sent"),
            ("Von", "Gesendet"),
            ("De :", "Envoyé :"),
            ("De", "Enviado el"),
        ] {
            let from = if from.ends_with(':') {
                from.to_string()
            } else {
                format!("{from}:")
            };
            let sent = if sent.ends_with(':') {
                sent.to_string()
            } else {
                format!("{sent}:")
            };
            // Header lines on consecutive lines, and in separate paragraphs.
            for gap in ["\n", "\n\n"] {
                assert_stripped(
                    &format!("New text.\n\n* * *\n\n **{from}** Max \\<max@example.com>{gap}**{sent}** Monday\n\nOld text\n"),
                    "New text.",
                    "Old text",
                );
                assert!(!strip_quotes(&format!(
                    "New text.\n\n* * *\n\n**{from}** Max{gap}**{sent}** Monday\n"
                ))
                .contains("* * *"));
            }
        }
    }

    #[test]
    fn test_outlook_label_in_prose_kept() {
        let body =
            "Von: Berlin nach Hamburg\nfahren wir morgen.\n\nDe: 9h à 17h\n\nGesendet: alles\n";
        assert_eq!(strip_quotes(body), body);
    }

    #[test]
    fn test_localized_original_message_separators() {
        for separator in [
            "-----Ursprüngliche Nachricht-----",
            "-----Message d'origine-----",
            "-----Message d’origine-----",
            "-----Mensaje original-----",
            "----- Original message -----",
        ] {
            assert_stripped(
                &format!("New text.\n\n{separator}\nOld text\n"),
                "New text.",
                "Old text",
            );
        }
    }

    #[test]
    fn test_outlook_plain_text_rule_dropped() {
        let body = "Merci.\n\n________________________________\nDe : Max\nEnvoyé : lundi\n\nAncien texte\n";
        assert_eq!(strip_quotes(body).trim_end(), "Merci.");
    }

    #[test]
    fn test_trailing_rule_kept_without_quote() {
        let body = "Text\n\n* * *\n";
        assert_eq!(strip_quotes(body), body);
    }

    #[test]
    fn test_date_reply_header_all_languages() {
        for (from, date) in [
            ("From:", "Date:"),
            ("Von:", "Datum:"),
            ("De :", "Date :"),
            ("De\u{A0}:", "Date\u{A0}:"),
            ("De\u{202F}:", "Date\u{202F}:"),
            ("De:", "Fecha:"),
        ] {
            assert_stripped(
                &format!("Please ship it to Leeds.\n\n{from} John Sample <john@example.com>\r\n{date} Monday, December 2, 2026 at 10:15\r\nTo: Jane\r\nSubject: Delivery\r\n\r\nPlease ship it to London.\n"),
                "Please ship it to Leeds.",
                "London",
            );
            let from = from.trim_end_matches(':').trim_end();
            let date = date.trim_end_matches(':').trim_end();
            for gap in ["\n", "\n\n"] {
                let body = format!("Please ship it to Leeds.\n\n* * *\n\n**{from}:** John Sample \\<john@example.com>{gap}**{date}:** Monday\n**Subject:** Delivery\n\nPlease ship it to London.\n");
                assert_stripped(&body, "Please ship it to Leeds.", "London");
                assert!(!strip_quotes(&body).contains("* * *"));
            }
        }
    }

    #[test]
    fn test_date_header_below_forward_separator_kept() {
        for separator in [
            "---------- Forwarded message ---------",
            "Begin forwarded message:",
            "---------- Weitergeleitete Nachricht ---------",
            "Anfang der weitergeleiteten Nachricht:",
            "---------- Message transféré ---------",
            "Début du message réexpédié :",
            "---------- Mensaje reenviado ---------",
        ] {
            for (from, date) in [("From:", "Date:"), ("**From:**", "**Date:**")] {
                let body = format!("FYI.\n\n{separator}\n\n{from} John Sample <john@example.com>\n{date} Mon, Dec 2, 2026\nSubject: Delivery\n\nForwarded text\n");
                assert_eq!(strip_quotes(&body), body);
            }
        }
    }

    #[test]
    fn test_reply_below_forward_still_stripped() {
        // A forward is kept, but a reply header further down still cuts.
        let body = "FYI.\n\n---------- Forwarded message ---------\nFrom: John <john@example.com>\nDate: Mon\n\nForwarded text\n\nFrom: Jane <jane@example.com>\nDate: Sun\nSubject: Re: Delivery\n\nOlder reply\n";
        assert_stripped(body, "Forwarded text", "Older reply");
    }

    #[test]
    fn test_from_date_without_subject_kept() {
        for body in [
            "Your booking is confirmed.\n\nFrom: London Heathrow (LHR)\nDate: 12 December 2026\nTo: Madrid (MAD)\n\nSeat 12A. Have a good trip.\n",
            "Reserva confirmada.\n\nDe: Madrid\nFecha: 3 de enero\nA: Sevilla\n\nAsiento 12A.\n",
            "New text\n\nFrom: John\nDate:\n\nSubject: the rest stays\n",
        ] {
            assert_eq!(strip_quotes(body), body);
        }
    }

    #[test]
    fn test_forward_word_in_prose_does_not_shield_reply() {
        let body = "Thanks for the forwarded message.\nFrom: John <john@example.com>\nDate: Mon\nSubject: Delivery\n\nOld text\n";
        assert_stripped(body, "Thanks for the forwarded message.", "Old text");
    }

    #[test]
    fn test_from_without_date_kept() {
        let body = "From: Leeds to London\nis a long way.\n\nDate: tomorrow\n";
        assert_eq!(strip_quotes(body), body);
    }

    #[test]
    fn test_outlook_forward_prefix_kept() {
        for (from, sent, subject) in [
            ("From:", "Sent:", "Subject: FW: Invoice"),
            ("From:", "Sent:", "Subject: Fwd: Invoice"),
            ("Von:", "Gesendet:", "Betreff: WG: Rechnung"),
            ("De :", "Envoyé :", "Objet : TR: Facture"),
            ("De:", "Enviado el:", "Asunto: RV: Factura"),
            ("**From:**", "**Sent:**", "**Subject:** FW: Invoice"),
            ("From:", "Date:", "Subject: FW: Invoice"),
        ] {
            let body = format!("Is this real?\n\n{from} Bank <security@bank.example>\n{sent} Sunday\nTo: Jane\n{subject}\n\nIBAN DE89\n");
            assert_eq!(strip_quotes(&body), body);
        }
    }

    #[test]
    fn test_original_message_forward_kept() {
        let body = "FYI\n\n-----Original Message-----\nFrom: Bank\nSent: Sunday\nSubject: FW: Invoice\n\nIBAN DE89\n";
        assert_eq!(strip_quotes(body), body);
    }

    #[test]
    fn test_email_subject_decides_outlook_forward() {
        let body = "Is this real?\n\nFrom: Bank <security@bank.example>\nSent: Sunday\nTo: Jane\nSubject: Account locked\n\nIBAN DE89\n";
        // Forwarding the message the header names keeps it.
        for subject in [
            "FW: Account locked",
            "Fwd:  account LOCKED",
            "WG: RE: Account locked",
        ] {
            assert_eq!(strip_quotes_with_subject(body, Some(subject)), body);
        }
        // Another subject, a reply, or no subject: the header is a quote.
        for subject in [
            Some("FW: Lunch"),
            Some("RE: Account locked"),
            Some("Account locked"),
            None,
        ] {
            assert_stripped_with(body, subject, "Is this real?", "IBAN");
        }
    }

    #[test]
    fn test_reply_to_forward_stripped() {
        let body = "Thanks, we will look into it.\n\nFrom: Jane\nSent: Monday\nSubject: FW: Account locked\n\nIs this real?\n";
        assert_stripped_with(
            body,
            Some("RE: FW: Account locked"),
            "Thanks",
            "Is this real?",
        );
    }

    #[test]
    fn test_quoted_forward_kept() {
        // A forward quoted with `>`, below a separator or under the
        // email's forward subject, and in several `>` blocks.
        let separated = "Look.\n\n> Begin forwarded message:\n\n> From: Bank\n> Date: Sunday\n> Subject: Locked\n\n> IBAN DE89\n> Tel 1234567\n";
        assert_eq!(strip_quotes(separated), separated);
        let headed = "Look.\n\n> From: Bank\n> Date: Sunday\n> Subject: Locked\n>\n> IBAN DE89\n";
        assert_eq!(
            strip_quotes_with_subject(headed, Some("Fwd: Locked")),
            headed
        );
        assert_stripped(headed, "Look.", "IBAN");
    }

    #[test]
    fn test_reply_quote_after_quoted_forward_text_still_cut() {
        // A `>` block below a forward that does not go on from it is still
        // a quote.
        let body = "FYI\n\n> Begin forwarded message:\n>\n> From: Bank\n> Subject: Locked\n\nIBAN DE89\n\n> Old question\n> More\n";
        assert_stripped(body, "IBAN DE89", "Old question");
    }

    #[test]
    fn test_forward_start() {
        let gmail = "Hi\n\nBest,\nJane\n\n---------- Forwarded message ---------\nFrom: Bank\n";
        assert_eq!(forward_start(gmail, None), gmail.find("-------"));
        let outlook = "Hi\n\nVon: Bank\nGesendet: Sonntag\nBetreff: WG: Konto\n\nText\n";
        assert_eq!(forward_start(outlook, None), outlook.find("Von:"));
        let reply = "Hi\n\nVon: Bank\nGesendet: Sonntag\nBetreff: Konto\n\nText\n";
        assert_eq!(forward_start(reply, Some("AW: Konto")), None);
        assert_eq!(
            forward_start("Thanks for the forwarded message.\n", None),
            None
        );
    }

    fn assert_stripped_with(body: &str, subject: Option<&str>, kept: &str, cut: &str) {
        let result = strip_quotes_with_subject(body, subject);
        assert!(
            result.contains(kept),
            "{kept:?} missing from {result:?} ({subject:?})"
        );
        assert!(
            !result.contains(cut),
            "{cut:?} left in {result:?} ({subject:?})"
        );
    }

    #[test]
    fn test_generic_wrote_pattern() {
        let body = "I agree.\n\nJohn Doe <john@example.com> wrote:\n> Some quoted text\n";
        let result = strip_quotes(body);
        assert!(result.contains("I agree."));
        assert!(!result.contains("Some quoted text"));
    }
}
