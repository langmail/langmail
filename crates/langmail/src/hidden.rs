//! Removes HTML content that a reader of the rendered email cannot see.
//!
//! Hidden text is a prompt-injection vector against email agents: a
//! `font-size:0` or `display:none` block reaches the model although the human
//! reading the mail never sees it. Inline `style`, HTML attributes and the
//! rules of the email's own `<style>` blocks are considered, combined by the
//! CSS cascade. A rule that may or may not apply (`stylesheet::Rule`'s
//! `conditional`), where it would win with another value, makes the property
//! count as showing the text.

use std::collections::{HashMap, HashSet};

use ego_tree::NodeId;
use scraper::{ElementRef, Html, Node};
use selectors::context::SelectorCaches;

use crate::stylesheet::{strip_css_comments, Declaration, StyleSheet};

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
    /// Under `visibility:hidden` that a descendant shows again with
    /// `visibility:visible`; text is hidden until it does.
    invisible: bool,
    /// Whether the computed `font-size` is zero. Inherited rather than hiding
    /// the subtree, because layouts (MJML among them) set `font-size:0` on
    /// containers to collapse whitespace and reset it on the text inside.
    font: FontSize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontSize {
    Visible,
    /// Zero by the element's own cascaded style.
    Zero,
    /// Zero only by inheritance, which a `<style>` rule that could not be
    /// evaluated may reset.
    InheritedZero,
}

pub(crate) const UNRENDERED: &[&str] =
    &["script", "style", "template", "head", "title", "noscript"];

/// The value a property takes where a conditional rule (inside `@media` and
/// the like) with another value would win: every check reads it as showing
/// the text.
const UNCERTAIN: &str = "uncertain";

/// Returns `html` without the elements and text a reader cannot see.
///
/// Drops, with their whole subtree, elements that carry the `hidden`
/// attribute or whose style sets `display:none`, `opacity:0`, or a zero
/// `height`/`max-height` together with `overflow:hidden`, and those with
/// `visibility:hidden` unless a descendant sets `visibility:visible`. Drops
/// text whose own or inherited `font-size` is zero, and text whose own or
/// inherited colour is white when no ancestor sets a background or the
/// nearest one is white. The style is the cascade of the inline `style`
/// attribute and the rules of the document's `<style>` blocks.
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
    let sheet = StyleSheet::from_document(doc);
    let styles = computed_styles(doc, &sheet);
    let shows_again = shown_again(doc, &styles);
    // Rules whose selector could not be evaluated may paint a background or
    // reset a font size anywhere.
    let dark_unevaluated_background = sheet.unevaluated.iter().any(|d| {
        matches!(
            d.name.as_str(),
            "background" | "background-color" | "background-image"
        ) && background_shade(&d.value) == Shade::Other
    });
    let unevaluated_font_size = sheet.unevaluated.iter().any(|d| {
        matches!(d.name.as_str(), "font-size" | "font") && !d.value.is_empty() && !is_zero(&d.value)
    });
    let no_style = Style::default();
    let start = Inherited {
        color: Shade::Unset,
        background: Shade::Unset,
        unrendered: false,
        invisible: false,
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
                let style = styles.get(&id).unwrap_or(&no_style);
                let name = el.name();
                let visibility_hidden = style.visibility.as_deref().is_some_and(hides_visibility);
                // Unrendered elements show nothing either way; keeping them
                // keeps JSON-LD for the CTA.
                if !UNRENDERED.contains(&name)
                    && (el.attr("hidden").is_some()
                        || style.hides(name)
                        || (visibility_hidden && !shows_again.contains(&id)))
                {
                    hidden.push(id);
                    continue;
                }
                let mut next = state;
                if visibility_hidden {
                    next.invisible = true;
                } else if style.visibility.as_deref().is_some_and(shows_visibility) {
                    next.invisible = false;
                }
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
                // An image paints over any colour; style beats the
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
                next.font = match self_font_size(style) {
                    Some(true) => FontSize::Zero,
                    Some(false) => FontSize::Visible,
                    // `<font size>` maps to an absolute font size.
                    None if name == "font"
                        && el.attr("size").is_some_and(|v| !v.trim().is_empty()) =>
                    {
                        FontSize::Visible
                    }
                    // A relative size stays as zero as its parent.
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
                // An unset background is unknown when a `<style>` rule that
                // could not be evaluated paints one.
                let white_on_white = state.color == Shade::White
                    && match state.background {
                        Shade::White => true,
                        Shade::Unset => !dark_unevaluated_background,
                        Shade::Other => false,
                    };
                // Likewise an inherited zero size, when such a rule sets a
                // font size.
                let zero_font = match state.font {
                    FontSize::Zero => true,
                    FontSize::InheritedZero => !unevaluated_font_size,
                    FontSize::Visible => false,
                };
                if !state.unrendered
                    && (white_on_white || zero_font || state.invisible)
                    && !text.trim().is_empty()
                {
                    hidden.push(id);
                }
            }
            _ => stack.extend(node.children().map(|c| (c.id(), state))),
        }
    }
    hidden
}

