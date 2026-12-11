//! Removes HTML content that a reader of the rendered email cannot see.
//!
//! Hidden text is a prompt-injection vector against email agents: a
//! `font-size:0` or `display:none` block reaches the model although the human
//! reading the mail never sees it. Only inline `style` and HTML attributes are
//! considered; rules in `<style>` blocks are not evaluated (issue #74).

use ego_tree::NodeId;
use scraper::{Html, Node};

use crate::depth;

/// What a background or text colour resolves to, as far as hiding goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shade {
    Unset,
    White,
    Other,
}

/// State inherited from ancestors while walking the tree.
#[derive(Clone, Copy)]
struct Inherited {
    color: Shade,
    background: Shade,
    /// Inside an element whose text is never rendered (`<script>`, `<style>`, …).
    unrendered: bool,
    /// Whether the computed `font-size` is zero. Inherited rather than hiding
    /// the subtree, because layouts (MJML among them) set `font-size:0` on
    /// containers to collapse whitespace and reset it on the text inside.
    font: FontSize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontSize {
    Visible,
    /// Zero by the element's own inline style, which no `<style>` rule beats.
    Zero,
    /// Zero only by inheritance, which a `<style>` rule may reset.
    InheritedZero,
}

pub(crate) const UNRENDERED: &[&str] =
    &["script", "style", "template", "head", "title", "noscript"];

/// Returns `html` without the elements and text a reader cannot see.
///
/// Drops, with their whole subtree, elements that carry the `hidden`
/// attribute or whose inline style sets `display:none`, `visibility:hidden`,
/// `opacity:0`, or a zero `height`/`max-height` together with
/// `overflow:hidden`. Drops text whose own or inherited `font-size` is zero,
/// and text whose own or inherited colour is white when no ancestor sets a
/// background or the nearest one is white.
///
/// Also caps how deeply elements nest ([`depth`]), so that no later stage
/// overflows the stack. Returns the input unchanged when nothing is hidden
/// and nothing nests too deeply.
pub(crate) fn strip_hidden(html: &str) -> String {
    let html = depth::limit_open_tags(html);
    let mut doc = Html::parse_document(&html);
    let hidden = hidden_nodes(&doc);
    for id in &hidden {
        if let Some(mut node) = doc.tree.get_mut(*id) {
            node.detach();
        }
    }
    // After hidden detection, which needs the full tree to see hidden text
    // nested past the cap.
    let flattened = depth::flatten(&mut doc);
    if hidden.is_empty() && !flattened {
        return html.into_owned();
    }
    doc.html()
}

/// Collects the ids of hidden elements and hidden text nodes, without
/// descending into hidden subtrees. Iterative, so deep nesting cannot
/// overflow the stack.
fn hidden_nodes(doc: &Html) -> Vec<NodeId> {
    let mut hidden = Vec::new();
    let dark_style_background = style_blocks_declare(
        doc,
        &["background", "background-color", "background-image"],
        |v| background_shade(v) == Shade::Other,
    );
    let style_font_size = style_blocks_declare(doc, &["font-size", "font"], |v| {
        !v.trim().is_empty() && !is_zero(v.trim())
    });
    let start = Inherited {
        color: Shade::Unset,
        background: Shade::Unset,
        unrendered: false,
        font: FontSize::Visible,
    };
    let mut stack: Vec<(NodeId, Inherited)> = doc
        .tree
        .root()
        .children()
        .map(|c| (c.id(), start))
        .collect();

    while let Some((id, state)) = stack.pop() {
        let Some(node) = doc.tree.get(id) else {
            continue;
        };
        match node.value() {
            Node::Element(el) => {
                let style = Style::parse(el.attr("style").unwrap_or(""));
                let name = el.name();
                // Unrendered elements show nothing either way; keeping them
                // keeps JSON-LD for the CTA.
                if !UNRENDERED.contains(&name) && (el.attr("hidden").is_some() || style.hides(name))
                {
                    hidden.push(id);
                    continue;
                }
                let mut next = state;
                if let Some(color) = style
                    .color
                    .as_deref()
                    .or_else(|| (name == "font").then(|| el.attr("color")).flatten())
                {
                    if let Some(shade) = color_shade(color) {
                        next.color = shade;
                    }
                } else if name == "a" && el.attr("href").is_some() {
                    // A link without its own colour renders in the link colour.
                    next.color = Shade::Other;
                }
                // An image paints over any colour; inline style beats the
                // `bgcolor` attribute.
                let background = [
                    style.background_image.as_deref().map(image_shade),
                    el.attr("background")
                        .filter(|v| !v.trim().is_empty())
                        .map(|_| Shade::Other),
                    style.background.as_deref().map(background_shade),
                    el.attr("bgcolor").map(background_shade),
                ]
                .into_iter()
                .flatten()
                .find(|s| *s != Shade::Unset);
                if let Some(background) = background {
                    next.background = background;
                }
                next.font = match self_font_size(&style) {
                    Some(true) => FontSize::Zero,
                    Some(false) => FontSize::Visible,
                    // `<font size>` maps to an absolute font size.
                    None if name == "font"
                        && el.attr("size").is_some_and(|v| !v.trim().is_empty()) =>
                    {
                        FontSize::Visible
                    }
                    // An inline relative size stays as zero as its parent.
                    None if style.font_size.is_some() => state.font,
                    None if state.font == FontSize::Zero => FontSize::InheritedZero,
                    None => state.font,
                };
                if UNRENDERED.contains(&name) {
                    next.unrendered = true;
                }
                stack.extend(node.children().map(|c| (c.id(), next)));
            }
            Node::Text(text) => {
                // An unset background is unknown when a `<style>` block
                // paints one, since its selectors are not evaluated.
                let white_on_white = state.color == Shade::White
                    && match state.background {
                        Shade::White => true,
                        Shade::Unset => !dark_style_background,
                        Shade::Other => false,
                    };
                // Likewise an inherited zero size, when a `<style>` block
                // sets a font size.
                let zero_font = match state.font {
                    FontSize::Zero => true,
                    FontSize::InheritedZero => !style_font_size,
                    FontSize::Visible => false,
                };
                if !state.unrendered && (white_on_white || zero_font) && !text.trim().is_empty() {
                    hidden.push(id);
                }
            }
            _ => stack.extend(node.children().map(|c| (c.id(), state))),
        }
    }
    hidden
}

/// The inline style declarations that matter for visibility.
#[derive(Default)]
struct Style {
    display: Option<String>,
    visibility: Option<String>,
    opacity: Option<String>,
    font_size: Option<String>,
    height: Option<String>,
    max_height: Option<String>,
    overflow: Option<String>,
    color: Option<String>,
    /// The later of `background` and `background-color`.
    background: Option<String>,
    background_image: Option<String>,
}

impl Style {
    /// Parses an inline `style` attribute. Case-insensitive; `!important` and
    /// surrounding whitespace are ignored; malformed declarations are skipped.
    /// Later declarations win, as in CSS.
    fn parse(style: &str) -> Self {
        let mut out = Style::default();
        for decl in strip_css_comments(&style.to_lowercase()).split(';') {
            let Some((prop, value)) = decl.split_once(':') else {
                continue;
            };
            let value = value.split('!').next().unwrap_or("").trim().to_string();
            let slot = match prop.trim() {
                "display" => &mut out.display,
                "visibility" => &mut out.visibility,
                "opacity" => &mut out.opacity,
                "font-size" => &mut out.font_size,
                "height" => &mut out.height,
                "max-height" => &mut out.max_height,
                "overflow" => &mut out.overflow,
                "color" => &mut out.color,
                "background" | "background-color" => &mut out.background,
                "background-image" => &mut out.background_image,
                _ => continue,
            };
            *slot = Some(value);
        }
        out
    }

