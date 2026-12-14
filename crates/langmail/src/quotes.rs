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
/// Forwarded messages are intentionally NOT matched here. Unlike quoted
/// replies (which repeat already-seen content), a forwarded message carries
/// new information and must be preserved for LLM consumption.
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

/// Where the first "From:"/"Date:" reply header starts, skipping the ones a
/// forward separator introduces and the ones without a subject line.
fn first_date_reply_header(body: &str) -> Option<usize> {
    DATE_REPLY_HEADERS
        .iter()
        .filter_map(|pattern| {
            pattern.find_iter(body).map(|m| m.start()).find(|&start| {
                has_subject_line(&body[start..]) && !follows_forward_separator(&body[..start])
            })
        })
        .min()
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
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| FORWARD_SEPARATOR.is_match(line))
}

/// Strip quoted reply content from an email body.
///
/// Returns just the new/original content from the most recent message,
/// removing quoted text from previous messages in the thread.
pub fn strip_quotes(body: &str) -> String {
    let mut earliest_quote_start = body.len();

    for pattern in QUOTE_HEADERS.iter() {
        if let Some(m) = pattern.find(body) {
            if m.start() < earliest_quote_start {
                earliest_quote_start = m.start();
            }
        }
    }
    if let Some(start) = first_date_reply_header(body) {
        earliest_quote_start = earliest_quote_start.min(start);
    }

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
    fn test_generic_wrote_pattern() {
        let body = "I agree.\n\nJohn Doe <john@example.com> wrote:\n> Some quoted text\n";
        let result = strip_quotes(body);
        assert!(result.contains("I agree."));
        assert!(!result.contains("Some quoted text"));
    }
}