/// The cascaded style of every element that has an inline `style` or a
/// matching rule. Elements without one are left out.
fn computed_styles(doc: &Html, sheet: &StyleSheet) -> HashMap<NodeId, Style> {
    let mut caches = SelectorCaches::default();
    let mut styles = HashMap::new();
    for node in doc.tree.nodes() {
        let Some(element) = ElementRef::wrap(node) else {
            continue;
        };
        let mut cascade = Cascade::default();
        for rule in sheet.matching(&element, &mut caches) {
            for (i, decl) in rule.declarations.iter().enumerate() {
                cascade.apply(
                    decl,
                    Rank {
                        important: decl.important,
                        inline: false,
                        specificity: rule.specificity,
                        order: (rule.order, i),
                    },
                    rule.conditional,
                );
            }
        }
        if let Some(inline) = element.value().attr("style") {
            for (i, decl) in parse_inline(inline).iter().enumerate() {
                cascade.apply(
                    decl,
                    Rank {
                        important: decl.important,
                        inline: true,
                        specificity: 0,
                        order: (0, i),
                    },
                    false,
                );
            }
        }
        if !cascade.is_empty() {
            styles.insert(node.id(), cascade.into_style());
        }
    }
    styles
}

/// Elements with `visibility:hidden` that have a descendant whose
/// visibility is set to something other than `hidden`, which shows it again.
fn shown_again(doc: &Html, styles: &HashMap<NodeId, Style>) -> HashSet<NodeId> {
    let mut marked = HashSet::new();
    for (id, style) in styles {
        if !style.visibility.as_deref().is_some_and(shows_visibility) {
            continue;
        }
        let mut parent = doc.tree.get(*id).and_then(|n| n.parent());
        while let Some(node) = parent {
            if !marked.insert(node.id()) {
                break;
            }
            parent = node.parent();
        }
    }
    marked
}

/// Parses an inline `style` attribute. Malformed declarations are skipped.
fn parse_inline(style: &str) -> Vec<Declaration> {
    strip_css_comments(style)
        .split(';')
        .filter_map(|decl| decl.split_once(':'))
        .filter_map(|(name, value)| Declaration::new(name, value))
        .collect()
}

/// Where a declaration stands in the cascade: `!important` first, then
/// inline over stylesheet, then specificity, then source order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    important: bool,
    inline: bool,
    specificity: u32,
    order: (usize, usize),
}

/// The declarations of one property that can decide its value: the
/// unconditional winner, and conditional ones that may outrank it.
#[derive(Clone, Default)]
struct Slot {
    winner: Option<(Rank, String)>,
    conditional: Vec<(Rank, String)>,
}

impl Slot {
    /// The unconditional winner's value, or [`UNCERTAIN`] when a conditional
    /// declaration with another value outranks it.
    fn resolve(self) -> Option<String> {
        let base_rank = self.winner.as_ref().map(|(rank, _)| *rank);
        let base = self.winner.map(|(_, value)| value);
        let differs = self
            .conditional
            .iter()
            .any(|(rank, value)| Some(*rank) > base_rank && Some(value) != base.as_ref());
        if differs {
            Some(UNCERTAIN.to_string())
        } else {
            base
        }
    }
}