    fn hides(&self, element: &str) -> bool {
        let is = |v: &Option<String>, s: &str| v.as_deref() == Some(s);
        let zero = |v: &Option<String>| v.as_deref().is_some_and(is_zero);
        is(&self.display, "none")
            || is(&self.visibility, "hidden")
            || zero(&self.opacity)
            // Table cells and rows grow to fit their content whatever their height.
            || (!matches!(element, "td" | "th" | "tr")
                && (zero(&self.height) || zero(&self.max_height))
                && is(&self.overflow, "hidden"))
    }
}

/// Whether the element's own `font-size` makes its text zero-sized
/// (`Some(true)`), resets it to a visible size (`Some(false)`), or keeps the
/// parent's state (`None`). A size relative to the parent (`em`, `%`,
/// `larger`, …) keeps it, since it is still zero under a zero-sized parent.
/// Other values count as visible, so a malformed one never hides text.
fn self_font_size(style: &Style) -> Option<bool> {
    let value = style.font_size.as_deref()?;
    if is_zero(value) {
        return Some(true);
    }
    let relative = [
        "inherit",
        "unset",
        "revert",
        "revert-layer",
        "larger",
        "smaller",
        "",
    ]
    .contains(&value)
        || value.contains('(')
        || value.ends_with('%')
        || (value.ends_with("em") && !value.ends_with("rem"))
        || value.ends_with("ex")
        || value.ends_with("ch");
    (!relative).then_some(false)
}

/// Removes `/* … */` comments; an unclosed one runs to the end.
fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// True when a `<style>` block declares one of `props` with a value that
/// `matches`.
fn style_blocks_declare(doc: &Html, props: &[&str], matches: impl Fn(&str) -> bool) -> bool {
    doc.tree.nodes().any(|node| {
        let Node::Element(el) = node.value() else {
            return false;
        };
        if el.name() != "style" {
            return false;
        }
        let css: String = node
            .children()
            .filter_map(|c| c.value().as_text().map(|t| t.to_lowercase()))
            .collect();
        strip_css_comments(&css)
            .split(['{', '}', ';'])
            .filter_map(|decl| decl.split_once(':'))
            .filter(|(prop, _)| props.contains(&prop.trim()))
            .any(|(_, value)| matches(value.split('!').next().unwrap_or("")))
    })
}

/// True for a CSS length or number that is zero: `0`, `0px`, `0.0em`, `0%`.
/// Anything else, including malformed values, is not zero.
fn is_zero(value: &str) -> bool {
    let unit =
        value.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '+');
    let number = &value[..value.len() - unit.len()];
    unit.chars().all(|c| c.is_ascii_alphabetic() || c == '%')
        && number.parse::<f64>().is_ok_and(|n| n == 0.0)
}

