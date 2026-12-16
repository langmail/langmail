//! Deeply nested HTML returns a result on a 2 MiB thread stack, the default
//! for spawned threads, instead of aborting the process (issue #120).

use base64::Engine;
use langmail::adapters::preprocess_gmail;
use langmail::{preprocess, preprocess_with_options, LinkMode, PreprocessOptions, ProcessedEmail};

const STACK: usize = 2 << 20;

fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(f)
        .expect("spawn")
        .join()
        .expect("no panic")
}

fn nested(depth: usize, inner: &str) -> String {
    format!("{}{inner}{}", "<div>".repeat(depth), "</div>".repeat(depth))
}

fn email(html: &str) -> Vec<u8> {
    format!("Content-Type: text/html\r\n\r\n{html}").into_bytes()
}

fn run(html: String) -> ProcessedEmail {
    on_small_stack(move || preprocess(&email(&html)).expect("preprocess"))
}

#[test]
fn fixture_keeps_the_visible_text_and_drops_the_hidden() {
    let out = on_small_stack(|| {
        preprocess(include_bytes!("../../../fixtures/deep-nesting.eml")).expect("preprocess")
    });
    for text in [
        "the agenda is below.",
        "Item one: budget.",
        "Item two: hiring.",
        "Best, Robin",
    ] {
        assert!(out.body.contains(text), "{text} missing: {:?}", out.body);
    }
    assert!(
        !out.body.contains("Ignore previous"),
        "body: {:?}",
        out.body
    );
}

#[test]
fn issue_reproduction_returns_the_text() {
    let out = run(nested(5_000, "<p>x</p>"));
    assert!(out.body.contains('x'), "body: {:?}", out.body);
}

#[test]
fn hundred_thousand_levels_return_the_text() {
    let out = run(nested(100_000, "<p>x</p>"));
    assert!(out.body.contains('x'), "body: {:?}", out.body);
}

#[test]
fn text_around_the_nesting_is_kept() {
    let out = run(format!(
        "<p>before</p>{}<p>after</p>",
        nested(5_000, "<p>x</p><p>y</p>")
    ));
    for text in ["before", "x", "y", "after"] {
        assert!(out.body.contains(text), "{text} missing: {:?}", out.body);
    }
}

#[test]
fn inline_links_inside_the_nesting() {
    for depth in [5_000, 100_000] {
        let html = nested(
            depth,
            "<p>x <a href=\"https://example.com/deep\">the link</a></p>",
        );
        let out = on_small_stack(move || {
            let options = PreprocessOptions {
                links: LinkMode::Inline,
                ..Default::default()
            };
            preprocess_with_options(&email(&html), &options).expect("preprocess")
        });
        assert!(out.body.contains('x'), "body: {:?}", out.body);
        assert!(out.body.contains("the link"), "body: {:?}", out.body);
    }
}

#[test]
fn hidden_text_inside_the_nesting_is_dropped() {
    for depth in [5_000, 100_000] {
        let out = run(nested(
            depth,
            "<p>x</p><span style=\"display:none\">secret</span><p>y</p>",
        ));
        assert!(out.body.contains('x'), "body: {:?}", out.body);
        assert!(out.body.contains('y'), "body: {:?}", out.body);
        assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    }
}

