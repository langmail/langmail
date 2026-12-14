use std::sync::{Arc, Mutex};

use htmd::element_handler::Handlers;
use htmd::{Element, HtmlToMarkdown};

use crate::LinkMode;

/// Stands in for a link target in [`LinkedMarkdown::marked`]: a private-use
/// character, which no cleaning step touches.
const LINK_MARK: char = '\u{E000}';

/// Link schemes whose targets [`LinkMode::Inline`] keeps. Any other scheme
/// (`javascript:`, `data:`, …) carries no address an agent can open.
const KEPT_SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Markdown of an HTML body, with the place of every kept link target marked.
///
/// The cleaning steps (quotes, footer, signature, whitespace) run on
/// [`LinkedMarkdown::markdown`], the text exactly as [`LinkMode::Drop`]
/// renders it, so both modes strip the same content; [`LinkedMarkdown::with_targets`]
/// then puts the targets back into what is left.
#[derive(Clone)]
pub struct LinkedMarkdown {
    /// The Markdown, with a [`LINK_MARK`] right after each link's `]` whose
    /// target is kept.
    pub marked: String,
    /// The kept targets, in the order of their marks.
    targets: Vec<String>,
}

impl LinkedMarkdown {
    /// A body without links, such as a plain-text one.
    pub fn text(text: String) -> Self {
        Self {
            marked: text.replace(LINK_MARK, ""),
            targets: Vec::new(),
        }
    }

    /// Applies `clean` to the marked text. `clean` must keep every
    /// [`LINK_MARK`] and the character before it.
    pub fn map(self, clean: impl FnOnce(&str) -> String) -> Self {
        Self {
            marked: clean(&self.marked),
            targets: self.targets,
        }
    }

    /// `self` followed by `other`, with the targets of both.
    pub fn append(mut self, other: Self) -> Self {
        self.marked.push_str(&other.marked);
        self.targets.extend(other.targets);
        self
    }

    /// The part before and the part from `at`, a byte offset into
    /// [`LinkedMarkdown::markdown`], each with the targets of its links.
    pub fn split_at(&self, at: usize) -> (Self, Self) {
        let mut offset = 0usize;
        let mut marks = 0usize;
        let mut split = self.marked.len();
        for (i, c) in self.marked.char_indices() {
            if c == LINK_MARK {
                marks += 1;
                continue;
            }
            if offset >= at {
                split = i;
                break;
            }
            offset += c.len_utf8();
        }
        let marks = marks.min(self.targets.len());
        (
            Self {
                marked: self.marked[..split].to_string(),
                targets: self.targets[..marks].to_vec(),
            },
            Self {
                marked: self.marked[split..].to_string(),
                targets: self.targets[marks..].to_vec(),
            },
        )
    }

    /// The Markdown as [`LinkMode::Drop`] renders it.
    pub fn markdown(&self) -> String {
        self.marked.chars().filter(|&c| c != LINK_MARK).collect()
    }

    /// Puts the link targets back into `cleaned`, which the cleaning steps
    /// made of [`LinkedMarkdown::markdown`] by keeping one run of whole lines
    /// and changing only whitespace inside it. The run is found by its
    /// non-whitespace characters, and each kept `]` gets the target of the
    /// link at that position. If no run of whole lines matches, or more than
    /// one does, `cleaned` comes back without targets.
    ///
    /// With `max_chars` above 0, the result stops at that many characters,
    /// and a target that would not fit whole is left out, so no link points
    /// at a cut URL.
    pub fn with_targets(&self, cleaned: &str, max_chars: usize) -> String {
        if self.targets.is_empty() {
            return cleaned.to_string();
        }
        // The non-whitespace characters of the Markdown, for each one the
        // target that follows it, if any, and whether it starts or ends a line.
        let mut source: Vec<char> = Vec::with_capacity(self.marked.len());
        let mut after: Vec<Option<usize>> = Vec::with_capacity(self.marked.len());
        let mut starts_line: Vec<bool> = Vec::with_capacity(self.marked.len());
        let mut ends_line: Vec<bool> = Vec::with_capacity(self.marked.len());
        let mut next_target = 0usize;
        let mut at_line_start = true;
        for c in self.marked.chars() {
            if c == LINK_MARK {
                if let Some(slot) = after.last_mut() {
                    *slot = Some(next_target);
                }
                next_target += 1;
            } else if c == '\n' {
                if let Some(end) = ends_line.last_mut() {
                    *end = true;
                }
                at_line_start = true;
            } else if !c.is_whitespace() {
                source.push(c);
                after.push(None);
                starts_line.push(at_line_start);
                ends_line.push(false);
                at_line_start = false;
            }
        }
        if let Some(end) = ends_line.last_mut() {
            *end = true;
        }
        if next_target != self.targets.len() {
            return cleaned.to_string();
        }
        let kept: Vec<char> = cleaned.chars().filter(|c| !c.is_whitespace()).collect();
        if kept.is_empty() || kept.len() > source.len() {
            return cleaned.to_string();
        }
        // Every cleaning step keeps whole lines, so the run starts and ends
        // on a line boundary. Exactly one such run must match.
        let mut runs = find_all(&source, &kept)
            .filter(|&start| starts_line[start] && ends_line[start + kept.len() - 1]);
        let (Some(first), None) = (runs.next(), runs.next()) else {
            return cleaned.to_string();
        };

        let budget = if max_chars == 0 {
            usize::MAX
        } else {
            max_chars
        };
        let mut used = 0usize;
        let mut out = String::with_capacity(
            cleaned.len() + self.targets.iter().map(|t| t.len() + 2).sum::<usize>(),
        );
        let mut index = first;
        for c in cleaned.chars() {
            if used >= budget {
                break;
            }
            out.push(c);
            used += 1;
            if c.is_whitespace() {
                continue;
            }
            let target = after
                .get(index)
                .copied()
                .flatten()
                .and_then(|t| self.targets.get(t));
            index += 1;
            if let Some(target) = target {
                let len = target.chars().count() + 2;
                if used.saturating_add(len) <= budget {
                    out.push('(');
                    out.push_str(target);
                    out.push(')');
                    used += len;
                }
            }
        }
        out
    }
}

