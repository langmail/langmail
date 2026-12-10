use once_cell::sync::Lazy;
use regex::Regex;

/// Lines longer than this are prose, never footer boilerplate.
const MAX_FOOTER_LINE_CHARS: usize = 300;

/// Phrases that appear in sender footers. Each counts as one footer signal,
/// and a cut takes two, so a personal email whose last line happens to say
/// "please update your settings" keeps it.
static PHRASE_MARKERS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?ix)
        \byou(?:'re|’re|\s+are)\s+receiving\s+(?:this|these|.{0,80}?\b(?:e-?mails?|messages?|notifications?|digests?|newsletters?)\b)
        | \byou\s+(?:received|got)\s+this\s+(?:e-?mail|message|notification)
        | \bthis\s+(?:e-?mail|message)\s+was\s+(?:sent|intended|addressed)\s+(?:to|for)\b
        | \breply\s+to\s+this\s+e-?mail\s+directly\b
        | \bto\s+(?:unsubscribe|opt\s+out|stop\s+receiving)(?:\s*[,:.]|\s+from\s+(?:this|these|our|all|future)\b)
        | ^unsubscribe(?:\s+here)?\s*:
        | \b(?:manage|update|change)\s+your\s+(?:e-?mail\s+|notification\s+|subscription\s+)?(?:preferences|subscriptions?)\b
        | \bview\s+(?:this\s+(?:e-?mail|message)\s+)?in\s+(?:your\s+|a\s+|the\s+)?(?:web\s+)?browser\b
        | \bif\s+you\s+no\s+longer\s+wish\s+to\s+receive\b
        | \b(?:newsletter|e-?mails?)\s+(?:abbestellen|abmelden)\b
        | \bdiese\s+e-?mail\s+wurde\s+an\b
        | \bour\s+mailing\s+address\s+is\b
        | \bchange\s+how\s+you\s+receive\s+these\s+e-?mails\b
        ",
    )
    .unwrap()
});

/// Link text (rendered as `[text]` by the HTML converter) that names a
/// footer link, such as `[Unsubscribe]` or `[Manage preferences]`. Text that
/// invites reading (`[Read the new Privacy Policy]`) is a call to action, not
/// a footer link.
static LINK_MARKER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\[(?:[^\[\]]{0,30}\s)?(?:unsubscribe|opt[\s-]out|preferences|notification\s+settings|e-?mail\s+settings|privacy|view\s+(?:it\s+)?(?:in|on)\s+(?:your\s+)?(?:browser|web|github)|view\s+online|abbestellen|abmelden|datenschutz)\b[^\[\]]{0,30}\]",
    )
    .unwrap()
});

/// Link text that opens with a verb asking the reader to read something.
static READ_LINK: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\[\s*(?:read|review|see|learn|check|open)\b").unwrap());

/// Copyright and legal lines.
static COPYRIGHT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)©|\(c\)\s*\d{4}|\bcopyright\s+\d{4}|\ball\s+rights\s+reserved\b").unwrap()
});