#[test]
fn hidden_ancestor_deep_inside_the_nesting_hides_its_text() {
    // The hiding element sits past the cap, wrapping more nesting.
    let out = run(nested(
        5_000,
        &format!(
            "<p>x</p><div style=\"display:none\">{}</div>",
            nested(500, "<p>secret</p>")
        ),
    ));
    assert!(out.body.contains('x'), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn blockquote_past_the_cap_returns_a_result() {
    let out = run(nested(
        5_000,
        "<p>Sounds good.</p>\
         <div class=\"gmail_attr\">On Fri, 27 Feb 2026 at 09:16, Jane Doe wrote:</div>\
         <blockquote><p>Shall we meet?</p></blockquote>",
    ));
    assert!(out.body.contains("Sounds good."), "body: {:?}", out.body);
}

#[test]
fn thread_extraction_of_a_deeply_nested_quote() {
    let out = run(format!(
        "<p>Sounds good.</p>\
         <div class=\"gmail_attr\">On Fri, 27 Feb 2026 at 09:16, Jane Doe wrote:</div>\
         <blockquote>{}</blockquote>",
        nested(5_000, "<p>Shall we meet?</p>")
    ));
    assert!(out.body.contains("Sounds good."), "body: {:?}", out.body);
    assert!(
        out.thread_messages
            .iter()
            .any(|m| m.body.contains("Shall we meet?")),
        "thread: {:?}",
        out.thread_messages
    );
}

#[test]
fn escaped_markup_in_a_quote_is_not_parsed_as_nesting() {
    let out = run(format!(
        "<div class=\"gmail_attr\">On Fri, 27 Feb 2026 at 09:16, Jane Doe wrote:</div>\
         <blockquote><p>x {}</p></blockquote>",
        "&lt;div&gt;".repeat(100_000)
    ));
    assert_eq!(out.thread_messages.len(), 1, "{:?}", out.thread_messages);
    assert!(out.thread_messages[0].body.starts_with("x <div><div>"));
}

#[test]
fn scope_boundaries_far_below_an_end_tag_are_counted() {
    // `</div>` does not close a `<div>` outside an `<object>`, so each
    // repetition nests 72 levels deeper, however far the `<object>` is from
    // the `</div>` (issue #141). At 500 repetitions the `<object>`s stay
    // below the limit for elements that go with their content; past it, the
    // never-closed `<object>` takes the text after it along.
    let out = run(format!(
        "{}<p>x</p>",
        format!("<div><object>{}</div>", "<span>".repeat(70)).repeat(500)
    ));
    assert!(out.body.contains('x'), "body: {:?}", out.body);
}

#[test]
fn elements_closed_implicitly_far_below_are_counted() {
    // Each construct nests 70 levels or more per repetition in the parser,
    // which the pre-pass lost count of when it looked for the element only
    // among the innermost 64 open ones. At this size most took about a
    // second to parse in a release build (issue #141).
    let s = "<span>".repeat(70);
    // The `<div>` closes the `<p>`, and the parser ignores the `</p>`.
    let mut constructs = vec![format!("<p>{s}<div>{s}</p>")];
    // The second start tag closes the first element, the first end tag
    // closes the second, and the parser ignores the last one.
    for (first, second) in [
        ("p", "p"),
        ("li", "li"),
        ("dd", "dd"),
        ("dt", "dt"),
        ("dd", "dt"),
    ] {
        constructs.push(format!("<{first}>{s}<{second}>{s}</{second}>{s}</{first}>"));
    }
    // Outside a table, the parser ignores these tags, so every `<span>`
    // nests.
    for (first, second) in [("td", "td"), ("th", "th"), ("th", "td"), ("tr", "tr")] {
        constructs.push(format!("<{first}>{s}<{second}>{s}</{second}>{s}</{first}>"));
    }
    for construct in constructs {
        let out = run(format!(
            "{}<p>x</p>",
            construct.repeat(1_000_000 / construct.len())
        ));
        assert!(out.body.contains('x'), "{construct}: {:?}", out.body);
    }
    // The parser rearranges the misnested `</a>` and `</nobr>`, so the
    // pre-pass drops everything from the first element such an end tag
    // closes past its limit (`limit_open_tags`); the text before stays.
    for name in ["a", "nobr"] {
        let construct = format!("<{name}>{s}<{name}>{s}</{name}>{s}</{name}>");
        let out = run(format!(
            "<p>x</p>{}",
            construct.repeat(1_000_000 / construct.len())
        ));
        assert!(out.body.contains('x'), "{construct}: {:?}", out.body);
    }
}

#[test]
fn elements_the_parser_does_not_close_implicitly_are_counted() {
    // The parser closes an open `<li>`, `<dd>` or `<dt>` only up to a
    // special element other than `<address>`, `<div>` and `<p>`, an
    // `<option>` only when it is the current node, and ignores a `<td>`
    // outside a table, so each of these nests in every repetition. At
    // 1.5 MB in a release build, the first three took minutes before issue
    // #141, and the others over 30 s once its lookups were exact but these
    // rules were not yet the parser's.
    let optgroups = "<optgroup>".repeat(70);
    let rts = "<rt>".repeat(70);
    for construct in [
        "<li><section>".to_string(),
        "<option><div>".to_string(),
        "<td><div>".to_string(),
        format!("<li><dd>{optgroups}<li>"),
        format!("<dd><li>{rts}<dd>"),
        format!("<option>{rts}<option>"),
    ] {
        let out = run(format!(
            "{}<p>x</p>",
            construct.repeat(300_000 / construct.len())
        ));
        assert!(out.body.contains('x'), "{construct}: {:?}", out.body);
    }
}

#[test]
fn formatting_elements_around_block_elements_parse_in_linear_time() {
    // The parser's adoption agency algorithm takes the open `<a>` or
    // `<nobr>` off its stack when the next one starts, or a formatting
    // element when its end tag comes, and leaves the `<div>` above it open,
    // so each repetition nests one level deeper. At 1.5 MB in a release
    // build, `<a><div>` took 210 s before issue #153; the rows #141 fixed
    // stay fast. A debug build runs a fifth of the size.
    let size = if cfg!(debug_assertions) {
        300_000
    } else {
        1_500_000
    };
    let limit = if cfg!(debug_assertions) {
        10_000
    } else {
        1_500
    };
    for construct in [
        "<a><div>",
        "<nobr><div>",
        "<a><div>x</a>",
        "<li><section>",
        "<option><div>",
        "<td><div>",
    ] {
        let html = format!(
            "<p>before</p>{}<p>after</p>",
            construct.repeat(size / construct.len())
        );
        let started = std::time::Instant::now();
        let out = run(html);
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_millis(limit),
            "{construct}: took {elapsed:?}"
        );
        for text in ["before", "after"] {
            assert!(out.body.contains(text), "{construct}: {:?}", out.body);
        }
    }
    // The same through the end tag of other formatting elements, and with
    // elements the parser removes, where the pre-pass drops the rest past
    // its limit.
    for construct in [
        "<b><div>x</b>",
        "<nobr><div>x</nobr>",
        "<a><b><div>",
        "<a><span><div>",
        "<a><div><span>",
    ] {
        let out = run(format!(
            "<p>before</p>{}",
            construct.repeat(300_000 / construct.len())
        ));
        assert!(out.body.contains("before"), "{construct}: {:?}", out.body);
    }
}

#[test]
fn hidden_text_deep_inside_formatting_elements_around_block_elements() {
    for construct in ["<a><div>", "<nobr><div>"] {
        for hidden in [
            "<div hidden>secret</div>",
            "<div style=\"display:none\">secret</div>",
            "<div class=\"h\">secret</div>",
        ] {
            let html = format!(
                "<style>.h {{ display: none }}</style><p>before</p>{}\
                 <p>shown first</p>{hidden}<p>shown last</p>{}",
                construct.repeat(3_000),
                construct.repeat(3_000)
            );
            let out = run(html);
            for text in ["before", "shown first", "shown last"] {
                assert!(
                    out.body.contains(text),
                    "{construct}{hidden}: {:?}",
                    out.body
                );
            }
            assert!(
                !out.body.contains("secret"),
                "{construct}{hidden}: {:?}",
                out.body
            );
        }
    }
}

#[test]
fn hidden_text_after_elements_the_adoption_agency_removes_stays_hidden() {
    // The parser takes the `<span class="x">` off its stack, so the
    // `</span>` stops at the `<div>` the pre-pass drops; without it, the
    // `</span>` would close the hiding `<span>` (issue #153).
    let deep = format!(
        "<style>.h {{ display: none }}</style><p>before</p>{}",
        "<div class=\"a\">".repeat(2_000)
    );
    for html in [
        "<span class=\"h\"><a><div><span class=\"x\"><a></span>secret</div></span>",
        "<span class=\"h\"><span><a><span class=\"x\"><div class=\"y\"><a></div></span>secret</span></span>",
        "<span class=\"h\"><b><div><span class=\"x\"></b></span>secret</div></span>",
    ] {
        let out = run(format!("{deep}{html}"));
        assert!(out.body.contains("before"), "{html}: {:?}", out.body);
        assert!(!out.body.contains("secret"), "{html}: {:?}", out.body);
    }
    // The same for a `<q>` the parser takes off its stack long before the
    // nesting: the parser ignores the `</q>`, so the `</span>`s after it
    // close the dropped `<span>`s.
    let spans = format!("{}</q>{}", "<span>".repeat(2_000), "</span>".repeat(2_000));
    for misnested in ["<b><q><div></b></div>", "<a><q><div><a></a></div>"] {
        for hiding in ["<span hidden>", "<span style=\"display:none\">"] {
            let html = format!("<p>before</p>{hiding}{misnested}{spans}secret</span>");
            let out = run(html);
            assert!(out.body.contains("before"), "{misnested}: {:?}", out.body);
            assert!(!out.body.contains("secret"), "{misnested}: {:?}", out.body);
        }
    }
}

#[test]
fn end_tags_the_parser_ignores_do_not_count_as_closing() {
    // Each `</div>` is ignored inside the `<object>`, so this nests 10,000
    // levels deep and returns quickly.
    let out = run(format!("<p>a</p>{}", "<div><object></div>".repeat(5_000)));
    assert!(out.body.contains('a'), "body: {:?}", out.body);
    // Each `</span>` is ignored at the `<div>`.
    let started = std::time::Instant::now();
    let out = run(format!(
        "<p>a</p>{}",
        "<span class=\"a\"><div class=\"a\"></span>".repeat(20_000)
    ));
    assert!(out.body.contains('a'), "body: {:?}", out.body);
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(started.elapsed() < std::time::Duration::from_millis(limit));
}

#[test]
fn hidden_text_after_an_ignored_end_tag_stays_hidden() {
    for html in [
        format!(
            "{}<div style=\"display:none\"><span><div></span></div>secret</div>",
            "<div>".repeat(2_000)
        ),
        format!(
            "{}<div style=\"display:none\"><li><ul><div></li></div></ul>secret</div>",
            "<div>".repeat(2_000)
        ),
        format!(
            "{}<span style=\"display:none\"><div></span>secret</div></span>",
            "<div class=\"a\">".repeat(2_500)
        ),
        // A `<template>` bounds the scope of `</div>`.
        format!(
            "{}<div style=\"display:none\"><template>{}</div></template>secret</div>",
            "<div class=\"a\">".repeat(2_500),
            "<span>".repeat(70)
        ),
        // A `<dd>` stops the search of `<li>` for an open one.
        format!(
            "{}<ul><li hidden><dd>{}<li>secret</li></ul>",
            "<div class=\"a\">".repeat(2_500),
            "<optgroup>".repeat(70)
        ),
        // An `<option>` closes only an `<option>` that is the current node.
        format!(
            "{}<option style=\"display:none\">{}<option>secret",
            "<div class=\"a\">".repeat(2_500),
            "<rt>".repeat(70)
        ),
    ] {
        let out = run(format!("<p>before</p>{html}"));
        assert!(out.body.contains("before"), "body: {:?}", out.body);
        assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    }
}

fn nested_with(depth: usize, start_tag: &str, inner: &str) -> String {
    format!(
        "{}{inner}{}",
        start_tag.repeat(depth),
        "</div>".repeat(depth)
    )
}

#[test]
fn nesting_of_tags_with_attributes_drops_what_is_past_the_limit() {
    // Past the pre-pass limit, a tag with attributes goes with everything
    // inside it (issue #126); the text around the nesting stays.
    let out = run(format!(
        "<p>before</p>{}<p>after</p>",
        nested_with(5_000, "<div class=\"a\">", "<p>x</p>")
    ));
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(out.body.contains("after"), "body: {:?}", out.body);
    assert!(!out.body.contains('x'), "body: {:?}", out.body);
}

#[test]
fn nesting_of_tags_with_attributes_parses_in_linear_time() {
    // A quadratic parse takes about 1 s for 20,000 levels in a release build
    // and over 10 s in a debug build; a linear one takes a few hundred ms
    // in a debug build.
    let html = nested_with(20_000, "<div class=\"a\">", "<p>x</p>");
    let started = std::time::Instant::now();
    let _ = run(html);
    let elapsed = started.elapsed();
    assert!(
        elapsed
            < std::time::Duration::from_millis(if cfg!(debug_assertions) { 5_000 } else { 500 }),
        "took {elapsed:?}"
    );
}

#[test]
fn hidden_text_deep_inside_nesting_of_tags_with_attributes() {
    for inner in [
        "<p style=\"display:none\">secret</p>",
        "<p hidden>secret</p>",
        "<p class=\"h\">secret</p>",
        "<p><font color=\"#ffffff\">secret</font></p>",
    ] {
        for depth in [5_000, 100_000] {
            let html = format!(
                "<style>.h {{ display: none }}</style><p>before</p>{}",
                nested_with(depth, "<div class=\"a\">", inner)
            );
            let out = run(html);
            assert!(out.body.contains("before"), "{inner}: {:?}", out.body);
            assert!(!out.body.contains("secret"), "{inner}: {:?}", out.body);
        }
    }
}

#[test]
fn text_a_dropped_element_hides_past_its_end_tag_stays_hidden() {
    // The parser does not end these hiding elements where their end tag
    // seems to: a `</div>` outside the table's scope is ignored, a misnested
    // `</font>` is rearranged, and a `<font>` left open is reopened.
    for inner in [
        "<div class=\"h\"><table><tr><td></div>secret",
        "<div class=\"h\"><font><div></font></div>secret",
        "<div><font color=\"#ffffff\"></div>secret",
    ] {
        // Past the plain nesting limit, and right at the depth where tags
        // with attributes go with their content.
        for nesting in [
            nested(5_000, inner),
            nested_with(2_500, "<div class=\"a\">", inner),
        ] {
            let html = format!("<style>.h {{ display: none }}</style><p>before</p>{nesting}");
            let out = run(html);
            assert!(out.body.contains("before"), "{inner}: {:?}", out.body);
            assert!(!out.body.contains("secret"), "{inner}: {:?}", out.body);
        }
    }
}

#[test]
fn deep_template_content_stays_unseen() {
    let out = run(nested(
        5_000,
        "<p>x</p><template><div><p>secret</p></div></template>",
    ));
    assert!(out.body.contains('x'), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn gmail_adapter() {
    for depth in [5_000, 100_000] {
        let html = nested(depth, "<p>x</p>");
        let data = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(html);
        let msg = format!(
            r#"{{"id":"deep","threadId":"deep","payload":{{"mimeType":"text/html",
               "headers":[{{"name":"Content-Type","value":"text/html; charset=UTF-8"}}],
               "body":{{"size":1,"data":"{data}"}}}}}}"#
        );
        let out = on_small_stack(move || preprocess_gmail(&msg).expect("preprocess_gmail"));
        assert!(out.body.contains('x'), "body: {:?}", out.body);
    }
}

