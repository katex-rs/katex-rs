use std::sync::Arc;

use katex::types::{OutputFormat, ParseErrorKind};
use katex::{KatexContext, Settings, StrictMode, StrictReturn, StrictSetting, render_to_string};

#[test]
fn explicit_font_hit_and_fallback_preserve_script_style_and_color() {
    let ctx = KatexContext::default();
    let settings = Settings::builder()
        .output(OutputFormat::Html)
        .strict(StrictSetting::Bool(true))
        .build();
    let markup = render_to_string(&ctx, r"x_{\color{blue}\mathbb{Ax}}", &settings).unwrap();
    assert!(markup.contains(r#"<span class="mord mathbb mtight" style="color:blue;">A</span>"#));
    assert!(
        markup.contains(r#"<span class="mord mathnormal mtight" style="color:blue;">x</span>"#)
    );
}

#[test]
fn strict_missing_metrics_applies_when_building_html_not_mathml() {
    let ctx = KatexContext::default();
    let settings = Settings::builder()
        .strict(StrictSetting::Bool(true))
        .build();
    let err = render_to_string(&ctx, r"\origof", &settings).unwrap_err();
    assert!(
        matches!(*err.kind, ParseErrorKind::StrictModeError { ref code, .. } if code == "symbolNotInFont")
    );
    let settings = Settings::builder()
        .strict(StrictSetting::Bool(true))
        .output(OutputFormat::Mathml)
        .build();
    assert!(render_to_string(&ctx, r"\origof", &settings).is_ok());
}

#[test]
fn callback_can_relax_missing_metrics_inside_styled_content() {
    let ctx = KatexContext::default();
    let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed = Arc::clone(&seen);
    let settings = Settings::builder()
        .strict(StrictSetting::Function(Arc::new(move |code, msg, loc| {
            if code == "symbolNotInFont" {
                assert!(msg.contains("No character metrics"));
                assert!(loc.is_none());
                observed.store(true, std::sync::atomic::Ordering::Relaxed);
                Some(StrictReturn::Bool(false))
            } else {
                Some(StrictReturn::Mode(StrictMode::Error))
            }
        })))
        .build();
    assert!(render_to_string(&ctx, r"x_{\color{blue}\origof}", &settings).is_ok());
    assert!(seen.load(std::sync::atomic::Ordering::Relaxed));
}
#[test]
fn kern_reports_invalid_units_once_and_skips_valid_units() {
    let ctx = KatexContext::default();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let settings = Settings::builder()
        .strict(StrictSetting::Function(Arc::new(move |code, msg, loc| {
            assert_eq!(code, "mathVsTextUnits");
            assert!(msg.contains("supports only mu units"));
            assert!(loc.is_none());
            observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(StrictReturn::Bool(false))
        })))
        .build();
    render_to_string(&ctx, r"x\mkern1mu y\mkern1em z", &settings).unwrap();
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
}