/// Postal-address-like lines: a house number and a capitalised street name,
/// a German street, a US state and ZIP code, or a postal code and a city
/// ending a line or comma-separated part.
static ADDRESS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?x)
        \b\d{1,6}\s+(?:\p{Lu}[\p{L}.'-]*\s+){1,4}(?:Street|St\.|Avenue|Ave\.?|Road|Rd\.?|Boulevard|Blvd\.?|Drive|Dr\.|Lane|Ln\.|Way|Place|Square)(?:\W|$)
        | \b\p{Lu}[\p{L}-]*(?:straße|strasse|str\.|weg|allee|platz|gasse)\s+\d{1,4}
        | ,\s*[A-Z]{2}\s+\d{5}(?:-\d{4})?\b
        | (?:^|,\s*)(?:[A-Z]-)?\d{5}\s+\p{Lu}\p{Ll}+(?:\s+\p{Lu}\p{Ll}+)?\s*(?:,|\(|$)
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
    Marker(usize),
    /// Copyright or postal address: boilerplate, but not enough to call a
    /// block a footer.
    Legal,
    /// Plain links. They don't end the trailing run, so a marker above
    /// them can still start the footer, but the cut never climbs over them.
    LinkOnly,
    /// A short line that isn't a sentence, such as a company name. It is
    /// cut below a footer marker but never climbed over above it.
    Short,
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
    let phrases = PHRASE_MARKERS.find_iter(t).count();
    let links = LINK_MARKER
        .find_iter(t)
        .filter(|m| !READ_LINK.is_match(m.as_str()))
        .count();
    let legal = COPYRIGHT.is_match(t) || ADDRESS.is_match(t);
    if phrases + links > 0 {
        return Kind::Marker(phrases + links + usize::from(legal));
    }
    if legal {
        return Kind::Legal;
    }
    if LINK_ONLY.is_match(t) {
        return Kind::LinkOnly;
    }
    if t.chars().count() <= 60 && !t.ends_with(['.', '!', '?', ':', ';', ',']) {
        return Kind::Short;
    }
    Kind::Content
}

/// Remove a trailing footer block (unsubscribe / preferences links, "you
/// are receiving this", the sender's postal address and copyright) from the
/// end of an email body.
///
/// A block counts as a footer only when it ends the body and carries at
/// least two footer signals from its first marker down (counting legal
/// lines right above that marker), so a lone
/// `[Unsubscribe]` link, a single footer-like sentence or an address in the
/// middle of a message stays.
pub fn strip_footer(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let kinds: Vec<Kind> = lines.iter().map(|l| classify(l)).collect();

    // The trailing run of lines that may belong to a footer.
    let mut run_start = kinds.len();
    while run_start > 0 && kinds[run_start - 1] != Kind::Content {
        run_start -= 1;
    }

    // Its topmost marker, and the footer signals from there down.
    let Some(top) = (run_start..kinds.len()).find(|&i| matches!(kinds[i], Kind::Marker(_))) else {
        return body.to_string();
    };
    let legal_above = kinds[run_start..top]
        .iter()
        .rev()
        .take_while(|kind| **kind == Kind::Legal)
        .count();
    let signals: usize = kinds[top - legal_above..]
        .iter()
        .map(|kind| match *kind {
            Kind::Marker(s) => s,
            Kind::Legal => 1,
            _ => 0,
        })
        .sum();
    if signals < 2 {
        return body.to_string();
    }

    // Extend the cut upward over separators, blank lines and legal lines,
    // but not over plain links, which may be a call to action.
    let mut cut = top;
    while cut > run_start && matches!(kinds[cut - 1], Kind::Blank | Kind::Separator | Kind::Legal) {
        cut -= 1;
    }
    // Legal lines in the same paragraph as content above them (a venue's
    // name and address) belong to the content.
    while cut < top
        && cut > 0
        && kinds[cut] == Kind::Legal
        && !matches!(kinds[cut - 1], Kind::Blank | Kind::Separator)
    {
        while cut < top && kinds[cut] == Kind::Legal {
            cut += 1;
        }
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
        let body = "Your report is ready.\n\n[Open report]\n\nYou are receiving this email because you signed up.\n[Unsubscribe]";
        assert_eq!(strip_footer(body), "Your report is ready.\n\n[Open report]");
    }

    #[test]
    fn keeps_prose_mentioning_unsubscribe() {
        let body = "Hi Sam,\n\nlet me know if you want me to unsubscribe you from the list.";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn keeps_single_footer_like_sentence() {
        for last in [
            "Please update your preferences in the print app before Friday.",
            "Unsubscribe me from the old list though, it is spamming me.",
            "This email was sent to the whole team by mistake, sorry!",
            "kannst du mich bitte vom Kurs abmelden?",
            "You received this message because you are subscribed to the Party group.",
        ] {
            let body = format!("Hi Sam,\n\n{last}");
            assert_eq!(strip_footer(&body), body);
        }
    }

    #[test]
    fn keeps_numbers_and_plain_words_out_of_addresses() {
        let body = "Hi Sam,\n\n2025 Revenue was up 12%\n\nSee you at 10 at the usual place.\n\nTo unsubscribe, reply STOP.";
        assert_eq!(strip_footer(body), body);
        let body = "Numbers:\n\n2025 Revenue was up 12%\n\n© 2026 Example Inc. · [Unsubscribe]";
        assert_eq!(strip_footer(body), "Numbers:\n\n2025 Revenue was up 12%");
    }

    #[test]
    fn keeps_address_in_content_paragraph() {
        let body = "Your stay is confirmed.\n\nHotel Example\n12 Harbour Road\n12345 Springfield\n\n[Manage preferences] [Privacy policy]";
        assert_eq!(
            strip_footer(body),
            "Your stay is confirmed.\n\nHotel Example\n12 Harbour Road\n12345 Springfield"
        );
    }

    #[test]
    fn keeps_read_privacy_policy_cta() {
        let body = "We have updated our Privacy Policy.\n\n[Read the new Privacy Policy]\n\n© 2026 Example Inc.";
        assert_eq!(strip_footer(body), body);
    }

    #[test]
    fn strips_substack_footer() {
        let body = "Thanks for reading!\n\n© 2026 Jane Example\n548 Market Street PMB 72296, San Francisco, CA 94104\n[Unsubscribe]\n\n[Start writing]";
        assert_eq!(strip_footer(body), "Thanks for reading!");
    }

    #[test]
    fn strips_mailchimp_footer() {
        let body = "See you next week!\n\n* * *\n\nCopyright © 2026 Example Co, All rights reserved.\nYou are receiving this email because you opted in via our website.\n\nOur mailing address is:\nExample Co\n123 Example Street\nSpringfield, IL 62701\n\nWant to change how you receive these emails?\nYou can [update your preferences] or [unsubscribe from this list].";
        assert_eq!(strip_footer(body), "See you next week!");
    }

    #[test]
    fn keeps_short_lines_above_footer() {
        let body = "Meeting notes\n\nAgenda\nBudget review\n\nYou are receiving this because you are on the team list.\n[Unsubscribe]";
        assert_eq!(strip_footer(body), "Meeting notes\n\nAgenda\nBudget review");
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
