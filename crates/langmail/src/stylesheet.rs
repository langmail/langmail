//! Reads the rules of an HTML email's `<style>` blocks that decide whether
//! text is visible, and matches them against its elements.
//!
//! Parsing uses `cssparser`, and selectors are parsed and matched with
//! `selectors` through `scraper`'s own selector implementation. Both crates
//! are the versions `scraper` depends on, and their versions must stay in
//! step with it. `scraper`'s implementation knows no dynamic pseudo-class
//! (`:hover`, `:checked`, …) and no pseudo-element, so rules using them fail
//! to parse. Those with a state pseudo-class are matched as conditional by
//! their last compound selector; the others are dropped, as in a browser.

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserInput, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
use ego_tree::NodeId;
use scraper::selector::{Parser as SelectorParser, Simple};
use scraper::{ElementRef, Html, Node};
use selectors::context::{
    MatchingContext, MatchingForInvalidation, MatchingMode, NeedsSelectorFlags, QuirksMode,
    SelectorCaches,
};
use selectors::parser::{ParseRelative, Selector, SelectorList};

/// Properties that can hide text. Declarations of anything else are dropped.
pub(crate) const VISIBILITY_PROPERTIES: &[&str] = &[
    "display",
    "visibility",
    "opacity",
    "font-size",
    "font",
    "height",
    "max-height",
    "overflow",
    "color",
    "background",
    "background-color",
    "background-image",
];

/// Nesting of at-rule blocks deeper than this is not read, and selectors
/// nested deeper than this are not parsed, so recursion stays bounded.
const MAX_DEPTH: usize = 16;

/// Above this matching cost (the selectors' length × the elements and their
/// ancestors, which a descendant combinator may walk), the stylesheet is not
/// evaluated at all, as if every selector failed to parse.
const MAX_MATCH_COST: usize = 400_000_000;

/// One declaration from a `<style>` block or an inline `style` attribute.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declaration {
    /// Lowercase property name.
    pub name: String,
    /// Lowercase value, without comments and without `!important`.
    pub value: String,
    pub important: bool,
}

impl Declaration {
    /// Builds a declaration from a raw name and value; `None` for a property
    /// that cannot hide text, or a value a browser drops as invalid (a `!`
    /// other than `!important`).
    pub(crate) fn new(name: &str, raw_value: &str) -> Option<Self> {
        let name = name.trim().to_lowercase();
        if !VISIBILITY_PROPERTIES.contains(&name.as_str()) {
            return None;
        }
        let value = strip_css_comments(&raw_value.to_lowercase());
        let (value, important) = match split_top_level(&value, '!').as_slice() {
            [value] => (value.trim().to_string(), false),
            [value, flag] if flag.trim() == "important" => (value.trim().to_string(), true),
            _ => return None,
        };
        Some(Declaration {
            name,
            value,
            important,
        })
    }
}

/// A rule whose selector was parsed: one per selector of a selector list.
pub(crate) struct Rule {
    selector: Selector<Simple>,
    pub specificity: u32,
    /// Position of the rule in the document's stylesheets.
    pub order: usize,
    /// May or may not apply: inside an at-rule such as `@media`, in a
    /// `<style media>` for some devices, or written for a mail client's
    /// markup or a state such as `:checked`, matched by its last compound
    /// selector alone.
    pub conditional: bool,
    /// The `<blockquote>` whose `<style>` the rule comes from; it applies
    /// only inside it, as webmail scopes the styles of a quoted message.
    scope: Option<NodeId>,
    pub declarations: Vec<Declaration>,
}

/// The visibility-relevant rules of all `<style>` blocks in a document.
pub(crate) struct StyleSheet {
    rules: Vec<Rule>,
    /// Declarations of rules whose selector could not be evaluated.
    pub unevaluated: Vec<Declaration>,
    pub quirks_mode: QuirksMode,
}