/// The start of every occurrence of `needle` in `haystack`, in order, found
/// by Knuth–Morris–Pratt in time linear in both lengths, so a crafted body of
/// repeated lines cannot make the search quadratic. `needle` must not be
/// empty.
fn find_all<'a>(haystack: &'a [char], needle: &'a [char]) -> impl Iterator<Item = usize> + 'a {
    // `border[i]`: the length of the longest proper prefix of
    // `needle[..=i]` that is also its suffix.
    let mut border = vec![0usize; needle.len()];
    let mut k = 0usize;
    for i in 1..needle.len() {
        while k > 0 && needle[i] != needle[k] {
            k = border[k - 1];
        }
        if needle[i] == needle[k] {
            k += 1;
        }
        border[i] = k;
    }
    let mut matched = 0usize;
    haystack.iter().enumerate().filter_map(move |(i, &c)| {
        while matched > 0 && c != needle[matched] {
            matched = border[matched - 1];
        }
        if c == needle[matched] {
            matched += 1;
        }
        if matched == needle.len() {
            matched = border[matched - 1];
            Some(i + 1 - needle.len())
        } else {
            None
        }
    })
}

/// Convert an HTML email body to clean Markdown suitable for LLM processing.
///
/// Uses htmd for proper HTML parsing and Markdown conversion, configured for
/// email-specific needs:
/// - Skips non-semantic tags (script, style, img, head, svg)
/// - Renders a link as its text in brackets and drops its href (email links
///   are almost always tracking URLs)
/// - Applies whitespace normalisation as a post-processing step
pub fn html_to_markdown(html: &str) -> String {
    convert(html, None)
}

/// Convert an HTML email body to Markdown, marking where each link target
/// goes when `links` is [`LinkMode::Inline`].
pub fn html_to_linked_markdown(html: &str, links: LinkMode) -> LinkedMarkdown {
    let plain = || LinkedMarkdown {
        marked: html_to_markdown(html),
        targets: Vec::new(),
    };
    if links == LinkMode::Drop {
        return plain();
    }
    let targets = Arc::new(Mutex::new(Vec::new()));
    let marked = convert(html, Some(Arc::clone(&targets)));
    let targets = match targets.lock() {
        Ok(mut targets) => std::mem::take(&mut *targets),
        Err(_) => return plain(),
    };
    // The email's own text can hold the mark character; then the marks no
    // longer line up with the targets, and the links render as in drop mode.
    if marked.chars().filter(|&c| c == LINK_MARK).count() != targets.len() {
        return plain();
    }
    LinkedMarkdown { marked, targets }
}

/// Runs htmd. With `targets`, a link with a kept target gets a [`LINK_MARK`]
/// after its `]`, and its target is pushed to `targets`.
fn convert(html: &str, targets: Option<Arc<Mutex<Vec<String>>>>) -> String {
    let converter = HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "img", "head", "svg"])
        // Render link text in brackets. Brackets signal "this was a link"
        // without the URL, which in emails is almost always an opaque
        // tracking URL with no semantic value for LLM consumption.
        .add_handler(
            vec!["a"],
            move |handlers: &dyn Handlers, element: Element| {
                let content = handlers.walk_children(element.node).content;
                let trimmed = content.trim();
                if trimmed.is_empty() {
                    return None;
                }
                let target = targets.as_ref().and_then(|targets| {
                    let href = element.attrs.iter().find(|a| &*a.name.local == "href")?;
                    let target = link_target(&href.value)?;
                    if is_link_text(trimmed, &target) {
                        return None;
                    }
                    targets.lock().ok()?.push(encode_target(&target));
                    Some(())
                });
                Some(match target {
                    Some(()) => format!("[{trimmed}]{LINK_MARK}").into(),
                    None => format!("[{trimmed}]").into(),
                })
            },
        )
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

