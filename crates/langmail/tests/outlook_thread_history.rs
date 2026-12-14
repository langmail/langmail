//! An HTML Outlook reply keeps each earlier message it quotes as a thread
//! entry, whether Outlook desktop or Outlook on the web wrote it and in
//! whatever language the reply header is, and so does a Gmail reply that
//! quotes an Outlook chain.

use langmail::{
    preprocess, preprocess_parsed, LlmContextOptions, ParsedInput, PreprocessOptions,
    ProcessedEmail, RenderMode,
};

static SCOPE_CHANGE_EML: &[u8] = include_bytes!("../../../fixtures/outlook-scope-change.eml");
static SCOPE_CHANGE_THREAD_HISTORY: &str =
    include_str!("../../../fixtures/outlook-scope-change-thread-history.txt");
static EN_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-en.eml");
static ES_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-es.eml");
static FR_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-fr.eml");
static MAC_EN_EML: &[u8] = include_bytes!("../../../fixtures/outlook-mac-reply-en.eml");
static DE_PLAIN_EML: &[u8] = include_bytes!("../../../fixtures/outlook-reply-de.eml");
static GMAIL_OVER_OUTLOOK_EML: &[u8] = include_bytes!("../../../fixtures/gmail-over-outlook.eml");
static GMAIL_OVER_OUTLOOK_THREAD_HISTORY: &str =
    include_str!("../../../fixtures/gmail-over-outlook-thread-history.txt");

fn from_html(html: &str) -> ProcessedEmail {
    preprocess_parsed(
        ParsedInput {
            html: Some(html.to_string()),
            ..Default::default()
        },
        &PreprocessOptions::default(),
    )
}

fn thread_history(out: &ProcessedEmail) -> String {
    out.to_llm_context_with_options(&LlmContextOptions {
        render_mode: RenderMode::ThreadHistory,
    })
}

#[test]
fn scope_change_body_holds_only_the_newest_message() {
    let out = preprocess(SCOPE_CHANGE_EML).unwrap();
    assert!(out.body.contains("keep the budget at EUR 12,000"));
    assert!(!out.body.contains("Finance did not approve"));
    assert!(!out.body.contains("EUR 18,500"));
}

#[test]
fn scope_change_thread_holds_both_older_messages_oldest_first() {
    let out = preprocess(SCOPE_CHANGE_EML).unwrap();
    let thread = &out.thread_messages;
    assert_eq!(thread.len(), 2, "thread: {thread:#?}");

    assert_eq!(thread[0].sender, "Marta Kowalczyk <marta@agency.example>");
    assert_eq!(thread[0].timestamp.as_deref(), Some("2026-11-05T09:40:00"));
    assert!(thread[0].body.contains("brings the budget to EUR 18,500"));

    assert_eq!(thread[1].sender, "Daniel Reyes <daniel@shop.example>");
    assert_eq!(thread[1].timestamp.as_deref(), Some("2026-11-06T14:05:00"));
    assert!(thread[1]
        .body
        .contains("Finance did not approve the increase"));
    assert!(
        !thread[1].body.contains("EUR 18,500"),
        "an entry repeats the message quoted below it: {}",
        thread[1].body
    );
    for message in thread {
        assert!(
            !message.body.contains("From:"),
            "header left in: {}",
            message.body
        );
    }
}

#[test]
fn scope_change_thread_history_matches_snapshot() {
    let out = preprocess(SCOPE_CHANGE_EML).unwrap();
    assert_eq!(thread_history(&out), SCOPE_CHANGE_THREAD_HISTORY);
}

fn assert_single_entry(out: &ProcessedEmail, sender: &str, text: &str) {
    assert_eq!(out.thread_messages.len(), 1, "{:#?}", out.thread_messages);
    let message = &out.thread_messages[0];
    assert_eq!(message.sender, sender);
    assert_eq!(message.timestamp.as_deref(), Some("2026-12-02T10:15:00"));
    assert!(message.body.contains(text), "body: {}", message.body);
}

#[test]
fn english_outlook_desktop() {
    let out = preprocess(EN_EML).unwrap();
    assert_single_entry(
        &out,
        "John Sample <john@example.com>",
        "Please ship the delivery to London.",
    );
}

#[test]
fn spanish_outlook_desktop() {
    let out = preprocess(ES_EML).unwrap();
    assert_single_entry(
        &out,
        "Pablo García <pablo@example.com>",
        "Por favor, envía la entrega a Madrid.",
    );
}