/// Selector parts written for the markup a mail client wraps the email in
/// (Gmail's `<u>` before the body, Outlook.com's `[owa]`, …), which the
/// email's own HTML never matches.
const CLIENT_SELECTORS: &[&str] = &[
    "u+",
    "u~",
    "[owa]",
    "[data-ogsc]",
    "[data-ogsb]",
    "#messageviewbody",
    ".externalclass",
    "#outlook",
    "[class^=\"x_\"]",
];

impl StyleSheet {
    /// Reads every `<style>` element of `doc` that a mail client applies.
    pub(crate) fn from_document(doc: &Html) -> Self {
        let mut raw = Vec::new();
        for node in doc.tree.nodes() {
            let Node::Element(el) = node.value() else {
                continue;
            };
            if el.name() != "style" {
                continue;
            }
            if el
                .attr("type")
                .is_some_and(|t| !matches!(t.trim().to_lowercase().as_str(), "" | "text/css"))
            {
                continue;
            }
            let mut scope = None;
            let mut inert = false;
            for ancestor in node.ancestors() {
                if let Node::Element(a) = ancestor.value() {
                    match a.name() {
                        "template" => inert = true,
                        "blockquote" if scope.is_none() => scope = Some(ancestor.id()),
                        _ => {}
                    }
                }
            }
            if inert {
                continue;
            }
            let conditional = el.attr("media").is_some_and(|m| !always_applies(m));
            let css: String = node
                .children()
                .filter_map(|c| c.value().as_text().map(|t| t.to_string()))
                .collect();
            let start = raw.len();
            parse_rules(&css, conditional, 0, &mut raw);
            for rule in &mut raw[start..] {
                rule.scope = scope;
            }
        }

        let quirks_mode = match format!("{:?}", doc.quirks_mode).as_str() {
            "Quirks" => QuirksMode::Quirks,
            "LimitedQuirks" => QuirksMode::LimitedQuirks,
            _ => QuirksMode::NoQuirks,
        };
        let mut sheet = StyleSheet {
            rules: Vec::new(),
            unevaluated: Vec::new(),
            quirks_mode,
        };
        let mut selector_cost = 0usize;
        for (order, rule) in raw.into_iter().enumerate() {
            selector_cost = selector_cost.saturating_add(rule.selectors.len());
            for part in split_top_level(&rule.selectors, ',') {
                let compact: String = part
                    .to_lowercase()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                let for_client = CLIENT_SELECTORS.iter().any(|p| compact.contains(p));
                let (list, conditional) = match parse_selectors(part).filter(|_| !for_client) {
                    Some(list) => (list, rule.conditional),
                    None => {
                        if !for_client {
                            sheet.unevaluated.extend(rule.declarations.iter().cloned());
                        }
                        // Only a selector a reader's client or action can make
                        // match falls back; a browser drops any other.
                        if !for_client && !has_state_pseudo_class(&compact) {
                            continue;
                        }
                        match last_compound(part).as_deref().and_then(parse_selectors) {
                            Some(list) => (list, true),
                            None => continue,
                        }
                    }
                };
                sheet.rules.extend(list.slice().iter().map(|selector| Rule {
                    specificity: selector.specificity(),
                    selector: selector.clone(),
                    order,
                    conditional,
                    scope: rule.scope,
                    declarations: rule.declarations.clone(),
                }));
            }
        }

        if selector_cost.saturating_mul(match_cost(doc)) > MAX_MATCH_COST {
            let rules = std::mem::take(&mut sheet.rules);
            sheet
                .unevaluated
                .extend(rules.into_iter().flat_map(|r| r.declarations));
        }
        sheet
    }

    /// The rules whose selector matches `element`.
    pub(crate) fn matching<'a>(
        &'a self,
        element: &ElementRef,
        caches: &mut SelectorCaches,
    ) -> Vec<&'a Rule> {
        if self.rules.is_empty() {
            return Vec::new();
        }
        let quotes: Vec<NodeId> = element
            .ancestors()
            .filter(|a| {
                a.value()
                    .as_element()
                    .is_some_and(|e| e.name() == "blockquote")
            })
            .map(|a| a.id())
            .collect();
        let mut context = MatchingContext::new(
            MatchingMode::Normal,
            None,
            caches,
            self.quirks_mode,
            NeedsSelectorFlags::No,
            MatchingForInvalidation::No,
        );
        self.rules
            .iter()
            .filter(|rule| rule.scope.is_none_or(|scope| quotes.contains(&scope)))
            .filter(|rule| {
                selectors::matching::matches_selector(
                    &rule.selector,
                    0,
                    None,
                    element,
                    &mut context,
                )
            })
            .collect()
    }
}