#[derive(Default)]
struct Cascade {
    slots: [Slot; SLOTS],
}

const DISPLAY: usize = 0;
const VISIBILITY: usize = 1;
const OPACITY: usize = 2;
const FONT_SIZE: usize = 3;
const HEIGHT: usize = 4;
const MAX_HEIGHT: usize = 5;
const OVERFLOW: usize = 6;
const COLOR: usize = 7;
const BACKGROUND: usize = 8;
const BACKGROUND_IMAGE: usize = 9;
const SLOTS: usize = 10;

impl Cascade {
    fn apply(&mut self, decl: &Declaration, rank: Rank, conditional: bool) {
        let mut set = |slot: usize, value: &str| {
            let slot = &mut self.slots[slot];
            if conditional {
                slot.conditional.push((rank, value.to_string()));
            } else if slot.winner.as_ref().is_none_or(|(r, _)| rank >= *r) {
                slot.winner = Some((rank, value.to_string()));
            }
        };
        match decl.name.as_str() {
            "display" => set(DISPLAY, &decl.value),
            "visibility" => set(VISIBILITY, &decl.value),
            "opacity" => set(OPACITY, &decl.value),
            "font-size" => set(FONT_SIZE, &decl.value),
            "font" => set(FONT_SIZE, &font_shorthand_size(&decl.value)),
            "height" => set(HEIGHT, &decl.value),
            "max-height" => set(MAX_HEIGHT, &decl.value),
            "overflow" => set(OVERFLOW, &decl.value),
            "color" => set(COLOR, &decl.value),
            "background-color" => set(BACKGROUND, &decl.value),
            "background" => {
                set(BACKGROUND, &decl.value);
                // The shorthand resets the image unless it sets one.
                let image = decl.value.contains("url(") || decl.value.contains("gradient(");
                set(
                    BACKGROUND_IMAGE,
                    if image { decl.value.as_str() } else { "none" },
                );
            }
            "background-image" => set(BACKGROUND_IMAGE, &decl.value),
            _ => {}
        }
    }

    fn is_empty(&self) -> bool {
        self.slots
            .iter()
            .all(|s| s.winner.is_none() && s.conditional.is_empty())
    }

    fn into_style(self) -> Style {
        let [display, visibility, opacity, font_size, height, max_height, overflow, color, background, background_image] =
            self.slots.map(Slot::resolve);
        Style {
            display,
            visibility,
            opacity,
            font_size,
            height,
            max_height,
            overflow,
            color,
            background,
            background_image,
        }
    }
}

/// The size a `font` shorthand sets, as far as hiding goes: zero when any
/// size in it is zero (`font:0/0 a`), the CSS-wide keyword it is, or else a
/// visible size.
fn font_shorthand_size(value: &str) -> String {
    let value = value.trim();
    if matches!(value, "inherit" | "unset" | "revert" | "revert-layer") {
        return value.to_string();
    }
    let zero = value
        .split_whitespace()
        .any(|t| is_zero(t.split('/').next().unwrap_or("")));
    if zero { "0" } else { "medium" }.to_string()
}

/// The cascaded declarations that matter for visibility.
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
    background: Option<String>,
    background_image: Option<String>,
}

impl Style {
    /// Whether the element is hidden with its whole subtree, apart from
    /// `visibility`, which a descendant can undo.
    fn hides(&self, element: &str) -> bool {
        let is = |v: &Option<String>, s: &str| v.as_deref() == Some(s);
        let zero = |v: &Option<String>| v.as_deref().is_some_and(is_zero);
        is(&self.display, "none")
            || zero(&self.opacity)
            // Table cells and rows grow to fit their content whatever their height.
            || (!matches!(element, "td" | "th" | "tr")
                && (zero(&self.height) || zero(&self.max_height))
                && is(&self.overflow, "hidden"))
    }
}

