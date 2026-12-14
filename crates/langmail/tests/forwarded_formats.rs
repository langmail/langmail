//! A forwarded email keeps the message it forwards, whichever client
//! forwarded it: the evidence in it (an IBAN, a phone number, the original
//! sender) must reach the LLM. A reply still loses what it quotes.

use langmail::{preprocess, preprocess_with_options, LinkMode, PreprocessOptions};

static OUTLOOK_DE: &[u8] = include_bytes!("../../../fixtures/outlook-forward-de.eml");
static OUTLOOK_EN: &[u8] = include_bytes!("../../../fixtures/outlook-forward-en.eml");
static OUTLOOK_MAC: &[u8] = include_bytes!("../../../fixtures/outlook-mac-forward-en.eml");
static APPLE_MAIL: &[u8] = include_bytes!("../../../fixtures/apple-mail-forward.eml");
static INLINE_QUOTED: &[u8] = include_bytes!("../../../fixtures/inline-quoted-forward.eml");
static BELOW_SIGNOFF: &[u8] = include_bytes!("../../../fixtures/gmail-forward-below-signoff.eml");
static ATTACHED: &[u8] = include_bytes!("../../../fixtures/forward-as-attachment.eml");
static GMAIL_HTML: &[u8] = include_bytes!("../../../fixtures/gmail-forward-html.eml");
static THUNDERBIRD: &[u8] = include_bytes!("../../../fixtures/thunderbird-forward-de.eml");
static REPLY_TO_FORWARD: &[u8] = include_bytes!("../../../fixtures/outlook-reply-to-forward.eml");

/// The forwarder's question and the forwarded evidence are both in `body`.
fn assert_forward_kept(body: &str, intro: &str) {
    for kept in [
        intro,
        "security@bank.example",
        "DE89 3704 0044 0532 0130 00",
        "+44 20 7946 0123",
    ] {
        assert!(body.contains(kept), "{kept:?} missing, body:\n{body}");
    }
}

#[test]
fn test_outlook_forward_german_plain_text() {
    let out = preprocess(OUTLOOK_DE).unwrap();
    assert_forward_kept(&out.body, "ist diese Mail echt?");
    assert!(out.body.contains("Ihr Sicherheitsteam"));
    // The forwarder's own sign-off still goes to the signature.
    assert!(!out.body.contains("Viele Grüße"), "body:\n{}", out.body);
    assert!(out.signature.unwrap().contains("Viele Grüße"));
}

#[test]
fn test_outlook_web_forward_html() {
    let out = preprocess(OUTLOOK_EN).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
    assert!(out.body.contains("**Subject:** Account locked"));
}

#[test]
fn test_outlook_web_forward_keeps_link_targets() {
    let options = PreprocessOptions {
        links: LinkMode::Inline,
        ..Default::default()
    };
    let out = preprocess_with_options(OUTLOOK_EN, &options).unwrap();
    assert!(
        out.body
            .contains("[Unlock your account](https://bank.example/unlock)"),
        "body:\n{}",
        out.body
    );
}

#[test]
fn test_outlook_mac_forward() {
    let out = preprocess(OUTLOOK_MAC).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
}

#[test]
fn test_apple_mail_forward_below_sent_from() {
    let out = preprocess(APPLE_MAIL).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
    assert!(out.body.contains("Begin forwarded message:"));
    assert_eq!(out.signature.as_deref(), Some("Sent from my iPhone"));
}

#[test]
fn test_inline_quoted_forward() {
    let out = preprocess(INLINE_QUOTED).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
}

#[test]
fn test_forward_below_signoff() {
    let out = preprocess(BELOW_SIGNOFF).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
    // The forwarded message's own sign-off stays with it.
    assert!(out.body.trim_end().ends_with("Your Security Team"));
    assert!(out.signature.unwrap().starts_with("Best regards,\nJane"));
}

#[test]
fn test_forward_as_attachment() {
    let out = preprocess(ATTACHED).unwrap();
    assert_forward_kept(&out.body, "The original is attached.");
    assert!(out.body.contains("Subject: Account locked"));
    assert!(out.body.contains("Date: 2026-12-13T20:12:00Z"));
    assert!(out.body.find("The original is attached.").unwrap() < out.body.find("IBAN").unwrap());
}

#[test]
fn test_forward_as_attachment_keeps_link_targets() {
    let options = PreprocessOptions {
        links: LinkMode::Inline,
        ..Default::default()
    };
    let out = preprocess_with_options(ATTACHED, &options).unwrap();
    assert!(
        out.body
            .contains("[Unlock your account](https://bank.example/unlock)"),
        "body:\n{}",
        out.body
    );
}

#[test]
fn test_forward_as_attachment_respects_max_body_length() {
    let options = PreprocessOptions {
        max_body_length: 60,
        ..Default::default()
    };
    let out = preprocess_with_options(ATTACHED, &options).unwrap();
    assert_eq!(out.body.chars().count(), 60, "body:\n{}", out.body);
    // A limit that ends at the gap before the attached email leaves no
    // trailing blank line.
    let intro = "Is this email real? The original is attached.";
    let options = PreprocessOptions {
        max_body_length: intro.chars().count() + 2,
        ..Default::default()
    };
    assert_eq!(
        preprocess_with_options(ATTACHED, &options).unwrap().body,
        intro
    );
}

#[test]
fn test_gmail_forward_html() {
    let out = preprocess(GMAIL_HTML).unwrap();
    assert_forward_kept(&out.body, "Is this email real?");
}

#[test]
fn test_thunderbird_forward_html() {
    let out = preprocess(THUNDERBIRD).unwrap();
    assert_forward_kept(&out.body, "Ist diese Mail echt?");
    assert!(out.body.contains("Ihr Sicherheitsteam"));
}

#[test]
fn test_own_link_kept_when_forward_repeats_it() {
    let html = r#"<p>Did you mean <a href="https://mine.example/">Unlock</a>?</p><p>---------- Forwarded message ---------<br>From: Bank &lt;security@bank.example&gt;<br>Date: Sun<br>Subject: Locked</p><p><a href="https://bank.example/unlock">Unlock</a></p>"#;
    let out = langmail::preprocess_parsed(
        langmail::ParsedInput {
            html: Some(html.to_string()),
            subject: Some("Fwd: Locked".to_string()),
            ..Default::default()
        },
        &PreprocessOptions {
            links: LinkMode::Inline,
            ..Default::default()
        },
    );
    assert!(
        out.body.contains("[Unlock](https://mine.example/)"),
        "body:\n{}",
        out.body
    );
    assert!(
        out.body.contains("[Unlock](https://bank.example/unlock)"),
        "body:\n{}",
        out.body
    );
}

#[test]
fn test_reply_to_forward_strips_the_quote() {
    let out = preprocess(REPLY_TO_FORWARD).unwrap();
    assert_eq!(out.body, "Thanks, we will look into it.");
}

#[test]
fn test_forward_not_repeated_in_thread_history() {
    for raw in [OUTLOOK_EN, APPLE_MAIL] {
        let out = preprocess(raw).unwrap();
        assert!(out.thread_messages.is_empty(), "{:?}", out.thread_messages);
    }
}

#[test]
fn test_truncated_forward_stays_in_thread_history() {
    let options = PreprocessOptions {
        max_body_length: 25,
        ..Default::default()
    };
    let out = preprocess_with_options(OUTLOOK_EN, &options).unwrap();
    assert!(!out.body.contains("IBAN"));
    assert!(
        out.thread_messages.iter().any(|m| m.body.contains("IBAN")),
        "{:?}",
        out.thread_messages
    );
}