/// Pseudo-classes for a state the reader puts an element in by acting on it.
const STATE_PSEUDO_CLASSES: &[&str] = &[
    "hover",
    "focus",
    "focus-within",
    "focus-visible",
    "active",
    "checked",
    "target",
    "visited",
    "link",
    "any-link",
    "enabled",
    "disabled",
    "indeterminate",
    "default",
    "placeholder-shown",
    "valid",
    "invalid",
];

/// Whether a lowercase selector without whitespace uses a state
/// pseudo-class and no pseudo-element, which styles a generated box rather
/// than the element.
fn has_state_pseudo_class(selector: &str) -> bool {
    if selector.contains("::") {
        return false;
    }
    selector.split(':').skip(1).any(|rest| {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        STATE_PSEUDO_CLASSES.contains(&name.as_str())
    })
}

/// Whether a media query list (`@media` or `<style media>`) applies on
/// every screen: empty, `all` or `screen`.
fn always_applies(query: &str) -> bool {
    let query = strip_css_comments(&query.to_lowercase());
    let words: Vec<&str> = query.split_whitespace().collect();
    matches!(
        words.as_slice(),
        [] | ["all"] | ["screen"] | ["only", "all"] | ["only", "screen"]
    )
}

/// Splits `text` at `separator` outside brackets, parentheses and strings.
fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut quote = None;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if c == separator && depth == 0 => {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The last compound selector of `selector` (the part a rule styles),
/// without pseudo-classes and pseudo-elements: `.tab2` for
/// `#t2:checked ~ .tab2`. `None` when nothing is left.
fn last_compound(selector: &str) -> Option<String> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut start = 0;
    for (i, c) in selector.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && (c.is_whitespace() || matches!(c, '>' | '+' | '~')) => {
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    let mut out = String::new();
    let mut depth = 0usize;
    let mut quote = None;
    let mut pseudo = false;
    for c in selector[start..].chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                ':' if depth == 0 => pseudo = true,
                '.' | '#' if depth == 0 => pseudo = false,
                _ => {}
            }
            if c == '[' && depth == 1 {
                pseudo = false;
            }
        }
        if !pseudo {
            out.push(c);
        }
    }
    let out = out.trim();
    (!out.is_empty() && out != "*").then(|| out.to_string())
}

/// The number of elements plus the number of their element ancestors.
/// Iterative, so deep nesting cannot overflow the stack.
fn match_cost(doc: &Html) -> usize {
    let mut cost = 0usize;
    let mut stack = vec![(doc.tree.root(), 0usize)];
    while let Some((node, depth)) = stack.pop() {
        let depth = if node.value().is_element() {
            cost = cost.saturating_add(depth + 1);
            depth + 1
        } else {
            depth
        };
        stack.extend(node.children().map(|c| (c, depth)));
    }
    cost
}

/// A rule as read from the stylesheet, before its selector is parsed.
struct RawRule {
    selectors: String,
    conditional: bool,
    scope: Option<NodeId>,
    declarations: Vec<Declaration>,
}

/// Parses a rule list, keeping rules with at least one visibility-relevant
/// declaration. Rules inside at-rule blocks are read as conditional.
fn parse_rules(css: &str, conditional: bool, depth: usize, out: &mut Vec<RawRule>) {
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    parse_rule_list(&mut parser, conditional, depth, out);
}

fn parse_rule_list(
    input: &mut Parser<'_, '_>,
    conditional: bool,
    depth: usize,
    out: &mut Vec<RawRule>,
) {
    let mut rules = RuleListParser {
        conditional,
        depth,
        out,
    };
    for _ in StyleSheetParser::new(input, &mut rules) {}
}