fn is_white(value: &str) -> bool {
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let compact = compact.to_lowercase();
    matches!(
        compact.as_str(),
        "#fff" | "#ffffff" | "white" | "rgb(255,255,255)"
    )
}

/// `None` for values that keep the inherited colour.
fn color_shade(value: &str) -> Option<Shade> {
    match value.trim().to_lowercase().as_str() {
        "" | "inherit" | "currentcolor" | "unset" | "revert" | "revert-layer" => None,
        v if is_white(v) => Some(Shade::White),
        _ => Some(Shade::Other),
    }
}

/// A `background`, `background-color` or `bgcolor` value. Images and
/// gradients count as non-white; `none`, `transparent` and the CSS-wide
/// keywords leave the inherited background as it is.
fn background_shade(value: &str) -> Shade {
    let value = value.trim().to_lowercase();
    if value.contains("url(") || value.contains("gradient(") {
        return Shade::Other;
    }
    if is_white(&value) {
        return Shade::White;
    }
    let mut shade = Shade::Unset;
    let mut tokens = value.as_str();
    while !tokens.is_empty() {
        // Keep functional colours such as `rgb(255, 255, 255)` in one token.
        let end = match tokens.find('(') {
            Some(open) if tokens[..open].find(' ').is_none() => {
                tokens.find(')').map_or(tokens.len(), |close| close + 1)
            }
            _ => tokens.find(' ').unwrap_or(tokens.len()),
        };
        let token = tokens[..end].trim();
        tokens = tokens[end..].trim_start();
        match token {
            "" | "none" | "transparent" | "inherit" | "initial" | "unset" | "revert" => {}
            t if is_white(t) => return Shade::White,
            _ => shade = Shade::Other,
        }
    }
    shade
}