/// The target of an `href` that [`LinkMode::Inline`] keeps: one with a
/// scheme from [`KEPT_SCHEMES`]. Tabs and line breaks inside it and control
/// characters and spaces around it are dropped first, as browsers do, so
/// `java\tscript:` is not mistaken for another scheme.
fn link_target(href: &str) -> Option<String> {
    let href: String = href
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let href = href.trim_matches(|c: char| c <= ' ');
    let (scheme, rest) = href.split_once(':')?;
    (!rest.trim_start_matches('/').is_empty()
        && KEPT_SCHEMES
            .iter()
            .any(|kept| scheme.eq_ignore_ascii_case(kept)))
    .then(|| href.to_string())
}

/// Unicode format characters that render as nothing or reorder text: soft
/// hyphen, zero-width and bidi controls, word joiners, the BOM, interlinear
/// annotation marks and tag characters.
fn is_invisible_format(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{180E}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}'
        | '\u{FEFF}'
        | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0000}'..='\u{E007F}')
}

/// Whether the link text already says the target, as in
/// `<a href="https://example.com">https://example.com</a>`, so the target
/// would only repeat it.
fn is_link_text(text: &str, target: &str) -> bool {
    let text = text.replace('\\', "");
    let target = target.strip_suffix('/').unwrap_or(target);
    let text = text.strip_suffix('/').unwrap_or(&text);
    text == target
        || target.split_once(':').is_some_and(|(scheme, rest)| {
            (scheme.eq_ignore_ascii_case("mailto") || scheme.eq_ignore_ascii_case("tel"))
                && text == rest
        })
}

/// Percent-encodes what would end a Markdown link target early or break it
/// across lines (whitespace, control characters, parentheses, angle brackets,
/// and backslashes, which would escape the closing parenthesis) and what
/// would hide part of it from a reader (zero-width, bidi and tag characters).
fn encode_target(target: &str) -> String {
    let mut out = String::with_capacity(target.len());
    for c in target.chars() {
        if c.is_whitespace()
            || c.is_control()
            || is_invisible_format(c)
            || matches!(c, '(' | ')' | '<' | '>' | '\\')
        {
            let mut buf = [0u8; 4];
            for byte in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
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

    fn linked(marked: &str, targets: &[&str]) -> LinkedMarkdown {
        LinkedMarkdown {
            marked: marked.replace('|', &LINK_MARK.to_string()),
            targets: targets.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn with_targets_finds_single_run_among_repeated_lines() {
        let source = linked(
            &format!(
                "{}[x]|\nOn Monday Bob wrote:\n{}",
                "a\n".repeat(50),
                "a\n".repeat(50)
            ),
            &["https://example.com/x"],
        );
        let cleaned = format!("{}[x]", "a\n".repeat(50));
        assert_eq!(
            source.with_targets(&cleaned, 0),
            format!("{}[x](https://example.com/x)", "a\n".repeat(50))
        );
    }

    #[test]
    fn with_targets_is_linear_on_repeated_lines() {
        // The kept run is the top half of a body of identical lines, so the
        // old search compared about half the body at each of its line
        // starts, about 5 · 10¹¹ characters here: two minutes in a debug
        // build, against well under a second now (issue #110).
        let lines = "a\n".repeat(1_000_000);
        let source = linked(
            &format!("{lines}[x]|\nOn Monday Bob wrote:\n{lines}"),
            &["https://example.com/x"],
        );
        let restored = source.with_targets(&format!("{lines}[x]"), 0);
        assert!(restored.ends_with("\n[x](https://example.com/x)"));
    }

    #[test]
    fn with_targets_drops_targets_when_two_runs_match_on_lines() {
        let source = linked(
            "a\n[x]|\na\n[x]|\na",
            &["https://example.com/1", "https://example.com/2"],
        );
        assert_eq!(source.with_targets("a\n[x]", 0), "a\n[x]");
    }

    #[test]
    fn with_targets_ignores_matches_off_line_boundaries() {
        // `a[x]` matches inside `ba` and across `aa`, but only the last two
        // lines hold it on line boundaries.
        let source = linked(
            "ba\n[x]|\naa\n[x]|\nc\na\n[x]|",
            &[
                "https://example.com/1",
                "https://example.com/2",
                "https://example.com/3",
            ],
        );
        assert_eq!(
            source.with_targets("a\n[x]", 0),
            "a\n[x](https://example.com/3)"
        );
        // With no match on line boundaries, no target comes back.
        let source = linked("ba\n[x]|", &["https://example.com/1"]);
        assert_eq!(source.with_targets("a\n[x]", 0), "a\n[x]");
    }

    #[test]
    fn find_all_finds_overlapping_occurrences() {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        let found: Vec<_> = find_all(&chars("aaaa"), &chars("aa")).collect();
        assert_eq!(found, [0, 1, 2]);
        let found: Vec<_> = find_all(&chars("abcabcab"), &chars("cab")).collect();
        assert_eq!(found, [2, 5]);
        assert_eq!(find_all(&chars("ab"), &chars("abc")).count(), 0);
    }
}
