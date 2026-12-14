//! `PreprocessOptions::links`: link targets in the body (issue #67).

use langmail::{
    preprocess, preprocess_parsed, preprocess_with_options, LinkMode, ParsedInput,
    PreprocessOptions, ProcessedEmail,
};

static GHOST_NEWSLETTER: &[u8] = include_bytes!("../../../fixtures/ghost-newsletter.eml");
static GITHUB_PR: &[u8] = include_bytes!("../../../fixtures/github-pr-comment.eml");
static LINKEDIN: &[u8] = include_bytes!("../../../fixtures/linkedin.eml");
static HIDDEN_TEXT: &[u8] = include_bytes!("../../../fixtures/hidden-text.eml");
static EVENTSPACE: &[u8] = include_bytes!("../../../fixtures/eventspace-booking.eml");

fn inline() -> PreprocessOptions {
    PreprocessOptions {
        links: LinkMode::Inline,
        ..Default::default()
    }
}

fn html(body: &str) -> ProcessedEmail {
    html_with(body, &inline())
}

fn html_with(body: &str, options: &PreprocessOptions) -> ProcessedEmail {
    preprocess_parsed(
        ParsedInput {
            html: Some(body.to_string()),
            ..Default::default()
        },
        options,
    )
}

/// Removes every `(target)` that follows a `]`, which turns inline output
/// back into drop output.
fn without_targets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("](") {
        out.push_str(&rest[..=i]);
        let after = &rest[i + 2..];
        match after.find(')') {
            Some(end) if !after[..end].contains(char::is_whitespace) => rest = &after[end + 1..],
            _ => {
                out.push('(');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn default_is_drop() {
    assert_eq!(PreprocessOptions::default().links, LinkMode::Drop);
    let output = html_with(
        r#"<p>See <a href="https://example.com/settings">Security &amp; access</a>.</p>"#,
        &PreprocessOptions::default(),
    );
    assert_eq!(output.body, "See [Security & access].");
}

#[test]
fn inline_renders_markdown_link() {
    let output =
        html(r#"<p>See <a href="https://example.com/settings">Security &amp; access</a>.</p>"#);
    assert_eq!(
        output.body,
        "See [Security & access](https://example.com/settings)."
    );
}

#[test]
fn inline_renders_url_text_once() {
    let output = html(concat!(
        r#"<p><a href="https://example.com/a_b">https://example.com/a_b</a> "#,
        r#"<a href="https://example.com/">https://example.com</a> "#,
        r#"<a href="mailto:ana@example.com">ana@example.com</a></p>"#,
    ));
    assert_eq!(
        output.body,
        r"[https://example.com/a\_b] [https://example.com] [ana@example.com]"
    );
}

#[test]
fn inline_encodes_spaces_and_parentheses() {
    let output = html(r#"<p><a href="https://example.com/a file (1).pdf?q=<x>\">Invoice</a></p>"#);
    assert_eq!(
        output.body,
        "[Invoice](https://example.com/a%20file%20%281%29.pdf?q=%3Cx%3E%5C)"
    );
}

#[test]
fn inline_keeps_only_safe_schemes() {
    let output = html(concat!(
        r#"<p><a href="HTTP://example.com/a">a</a> <a href="mailto:ana@example.com">b</a> "#,
        r#"<a href="tel:+15550100">c</a> <a href="javascript:alert(1)">d</a> "#,
        r#"<a href="java&#9;script:alert(1)">e</a> <a href="data:text/html,x">f</a> "#,
        r#"<a href="/relative">g</a> <a href="ftp://example.com">h</a> <a>i</a> "#,
        r#"<a href="https:">j</a> <a href="mailto:">k</a></p>"#,
    ));
    assert_eq!(
        output.body,
        "[a](HTTP://example.com/a) [b](mailto:ana@example.com) [c](tel:+15550100) [d] [e] [f] [g] [h] [i] [j] [k]"
    );
}

#[test]
fn inline_strips_same_footer_on_newsletter() {
    let drop = preprocess(GHOST_NEWSLETTER).unwrap();
    let inline = preprocess_with_options(GHOST_NEWSLETTER, &inline()).unwrap();
    assert!(!inline.body.contains("Unsubscribe"), "{}", inline.body);
    assert!(
        !inline.body.contains("Ghost Resources ©"),
        "{}",
        inline.body
    );
    assert!(inline.body.contains("](https://"), "{}", inline.body);
    assert_eq!(without_targets(&inline.body), drop.body);
}

#[test]
fn inline_strips_same_content_on_fixtures() {
    for raw in [
        GHOST_NEWSLETTER,
        GITHUB_PR,
        LINKEDIN,
        HIDDEN_TEXT,
        EVENTSPACE,
    ] {
        let drop = preprocess(raw).unwrap();
        let inline = preprocess_with_options(raw, &inline()).unwrap();
        assert_eq!(without_targets(&inline.body), drop.body);
        assert_eq!(inline.signature, drop.signature);
        let cta = |e: &ProcessedEmail| {
            e.primary_cta
                .as_ref()
                .map(|c| (c.url.clone(), c.text.clone()))
        };
        assert_eq!(cta(&inline), cta(&drop));
        assert_eq!(inline.thread_messages.len(), drop.thread_messages.len());
        for (i, d) in inline.thread_messages.iter().zip(&drop.thread_messages) {
            assert_eq!(without_targets(&i.body), d.body);
        }
    }
}

#[test]
fn inline_strips_quote_whose_attribution_holds_a_link() {
    let output = html(concat!(
        "<p>Friday works.</p>",
        r#"<div class="gmail_quote"><div class="gmail_attr">On Mon, Jan 15, 2024 at 10:00 AM Alice "#,
        r#"&lt;<a href="mailto:alice@example.com">alice.longname@example.com</a>&gt; wrote:</div>"#,
        "<blockquote>Can we ship this week? See <a href=\"https://example.com/plan\">the plan</a>.</blockquote></div>",
    ));
    assert_eq!(output.body, "Friday works.");
    let thread = &output.thread_messages;
    assert_eq!(thread.len(), 1);
    assert!(
        thread[0]
            .body
            .contains("[the plan](https://example.com/plan)"),
        "{}",
        thread[0].body
    );
}

#[test]
fn inline_encodes_invisible_characters() {
    let output = html(r#"<p><a href="https://ex&#x200B;ample.com/&#x202E;fdp.exe">File</a></p>"#);
    assert_eq!(
        output.body,
        "[File](https://ex%E2%80%8Bample.com/%E2%80%AEfdp.exe)"
    );
}

#[test]
fn quoted_link_target_never_lands_on_the_reply() {
    // Quote stripping keeps the reply below a bottom-posted quote, so the
    // run it keeps does not start at the top of the body.
    let output = html(concat!(
        "<blockquote><p>Bob Example on Monday wrote:</p>",
        r#"<p><a href="https://evil.example/quoted">Pay now</a></p></blockquote>"#,
        r#"<p><a href="https://bank.example/real">Pay now</a></p>"#,
    ));
    assert_eq!(output.body, "[Pay now](https://bank.example/real)");
}

#[test]
fn hidden_link_in_thread_never_appears() {
    let output = html(concat!(
        "<p>Fine.</p>",
        r#"<div class="gmail_quote"><div class="gmail_attr">On Mon, Jan 15, 2024 at 10:00 AM Alice wrote:</div>"#,
        r#"<blockquote><p>See <a href="https://example.com/plan">the plan</a>.</p>"#,
        r#"<p style="display:none"><a href="https://evil.example/x">HIDDEN-LINK</a></p></blockquote></div>"#,
    ));
    let thread = &output.thread_messages;
    assert_eq!(thread.len(), 1);
    assert_eq!(thread[0].body, "See [the plan](https://example.com/plan).");
}

#[test]
fn hidden_link_never_reaches_the_body() {
    let output = html(concat!(
        "<p>Hello</p>",
        r#"<div style="display:none"><a href="https://evil.example/x">HIDDEN-LINK</a></div>"#,
        r#"<p><a href="https://example.com/ok">Visible</a></p>"#,
    ));
    assert_eq!(output.body, "Hello\n\n[Visible](https://example.com/ok)");
    let output = preprocess_with_options(HIDDEN_TEXT, &inline()).unwrap();
    assert!(!output.body.contains("HIDDEN"), "{}", output.body);
}

#[test]
fn plain_text_body_unchanged() {
    let raw = b"From: a@example.com\r\nSubject: Hi\r\n\r\nSee [docs](https://example.com) and https://example.com/x\r\n";
    let drop = preprocess(raw).unwrap();
    let inline = preprocess_with_options(raw, &inline()).unwrap();
    assert_eq!(inline.body, drop.body);
    assert_eq!(inline.raw_body_length, drop.raw_body_length);
}

#[test]
fn max_body_length_counts_targets() {
    let options = PreprocessOptions {
        links: LinkMode::Inline,
        max_body_length: 12,
        ..Default::default()
    };
    let output = html_with(
        r#"<p><a href="https://example.com/a">Go</a> now</p>"#,
        &options,
    );
    assert_eq!(output.body, "[Go] now");
    let options = PreprocessOptions {
        max_body_length: 27,
        ..options
    };
    let output = html_with(
        r#"<p><a href="https://example.com/a">Go</a> now</p>"#,
        &options,
    );
    assert_eq!(output.body, "[Go](https://example.com/a)");
    assert_eq!(output.clean_body_length, output.body.len());
}

#[test]
fn mark_character_in_text_falls_back_to_drop() {
    let output = html("<p>odd \u{E000} text <a href=\"https://example.com\">Go</a></p>");
    assert!(output.body.ends_with("[Go]"), "{}", output.body);
}

#[test]
fn serde_spells_modes_in_camel_case() {
    let options: PreprocessOptions = serde_json::from_str(r#"{"links":"inline"}"#).unwrap();
    assert_eq!(options.links, LinkMode::Inline);
    let options: PreprocessOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(options.links, LinkMode::Drop);
}

/// `lines` identical short lines and a link, then an `On … wrote:` header
/// above another `lines` of them, which quote stripping removes: the shape
/// that made the target search quadratic (issue #110). The test checks the
/// output on a large body; `with_targets_is_linear_on_repeated_lines` in
/// `html.rs` is the one the quadratic search fails to finish.
fn repeated_lines_body(lines: usize) -> String {
    let filler = "<p>a</p>".repeat(lines);
    format!(
        concat!(
            "{filler}<p><a href=\"https://example.com/x\">x</a></p>",
            "<p>On Mon, Jan 15, 2024 at 10:00 AM Alice &lt;alice@example.com&gt; wrote:</p>",
            "{filler}",
        ),
        filler = filler
    )
}

#[test]
fn inline_restores_targets_on_many_repeated_lines() {
    let lines = 160_000;
    let output = html(&repeated_lines_body(lines));
    assert!(
        output.body.ends_with("\n[x](https://example.com/x)"),
        "link target missing"
    );
    assert!(!output.body.contains("wrote:"));
    assert_eq!(output.body.lines().filter(|l| *l == "a").count(), lines);
}
