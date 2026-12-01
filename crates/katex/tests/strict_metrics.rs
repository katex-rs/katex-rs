use std::sync::Arc;

use katex::types::{OutputFormat, ParseErrorKind};
use katex::{KatexContext, Settings, StrictMode, StrictReturn, StrictSetting, render_to_string};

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
