//! Argument scanning and substitution at the parser/expander boundary.
use katex::macro_expander::MacroExpander;
use katex::macros::{MacroContextInterface as _, MacroDefinition};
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

#[test]
fn string_macro_bodies_keep_distinct_locations_and_leave_no_tokens_on_limit() {
    let ctx = KatexContext::default();
    let settings = Settings::builder().max_expand(2).build();
    settings.macros.borrow_mut().insert(
        r"\pair".to_owned(),
        MacroDefinition::String("ab".to_owned()),
    );
    let mut g = MacroExpander::new("z", &settings, Mode::Math, &ctx);
    for text in ["t", r"\pair", r"\pair", r"\pair"] {
        g.push_token(Token::new(text, None));
    }
    let mut bodies = Vec::new();
    for _ in 0..2 {
        let a = g.expand_next_token().unwrap();
        let b = g.expand_next_token().unwrap();
        assert_eq!(a.text, "a");
        assert_eq!(b.text, "b");
        let loc = SourceLocation::range(a.loc, b.loc).unwrap();
        assert_eq!((loc.start, loc.end), (0, 2));
        bodies.push(loc);
    }
    assert!(SourceLocation::range(bodies.pop(), bodies.pop()).is_none());
    assert!(matches!(
        *g.expand_next_token().unwrap_err().kind,
        ParseErrorKind::MacroTooManyExpansions
    ));
    assert_eq!(g.pop_token().unwrap().text, "t");
    assert_eq!(g.pop_token().unwrap().text, "z");
}

#[test]
fn string_macros_substitute_placeholders_after_lexing_their_bodies() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    settings.macros.borrow_mut().insert(
        r"\swap".to_owned(),
        MacroDefinition::String("#2##1#1".to_owned()),
    );
    let mut g = MacroExpander::new(r"\swap{ab}{cd}z", &settings, Mode::Math, &ctx);
    for expected in ["c", "d", "#", "1", "a", "b", "z"] {
        assert_eq!(g.expand_next_token().unwrap().text, expected);
    }
}

#[test]
fn string_macro_body_lex_errors_are_reported() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    for (name, body, expression) in [
        (r"\bad", "x\\", r"\bad"),
        (r"\witharg", "#1\\", r"\witharg{x}"),
    ] {
        settings
            .macros
            .borrow_mut()
            .insert(name.to_owned(), MacroDefinition::String(body.to_owned()));
        let error = render_to_string(&ctx, expression, &settings).unwrap_err();
        assert!(
            matches!(error.kind.as_ref(), ParseErrorKind::UnexpectedCharacter { character } if character == "\\")
        );
        assert_eq!(error.position(), Some(body.len() - 1));
        assert_eq!(error.length(), Some(1));
    }
}

#[test]
fn failed_string_macro_expansion_does_not_leave_partial_body_on_stack() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    settings.macros.borrow_mut().insert(
        r"\bad".to_owned(),
        MacroDefinition::String("x\\".to_owned()),
    );
    let mut gullet = MacroExpander::new("y", &settings, Mode::Math, &ctx);
    gullet.push_token(Token::new("t", None));
    gullet.push_token(Token::new(r"\bad", None));
    assert!(gullet.expand_next_token().is_err());
    assert_eq!(gullet.expand_next_token().unwrap().text(), "t");
    assert_eq!(gullet.expand_next_token().unwrap().text(), "y");
}

#[test]
fn parse_error_identifies_text_macro_definition_and_expansion_chain() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    settings.macros.borrow_mut().insert(
        r"\outer".to_owned(),
        MacroDefinition::String(r"x+\inner{#1}".to_owned()),
    );
    settings.macros.borrow_mut().insert(
        r"\inner".to_owned(),
        MacroDefinition::String("\\G\u{e4}mma{#1}".to_owned()),
    );

    let error = render_to_string(&ctx, r"z+\outer{x}", &settings).unwrap_err();
    assert!(
        matches!(error.kind.as_ref(), ParseErrorKind::UndefinedControlSequence { name } if name == r"\G")
    );
    assert_eq!(error.position(), Some(0));
    assert_eq!(error.length(), Some(2));
    let chain = error.macro_expansions();
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].name, r"\outer");
    assert_eq!(chain[0].invocation.as_ref().unwrap().start(), 2);
    assert_eq!(chain[1].name, r"\inner");
    assert_eq!(chain[1].invocation.as_ref().unwrap().start(), 2);
    assert_eq!(
        chain[1].invocation.as_ref().unwrap().input.as_ref(),
        r"x+\inner{#1}"
    );
}

#[test]
fn parse_error_in_user_argument_does_not_claim_macro_body_origin() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    settings.macros.borrow_mut().insert(
        r"\pass".to_owned(),
        MacroDefinition::String("#1".to_owned()),
    );
    let error = render_to_string(&ctx, "\\pass{\\G\u{e4}mma}", &settings).unwrap_err();
    assert_eq!(error.position(), Some(6));
    assert!(matches!(error.macro_expansions(), []));
}

#[test]
fn lexer_error_in_nested_macro_has_expansion_chain() {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    settings.macros.borrow_mut().insert(
        r"\outer".to_owned(),
        MacroDefinition::String(r"\bad".to_owned()),
    );
    settings.macros.borrow_mut().insert(
        r"\bad".to_owned(),
        MacroDefinition::String("x\\".to_owned()),
    );
    let error = render_to_string(&ctx, r"\outer", &settings).unwrap_err();
    assert!(matches!(
        error.kind.as_ref(),
        ParseErrorKind::UnexpectedCharacter { .. }
    ));
    assert_eq!(error.position(), Some(1));
    let chain: Vec<_> = error
        .macro_expansions()
        .iter()
        .map(|frame| frame.name.as_str())
        .collect();
    assert_eq!(chain, [r"\outer", r"\bad"]);
}
