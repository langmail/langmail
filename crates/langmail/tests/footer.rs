//! Trailing footer boilerplate (unsubscribe / preferences links, "you are
//! receiving this", the sender's address and copyright) is stripped from the
//! body when `strip_signature` is on, and only then.

use langmail::{preprocess, preprocess_with_options, PreprocessOptions, ProcessedEmail};

static GITHUB_PR: &[u8] = include_bytes!("../../../fixtures/github-pr-comment.eml");
static NOTION_INVITE: &[u8] = include_bytes!("../../../fixtures/notion-page-invite.eml");
static LINKEDIN: &[u8] = include_bytes!("../../../fixtures/linkedin.eml");
static GHOST_NEWSLETTER: &[u8] = include_bytes!("../../../fixtures/ghost-newsletter.eml");
static EVENTSPACE: &[u8] = include_bytes!("../../../fixtures/eventspace-booking.eml");

fn keep_footer(raw: &[u8]) -> ProcessedEmail {
    let options = PreprocessOptions {
        strip_signature: false,
        ..PreprocessOptions::default()
    };
    preprocess_with_options(raw, &options).unwrap()
}

fn assert_absent(body: &str, needles: &[&str]) {
    for needle in needles {
        assert!(!body.contains(needle), "{needle:?} left in body:\n{body}");
    }
}

#[test]
fn github_notification_footer_stripped() {
    let output = preprocess(GITHUB_PR).unwrap();
    let body = &output.body;
    assert_absent(
        body,
        &[
            "Reply to this email directly",
            "unsubscribe",
            "You are receiving this",
            "Message ID:",
            "\\<",
            "\\>",
        ],
    );
    assert!(
        body.ends_with(
            "### Recommendation\n\nApprove once remaining CI jobs go green. The `native.js` concern is worth verifying out-of-band but shouldn't block the release."
        ),
        "comment text changed:\n{body}"
    );
    assert!(output.signature.is_none());
    assert!(output.primary_cta.is_none());
    assert!(!output.is_newsletter);
}

#[test]
fn notion_invite_footer_stripped() {
    let output = preprocess(NOTION_INVITE).unwrap();
    let body = &output.body;
    assert_absent(
        body,
        &[
            "Market Street",
            "Unsubscribe",
            "Manage preferences",
            "Privacy Policy",
            "View in browser",
        ],
    );
    assert!(
        body.ends_with(
            "View “Test Page” in Notion.\n\n[Get started]\n\nWrite, plan, organize.\nIn one AI-powered workspace."
        ),
        "content changed:\n{body}"
    );
    assert!(output.signature.is_none());
    assert!(output.primary_cta.is_none());
    assert!(!output.is_newsletter);
}

#[test]
fn linkedin_footer_stripped() {
    let output = preprocess(LINKEDIN).unwrap();
    let body = &output.body;
    assert_absent(
        body,
        &[
            "This email was intended for",
            "Learn why we included this",
            "You are receiving",
            "Unsubscribe",
            "© 2025 LinkedIn",
            "Sunnyvale",
        ],
    );
    assert!(body.contains("Bringing Kubernetes to new places\n\n[[View message]]"));
    assert!(
        body.ends_with("## Also available on mobile"),
        "content changed:\n{body}"
    );
    assert!(output.signature.is_none());
    let cta = output.primary_cta.expect("CTA unchanged");
    assert_eq!(cta.text, "View message");
    assert_eq!(
        cta.url,
        "https://www.linkedin.com/messaging/thread/test-thread-id"
    );
}

#[test]
fn ghost_newsletter_footer_stripped() {
    let output = preprocess(GHOST_NEWSLETTER).unwrap();
    let body = &output.body;
    assert_absent(body, &["Ghost Resources ©", "[Unsubscribe]"]);
    assert!(
        body.contains("**Join our Ghost Creator Community!**"),
        "content changed:\n{body}"
    );
    assert!(output.signature.is_none());
    let cta = output.primary_cta.expect("CTA unchanged");
    assert_eq!(cta.text, "View in browser");
    assert!(output.is_newsletter);
}

#[test]
fn footer_kept_without_strip_signature() {
    let cases: [(&[u8], &str); 4] = [
        (
            GITHUB_PR,
            "You are receiving this because you authored the thread.",
        ),
        (
            NOTION_INVITE,
            "[Unsubscribe] [Manage preferences] [Privacy Policy] [View in browser]",
        ),
        (LINKEDIN, "You are receiving Messages digest emails."),
        (GHOST_NEWSLETTER, "Ghost Resources © 2026 – [Unsubscribe]"),
    ];
    for (raw, footer) in cases {
        let body = keep_footer(raw).body;
        assert!(body.contains(footer), "{footer:?} missing:\n{body}");
    }
}

#[test]
fn github_footer_unescaped_without_strip_signature() {
    let body = keep_footer(GITHUB_PR).body;
    assert_absent(&body, &["\\<", "\\>"]);
    // The footer's "Message ID: <…>" sits in a display:none span, so hidden
    // text removal drops it; html.rs tests the unescaping of visible `&lt;`.
    assert_absent(&body, &["c1234567890@github.com"]);
    assert!(body.contains("You are receiving this because you authored the thread."));
}

#[test]
fn address_outside_trailing_footer_kept() {
    let output = preprocess(EVENTSPACE).unwrap();
    assert!(output
        .body
        .ends_with("– Ist Catering oder sind Getränke gewünscht?"));
    assert!(output
        .signature
        .expect("signature unchanged")
        .contains("Musterstrasse 42, D-80331 München"));
}
