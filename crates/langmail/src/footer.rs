use once_cell::sync::Lazy;
use regex::Regex;

/// Lines longer than this are prose, never footer boilerplate.
const MAX_FOOTER_LINE_CHARS: usize = 300;

/// Phrases that only appear in sender footers. Bare words such as
/// "unsubscribe" in prose do not count, so a personal email that mentions
/// them keeps its last paragraph.
static PHRASE_MARKERS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?ix)
        \byou(?:'re|’re|\s+are)\s+receiving\s+(?:this|these|.{0,80}?\b(?:e-?mails?|messages?|notifications?|digests?|newsletters?)\b)
        | \byou\s+(?:received|got)\s+this\s+(?:e-?mail|message|notification)
        | \bthis\s+(?:e-?mail|message)\s+was\s+(?:sent|intended|addressed)\s+(?:to|for)\b
        | \breply\s+to\s+this\s+e-?mail\s+directly\b
        | \bto\s+(?:unsubscribe|opt\s+out|stop\s+receiving)(?:\s*[,:.]|\s+from\s+(?:this|these|our|all|future)\b)
        | ^unsubscribe\b
        | \b(?:manage|update|change)\s+(?:your\s+)?(?:e-?mail\s+|notification\s+|subscription\s+)?(?:preferences|settings|subscriptions?)\b
        | \bview\s+(?:this\s+(?:e-?mail|message)\s+)?in\s+(?:your\s+|a\s+|the\s+)?(?:web\s+)?browser\b
        | \bif\s+you\s+no\s+longer\s+wish\s+to\s+receive\b
        | \b(?:abbestellen|abmelden|newsletter\s+abbestellen)\b
        | \bdiese\s+e-?mail\s+wurde\s+an\b
        ",
    )
    .unwrap()
});

/// Link text (rendered as `[text]` by the HTML converter) that marks a
/// footer link.
static LINK_MARKER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\[[^\[\]]{0,60}\b(?:unsubscribe|opt[\s-]out|(?:e-?mail\s+|notification\s+)?preferences|notification\s+settings|e-?mail\s+settings|privacy(?:\s+policy)?|view\s+(?:it\s+)?(?:in|on)\s+(?:your\s+)?(?:browser|web)|view\s+online|abbestellen|abmelden|datenschutz)\b[^\[\]]{0,60}\]",
    )
    .unwrap()
});

/// Copyright and legal lines.
static COPYRIGHT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)©|\(c\)\s*\d{4}|\bcopyright\s+(?:©\s*)?\d{4}|\ball\s+rights\s+reserved\b")
        .unwrap()
});

/// Postal-address-like lines: a street with a house number, or a postal
/// code next to a place name.
static ADDRESS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?ix)
        \b\d{1,6}\s+(?:[\p{L}.'-]+\s+){0,4}(?:street|st\.?|avenue|ave\.?|road|rd\.?|boulevard|blvd\.?|drive|dr\.?|lane|ln\.?|way|place|pl\.?|square|suite|floor)(?:\W|$)
        | \b[\p{L}-]+(?:straße|strasse|str\.|weg|allee|platz|gasse)\s+\d{1,4}
        | ,\s*[A-Z]{2}\s+\d{5}(?:-\d{4})?\b
        | (?:^|,\s*)\d{4,5}\s+\p{Lu}\p{Ll}+
        ",
    )
    .unwrap()
});

/// A line made only of bracketed links and separators, such as
/// `[Unsubscribe] · [Help]`.
static LINK_ONLY: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:\[[^\[\]]*\][\s·•|/–—-]*)+$").unwrap());

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Blank,
    Separator,
    /// A footer marker, with how many footer signals it carries.
    Marker {
        phrase: bool,
        signals: usize,
    },
    /// Copyright or postal address: boilerplate on its own, but not enough
    /// to call the block a footer.
    Legal,
    LinkOnly,
    Content,
}

fn classify(line: &str) -> Kind {
    let t = line.trim().trim_matches(|c| c == '*' || c == '_').trim();
    if t.is_empty() {
        return Kind::Blank;
    }
    if t.chars().count() > MAX_FOOTER_LINE_CHARS {
        return Kind::Content;
    }
    if t.chars()
        .all(|c| c.is_whitespace() || "-—–_*=·•|~".contains(c))
    {
        return Kind::Separator;
    }
    let phrase = PHRASE_MARKERS.is_match(t);
    let links = LINK_MARKER.find_iter(t).count();
    let legal = COPYRIGHT.is_match(t) || ADDRESS.is_match(t);
    if phrase || links > 0 {
        return Kind::Marker {
            phrase,
            signals: links + usize::from(phrase) + usize::from(legal),
        };
    }
    if legal {
        return Kind::Legal;
    }
    if LINK_ONLY.is_match(t) {
        return Kind::LinkOnly;
    }
    Kind::Content
}

