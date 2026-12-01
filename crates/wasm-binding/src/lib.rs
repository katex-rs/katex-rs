#![cfg(target_arch = "wasm32")]

//! WebAssembly bindings that expose a KaTeX-compatible JavaScript API.
//!
//! The real KaTeX package for Node.js exports two primary entry points –
//! `render` and `renderToString` – as plain JavaScript functions that accept a
//! KaTeX-style options object. Consumers expect to be able to call these
//! functions directly without constructing intermediate Rust objects. The
//! previous bindings exported thin wrappers around [`katex::types::Settings`],
//! which made the WASM build awkward to use and required a bespoke shim in the
//! screenshotter tests.
//!
//! This crate mirrors the Node.js surface. Options are accepted as plain
//! JavaScript objects, `ParseError`s are thrown just like in KaTeX.js, and the
//! exported names match the canonical camelCase spellings. This allows the
//! generated `pkg/katex.js` bundle to be dropped into existing KaTeX tooling –
//! including the upstream screenshotter – without additional glue code.

use std::{cell::RefCell, rc::Rc, sync::OnceLock};

use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::*;

use katex::ParseError;
use katex::context::KatexContext;
use katex::core;
use katex::macro_expander::MacroMap;
use katex::macros::MacroDefinition;
use katex::types::{
    ErrorLocationProvider, OutputFormat, Settings, StrictMode, StrictSetting, TrustSetting,
};

/// Cached global [`KatexContext`].
fn get_context() -> &'static KatexContext {
    static CONTEXT: OnceLock<KatexContext> = OnceLock::new();
    CONTEXT.get_or_init(KatexContext::default)
}

/// Each invocation owns its callback and exception slot, including reentrant
/// renders. No JS exception crosses a live Rust stack frame.
struct JsSettings {
    settings: Settings,
    exception: Option<Rc<RefCell<Option<JsValue>>>>,
}

impl JsSettings {
    fn run<T>(
        &self,
        render: impl FnOnce(&Settings) -> Result<T, ParseError>,
    ) -> Result<T, JsValue> {
        let result = render(&self.settings);
        if let Some(error) = self.exception.as_ref().and_then(|slot| slot.take()) {
            Err(error)
        } else {
            result.map_err(map_parse_error)
        }
    }
}

fn strict_token(token: Option<&dyn ErrorLocationProvider>) -> Result<JsValue, JsValue> {
    let Some(loc) = token.and_then(ErrorLocationProvider::loc) else {
        return Ok(JsValue::UNDEFINED);
    };
    let input = loc.input();
    let (Some(prefix), Some(text)) = (input.get(..loc.start()), input.get(loc.start()..loc.end()))
    else {
        return Ok(JsValue::UNDEFINED);
    };
    // SourceLocation uses UTF-8 offsets; JavaScript indexes UTF-16 code units.
    let start = prefix.encode_utf16().count();
    let lexer = Object::new();
    Reflect::set(&lexer, &"input".into(), &input.into())?;
    let location = Object::new();
    Reflect::set(&location, &"lexer".into(), &lexer)?;
    Reflect::set(&location, &"start".into(), &(start as f64).into())?;
    Reflect::set(
        &location,
        &"end".into(),
        &((start + text.encode_utf16().count()) as f64).into(),
    )?;
    let token = Object::new();
    Reflect::set(&token, &"loc".into(), &location)?;
    Reflect::set(&token, &"text".into(), &text.into())?;
    Ok(token.into())
}

fn strict_mode(value: &JsValue) -> StrictMode {
    match value.as_bool() {
        Some(true) => StrictMode::Error,
        Some(false) => StrictMode::Ignore,
        None => match value.as_string().as_deref() {
            Some("error") => StrictMode::Error,
            Some("ignore") => StrictMode::Ignore,
            _ => StrictMode::Warn,
        },
    }
}

fn js_error(message: &str) -> JsValue {
    JsValue::from_str(message)
}

fn parse_js_bool(value: &JsValue, key: &str) -> Result<bool, JsValue> {
    value
        .as_bool()
        .ok_or_else(|| js_error(&format!("option '{key}' must be a boolean")))
}

fn parse_js_number(value: &JsValue, key: &str) -> Result<f64, JsValue> {
    value
        .as_f64()
        .ok_or_else(|| js_error(&format!("option '{key}' must be a number")))
}

fn parse_js_string(value: &JsValue, key: &str) -> Result<String, JsValue> {
    value
        .as_string()
        .ok_or_else(|| js_error(&format!("option '{key}' must be a string")))
}

