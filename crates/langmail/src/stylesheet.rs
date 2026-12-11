//! Reads the rules of an HTML email's `<style>` blocks that decide whether
//! text is visible, and matches them against its elements.
//!
//! Parsing uses `cssparser`, and selectors are parsed and matched with
//! `selectors` through `scraper`'s own selector implementation. Both crates
//! are the versions `scraper` depends on, and their versions must stay in
//! step with it. `scraper`'s implementation knows no dynamic pseudo-class
//! (`:hover`, `:focus`, …) and no pseudo-element, so rules using them fail to
//! parse and never hide anything.

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserInput, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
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

/// Above this matching cost (selectors × the elements and their ancestors,
/// which a descendant combinator may walk), the stylesheet is not evaluated
/// at all, as if every selector failed to parse.
const MAX_MATCH_COST: usize = 30_000_000;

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
    /// that cannot hide text.
    pub(crate) fn new(name: &str, raw_value: &str) -> Option<Self> {
        let name = name.trim().to_lowercase();
        if !VISIBILITY_PROPERTIES.contains(&name.as_str()) {
            return None;
        }
        let value = strip_css_comments(&raw_value.to_lowercase());
        let important = value
            .trim_end()
            .strip_suffix("important")
            .is_some_and(|rest| rest.trim_end().ends_with('!'));
        let value = value.split('!').next().unwrap_or("").trim().to_string();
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
    /// Inside an at-rule such as `@media`, which may or may not apply.
    pub conditional: bool,
    pub declarations: Vec<Declaration>,
}

/// The visibility-relevant rules of all `<style>` blocks in a document.
#[derive(Default)]
pub(crate) struct StyleSheet {
    rules: Vec<Rule>,
    /// Declarations of rules whose selector could not be evaluated.
    pub unevaluated: Vec<Declaration>,
}

impl StyleSheet {
    /// Reads every `<style>` element of `doc`.
    pub(crate) fn from_document(doc: &Html) -> Self {
        let mut raw = Vec::new();
        for node in doc.tree.nodes() {
            let Node::Element(el) = node.value() else {
                continue;
            };
            if el.name() != "style" {
                continue;
            }
            let css: String = node
                .children()
                .filter_map(|c| c.value().as_text().map(|t| t.to_string()))
                .collect();
            parse_rules(&css, false, 0, &mut raw);
        }

        let mut sheet = StyleSheet::default();
        for (order, rule) in raw.into_iter().enumerate() {
            match parse_selectors(&rule.selectors) {
                Some(list) => sheet.rules.extend(list.slice().iter().map(|selector| Rule {
                    specificity: selector.specificity(),
                    selector: selector.clone(),
                    order,
                    conditional: rule.conditional,
                    declarations: rule.declarations.clone(),
                })),
                None => sheet.unevaluated.extend(rule.declarations),
            }
        }

        if sheet.rules.len().saturating_mul(match_cost(doc)) > MAX_MATCH_COST {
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
        let mut context = MatchingContext::new(
            MatchingMode::Normal,
            None,
            caches,
            QuirksMode::NoQuirks,
            NeedsSelectorFlags::No,
            MatchingForInvalidation::No,
        );
        self.rules
            .iter()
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
        let query = strip_css_comments(&input.slice_from(start).to_lowercase());
        let query: Vec<&str> = query.split_whitespace().collect();
        Ok(name.eq_ignore_ascii_case("media")
            && matches!(
                query.as_slice(),
                ["all"] | ["screen"] | ["only", "all"] | ["only", "screen"]
            ))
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
        assert_eq!(s.rules.len(), 1);
        assert!(!s.unevaluated.is_empty());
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
