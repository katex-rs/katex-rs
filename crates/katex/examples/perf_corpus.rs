//! Untimed differential rendering of JSON fixtures supplied on stdin.
use std::io::{self, Read};

use katex::macros::MacroDefinition;
use katex::types::{StrictMode, StrictSetting, TrustSetting};
use katex::{KatexContext, Settings, render_to_string};
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let cases: Vec<Value> = serde_json::from_str(&input)?;
    let ctx = KatexContext::default();
    let mut results = Vec::new();
    for case in cases {
        let settings = Settings::builder()
            .display_mode(case["displayMode"].as_bool().unwrap_or(false))
            .trust(TrustSetting::Bool(true))
            .strict(StrictSetting::Mode(StrictMode::Ignore))
            .build();
        if let Some(macros) = case["macros"].as_object() {
            for (name, value) in macros {
                if let Some(value) = value.as_str() {
                    settings
                        .macros
                        .borrow_mut()
                        .insert(name.clone(), MacroDefinition::String(value.to_owned()));
                }
            }
        }
        let expression = case["expression"].as_str().ok_or("missing expression")?;
        let result = match render_to_string(&ctx, expression, &settings) {
            Ok(html) => json!({"html": html}),
            Err(error) => json!({"error": error.to_string()}),
        };
        results.push(json!({"input": case, "result": result}));
    }
    println!("{}", serde_json::to_string(&results)?);
    Ok(())
}