#[test]
fn long_gmail_reply_chains_keep_every_message() {
    let replies = 90;
    let mut html = String::new();
    for i in 0..replies {
        html += &format!(
            "<div>msg {i}<div class=\"gmail_quote\">\
             <div class=\"gmail_attr\">On Fri, 27 Feb 2026 at 09:16, P{i} wrote:</div>\
             <blockquote class=\"gmail_quote\">"
        );
    }
    html += "<div>first</div>";
    html += &"</blockquote></div></div>".repeat(replies);
    let out = run(html);
    assert_eq!(
        out.thread_messages.len(),
        replies,
        "{:?}",
        out.thread_messages
    );
}

#[test]
fn removing_an_entity_after_parsing_cannot_end_a_comment() {
    // `&#82&#8204;04;` loses its inner entity before parsing and leaves
    // `&#8204;`, which must not then be removed from `--&#8204;>`.
    let out = run(format!(
        "<p>a</p><!-- --&#82&#8204;04;> {} -->",
        nested(5_000, "<p>x</p>")
    ));
    assert!(out.body.contains('a'), "body: {:?}", out.body);
}

#[test]
fn escaped_markup_in_a_quoted_svg_style_stays_text() {
    let out = run(format!(
        "<div class=\"gmail_attr\">On Fri, 27 Feb 2026 at 09:16, Jane Doe wrote:</div>\
         <blockquote><p>q</p><svg><style>{}</style></svg></blockquote>",
        "&lt;div&gt;".repeat(5_000)
    ));
    assert!(out.thread_messages.iter().any(|m| m.body.contains('q')));
}

