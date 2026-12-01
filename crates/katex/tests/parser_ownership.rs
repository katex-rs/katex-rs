//! Regression cases for consuming parser tokens and arguments by ownership.
use katex::parser::Parser;
use katex::parser::parse_node::ParseNode;
use katex::types::{ErrorLocationProvider as _, ParseErrorKind};
use katex::{KatexContext, Settings, parse};

#[test]
fn text_ligatures_preserve_ranges_and_neighboring_nested_groups() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let source = r"\text{''--{a}---``}";
    let tree = parse(&ctx, source, &settings).unwrap();
    let ParseNode::Text(text) = &tree[0] else {
        panic!("expected text");
    };
    let body = &text.body;
    assert!(matches!(body[2], ParseNode::OrdGroup(_)));
    for (index, expected) in [(0, "''"), (1, "--"), (3, "---"), (4, "``")] {
        let token = &body[index];
        let loc = token.loc().unwrap();
        assert_eq!(token.text(), Some(expected));
        assert_eq!(&source[loc.start..loc.end], expected);
    }
}

#[test]
fn unbraced_sizes_leave_the_following_token_and_keep_error_locations() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let tree = parse(&ctx, r"\kern- .25em\kern{+ 2. pt}x", &settings).unwrap();
    let [ParseNode::Kern(first), ParseNode::Kern(second), symbol] = &tree[..] else {
        panic!("expected two kerns and a trailing symbol");
    };
    assert_eq!(
        (first.dimension.number, first.dimension.unit.as_str()),
        (-0.25, "em")
    );
    assert_eq!(
        (second.dimension.number, second.dimension.unit.as_str()),
        (2.0, "pt")
    );
    assert_eq!(symbol.text(), Some("x"));

    let mut parser = Parser::new(r"x\notKnown", &settings, &ctx);
    let error = parser.parse().unwrap_err();
    assert!(matches!(
        *error.kind,
        ParseErrorKind::UndefinedControlSequence { .. }
    ));
    assert_eq!(error.position(), Some(1));
    assert_eq!(parser.fetch().unwrap().text, r"\notKnown");
}