struct RuleListParser<'a> {
    conditional: bool,
    depth: usize,
    out: &'a mut Vec<RawRule>,
}

impl<'i> QualifiedRuleParser<'i> for RuleListParser<'_> {
    type Prelude = &'i str;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        input: &mut Parser<'i, 't>,
    ) -> Result<&'i str, ParseError<'i, ()>> {
        let start = input.position();
        while input.next().is_ok() {}
        Ok(input.slice_from(start))
    }

    fn parse_block<'t>(
        &mut self,
        prelude: &'i str,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        let declarations: Vec<Declaration> = RuleBodyParser::new(input, &mut DeclarationListParser)
            .filter_map(|d| d.ok().flatten())
            .collect();
        if !declarations.is_empty() {
            self.out.push(RawRule {
                selectors: prelude.to_string(),
                conditional: self.conditional,
                scope: None,
                declarations,
            });
        }
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for RuleListParser<'_> {
    /// Whether the at-rule always applies on a screen.
    type Prelude = bool;
    type AtRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
    ) -> Result<bool, ParseError<'i, ()>> {
        let start = input.position();
        while input.next().is_ok() {}
        Ok(name.eq_ignore_ascii_case("media") && always_applies(input.slice_from(start)))
    }

    fn rule_without_block(&mut self, _prelude: bool, _start: &ParserState) -> Result<(), ()> {
        Ok(())
    }

    /// Reads the rules of an at-rule block as conditional, unless it is
    /// `@media all` or `@media screen`: whether `@media (max-width:600px)`,
    /// `@supports` or `@container` applies depends on a reader langmail does
    /// not have. Blocks of declarations (`@font-face`) yield no rules.
    fn parse_block<'t>(
        &mut self,
        always: bool,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        if self.depth < MAX_DEPTH {
            parse_rule_list(input, self.conditional || !always, self.depth + 1, self.out);
        }
        Ok(())
    }
}

struct DeclarationListParser;

impl<'i> DeclarationParser<'i> for DeclarationListParser {
    type Declaration = Option<Declaration>;
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
        _start: &ParserState,
    ) -> Result<Option<Declaration>, ParseError<'i, ()>> {
        let start = input.position();
        while input.next().is_ok() {}
        Ok(Declaration::new(&name, input.slice_from(start)))
    }
}

impl<'i> AtRuleParser<'i> for DeclarationListParser {
    type Prelude = ();
    type AtRule = Option<Declaration>;
    type Error = ();
}

impl<'i> QualifiedRuleParser<'i> for DeclarationListParser {
    type Prelude = ();
    type QualifiedRule = Option<Declaration>;
    type Error = ();
}

impl<'i> RuleBodyItemParser<'i, Option<Declaration>, ()> for DeclarationListParser {
    fn parse_declarations(&self) -> bool {
        true
    }

    /// Nested rules (CSS nesting) are skipped.
    fn parse_qualified(&self) -> bool {
        false
    }
}

/// Parses a selector list. `None` when it does not parse, nests deeper than
/// [`MAX_DEPTH`], or uses `:has()`, whose matching cost grows with the
/// document.
fn parse_selectors(text: &str) -> Option<SelectorList<Simple>> {
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return None;
                }
            }
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if text.to_lowercase().contains(":has(") {
        return None;
    }
    let mut input = ParserInput::new(text);
    let mut parser = Parser::new(&mut input);
    SelectorList::parse(&SelectorParser, &mut parser, ParseRelative::No).ok()
}

