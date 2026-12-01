//! Regression cases from the bundled KaTeX delimiter and radical builders.
use katex::{KatexContext, Settings, render_to_string, types::OutputFormat};

#[test]
fn sqrt_path_and_viewbox_use_the_same_units() {
    let ctx = KatexContext::default();
    let thick = Settings::builder()
        .output(OutputFormat::Html)
        .min_rule_thickness(0.1005)
        .build();
    let small = render_to_string(&ctx, r"\sqrt{x}", &thick).unwrap();
    assert!(small.contains(r#"viewBox="0 0 400000 1140.5""#));
    assert!(small.contains("<path d=\"M95,762.5\n"));

    let tall =
        render_to_string(&ctx, r"\sqrt{\rule{1em}{4.1259em}}", &Settings::default()).unwrap();
    assert!(tall.contains(r#"viewBox="0 0 400000 4295""#));
    assert!(tall.contains("H742v4161l"));
}

#[test]
fn script_radical_index_has_a_plain_kerning_wrapper() {
    let ctx = KatexContext::default();
    let html = render_to_string(&ctx, r"x^{\sqrt[3]{y}}", &Settings::default()).unwrap();
    assert!(html.contains(r#"<span class="katex-root"><span class="vlist-t">"#));
}

#[test]
fn small_parentheses_put_the_glyph_directly_in_the_centered_span() {
    let settings = Settings::builder().output(OutputFormat::Html).build();
    let html = render_to_string(&KatexContext::default(), r"\left(x\right)", &settings).unwrap();
    assert!(html.contains(r#"<span class="mopen delimcenter" style="top:0em;">(</span>"#));
    assert!(html.contains(r#"<span class="mclose delimcenter" style="top:0em;">)</span>"#));
}

#[test]
fn invisible_middle_keeps_an_empty_null_delimiter_between_atoms() {
    let settings = Settings::builder().output(OutputFormat::Html).build();
    let html = render_to_string(
        &KatexContext::default(),
        r"\left(a\middle.b\right)",
        &settings,
    )
    .unwrap();
    assert!(html.contains(
        r#">a</span><span class="nulldelimiter"></span><span class="mord mathnormal">b</span>"#
    ));
}