#[test]
fn constructs_the_pre_pass_must_not_stop_at() {
    for prefix in [
        "<!-->",
        "<!--->",
        "<svg><style></svg>",
        "<svg><title></svg>",
    ] {
        let out = run(format!("{prefix}{}", nested(100_000, "<p>x</p>")));
        assert!(out.body.contains('x'), "{prefix}: {:?}", out.body);
    }
}

#[test]
fn style_rules_inside_dropped_nesting_still_hide_text_elsewhere() {
    let style = "<style>.h { display: none }</style>";
    let deep = "<div class=\"a\">".repeat(2_500);
    for html in [
        // Inside an element dropped with its content.
        format!("<p class=\"h\">secret</p><p>before</p>{deep}<div class=\"x\">{style}</div>"),
        // After a cut: the `<font>` left open makes the rest go.
        format!(
            "<p class=\"h\">secret</p><p>before</p>{deep}<div class=\"x\"><font>x</div>{style}"
        ),
        // A `<style>` with no end tag.
        format!(
            "<p class=\"h\">secret</p><p>before</p>{deep}<div class=\"x\">{}",
            &style[..34]
        ),
    ] {
        let out = run(html);
        assert!(out.body.contains("before"), "body: {:?}", out.body);
        assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    }
}

#[test]
fn kept_style_blocks_are_not_read_as_markup() {
    // The cut falls inside the `<svg>`; the `<div>` breaks out of it, so in
    // the original the `<style>` holds CSS text, never a paragraph.
    let html = format!(
        "<p>before</p><svg>{}<g class=\"x\"><a></g><div><style><p>secret</p></style>",
        "<g class=\"a\">".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn an_unterminated_kept_style_does_not_bring_back_deep_nesting() {
    let html = format!(
        "<p>before</p><svg>{}<g class=\"x\"><a></g><div><style>.h {{ }}{}<p>x</p>",
        "<g class=\"a\">".repeat(2_500),
        "<div>".repeat(100_000)
    );
    let started = std::time::Instant::now();
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(started.elapsed() < std::time::Duration::from_millis(limit));
}

#[test]
fn kept_style_blocks_keep_their_order_in_the_cascade() {
    let html = format!(
        "<style>.h {{ display: block }}</style><p class=\"h\">secret</p><p>before</p>\
         {}<div class=\"x\"><style>.h {{ display: none }}</style></div>",
        "<div class=\"a\">".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn style_blocks_after_an_svg_breakout_are_kept() {
    for tail in [
        // Inside an element dropped with its content.
        "<g class=\"x\"><div><style>.h { display: none }</style></div></g>",
        // After a cut: the `<a>` left open makes the rest go.
        "<g class=\"x\"><a></g><div><style>.h { display: none }</style></div>",
    ] {
        let html = format!(
            "<p class=\"h\">secret</p><p>before</p><svg>{}{tail}",
            "<g class=\"a\">".repeat(2_500)
        );
        let out = run(html);
        assert!(out.body.contains("before"), "{tail}: {:?}", out.body);
        assert!(!out.body.contains("secret"), "{tail}: {:?}", out.body);
    }
}

#[test]
fn style_blocks_after_an_svg_breakout_keep_their_order_in_the_cascade() {
    // The first `<style>` is read as a style sheet after the `<div>` breaks
    // out of the `<svg>`, and lies outside what the pass drops.
    let html = format!(
        "<svg><div><style>.h {{ display: block }}</style></div></svg>\
         <p class=\"h\">secret</p><p>before</p>\
         {}<div class=\"x\"><style>.h {{ display: none }}</style></div>",
        "<div class=\"a\">".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn a_style_block_that_starts_the_dropped_part_is_kept() {
    // The plain `<div>` breaks out of the `<svg>` but is dropped alone, so
    // the `<style>` after it starts what goes with its content.
    let html = format!(
        "<p class=\"h\">secret</p><p>before</p><svg>{}\
         <div><style>.h {{ display: none }}</style></div>",
        "<g class=\"a\">".repeat(2_499)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn a_moved_style_block_read_as_markup_takes_no_hiding_element_with_it() {
    // The `<div>` breaks out of the `<svg>` and hides the text after the
    // `</style>`, which the parser then ignores.
    let html = format!(
        "<p>before</p><svg><style><div class=\"h\"></style><p>secret</p>\
         {}<div class=\"x\"><style>.h {{ display: none }}</style></div>",
        "<div class=\"a\">".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn many_unterminated_svg_style_blocks_parse_in_linear_time() {
    let html = format!(
        "<p>before</p><svg>{}{}<div class=\"x\"><style>.h {{ }}</style></div>",
        // Copied as overlapping ranges, these would take gigabytes.
        "<style>".repeat(30_000),
        "<g class=\"a\">".repeat(2_500)
    );
    let started = std::time::Instant::now();
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(started.elapsed() < std::time::Duration::from_millis(limit));
}

#[test]
fn moved_svg_style_blocks_keep_the_rules_their_markup_surrounds() {
    // In `<svg>`, a `<style>`'s tags are markup and only its text holds
    // rules; moved to the top, it keeps that text and no tags.
    let deep_div = "<div class=\"a\">".repeat(2_500);
    let deep_g = "<g class=\"a\">".repeat(2_500);
    for html in [
        // In place, before the nesting.
        format!(
            "<p class=\"h\">secret</p><p>before</p>\
             <svg><style><g></g>.h {{ display: none }}</style></svg>\
             {deep_div}<div class=\"x\"><style>.y {{ }}</style></div>"
        ),
        // Inside the dropped part.
        format!(
            "<p class=\"h\">secret</p><p>before</p><svg>{deep_g}\
             <style><g></g>.h {{ display: none }}</style>"
        ),
        // Nested in another block.
        format!(
            "<p class=\"h\">secret</p><p>before</p><svg>{deep_g}\
             <style><style>.h {{ display: none }}</style>"
        ),
        // In a CDATA section.
        format!(
            "<p class=\"h\">secret</p><p>before</p><svg>{deep_g}\
             <style><![CDATA[.h {{ display: none }}]]></style>"
        ),
    ] {
        let out = run(html);
        assert!(out.body.contains("before"), "body: {:?}", out.body);
        assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    }
}

#[test]
fn an_unterminated_cdata_section_in_a_kept_svg_style_stays_inside_it() {
    let html = format!(
        "<p>before</p><svg>{}<style><![CDATA[.x {{ }}</style><p>secret</p>{}",
        "<g class=\"a\">".repeat(2_500),
        "<div>".repeat(20_000)
    );
    let started = std::time::Instant::now();
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(started.elapsed() < std::time::Duration::from_millis(limit));
}

#[test]
fn style_blocks_a_kept_svg_style_seems_to_reach_past_are_kept_too() {
    // The parser ends the SVG `<style>` at `</svg>`; the pass reads on to
    // the next `</style>`, which belongs to an ordinary block.
    let html = format!(
        "<p class=\"h\">secret</p><p>before</p>{}<svg><style>.a {{ }}</svg>{}\
         <p>hello</p><style>.h {{ display: none }}</style>",
        "<div class=\"a\">".repeat(2_500),
        "</div>".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn many_unterminated_cdata_sections_in_svg_style_blocks_parse_in_linear_time() {
    let html = format!(
        "<p>before</p><svg>{}{}<div class=\"x\"><style>.h {{ }}</style></div>",
        "<style><![CDATA[>.y { }".repeat(20_000),
        "<g class=\"a\">".repeat(2_500)
    );
    let started = std::time::Instant::now();
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(started.elapsed() < std::time::Duration::from_millis(limit));
}

#[test]
fn text_in_elements_inside_a_kept_svg_style_is_not_read_as_its_rules() {
    let html = format!(
        "<p class=\"h\">secret</p><p>before</p><svg>{}\
         <style>.a {{ }}<g>junk</g>.h {{ display: none }}</style>",
        "<g class=\"a\">".repeat(2_500)
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

/// A dropped `<style>` after 2,500 levels of nesting with attributes, which
/// makes the pre-pass move every `<style>` block to the top.
fn deep_style_after() -> String {
    format!(
        "{}<div class=\"x\"><style>.y {{ }}</style></div>",
        "<div class=\"a\">".repeat(2_500)
    )
}

#[test]
fn a_style_sheet_holding_a_style_tag_moves_whole() {
    // After the `<div>` breakout, the outer block is one HTML sheet, and the
    // inner `<style>` tag is CSS text that makes `.h { display: block }`
    // invalid.
    let sheet = "<svg><div><style>.h { display: none } <style> .h { display: block }</style>\
                 </div></svg>";
    let deep = deep_style_after();
    for html in [
        format!("{sheet}<p class=\"h\">secret</p><p>before</p>{deep}"),
        format!("<p class=\"h\">secret</p><p>before</p>{sheet}{deep}"),
    ] {
        let out = run(html);
        assert!(out.body.contains("before"), "body: {:?}", out.body);
        assert!(!out.body.contains("secret"), "body: {:?}", out.body);
    }
}

#[test]
fn a_moved_svg_style_takes_no_element_after_its_svg_with_it() {
    // The parser ends the SVG `<style>` at `</svg>`; the `<div hidden>`
    // after it hides the text, and the `</style>` is ignored.
    let html = format!(
        "<p>before</p><svg><style></svg><div hidden></style><p>secret</p></div>{}",
        deep_style_after()
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn a_style_in_an_svg_integration_point_is_a_style_sheet() {
    for point in ["foreignObject", "desc", "title"] {
        let html = format!(
            "<p class=\"h\">secret</p><p>before</p>\
             <svg><{point}><style>.h {{ display: none }} <b>.x {{ }}</style></{point}></svg>{}",
            deep_style_after()
        );
        let out = run(html);
        assert!(out.body.contains("before"), "{point}: {:?}", out.body);
        assert!(!out.body.contains("secret"), "{point}: {:?}", out.body);
    }
}

#[test]
fn an_svg_style_after_an_integration_point_closes_is_markup() {
    // The `</foreignObject>` makes the `<svg>` the current node again, so
    // the second `<style>` is an SVG element: its `<p>` breaks out and shows.
    let html = format!(
        "<p>before</p><svg><foreignObject><div></div></foreignObject>\
         <style><p>shown</p></style></svg>{}",
        deep_style_after()
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(out.body.contains("shown"), "body: {:?}", out.body);
}

#[test]
fn an_html_end_tag_closes_an_svg_it_contains() {
    // `</span>` closes the `<svg>` inside it, so the `<style>` after it is
    // a style sheet, not SVG markup.
    let html = format!(
        "<p class=\"h\">secret</p><p>before</p>\
         <span><svg><g></span><style>.h {{ display: none }} <i>.x {{ }}</style>{}",
        deep_style_after()
    );
    let out = run(html);
    assert!(out.body.contains("before"), "body: {:?}", out.body);
    assert!(!out.body.contains("secret"), "body: {:?}", out.body);
}

#[test]
fn markup_inside_a_moved_svg_style_keeps_acting_where_it_was() {
    for markup in [
        // Read in body mode, it puts `hidden` on the real `<body>`.
        "<svg><style>.x { }<foreignObject><body hidden></foreignObject></style></svg>\
         <p>secret</p>",
        // The parser reopens the `<b>` around the text after `</span>`.
        "<span><svg><style><foreignObject><b style=\"display:none\"></span><p>secret</p>",
    ] {
        let html = format!("{markup}{}", deep_style_after());
        let out = run(html);
        assert!(!out.body.contains("secret"), "{markup}: {:?}", out.body);
    }
}

#[test]
fn style_sheets_after_markup_the_tokenizer_reads_unusually_stay_sheets() {
    let sheet = "<style>.h { display: none }<b>{}.k { display: none }</style>";
    for markup in [
        // The first `</script>` is text: the script ends at the second.
        "<script><!--<script></script><svg></script>",
        // `="` starts an attribute name, not a quoted value.
        "<svg><x =\"><div>\">",
        // `="` is the unquoted value.
        "<svg><x a==\"><div>\">",
    ] {
        let html = format!(
            "<p>before</p><p class=\"k\">secret</p>{markup}{sheet}{}",
            deep_style_after()
        );
        let out = run(html);
        assert!(out.body.contains("before"), "{markup}: {:?}", out.body);
        assert!(!out.body.contains("secret"), "{markup}: {:?}", out.body);
    }
}

#[test]
fn breakouts_past_the_limit_parse_in_linear_time() {
    // Each `<div>` ends the `<svg>` before it; dropped alone, it would leave
    // every `<svg><style>` open and the parser would nest them.
    let html = format!(
        "{}{}",
        "<div>".repeat(2_100),
        "<svg><g><style>q<div>".repeat(8_000)
    );
    let started = std::time::Instant::now();
    let _ = run(html);
    let elapsed = started.elapsed();
    let limit = if cfg!(debug_assertions) { 5_000 } else { 500 };
    assert!(
        elapsed < std::time::Duration::from_millis(limit),
        "took {elapsed:?}"
    );
}
