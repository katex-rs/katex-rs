use katex::{
    KatexContext, Settings, parse,
    parser::parse_node::ParseNode,
    render_to_string,
    types::{OutputFormat, StrictMode, StrictSetting, TrustSetting},
};

#[test]
fn reflected_text_and_math_keep_their_argument_modes() {
    let ctx = KatexContext::default();
    let html = Settings::builder().output(OutputFormat::Html).build();
    assert!(parse(&ctx, r"\reflectbox{x^2}", &html).is_err());
    for expression in [r"\text{\reflectbox{abc}}", r"x_{\mathreflectbox{x^2}}"] {
        let markup = render_to_string(&ctx, expression, &html).unwrap();
        assert!(markup.contains("mord reflectbox"), "{expression}");
    }

    let mml = Settings::builder().output(OutputFormat::Mathml).build();
    for expression in [r"\reflectbox{$x^2$}", r"\mathreflectbox{x^2}"] {
        let markup = render_to_string(&ctx, expression, &mml).unwrap();
        assert!(markup.contains("<msup>"), "{expression}");
        assert!(!markup.contains("class=\"reflectbox\""), "{expression}");
    }
}

#[test]
fn mapsfrom_is_a_mirrored_html_relation_with_native_mathml() {
    let ctx = KatexContext::default();
    let html = Settings::builder().output(OutputFormat::Html).build();
    let command = render_to_string(&ctx, r"a\mapsfrom b", &html).unwrap();
    assert_eq!(
        command,
        render_to_string(&ctx, "a\u{21a4}b", &html).unwrap()
    );
    assert!(command.contains("mord reflectbox"));
    assert_eq!(command.matches("margin-right:0.2778em").count(), 2);
    let mml = render_to_string(&ctx, r"\mapsfrom", &Settings::default()).unwrap();
    assert!(mml.contains(">\u{21a4}</mo>"));
}

#[test]
fn raw_percentages_do_not_change_how_adjacent_comments_lex() {
    let ctx = KatexContext::default();
    let html = Settings::builder()
        .trust(TrustSetting::Bool(true))
        .strict(StrictSetting::Mode(StrictMode::Ignore))
        .output(OutputFormat::Html)
        .build();
    let inline = render_to_string(&ctx, r"\htmlStyle{width:50%;}{x}", &html).unwrap();
    let comments =
        render_to_string(&ctx, "\\htmlStyle %before\n{width:50%;}%after\n{x}", &html).unwrap();
    assert_eq!(inline, comments);
    assert!(inline.contains(r#"style="width:50%;""#));
}

#[test]
fn final_empty_row_survives_only_if_numbered_or_manually_tagged() {
    let ctx = KatexContext::default();
    let settings = Settings::builder().display_mode(true).build();
    for (expr, expected_rows) in [
        (r"\begin{align}a&=b\\\end{align}", 2),
        (r"\begin{align}a&=b\\\nonumber\end{align}", 1),
        (r"\begin{aligned}a&=b\\\end{aligned}", 1),
        (r"\begin{align*}a&=b\\\tag{T}\end{align*}", 2),
    ] {
        let tree = parse(&ctx, expr, &settings).unwrap();
        let ParseNode::Array(array) = &tree[0] else {
            panic!("expected array: {expr}")
        };
        assert_eq!(array.body.len(), expected_rows, "{expr}");
    }
}
