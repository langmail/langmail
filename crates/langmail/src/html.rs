use htmd::element_handler::Handlers;
use htmd::{Element, HtmlToMarkdown};

/// Convert an HTML email body to clean Markdown suitable for LLM processing.
///
/// Uses htmd for proper HTML parsing and Markdown conversion, configured for
/// email-specific needs:
/// - Skips non-semantic tags (script, style, img, head, svg)
/// - Drops anchor hrefs (email links are almost always tracking URLs)
/// - Applies whitespace normalisation as a post-processing step
pub fn html_to_markdown(html: &str) -> String {
    let converter = HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "img", "head", "svg"])
        // Render link text in brackets; drop the href entirely.
        // Email links are almost always opaque tracking URLs with no semantic
        // value for LLM consumption. Brackets signal "this was a link" without
        // exposing the URL.
        .add_handler(vec!["a"], |handlers: &dyn Handlers, element: Element| {
            let content = handlers.walk_children(element.node).content;
            let trimmed = content.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(format!("[{trimmed}]").into())
            }
        })
        // HTML emails use <table> for layout, not data. Rendering them as
        // Markdown tables escapes every `|` in cell content as `&#124;` and
        // produces unreadable output. Override the entire table family to
        // simply walk children, with each cell treated as a paragraph.
        .add_handler(
            vec!["table", "thead", "tbody", "tfoot", "tr"],
            |handlers: &dyn Handlers, element: Element| Some(handlers.walk_children(element.node)),
        )
        .add_handler(
            vec!["td", "th"],
            |handlers: &dyn Handlers, element: Element| {
                let content = handlers.walk_children(element.node).content;
                let trimmed = content.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(format!("\n\n{trimmed}\n\n").into())
                }
            },
        )
        .build();

    let md = converter.convert(html).unwrap_or_default();
    collapse_whitespace(&unescape_angle_brackets(&md))
}

/// Undo the backslash htmd puts before `<` (and before a `>` that starts a
/// text node), so text like `&lt;id@example.com&gt;` reads as
/// `<id@example.com>`. htmd escapes them so the Markdown is not read as raw
/// HTML or a block quote, which an LLM doesn't need.
///
/// htmd doubles every literal backslash in a text node it escapes, so a `<`
/// or `>` after an odd run of backslashes carries htmd's escape: drop one.
/// Code spans and `<pre>` are not escaped by htmd, so a literal `\<` there
/// loses its backslash too; that is rare enough to accept. A
/// `>` that starts a line keeps its escape, because without it the line
/// would read as quoted text and quote stripping would drop it.
fn unescape_angle_brackets(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut backslashes = 0usize;
    let mut line_start = true;
    for ch in md.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
                continue;
            }
            '<' | '>' if backslashes % 2 == 1 && !(ch == '>' && line_start) => {
                backslashes -= 1;
            }
            _ => {}
        }
        out.extend(std::iter::repeat_n('\\', backslashes));
        backslashes = 0;
        out.push(ch);
        if ch == '\n' {
            line_start = true;
        } else if !ch.is_whitespace() {
            line_start = false;
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes));
    out
}