fn own_option(obj: &Object, key: &JsValue, name: &str) -> Result<Option<JsValue>, JsValue> {
    if !Object::has_own(obj, key) {
        return Ok(None);
    }
    let value =
        Reflect::get(obj, key).map_err(|_| js_error(&format!("failed to read option '{name}'")))?;
    Ok((!value.is_null_or_undefined()).then_some(value))
}

fn parse_js_options(options: JsValue) -> Result<JsSettings, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(JsSettings {
            settings: Settings::default(),
            exception: None,
        });
    }

    if !options.is_object() {
        return Err(js_error("options must be a plain object"));
    }

    let obj: Object = options.into();
    // Cache the property names, not the options: accessors and mutable
    // option/macro objects must still be read afresh on every render.
    macro_rules! option {
        ($name:literal) => {{
            thread_local! { static KEY: JsValue = JsValue::from_str($name); }
            KEY.with(|key| own_option(&obj, key, $name))?
        }};
        ($name:literal, $parse:ident) => {
            option!($name).map(|v| $parse(&v, $name)).transpose()?
        };
    }

    let mut settings = Settings::default();
    let mut exception = None;

    if let Some(display_mode) = option!("displayMode", parse_js_bool) {
        settings.display_mode = display_mode;
    } else if let Some(display) = option!("display", parse_js_bool) {
        settings.display_mode = display;
    }

    match (
        option!("throwOnError", parse_js_bool),
        option!("noThrow", parse_js_bool),
    ) {
        (Some(throw_on_error), _) => settings.throw_on_error = throw_on_error,
        (None, Some(no_throw)) => settings.throw_on_error = !no_throw,
        (None, None) => {}
    }

    if let Some(color) = option!("errorColor", parse_js_string) {
        settings.error_color = color;
    }

    if let Some(color) = option!("color", parse_js_string) {
        settings.color = Some(color);
    }

    if let Some(leqno) = option!("leqno", parse_js_bool) {
        settings.leqno = leqno;
    }
    if let Some(fleqn) = option!("fleqn", parse_js_bool) {
        settings.fleqn = fleqn;
    }
    if let Some(color_is_text_color) = option!("colorIsTextColor", parse_js_bool) {
        settings.color_is_text_color = color_is_text_color;
    }
    if let Some(global_group) = option!("globalGroup", parse_js_bool) {
        settings.global_group = global_group;
    }

    if let Some(min_rule_thickness) = option!("minRuleThickness", parse_js_number) {
        if !(min_rule_thickness.is_finite() && min_rule_thickness >= 0.0) {
            return Err(js_error(
                "option 'minRuleThickness' must be a non-negative finite number",
            ));
        }
        settings.min_rule_thickness = min_rule_thickness;
    }

    if let Some(size_multiplier) = option!("sizeMultiplier", parse_js_number) {
        if !(size_multiplier.is_finite() && size_multiplier >= 0.0) {
            return Err(js_error(
                "option 'sizeMultiplier' must be a non-negative finite number",
            ));
        }
        settings.size_multiplier = size_multiplier;
    }

    if let Some(max_size) = option!("maxSize", parse_js_number) {
        if !(max_size.is_finite() && max_size >= 0.0) {
            return Err(js_error(
                "option 'maxSize' must be a non-negative finite number",
            ));
        }
        settings.max_size = max_size;
    }

    if let Some(max_expand) = option!("maxExpand", parse_js_number) {
        if !(max_expand.is_finite() && max_expand >= 0.0) {
            return Err(js_error(
                "option 'maxExpand' must be a finite non-negative integer",
            ));
        }
        if max_expand.fract() != 0.0 {
            return Err(js_error("option 'maxExpand' must be an integer"));
        }
        settings.max_expand = max_expand as usize;
    }

    if let Some(strict_value) = option!("strict") {
        if let Some(strict_bool) = strict_value.as_bool() {
            settings.strict = StrictSetting::Bool(strict_bool);
        } else if let Some(strict_string) = strict_value.as_string() {
            let strict_mode = match strict_string.as_str() {
                s if s.eq_ignore_ascii_case("ignore") => StrictMode::Ignore,
                s if s.eq_ignore_ascii_case("warn") => StrictMode::Warn,
                s if s.eq_ignore_ascii_case("error") => StrictMode::Error,
                other => {
                    let other = other.to_lowercase();
                    return Err(js_error(&format!(
                        "option 'strict' string not recognized: '{other}'; expected 'ignore' | 'warn' | 'error'",
                    )));
                }
            };
            settings.strict = StrictSetting::Mode(strict_mode);
        } else if let Some(callback) = strict_value.dyn_ref::<Function>() {
            let callback = callback.clone();
            let pending = Rc::new(RefCell::new(None));
            exception = Some(Rc::clone(&pending));
            settings.strict =
                StrictSetting::WebFunction(Rc::new(move |code, message, token, report| {
                    if pending.borrow().is_some() {
                        return StrictMode::Error;
                    }
                    let result = strict_token(token).and_then(|token| {
                        callback.call3(&JsValue::UNDEFINED, &code.into(), &message.into(), &token)
                    });
                    match result {
                        Ok(value) => strict_mode(&value),
                        Err(error) => {
                            if report {
                                pending.replace(Some(error));
                            }
                            StrictMode::Error
                        }
                    }
                }));
        } else {
            return Err(js_error(
                "option 'strict' must be a function, a boolean, or one of: 'ignore' | 'warn' | 'error'",
            ));
        }
    }

    if let Some(trust_value) = option!("trust") {
        if let Some(trust_bool) = trust_value.as_bool() {
            settings.trust = TrustSetting::Bool(trust_bool);
        } else {
            return Err(js_error("option 'trust' currently supports only boolean"));
        }
    }

    if let Some(output) = option!("output", parse_js_string) {
        settings.output = match output.as_str() {
            s if s.eq_ignore_ascii_case("html") => OutputFormat::Html,
            s if s.eq_ignore_ascii_case("mathml") => OutputFormat::Mathml,
            s if s.eq_ignore_ascii_case("htmlAndMathml") => OutputFormat::HtmlAndMathml,
            other => {
                let other = other.to_lowercase();
                return Err(js_error(&format!(
                    "option 'output' must be one of 'html', 'mathml', 'htmlAndMathml'; received '{other}'",
                )));
            }
        };
    }

    if let Some(macros_value) = option!("macros") {
        if Array::is_array(&macros_value) {
            return Err(js_error(
                "option 'macros' must be a plain object, not an array",
            ));
        }
        if !macros_value.is_object() {
            return Err(js_error("option 'macros' must be a plain object"));
        }

        let macros_obj: Object = macros_value.into();
        let keys = Object::keys(&macros_obj);
        let mut macros = MacroMap::default();
        for key in keys.iter() {
            let Some(name) = key.as_string() else {
                return Err(js_error("macros keys must be strings"));
            };
            let value = Reflect::get(&macros_obj, &key)
                .map_err(|_| js_error(&format!("failed to read macros['{name}']")))?;
            let Some(expansion) = value.as_string() else {
                return Err(js_error(&format!("macros['{name}'] must be a string")));
            };
            macros.insert(name, MacroDefinition::String(expansion));
        }
        *settings.macros.borrow_mut() = macros;
    }

    Ok(JsSettings {
        settings,
        exception,
    })
}