#[test]
fn french_outlook_on_the_web() {
    let out = preprocess(FR_EML).unwrap();
    assert_single_entry(
        &out,
        "Louis Martin <louis@example.com>",
        "Merci d'envoyer la livraison à Paris.",
    );
}

#[test]
fn german_outlook_desktop() {
    let out = from_html(
        r#"<html><body><div class="WordSection1"><p class="MsoNormal">Bitte die Lieferung nach Berlin schicken, nicht nach München.<o:p></o:p></p><div><div style="border:none;border-top:solid #E1E1E1 1.0pt;padding:3.0pt 0cm 0cm 0cm"><p class="MsoNormal"><b><span lang="DE">Von:</span></b><span lang="DE"> Max Mustermann &lt;max@example.com&gt; <br><b>Gesendet:</b> Mittwoch, 2. Dezember 2026 10:15<br><b>An:</b> Erika Musterfrau &lt;erika@example.com&gt;<br><b>Betreff:</b> Lieferung<o:p></o:p></span></p></div></div><p class="MsoNormal">Bitte schicken Sie die Lieferung nach München &lt;Lager 3&gt;.<o:p></o:p></p></div></body></html>"#,
    );
    assert_single_entry(
        &out,
        "Max Mustermann <max@example.com>",
        "Bitte schicken Sie die Lieferung nach München <Lager 3>.",
    );
}

#[test]
fn unreadable_sent_time_keeps_the_entry() {
    let out = from_html(
        r#"<div>New text.</div><div id="divRplyFwdMsg"><b>From:</b> Old Sender &lt;old@example.com&gt;<br><b>Sent:</b> 12/02/2026 10:15<br><b>Subject:</b> Hi</div><div>Old text.</div>"#,
    );
    assert_eq!(out.thread_messages.len(), 1, "{:#?}", out.thread_messages);
    assert_eq!(
        out.thread_messages[0].sender,
        "Old Sender <old@example.com>"
    );
    assert_eq!(out.thread_messages[0].timestamp, None);
    assert_eq!(out.thread_messages[0].body, "Old text.");
}

#[test]
fn separator_without_a_header_is_not_a_split() {
    let out = from_html(
        r#"<div>New text.</div><div style="border:none;border-top:solid #E1E1E1 1.0pt"></div><div>More text.</div>"#,
    );
    assert!(out.thread_messages.is_empty());
    assert!(out.body.contains("More text."));
}

#[test]
fn header_with_nothing_below_it_gives_no_entry() {
    let out = from_html(
        r#"<div>New text.</div><div id="divRplyFwdMsg"><b>From:</b> Old &lt;old@example.com&gt;<br><b>Sent:</b> Monday, December 2, 2026 10:15 AM</div>"#,
    );
    assert!(out.thread_messages.is_empty(), "{:#?}", out.thread_messages);
}

#[test]
fn malformed_headers_do_not_panic() {
    for html in [
        r#"<div id="divRplyFwdMsg"><b>From:</b><br><b>Sent:</b></div>"#,
        r#"<div id="divRplyFwdMsg"><b>Sent:</b> Monday<br><b>From:</b> x</div><p>y</p>"#,
        r#"<div style="border-top:solid #E1E1E1"><b>From:</b> Ö<br><b>Sent:</b> 99:99 PM 2026 é</div>"#,
        r#"<blockquote><div id="divRplyFwdMsg"><b>From:</b> a<br><b>Sent:</b> b</div>c</blockquote>"#,
        r#"<p><b>From:</b> a<br><b>Sent:</b> b</p></div></div></blockquote>c"#,
        r#"<div class="gmail_attr">On Mon, 9 Nov 2026 at 10:05, A wrote:</div><blockquote><div id="divRplyFwdMsg"><b>From:</b> a<br><b>Sent:</b> b</div></blockquote>"#,
        r#"<div class="gmail_attr">x</div><blockquote><p><b>From:</b> a<br><b>Sent:</b> b</p><div class="gmail_attr">y</div><blockquote><div id="divRplyFwdMsg"><b>From:</b><br><b>Sent:</b></div>z"#,
    ] {
        let out = from_html(html);
        assert!(
            out.thread_messages.iter().all(|m| !m.body.is_empty()),
            "{html}"
        );
    }
}