/// Collapse runs of whitespace and limit consecutive blank lines to two.
///
/// Multiple spaces collapse to one; more than two consecutive newlines collapse
/// to two. This keeps the Markdown readable without destroying structure.
fn collapse_whitespace(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut consecutive_newlines = 0;
    let mut last_was_space = false;

    for ch in text.chars() {
        if ch == '\n' {
            consecutive_newlines += 1;
            last_was_space = false;
            if consecutive_newlines <= 2 {
                result.push('\n');
            }
        } else if ch.is_whitespace() {
            consecutive_newlines = 0;
            if !last_was_space {
                result.push(' ');
                last_was_space = true;
            }
        } else {
            consecutive_newlines = 0;
            last_was_space = false;
            result.push(ch);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_html() {
        let html = "<p>Hello <b>world</b>!</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("Hello **world**!"), "got: {text}");
    }

    #[test]
    fn test_strips_script_and_style() {
        let html = r#"
            <style>body { color: red; }</style>
            <p>Visible text</p>
            <script>alert('hidden')</script>
        "#;
        let text = html_to_markdown(html);
        assert!(text.contains("Visible text"));
        assert!(!text.contains("color: red"));
        assert!(!text.contains("alert"));
    }

    #[test]
    fn test_entities() {
        let html = "<p>Tom &amp; Jerry &mdash; classic</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("Tom & Jerry — classic"));
    }

    #[test]
    fn test_block_elements_produce_newlines() {
        let html = "<p>First paragraph</p><p>Second paragraph</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("First paragraph\n"));
        assert!(text.contains("Second paragraph"));
    }

    #[test]
    fn test_preserves_unicode() {
        let html = "<p>Héllo wörld 🌍</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("Héllo wörld 🌍"));
    }

    #[test]
    fn test_bare_ampersand_preserved() {
        let html = "<p>Security &amp; access</p>";
        let text = html_to_markdown(html);
        assert!(
            text.contains("Security & access"),
            "ampersand should be preserved, got: {text}"
        );
    }

    #[test]
    fn test_anchor_renders_as_bracketed_text() {
        // Links render as [text] — href is dropped (tracking URLs have no semantic value).
        let html = r#"<p><a href="https://tracking.example.com/click/abc123">Click here</a></p>"#;
        let text = html_to_markdown(html);
        assert!(
            text.contains("[Click here]"),
            "expected [Click here], got: {text}"
        );
        assert!(
            !text.contains("tracking.example.com"),
            "href should be dropped, got: {text}"
        );
    }

    #[test]
    fn test_unsubscribe_link_renders_as_bracketed_text() {
        // Unsubscribe links (common in marketing emails) should come out as [Unsubscribe].
        let html = r#"<p style="font-size: 12px; color: #666;">
  <a href="https://example.com/unsubscribe?email=test%40example.com" style="color: #666;">Unsubscribe</a>
</p>"#;
        let text = html_to_markdown(html);
        assert!(
            text.contains("[Unsubscribe]"),
            "expected [Unsubscribe], got: {text}"
        );
        assert!(
            !text.contains("example.com/unsubscribe"),
            "href should be dropped, got: {text}"
        );
    }

    #[test]
    fn test_ordered_list() {
        let html = "<ol><li>first</li><li>second</li><li>third</li></ol>";
        let text = html_to_markdown(html);
        assert!(text.contains("1. first"), "got: {text}");
        assert!(text.contains("2. second"), "got: {text}");
        assert!(text.contains("3. third"), "got: {text}");
    }

    #[test]
    fn test_unordered_list() {
        let html = "<ul><li>alpha</li><li>beta</li></ul>";
        let text = html_to_markdown(html);
        assert!(text.contains("* alpha"), "got: {text}");
        assert!(text.contains("* beta"), "got: {text}");
    }

    #[test]
    fn test_hr_produces_separator() {
        let html = "<p>before</p><hr/><p>after</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("* * *"), "missing HR, got: {text}");
        assert!(text.contains("before"), "got: {text}");
        assert!(text.contains("after"), "got: {text}");
    }

    #[test]
    fn test_self_closing_br() {
        let html = "line one<br/>line two";
        let text = html_to_markdown(html);
        assert!(text.contains("line one"), "got: {text}");
        assert!(text.contains("line two"), "got: {text}");
        // Both parts must be on separate lines (br produces a newline)
        let line_one_pos = text.find("line one").unwrap();
        let line_two_pos = text.find("line two").unwrap();
        assert!(
            text[line_one_pos..line_two_pos].contains('\n'),
            "br should produce a newline between the two lines, got: {text}"
        );
    }

    #[test]
    fn test_para_elements_double_newline() {
        let html = "<p>first</p><p>second</p>";
        let text = html_to_markdown(html);
        assert!(text.contains("first\n\nsecond"), "got: {text}");
    }

    #[test]
    fn test_no_leading_space_from_indented_inline_child() {
        // HTML indentation between a block element and its first inline child
        // must not produce a leading space on the output line.
        let html = "<p>\n  <a href=\"https://example.com\">Unsubscribe</a>\n</p>";
        let text = html_to_markdown(html);
        assert!(
            text.contains("[Unsubscribe]"),
            "[Unsubscribe] text missing, got: {text}"
        );
        for line in text.lines() {
            if line.contains("Unsubscribe") {
                assert!(
                    !line.starts_with(' '),
                    "line with Unsubscribe should not have a leading space, got: {line:?}"
                );
            }
        }
    }

    #[test]
    fn test_layout_table_content_preserved_without_pipe_escaping() {
        // HTML emails use <table> for layout. Content must be extracted as
        // plain paragraphs; pipe characters must never be escaped as &#124;.
        let html = r#"
            <table>
              <tr>
                <td><p>Hello from cell one</p></td>
                <td><p>Cell two | with | pipes</p></td>
              </tr>
              <tr>
                <td><p>Row two content</p></td>
                <td></td>
              </tr>
            </table>
        "#;
        let text = html_to_markdown(html);
        assert!(text.contains("Hello from cell one"), "got: {text}");
        assert!(
            text.contains("Cell two | with | pipes"),
            "pipe characters should be unescaped, got: {text}"
        );
        assert!(text.contains("Row two content"), "got: {text}");
        assert!(
            !text.contains("&#124;"),
            "pipe should not be escaped as &#124;, got: {text}"
        );
        // No Markdown table syntax
        assert!(
            !text.contains("| ---"),
            "no table divider expected, got: {text}"
        );
    }

    #[test]
    fn test_angle_bracket_entities_not_escaped() {
        let html = "<p>Message ID: &lt;owner/repo/pull/42@example.com&gt;</p><p>a <b>b</b>&gt; c &lt;tag&gt;</p>";
        let text = html_to_markdown(html);
        assert!(
            text.contains("Message ID: <owner/repo/pull/42@example.com>"),
            "got: {text}"
        );
        assert!(text.contains("a **b**> c <tag>"), "got: {text}");
        assert!(
            !text.contains("\\<") && !text.contains("\\>"),
            "got: {text}"
        );
    }

    #[test]
    fn test_line_start_gt_keeps_escape() {
        // Unescaped, the line would read as a quote and quote stripping would
        // drop it.
        let text = html_to_markdown("<p>&gt; not a quote</p>");
        assert!(text.contains("\\> not a quote"), "got: {text}");
    }

    #[test]
    fn test_literal_backslash_before_lt_kept() {
        let text = html_to_markdown("<p>C:\\dir &lt;x&gt; and *star*</p>");
        assert!(text.contains("C:\\\\dir <x>"), "got: {text}");
    }

    #[test]
    fn test_inline_spaces_within_paragraph_preserved() {
        let html = "<p>hello world and more</p>";
        let text = html_to_markdown(html);
        assert!(
            text.contains("hello world and more"),
            "word spacing lost, got: {text}"
        );
    }
}