/// Removes `/* … */` comments; an unclosed one runs to the end.
pub(crate) fn strip_css_comments(css: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(css: &str) -> StyleSheet {
        StyleSheet::from_document(&Html::parse_document(&format!(
            "<style>{css}</style><p class=a id=b>x</p>"
        )))
    }

    #[test]
    fn keeps_only_visibility_declarations() {
        let s = sheet(".a { padding: 4px; DISPLAY: None !Important; color: red }");
        assert_eq!(s.rules.len(), 1);
        assert_eq!(
            s.rules[0].declarations,
            vec![
                Declaration {
                    name: "display".into(),
                    value: "none".into(),
                    important: true
                },
                Declaration {
                    name: "color".into(),
                    value: "red".into(),
                    important: false
                },
            ]
        );
    }

    #[test]
    fn selector_lists_split_with_their_own_specificity() {
        let s = sheet("p, .a, #b, p.a:first-child { display: none }");
        let specs: Vec<u32> = s.rules.iter().map(|r| r.specificity).collect();
        assert_eq!(specs.len(), 4);
        assert!(specs[0] < specs[1] && specs[1] < specs[2] && specs[1] < specs[3]);
        assert!(s.rules.iter().all(|r| r.order == 0));
    }

    #[test]
    fn at_rule_blocks_are_conditional() {
        let s = sheet(
            "@media (max-width:600px) { .a { display:block } @supports (x:y) { p { color:#fff } } }\
             @font-face { font-family: x; src: url(x.woff) } @import url(x.css); .a{display:none} \
             @media all { .a{color:red} } @media ONLY Screen { .a{color:red} @media print { .a{color:red} } }",
        );
        let flags: Vec<bool> = s.rules.iter().map(|r| r.conditional).collect();
        assert_eq!(flags, vec![true, true, false, false, false, true]);
    }

    #[test]
    fn dynamic_pseudo_classes_and_bad_selectors_are_unevaluated() {
        let s = sheet(
            ".a:hover{display:none} .a::before{display:none} .a:not(:focus){display:none} \
             p:has(.a){display:none} .a{display:none}",
        );
        assert_eq!(s.rules.iter().filter(|r| !r.conditional).count(), 1);
        // `:hover` and `:focus` fall back to their last compound selector, `.a`;
        // the pseudo-element and `:has()` are dropped.
        assert_eq!(s.rules.iter().filter(|r| r.conditional).count(), 2);
        assert!(!s.unevaluated.is_empty());
    }

    #[test]
    fn a_bang_inside_a_string_or_url_is_not_a_flag() {
        for (raw, value, important) in [
            ("url(a!b.png)", "url(a!b.png)", false),
            ("12px \"A!B\" !important", "12px \"a!b\"", true),
            ("none ! IMPORTANT", "none", true),
        ] {
            let d = Declaration::new("background", raw).expect(raw);
            assert_eq!((d.value.as_str(), d.important), (value, important), "{raw}");
        }
        assert!(Declaration::new("display", "none !ie").is_none());
    }

    #[test]
    fn last_compound_selectors() {
        for (selector, last) in [
            ("#t2:checked ~ .tab2", Some(".tab2")),
            ("u + .body .gmail-show", Some(".gmail-show")),
            (".a:not(:focus)", Some(".a")),
            ("a[href^='x:y']:hover", Some("a[href^='x:y']")),
            ("div > p.x::before", Some("p.x")),
            (":checked", None),
            ("*", None),
        ] {
            assert_eq!(last_compound(selector).as_deref(), last, "{selector}");
        }
    }

    #[test]
    fn malformed_css_never_panics() {
        for css in [
            "",
            "}}}}",
            "{{{{",
            ".a{display:",
            ".a{display:none",
            "@media{",
            "@media (x) { .a { display:none",
            "/* unclosed",
            ".a{display:none !}",
            "\"unterminated { display:none }",
            "<!-- .a{display:none} -->",
            ".a{;;:;display::none}",
            "@\u{0}{}",
        ] {
            let _ = sheet(css);
        }
        let deep = format!(
            "{}.a{{display:none}}{}",
            "@media x{".repeat(10_000),
            "}".repeat(10_000)
        );
        let _ = sheet(&deep);
        let deep_selector = format!(
            "{}.a{}{{display:none}}",
            ":is(".repeat(10_000),
            ")".repeat(10_000)
        );
        assert!(sheet(&deep_selector).rules.is_empty());
    }
}