#[test]
fn same_text_from_two_senders_keeps_both_entries() {
    let header = |name: &str, day: u32| {
        format!(
            r#"<div id="divRplyFwdMsg"><b>From:</b> {name} &lt;{name}@example.com&gt;<br><b>Sent:</b> Monday, December {day}, 2026 10:15 AM</div>"#
        )
    };
    let out = from_html(&format!(
        "<p>Done.</p>{}<p>Thanks!</p>{}<p>Thanks!</p>{}<p>Can you review?</p>",
        header("bob", 3),
        header("carol", 2),
        header("alice", 1),
    ));
    let senders: Vec<&str> = out
        .thread_messages
        .iter()
        .map(|m| m.sender.as_str())
        .collect();
    assert_eq!(
        senders,
        [
            "alice <alice@example.com>",
            "carol <carol@example.com>",
            "bob <bob@example.com>"
        ]
    );
}

#[test]
fn outlook_for_mac_date_header() {
    let out = preprocess(MAC_EN_EML).unwrap();
    assert_single_entry(
        &out,
        "John Sample <john@example.com>",
        "Please ship the delivery to London.",
    );
    assert!(!out.body.contains("Please ship the delivery to London."));
}

#[test]
fn older_outlook_desktop_header_below_a_rule() {
    let out = from_html(
        r#"<p class="MsoNormal">New reply.</p><div class="MsoNormal" align="center"><hr size="2" width="100%"></div><p class="MsoNormal"><b>From:</b> Bob [mailto:bob@example.com]<br><b>Sent:</b> Monday, December 2, 2026 10:15 AM<br><b>To:</b> Jane<br><b>Subject:</b> Delivery</p><p class="MsoNormal">Old text.</p>"#,
    );
    assert_eq!(out.thread_messages.len(), 1, "{:#?}", out.thread_messages);
    assert_eq!(
        out.thread_messages[0].sender,
        "Bob [mailto:bob@example.com]"
    );
    assert_eq!(out.thread_messages[0].body, "Old text.");
}

#[test]
fn quote_without_attribution_stays_in_its_message() {
    let out = from_html(
        r#"<p>New.</p><div id="divRplyFwdMsg"><b>From:</b> Bob &lt;bob@example.com&gt;<br><b>Sent:</b> Monday, December 2, 2026 10:15 AM</div><p>See the clause:</p><blockquote>The supplier delivers within 30 days.</blockquote><p>Is that OK?</p>"#,
    );
    assert_eq!(out.thread_messages.len(), 1, "{:#?}", out.thread_messages);
    let body = &out.thread_messages[0].body;
    assert!(
        body.contains("The supplier delivers within 30 days."),
        "{body}"
    );
    assert!(body.contains("Is that OK?"), "{body}");
}

#[test]
fn plain_text_outlook_reply_is_unchanged() {
    let out = preprocess(DE_PLAIN_EML).unwrap();
    assert_eq!(
        out.body,
        "Bitte die Lieferung nach Berlin schicken, nicht nach München."
    );
    assert!(out.thread_messages.is_empty());
}

#[test]
fn gmail_over_outlook_body_is_unchanged() {
    let out = preprocess(GMAIL_OVER_OUTLOOK_EML).unwrap();
    assert_eq!(
        out.body,
        "Hi Tomas,\n\nGreat, 40 seats works. Please send the contract to our office address.\n\nPriya"
    );
}

#[test]
fn gmail_over_outlook_thread_has_one_entry_per_message_oldest_first() {
    let out = preprocess(GMAIL_OVER_OUTLOOK_EML).unwrap();
    let thread = &out.thread_messages;
    assert_eq!(thread.len(), 3, "thread: {thread:#?}");

    // Each older message gets the sender and time of its Outlook header.
    assert_eq!(thread[0].sender, "Tomas Lindqvist <tomas@venue.example>");
    assert_eq!(thread[0].timestamp.as_deref(), Some("2026-11-05T09:15:00"));
    assert!(thread[0].body.contains("EUR 2,400 a day"));
    assert_eq!(
        thread[1].sender,
        "Priya Natarajan <priya.natarajan.test@gmail.com>"
    );
    assert_eq!(thread[1].timestamp.as_deref(), Some("2026-11-06T16:30:00"));
    assert!(thread[1].body.contains("We are now 60 people."));
    // The Gmail attribution belongs to the newest quoted message.
    assert_eq!(thread[2].sender, "Tomas Lindqvist <tomas@venue.example>");
    assert_eq!(thread[2].timestamp.as_deref(), Some("2026-11-09T10:05:00"));
    assert!(thread[2].body.contains("The hall holds 40 seats"));

    let texts = [
        "EUR 2,400 a day",
        "We are now 60 people.",
        "The hall holds 40 seats",
    ];
    for (i, message) in thread.iter().enumerate() {
        for (j, text) in texts.iter().enumerate() {
            assert_eq!(
                message.body.contains(text),
                i == j,
                "entry {i} and {text:?}: {}",
                message.body
            );
        }
        for leftover in ["From:", "Sent:", "Subject:", "---"] {
            assert!(
                !message.body.contains(leftover),
                "{leftover} left in: {}",
                message.body
            );
        }
    }
}