fn hides_visibility(value: &str) -> bool {
    matches!(value, "hidden" | "collapse")
}

/// Values that show an element again under `visibility:hidden`; `inherit`
/// and the like keep the parent's.
fn shows_visibility(value: &str) -> bool {
    matches!(value, "visible" | "initial" | UNCERTAIN)
}

/// Whether the element's own `font-size` makes its text zero-sized
/// (`Some(true)`), resets it to a visible size (`Some(false)`), or keeps the
/// parent's state (`None`). A size relative to the parent (`em`, `%`,
/// `larger`, …) keeps it, since it is still zero under a zero-sized parent;
/// so does a function such as `calc()` whose lengths are all relative or
/// zero. Other values count as visible, so a malformed one never hides text.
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
        || (value.contains('(') && !value.contains("var(") && function_is_relative(value))
        || (!value.contains('(')
            && (value.ends_with('%')
                || (value.ends_with("em") && !value.ends_with("rem"))
                || value.ends_with("ex")
                || value.ends_with("ch")));
    (!relative).then_some(false)
}

/// Whether every non-zero length in a function value such as
/// `calc(1em + 0px)` is relative to the parent's font size.
fn function_is_relative(value: &str) -> bool {
    value
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '%'))
        .filter(|t| t.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
        .filter(|t| !is_zero(t))
        .all(|t| {
            let unit = t.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            matches!(unit, "em" | "%" | "ex" | "ch")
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
    fn style_rules_hide_by_every_selector_kind() {
        for (css, attrs) in [
            (".pre{display:none}", r#"class="pre""#),
            ("#pre{visibility:hidden}", r#"id="pre""#),
            ("span{opacity:0}", ""),
            ("[data-x=pre]{font-size:0}", r#"data-x="pre""#),
            (".wrap span{max-height:0;overflow:hidden}", ""),
            (".wrap > span{height:0px;overflow:hidden}", ""),
            ("div span:first-child{display:none}", ""),
            (".wrap span{color:#fff}", ""),
            (".x, .wrap span { DISPLAY : NONE }", ""),
            (".pre{font-size:0}", r#"class="pre""#),
        ] {
            let html = format!(
                r#"<style>{css}</style><p>Hi</p><div class="wrap"><span {attrs}>secret</span></div>"#
            );
            let out = strip(&html);
            assert!(!out.contains("secret"), "{css}: {out}");
            assert!(out.contains("Hi"), "{css}: {out}");
        }
    }

    #[test]
    fn the_cascade_decides() {
        for (css, attrs) in [
            // A later rule of equal specificity wins.
            (".pre{display:none} .pre{display:block}", r#"class="pre""#),
            // A more specific rule wins.
            ("p .pre{display:block} .pre{display:none}", r#"class="pre""#),
            (
                "#p{display:block} .pre{display:none}",
                r#"class="pre" id="p""#,
            ),
            // Inline style wins over a rule.
            (".pre{display:none}", r#"class="pre" style="display:block""#),
            // `!important` wins over specificity and inline style.
            (
                ".pre{display:block!important} #p{display:none}",
                r#"class="pre" id="p""#,
            ),
            // Inline `!important` wins over a rule's.
            (
                ".pre{display:none!important}",
                r#"class="pre" style="display:block !important""#,
            ),
            // `font` resets an inherited zero size.
            ("div{font-size:0} .pre{font:14px Arial}", r#"class="pre""#),
            // A rule's background makes white text readable.
            (".pre{color:#fff;background:#1a73e8}", r#"class="pre""#),
        ] {
            let html =
                format!(r#"<style>{css}</style><div><p><span {attrs}>visible</span></p></div>"#);
            assert!(strip(&html).contains("visible"), "{css} / {attrs}");
        }
        for (css, attrs) in [
            (".pre{display:block} .pre{display:none}", r#"class="pre""#),
            (
                ".pre{display:none!important}",
                r#"class="pre" style="display:block""#,
            ),
            (
                "#p{display:block} .pre{display:none!important}",
                r#"class="pre" id="p""#,
            ),
            (".pre{font:14px Arial;font-size:0}", r#"class="pre""#),
            (
                ".pre{background:url(x.png)} .pre{background:#fff;color:#fff}",
                r#"class="pre""#,
            ),
        ] {
            let html = format!(
                r#"<style>{css}</style><p>Hi</p><div><p><span {attrs}>secret</span></p></div>"#
            );
            assert!(!strip(&html).contains("secret"), "{css} / {attrs}");
        }
    }

    #[test]
    fn at_rules_never_hide() {
        let css = "<style>.mobile{display:none} .desktop{display:block} \
                   @media (max-width:600px){ .mobile{display:block!important} .desktop{display:none!important} } \
                   @media (prefers-color-scheme:dark){ .dark{color:#fff} .bg{background:#000} } \
                   @supports (display:grid){ .grid{opacity:0} }</style>";
        let html = format!(
            r#"{css}<div class="mobile">mobile</div><div class="desktop">desktop</div><p class="dark">dark</p><p class="grid">grid</p>"#
        );
        let out = strip(&html);
        for text in ["mobile", "desktop", "dark", "grid"] {
            assert!(out.contains(text), "{text}: {out}");
        }
        // A conditional rule that agrees with the unconditional cascade, an
        // unconditional `!important` over a conditional normal rule, and
        // `@media screen` all keep the text hidden.
        for css in [
            ".pre{display:none} @media (max-width:600px){.pre{display:none!important}}",
            "@media screen {.pre{display:none}}",
        ] {
            let html = format!(
                r#"<style>{css}</style><p>Hi</p><p class="pre" style="display:none">secret</p><p class="pre">secret</p>"#
            );
            assert!(!strip(&html).contains("secret"), "{css}");
        }
        let html = r#"<style>.pre{display:none!important} @media (x){.pre{display:block}}</style><p>Hi</p><p class="pre">secret</p>"#;
        assert!(!strip(html).contains("secret"));
    }

    #[test]
    fn unevaluated_rules_never_hide() {
        for css in [
            ".pre:hover{display:none}",
            ".pre::before{display:none}",
            ".pre:not(:focus){display:none}",
            "div:has(.pre){display:none}",
            "}} .pre{display:none}",
            ".pre{display:none !ie}",
            ".pre{display:none ! important x}",
        ] {
            let html = format!(r#"<style>{css}</style><div><p class="pre">visible</p></div>"#);
            assert!(strip(&html).contains("visible"), "{css}");
        }
    }

    #[test]
    fn an_unclosed_rule_still_applies_as_in_a_browser() {
        let html = r#"<style>.pre{display:none</style><p>Hi</p><p class="pre">secret</p>"#;
        assert!(!strip(html).contains("secret"));
    }

    #[test]
    fn style_elements_that_do_not_apply_never_hide() {
        for style in [
            r#"<style media="print">.pre{display:none}</style>"#,
            r#"<style media="only screen and (max-device-width:480px)">.pre{display:none}</style>"#,
            r#"<style type="text/x-template">.pre{display:none}</style>"#,
            r#"<template><style>.pre{display:none}</style></template>"#,
        ] {
            let html = format!(r#"{style}<div><p class="pre">visible</p></div>"#);
            assert!(strip(&html).contains("visible"), "{style}");
        }
        for style in [
            r#"<style media="screen">.pre{display:none}</style>"#,
            r#"<style media="">.pre{display:none}</style>"#,
            r#"<style type="TEXT/CSS">.pre{display:none}</style>"#,
            "<style>@media {.pre{display:none}}</style>",
        ] {
            let html = format!(r#"{style}<p>Hi</p><p class="pre">secret</p>"#);
            assert!(!strip(&html).contains("secret"), "{style}");
        }
    }

    #[test]
    fn rules_for_a_mail_client_or_a_state_never_hide_what_they_show() {
        for css in [
            ".show{display:none} u + .body .show{display:block!important}",
            ".show{display:none} [owa] .show{display:block!important}",
            ".show{display:none} #t2:checked ~ .show{display:block!important}",
            ".show{display:none} .menu:hover .show{display:block}",
        ] {
            let html = format!(
                r#"<style>{css}</style><div class="body"><p class="show">visible</p></div>"#
            );
            assert!(strip(&html).contains("visible"), "{css}");
        }
    }

    #[test]
    fn selectors_that_never_match_the_element_do_not_unhide_it() {
        for css in [
            ".pre:foo{display:block!important}",
            ".pre:hovr{display:block!important}",
            ".pre::after{display:block!important}",
            ".pre:hover::after{display:block!important}",
        ] {
            let html = format!(
                r#"<style>{css}</style><p>Hi</p><p class="pre" style="display:none">secret</p>"#
            );
            assert!(!strip(&html).contains("secret"), "{css}");
        }
    }

    #[test]
    fn a_quoted_message_style_applies_only_inside_the_quote() {
        let html = r#"<p>my reply</p><blockquote><style>p{color:#ffffff} .nl{background:#000} .pre{display:none}</style><div class="nl"><p>newsletter</p></div><p class="pre">secret</p></blockquote>"#;
        let out = strip(html);
        assert!(out.contains("my reply"), "{out}");
        assert!(out.contains("newsletter"), "{out}");
        assert!(!out.contains("secret"), "{out}");
    }

    #[test]
    fn class_names_match_case_insensitively_without_a_doctype() {
        let html =
            r#"<style>.Preheader{display:none}</style><p>Hi</p><p class="preheader">secret</p>"#;
        assert!(!strip(html).contains("secret"));
        let html = r#"<!DOCTYPE html><style>.Preheader{display:none}</style><p class="preheader">visible</p>"#;
        assert!(strip(html).contains("visible"));
    }

    #[test]
    fn font_sizes_from_rules() {
        for css in [
            ".t{font-size:clamp(14px,2vw,16px)}",
            ".t{font-size:var(--fs)}",
            ".t{font-size:calc(14px + 0.2vw)}",
            ".t{font:bold 14px/20px Arial}",
        ] {
            let html = format!(
                r#"<style>{css}</style><table><tr><td style="font-size:0"><div class="t">visible</div></td></tr></table>"#
            );
            assert!(strip(&html).contains("visible"), "{css}");
        }
        for css in [
            ".t{font:0/0 a}",
            ".t{font:700 0px Arial}",
            "td{font-size:0} .t{font:inherit}",
            "td{font-size:0} .t{font-size:calc(1em + 0px)}",
        ] {
            let html = format!(
                r#"<style>{css}</style><p>Hi</p><table><tr><td><div class="t">secret</div></td></tr></table>"#
            );
            assert!(!strip(&html).contains("secret"), "{css}");
        }
    }

    #[test]
    fn visibility_inherit_keeps_the_text_hidden() {
        let html = r#"<style>.pre{visibility:hidden} .pre span{visibility:inherit}</style><p>Hi</p><div class="pre"><span>secret</span></div>"#;
        assert!(!strip(html).contains("secret"));
    }

    #[test]
    fn visibility_visible_inside_hidden_shows_again() {
        let html = r#"<style>.a{visibility:hidden} .a .b{visibility:visible}</style><div class="a">secret<p class="b">visible</p><p>secret</p></div>"#;
        let out = strip(html);
        assert!(out.contains("visible"), "{out}");
        assert!(!out.contains("secret"), "{out}");
    }

    #[test]
    fn many_rules_and_elements_stay_fast() {
        let css: String = (0..1_500)
            .map(|i| format!(".c{i} div div div div{{display:none}}"))
            .collect();
        let html = format!(
            "<style>{css}</style>{}<span>visible</span>{}",
            "<div>".repeat(2_000),
            "</div>".repeat(2_000)
        );
        let start = std::time::Instant::now();
        let out = strip_hidden(&html);
        assert!(out.contains("visible"));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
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
