use katex::{KatexContext, ParseError, Settings, render_to_string, types::OutputFormat};

#[test]
fn arrows_align_the_svg_wrapper_and_pad_each_label() -> Result<(), ParseError> {
    let ctx = KatexContext::default();
    let settings = Settings::builder().output(OutputFormat::Html).build();
    for (expr, nlabels) in [
        (r"\xrightarrow[b]{a}", 2),
        (r"\xrightequilibrium{a}", 1),
        (r"\xlongequal{a}", 1),
    ] {
        let html = render_to_string(&ctx, expr, &settings)?;
        assert_eq!(html.matches("x-arrow-pad").count(), nlabels, "{expr}");
        assert_eq!(html.matches("class=\"svg-align\"").count(), 1, "{expr}");
    }
    let cd = Settings::builder().display_mode(true).build();
    let markup = render_to_string(&ctx, r"\begin{CD} A @= B \end{CD}", &cd)?;
    assert!(markup.contains(">=</mo>"));
    assert!(markup.contains("v40H0z M0 50 h400000"));
    Ok(())
}

#[test]
fn accent_segments_and_cramped_scripts_match_katex() -> Result<(), ParseError> {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    for expr in [r"\overlinesegment{AB}", r"\underlinesegment{AB}"] {
        let markup = render_to_string(&ctx, expr, &settings)?;
        assert!(markup.contains(">undefined</mo>"));
        assert!(markup.contains("H400000 v40z M40 281"));
        assert!(markup.contains("H0 v-40z M399960 241"));
    }
    let accent = render_to_string(&ctx, r"\hat{x^2}", &settings)?;
    assert!(accent.contains("height:1.0035em;"));
    Ok(())
}
