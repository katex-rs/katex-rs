//! Argument scanning and substitution at the parser/expander boundary.
use katex::macro_expander::MacroExpander;
use katex::macros::MacroContextInterface as _;
use katex::types::{Mode, ParseErrorKind, SourceLocation, Token};
use katex::{KatexContext, OutputFormat, Settings, parse, render_to_string};

#[test]
fn stacked_nested_and_empty_groups_keep_their_ranges_and_eof_boundaries() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let mut g = MacroExpander::new("  {{ab}{}c}z", &settings, Mode::Math, &ctx);
    let range = |t: Token| t.loc.map(|l| (l.start, l.end));
    assert_eq!(
        range(g.scan_argument(false).unwrap().unwrap()),
        Some((2, 11))
    );
    assert_eq!(
        range(g.scan_argument(false).unwrap().unwrap()),
        Some((3, 7))
    );
    assert_eq!(g.pop_token().unwrap().text, "a");
    assert_eq!(g.pop_token().unwrap().text, "b");
    let eof = g.pop_token().unwrap();
    assert_eq!(eof.text, "EOF");
    assert_eq!(range(eof), Some((6, 7)));
    assert_eq!(
        range(g.scan_argument(false).unwrap().unwrap()),
        Some((7, 9))
    );
    assert_eq!(g.pop_token().unwrap().text, "EOF");
    assert_eq!(g.pop_token().unwrap().text, "c");
    let eof = g.pop_token().unwrap();
    assert_eq!(eof.text, "EOF");
    assert_eq!(range(eof), Some((10, 11)));
    assert_eq!(g.pop_token().unwrap().text, "z");
}

#[test]
fn partial_stack_groups_continue_in_the_lexer_but_not_past_an_argument_end() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let mut g = MacroExpander::new("b}t", &settings, Mode::Math, &ctx);
    g.push_tokens(vec![Token::new("a", None), Token::new("{", None)]);
    g.scan_argument(false).unwrap();
    for expected in ["a", "b", "EOF", "t"] {
        assert_eq!(g.pop_token().unwrap().text, expected);
    }
    g.push_tokens(vec![
        Token::new("}", None),
        Token::new("EOF", Some(SourceLocation::from_str("a}", 1, 2))),
        Token::new("{", None),
    ]);
    let error = g.scan_argument(false).unwrap_err();
    assert!(matches!(
        *error.kind,
        ParseErrorKind::UnexpectedEndOfMacroArgument { .. }
    ));
    assert_eq!(error.position(), Some(1));
    assert_eq!(g.pop_token().unwrap().text, "}");
}

#[test]
fn partially_buffered_nested_group_ends_before_the_next_lexer_token() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let mut g = MacroExpander::new("b}c}z", &settings, Mode::Math, &ctx);
    for text in ["a", "{", "{"] {
        g.push_token(Token::new(text, None));
    }
    g.scan_argument(false).unwrap();
    g.scan_argument(false).unwrap();
    for expected in ["a", "b", "EOF", "c", "EOF", "z"] {
        assert_eq!(g.pop_token().unwrap().text, expected);
    }
}

#[test]
fn lexer_error_discards_only_the_unfinished_argument() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let mut g = MacroExpander::new("{ab\u{7}z", &settings, Mode::Math, &ctx);
    let error = g.scan_argument(false).unwrap_err();
    assert!(matches!(
        *error.kind,
        ParseErrorKind::UnexpectedCharacter { .. }
    ));
    assert_eq!(error.position(), Some(3));
    assert_eq!(g.pop_token().unwrap().text, "z");
}

#[test]
fn substitutions_preserve_order_and_ignore_hashes_inside_the_arguments() {
    let ctx = KatexContext::default();
    let settings = Settings::builder().output(OutputFormat::Html).build();
    for (input, expected) in [
        (r"\def\pair#1,#2;{(#2+#1+#2)}\pair{a,b},c;", "(c+a,b+c)"),
        (r"\def\twice#1#2{#2#1#2}\twice{}{xy}", "xyxy"),
        // ##1 is a literal #1 in the inner definition; #1 in an actual
        // argument also passes through unchanged until that definition runs.
        (
            r"\def\outer#1{\def\inner##1{##1+#1}}\outer{#1}\inner x",
            "x+x",
        ),
        (
            r"\def\inside#1#2{\frac{#2}{#1}}\sqrt[2]{\inside bc}",
            r"\sqrt[2]{\frac{c}{b}}",
        ),
    ] {
        assert_eq!(
            render_to_string(&ctx, input, &settings).unwrap(),
            render_to_string(&ctx, expected, &settings).unwrap(),
            "{input}"
        );
    }
}

#[test]
fn malformed_placeholders_are_reported_at_the_first_bad_token() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    for digit in ["0", "2", "x"] {
        let input = format!(r"\def\f#1{{#1+#{digit}+#}}\f x");
        let error = parse(&ctx, &input, &settings).unwrap_err();
        assert!(
            matches!(&*error.kind, ParseErrorKind::InvalidMacroArgumentNumber { value } if value == digit)
        );
        assert_eq!(
            error.position(),
            input.find(&format!("#{digit}")).map(|i| i + 1)
        );
    }
    let error = parse(&ctx, r"\def\f#1{#1+#}\f x", &settings).unwrap_err();
    assert!(matches!(
        *error.kind,
        ParseErrorKind::MacroIncompletePlaceholder
    ));
}