fn map_parse_error(error: ParseError) -> JsValue {
    JsValue::from(error)
}

fn element_from_js(element: JsValue) -> Result<web_sys::Element, JsValue> {
    if element.is_null() || element.is_undefined() {
        return Err(js_error("katex.render: element is required"));
    }

    element
        .dyn_into::<web_sys::Element>()
        .map_err(|_| js_error("katex.render: element must be a DOM Element"))
}

/// Exported as `katex.render`.
#[wasm_bindgen(js_name = render)]
pub fn render(tex: &str, element: JsValue, options: JsValue) -> Result<(), JsValue> {
    let element = element_from_js(element)?;
    let parsed = parse_js_options(options)?;
    let node: web_sys::Node = element.unchecked_into();
    parsed.run(|settings| core::render(get_context(), tex, &node, settings))
}

/// Exported as `katex.renderToString`.
#[wasm_bindgen(js_name = renderToString)]
pub fn render_to_string(tex: &str, options: JsValue) -> Result<String, JsValue> {
    let parsed = parse_js_options(options)?;
    parsed.run(|settings| core::render_to_string(get_context(), tex, settings))
}

/// Exported as `katex.renderToHTML`.
#[wasm_bindgen(js_name = renderToHTML)]
pub fn render_to_html(tex: &str, options: JsValue) -> Result<String, JsValue> {
    let mut parsed = parse_js_options(options)?;
    parsed.settings.output = OutputFormat::Html;
    parsed.run(|settings| core::render_to_string(get_context(), tex, settings))
}

/// Exported as `katex.renderToMathML`.
#[wasm_bindgen(js_name = renderToMathML)]
pub fn render_to_mathml(tex: &str, options: JsValue) -> Result<String, JsValue> {
    let mut parsed = parse_js_options(options)?;
    parsed.settings.output = OutputFormat::Mathml;
    parsed.run(|settings| core::render_to_string(get_context(), tex, settings))
}

/// Exported as `katex.version`.
#[wasm_bindgen(js_name = version)]
#[must_use]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Hook to install better panic messages in WASM.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}