fn image_shade(value: &str) -> Shade {
    match value.trim() {
        "" | "none" | "inherit" | "initial" | "unset" | "revert" => Shade::Unset,
        _ => Shade::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(html: &str) -> String {
        crate::html::html_to_markdown(&strip_hidden(html))
    }

    #[test]
    fn unchanged_when_nothing_hidden() {
        let html = "<p>Hello <b>there</b> &amp; welcome</p>";
        assert_eq!(strip_hidden(html), html);
    }

    #[test]
    fn hiding_styles_drop_the_subtree() {
        for style in [
            "display:none",
            "DISPLAY : None !important",
            "visibility:hidden",
            "opacity:0",
            "opacity:0.0",
            "font-size:0",
            "font-size:0px",
            "font-size:0pt",
            "font-size:0em",
            "font-size:0%",
            "max-height:0;overflow:hidden",
            "height:0px; overflow: hidden",
        ] {
            let out = strip(&format!(
                r#"<p>Hello</p><div style="{style}"><p>secret <b>text</b></p></div>"#
            ));
            assert!(!out.contains("secret"), "{style}: {out}");
            assert!(out.contains("Hello"), "{style}: {out}");
        }
    }

    #[test]
    fn font_size_reset_inside_a_zero_font_size_container_stays() {
        let html = r#"<table><tr><td style="font-size:0px"><div style="font-size:14px">visible</div><span style="font-size:inherit">secret</span></td></tr></table>"#;
        let out = strip(html);
        assert!(out.contains("visible"), "{out}");
        assert!(!out.contains("secret"), "{out}");
    }

    #[test]
    fn relative_font_size_inside_a_zero_font_size_container_stays_hidden() {
        for size in ["1em", "100%", "larger", "2ex", "calc(1em + 0px)", "inherit"] {
            let html = format!(
                r#"<p>Hi</p><div style="font-size:0"><span style="font-size:{size}">secret</span></div>"#
            );
            let out = strip(&html);
            assert!(!out.contains("secret"), "{size}: {out}");
        }
        for html in [
            r#"<div style="font-size:0"><span style="font-size:1rem">visible</span></div>"#,
            r#"<div style="font-size:0"><span style="font-size:medium">visible</span></div>"#,
            r#"<table><tr><td style="font-size:0"><font size="3">visible</font></td></tr></table>"#,
        ] {
            assert!(strip(html).contains("visible"), "{html}");
        }
    }

    #[test]
    fn inherited_zero_font_size_stays_when_a_style_block_sets_a_font_size() {
        let css = "<style>.col p { font-size:16px }</style>";
        let visible = format!(
            r#"{css}<table><tr><td style="font-size:0"><div class="col"><p>visible</p></div></td></tr></table>"#
        );
        assert!(strip(&visible).contains("visible"));
        for html in [
            format!(r#"{css}<p>Hi</p><p style="font-size:0">secret</p>"#),
            format!(
                r#"{css}<p>Hi</p><div style="font-size:0">secret<span style="font-size:1em">secret</span></div>"#
            ),
            r#"<p>Hi</p><div style="font-size:0"><p>secret</p></div>"#.to_string(),
        ] {
            let out = strip(&html);
            assert!(!out.contains("secret"), "{html}: {out}");
        }
    }

    #[test]
    fn css_comments_do_not_hide_a_declaration() {
        for style in [
            "/*x*/display:none",
            "display:/**/none",
            "display:none/* unclosed",
        ] {
            let out = strip(&format!(r#"<p>Hi</p><p style="{style}">secret</p>"#));
            assert!(!out.contains("secret"), "{style}: {out}");
        }
    }

    #[test]
    fn hidden_attribute_drops_the_subtree() {
        let out = strip("<p>Hello</p><div hidden><p>secret</p></div>");
        assert_eq!(out.trim(), "Hello");
    }

    #[test]
    fn visible_styles_keep_the_text() {
        for style in [
            "display:block",
            "display:",
            "font-size:abc",
            "font-size:10px",
            "font-size:0.5em",
            "opacity:0.5",
            "max-height:0",
            "overflow:hidden",
            "height:0px; overflow:visible",
            "/* display:none */",
            "font-size:０",
            "opacity:٠",
            "font-size",
            ";;;:",
            "color:#fff; background:#000",
            "aria-hidden:true",
            "mso-hide:all",
            "font-size:0px;font-size:14px",
        ] {
            let out = strip(&format!(r#"<p style="{style}">visible</p>"#));
            assert!(out.contains("visible"), "{style}: {out}");
        }
    }

    #[test]
    fn hidden_text_inside_a_visible_block() {
        let out = strip(r#"<p>Hello <span style="display:none">secret</span>world</p>"#);
        assert_eq!(out.trim(), "Hello world");
    }

    #[test]
    fn white_text_on_white_or_unset_background_is_dropped() {
        for html in [
            r#"<p>Hi</p><p style="color:#fff">secret</p>"#,
            r#"<p>Hi</p><p style="color:#FFFFFF">secret</p>"#,
            r#"<p>Hi</p><p style="color: white">secret</p>"#,
            r#"<p>Hi</p><p style="color:rgb( 255 , 255 , 255 )">secret</p>"#,
            r##"<p>Hi</p><font color="#ffffff">secret</font>"##,
            r#"<div style="color:#fff"><p>Hi</p><p>secret</p></div><p>Hi</p>"#,
            r#"<p>Hi</p><div style="background:#ffffff"><p style="color:#fff">secret</p></div>"#,
            r##"<p>Hi</p><table bgcolor="#fff"><tr><td style="color:#fff">secret</td></tr></table>"##,
            r#"<p>Hi</p><div style="background:#000"><div style="background-color:#fff"><p style="color:#fff">secret</p></div></div>"#,
            r#"<p>Hi</p><div style="background:none"><p style="color:#fff">secret</p></div>"#,
            r#"<p>Hi</p><div style="background-color:transparent"><p style="color:#fff">secret</p></div>"#,
            r#"<p>Hi</p><div style="color:#fff"><p style="color:inherit">secret</p></div>"#,
            r#"<p>Hi</p><div style="color:#fff"><p style="color:currentColor">secret</p></div>"#,
            r#"<p>Hi</p><div style="color:#fff"><a name="x">secret</a></div>"#,
            r#"<p>Hi</p><div style="background-color:#000;background:#fff"><p style="color:#fff">secret</p></div>"#,
            r#"<style>.x{background:#fff;color:#000}</style><p>Hi</p><p style="color:#fff">secret</p>"#,
        ] {
            let out = strip(html);
            assert!(!out.contains("secret"), "{html}: {out}");
            assert!(out.contains("Hi"), "{html}: {out}");
        }
    }

    #[test]
    fn white_text_on_dark_or_image_background_stays() {
        for html in [
            r#"<div style="background:#000"><p style="color:#fff">visible</p></div>"#,
            r##"<table bgcolor="#1a73e8"><tr><td><a style="color:#fff">visible</a></td></tr></table>"##,
            r#"<div style="background-image:url(bg.png)"><p style="color:#fff">visible</p></div>"#,
            r#"<div style="background:url(data:image/png;base64,AAAA) no-repeat"><p style="color:#fff">visible</p></div>"#,
            r#"<table><tr><td background="bg.jpg"><p style="color:#fff">visible</p></td></tr></table>"#,
            r#"<div style="background:linear-gradient(#000,#333)"><p style="color:#fff">visible</p></div>"#,
            r#"<div style="background:#ffffff"><div style="background-color:rgb(0,0,0)"><p style="color:#fff">visible</p></div></div>"#,
            r#"<div style="color:#fff"><a href="https://example.com">visible</a></div>"#,
            r#"<div style="color:#fff"><p style="color:#333">visible</p></div>"#,
            r##"<table><tr><td bgcolor="#ffffff" background="hero.jpg"><p style="color:#ffffff">visible</p></td></tr></table>"##,
            r#"<table><tr><td style="background-color:#ffffff" background="hero.jpg"><p style="color:#ffffff">visible</p></td></tr></table>"#,
            r#"<div style="background:#fff;background-color:#000"><p style="color:#fff">visible</p></div>"#,
            r#"<style>body{background:#111111}</style><p style="color:#ffffff">visible</p>"#,
            r#"<style>.btn{background:#1a73e8}</style><a class="btn" href="https://example.com" style="color:#ffffff">visible</a>"#,
        ] {
            let out = strip(html);
            assert!(out.contains("visible"), "{html}: {out}");
        }
    }

    #[test]
    fn zero_height_table_cell_stays() {
        let html = r#"<table><tr><td style="height:0;overflow:hidden">visible</td></tr></table>"#;
        assert!(strip(html).contains("visible"));
    }

    #[test]
    fn hidden_json_ld_script_is_kept() {
        let html = r#"<p>Hi</p><script type="application/ld+json" hidden>{"a":1}</script>"#;
        assert!(strip_hidden(html).contains(r#"{"a":1}"#));
    }

    #[test]
    fn script_under_white_text_is_kept() {
        let html =
            r#"<div style="color:#fff"><script type="application/ld+json">{"a":1}</script></div>"#;
        assert!(strip_hidden(html).contains(r#"{"a":1}"#));
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let html = format!(
            "{}<span style=\"display:none\">secret</span>visible{}",
            "<div>".repeat(5_000),
            "</div>".repeat(5_000)
        );
        let out = strip_hidden(&html);
        assert!(!out.contains("secret"));
        assert!(out.contains("visible"));
    }

    #[test]
    fn is_zero_values() {
        for v in ["0", "0px", "0.0em", "0%", "-0", ".0", "+0pt"] {
            assert!(is_zero(v), "{v}");
        }
        for v in [
            "", "abc", "1px", "0.1", "0 px", "0px 1px", "px", "０", "0.0.0",
        ] {
            assert!(!is_zero(v), "{v}");
        }
    }
}