/// Remove a trailing footer block (unsubscribe / preferences links, "you
/// are receiving this", the sender's postal address and copyright) from the
/// end of an email body.
///
/// A block counts as a footer only when it ends the body, holds a footer
/// marker, and either has a footer phrase or at least two footer signals,
/// so a lone `[Unsubscribe]` link or an address in the middle of a message
/// stays.
pub fn strip_footer(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let kinds: Vec<Kind> = lines.iter().map(|l| classify(l)).collect();

    // The trailing run of lines that may belong to a footer.
    let mut run_start = kinds.len();
    while run_start > 0 && kinds[run_start - 1] != Kind::Content {
        run_start -= 1;
    }

    // Its topmost marker, and what the run below it carries.
    let Some(top) = (run_start..kinds.len()).find(|&i| matches!(kinds[i], Kind::Marker { .. }))
    else {
        return body.to_string();
    };
    let mut has_phrase = false;
    let mut signals = 0;
    for kind in &kinds[top..] {
        match *kind {
            Kind::Marker { phrase, signals: s } => {
                has_phrase |= phrase;
                signals += s;
            }
            Kind::Legal => signals += 1,
            _ => {}
        }
    }

    // Extend the cut upward over separators, blank lines and legal lines,
    // but not over plain links, which may be a call to action.
    let mut cut = top;
    while cut > run_start && matches!(kinds[cut - 1], Kind::Blank | Kind::Separator | Kind::Legal) {
        cut -= 1;
        if kinds[cut] == Kind::Legal {
            signals += 1;
        }
    }

    if !has_phrase && signals < 2 {
        return body.to_string();
    }

    lines[..cut].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_link_cluster_with_address() {
        let body = "Hello there.\n\nWrite, plan.\n\n685 Market Street, San Francisco, CA 94105\n\n[Unsubscribe] [Manage preferences] [Privacy Policy] [View in browser]";
        assert_eq!(strip_footer(body), "Hello there.\n\nWrite, plan.");
    }

    #[test]
    fn strips_receiving_phrase() {
        let body = "Looks good to me.\n\n—\nReply to this email directly, [view it on GitHub], or [unsubscribe].\nYou are receiving this because you authored the thread.";
        assert_eq!(strip_footer(body), "Looks good to me.");
    }

    #[test]
    fn keeps_lone_unsubscribe_link() {
        let body = "what should we ship next?\n\n* * *\n\n[Unsubscribe]";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn strips_unsubscribe_link_with_copyright() {
        let body = "Content.\n\n[More like this]\n\nAcme © 2026 – [Unsubscribe]";
        assert_eq!(strip_footer(body), "Content.\n\n[More like this]");
    }

    #[test]
    fn keeps_cta_link_above_footer() {
        let body = "Your report is ready.\n\n[Open report]\n\nYou are receiving this email because you signed up.";
        assert_eq!(strip_footer(body), "Your report is ready.\n\n[Open report]");
    }

    #[test]
    fn keeps_prose_mentioning_unsubscribe() {
        let body = "Hi Sam,\n\nlet me know if you want me to unsubscribe you from the list.";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn keeps_address_without_marker() {
        let body = "Your booking is confirmed.\n\nVenue: 12 Example Street, Springfield\n\nSee you there!\n\n685 Market Street, San Francisco, CA 94105";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn keeps_address_in_middle() {
        let body = "Venue:\n12 Example Street\n10115 Berlin\n\nWe look forward to seeing you.";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn plain_text_unsubscribe_line() {
        let body = "Weekly digest.\n\nUnsubscribe: https://example.com/u/123\n© 2026 Example Inc.";
        assert_eq!(strip_footer(body), "Weekly digest.");
    }

    #[test]
    fn german_footer() {
        let body = "Neuigkeiten der Woche.\n\nBeispielstraße 12, 10115 Berlin\n[Newsletter abbestellen] | [Datenschutz]";
        assert_eq!(strip_footer(body), "Neuigkeiten der Woche.");
    }

    #[test]
    fn edge_cases_do_not_panic() {
        assert_eq!(strip_footer(""), "");
        assert_eq!(strip_footer("\n\n"), "\n\n");
        assert_eq!(
            strip_footer("[Unsubscribe] · [Privacy policy]\nYou are receiving this email."),
            ""
        );
        let non_ascii = "Grüße 🌍 ünïcödé\n\n© 2026 Ünïcödé GmbH · [Abmelden]";
        assert_eq!(strip_footer(non_ascii), "Grüße 🌍 ünïcödé");
        let long = "x".repeat(10_000);
        assert_eq!(strip_footer(&long), long);
    }
}
