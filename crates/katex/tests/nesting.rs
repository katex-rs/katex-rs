use katex::{
    KatexContext, ParseError, Settings,
    build_common::make_span,
    build_tree::build_tree,
    parse,
    parser::parse_node::{AnyParseNode, ParseNodeOrdGroup},
    render_to_dom_tree, render_to_html_tree, render_to_string,
    tree::VirtualNode as _,
    types::{Mode, OutputFormat, ParseErrorKind},
};

fn is_nesting_error<T>(result: Result<T, ParseError>) -> bool {
    matches!(result, Err(error) if matches!(*error.kind, ParseErrorKind::NestingLimitExceeded { .. }))
}

#[test]
fn eight_nested_fractions_render_html_and_mathml() {
    let expression = (0..8).fold("x".to_owned(), |den, _| format!(r"\frac{{1}}{{{den}}}"));
    let html =
        render_to_string(&KatexContext::default(), &expression, &Settings::default()).unwrap();
    assert_eq!(html.matches("<mfrac>").count(), 8);
    assert!(html.contains("katex-html"));
}

#[test]
fn nesting_is_not_width_or_number_of_macro_expansions() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let expr = r"\def\a{{{x}}}\a".to_owned() + &r"\a ".repeat(64);
    assert!(render_to_string(&ctx, &expr, &settings).is_ok());
}

#[test]
fn group_limit_also_applies_after_expansion_and_unwinds() {
    let ctx = KatexContext::default();
    let settings = Settings::builder().throw_on_error(false).build();
    let groups = "{".repeat(32) + "x" + &"}".repeat(32);
    let expanded = format!(r"\def\a{{{groups}}}\a");
    assert!(is_nesting_error(parse(&ctx, &groups, &settings)));
    assert!(is_nesting_error(render_to_dom_tree(
        &ctx, &expanded, &settings
    )));
    assert!(is_nesting_error(render_to_html_tree(
        &ctx, &groups, &settings
    )));
    assert!(is_nesting_error(render_to_string(&ctx, &groups, &settings)));

    // Reuse the same context and settings after the early return.
    assert!(render_to_string(&ctx, r"\sqrt{a^2 + b^2}", &settings).is_ok());
    assert!(
        render_to_string(&ctx, "}", &settings)
            .unwrap()
            .contains("katex-error")
    );
}

#[test]
fn combining_accents_count_as_nested_ast_nodes() {
    let ctx = KatexContext::default();
    let expression = "a".to_owned() + &"\u{0301}".repeat(32);
    assert!(is_nesting_error(parse(
        &ctx,
        &expression,
        &Settings::default()
    )));
}

#[test]
fn builders_and_markup_bound_depth_even_without_parsing() {
    let ctx = KatexContext::default();
    let mut tree = parse(&ctx, "x", &Settings::default()).unwrap();
    for _ in 0..32 {
        tree = vec![AnyParseNode::OrdGroup(ParseNodeOrdGroup {
            mode: Mode::Math,
            loc: None,
            body: tree,
            semisimple: None,
        })];
    }
    for output in [OutputFormat::Mathml, OutputFormat::Html] {
        let settings = Settings::builder().output(output).build();
        assert!(is_nesting_error(build_tree(&ctx, &tree, "", &settings)));
    }
    let mut span = make_span("mord", vec![], None, None);
    for _ in 0..192 {
        span = make_span("mord", vec![span.into()], None, None);
    }
    assert!(is_nesting_error(span.to_markup()));
}