#[test]
fn gmail_over_outlook_thread_history_matches_snapshot() {
    let out = preprocess(GMAIL_OVER_OUTLOOK_EML).unwrap();
    assert_eq!(thread_history(&out), GMAIL_OVER_OUTLOOK_THREAD_HISTORY);
}

#[test]
fn gmail_quote_with_outlook_desktop_header_first() {
    let out = from_html(
        r#"<div dir="ltr">Thanks!</div><div class="gmail_quote"><div class="gmail_attr">On Wed, 2 Dec 2026 at 11:00, Bob &lt;bob@example.com&gt; wrote:</div><blockquote class="gmail_quote"><div class="WordSection1"><p class="MsoNormal">Newest text.</p><div><div style="border:none;border-top:solid #E1E1E1 1.0pt;padding:3.0pt 0cm 0cm 0cm"><p class="MsoNormal"><b>From:</b> Ann &lt;ann@example.com&gt;<br><b>Sent:</b> Wednesday, December 2, 2026 10:15 AM<br><b>Subject:</b> Hi</p></div></div><p class="MsoNormal">Oldest text.</p></div></blockquote></div>"#,
    );
    let entries: Vec<(&str, Option<&str>, &str)> = out
        .thread_messages
        .iter()
        .map(|m| (m.sender.as_str(), m.timestamp.as_deref(), m.body.as_str()))
        .collect();
    assert_eq!(
        entries,
        [
            (
                "Ann <ann@example.com>",
                Some("2026-12-02T10:15:00"),
                "Oldest text."
            ),
            (
                "Bob <bob@example.com>",
                Some("2026-12-02T11:00:00"),
                "Newest text."
            ),
        ]
    );
    assert_eq!(out.body, "Thanks!");
}

// Deeper nesting overflows the stack outside the thread split:
// https://github.com/langmail/langmail/issues/120
#[test]
fn deeply_nested_gmail_quotes_over_outlook_do_not_panic() {
    let level = r#"<div class="gmail_attr">On Wed, 2 Dec 2026 at 11:00, Bob &lt;bob@example.com&gt; wrote:</div><blockquote><p>Text.</p><div id="divRplyFwdMsg"><b>From:</b> Ann<br><b>Sent:</b> Wednesday, December 2, 2026 10:15 AM</div><p>Older.</p>"#;
    let html = format!("{}{}", level.repeat(300), "</blockquote>".repeat(300));
    let out = from_html(&html);
    assert!(out.thread_messages.iter().all(|m| !m.body.is_empty()));
}

#[test]
fn blockquote_styled_as_a_header_is_not_a_split() {
    let out = from_html(
        r#"<div>My reply.</div><blockquote id="divRplyFwdMsg"><p><b>From:</b> Ann &lt;ann@example.com&gt;<br><b>Sent:</b> Monday, December 2, 2026 10:15 AM</p><div>Quoted text.</div></blockquote><div>Trailing text.</div>"#,
    );
    assert!(out.thread_messages.is_empty(), "{:#?}", out.thread_messages);
}

#[test]
fn quoter_signature_stays_out_of_the_newest_quoted_message() {
    let out = from_html(
        r#"<div>Thanks!</div><div class="gmail_quote"><div class="gmail_attr">On Wed, 2 Dec 2026 at 11:00, Bob &lt;bob@example.com&gt; wrote:</div><blockquote><div>Newest text.</div><div class="gmail_signature">Bob Example, Venue Manager</div><div id="divRplyFwdMsg"><b>From:</b> Ann &lt;ann@example.com&gt;<br><b>Sent:</b> Wednesday, December 2, 2026 10:15 AM</div><div>Oldest text.</div></blockquote></div>"#,
    );
    let bodies: Vec<&str> = out
        .thread_messages
        .iter()
        .map(|m| m.body.as_str())
        .collect();
    assert_eq!(bodies, ["Oldest text.", "Newest text."]);
}
