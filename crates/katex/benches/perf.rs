extern crate alloc;

use alloc::rc::Rc;
use alloc::sync::Arc;
use std::error::Error;
use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use katex::macro_expander::MacroExpander;
use katex::types::Mode;
use katex::{KatexContext, Settings, parse, render_to_string};

#[path = "support.rs"]
mod support;

use support::{CaseDefinition, build_settings, load_case_definitions};

struct PreparedCase {
    name: &'static str,
    tex: Arc<str>,
    settings: Rc<Settings>,
}

fn load_cases() -> Result<Vec<PreparedCase>, Box<dyn Error>> {
    let cases = load_case_definitions()?;

    cases
        .into_iter()
        .map(
            |CaseDefinition {
                 name,
                 tex,
                 display_mode,
                 macros,
             }| {
                Ok(PreparedCase {
                    name,
                    tex,
                    settings: Rc::new(build_settings(display_mode, &macros)),
                })
            },
        )
        .collect()
}

fn bench_rendering(c: &mut Criterion) {
    let ctx = Arc::new(KatexContext::default());
    let cases = load_cases().expect("failed to load KaTeX screenshotter cases");

    let mut group = c.benchmark_group("katex_render");
    for PreparedCase {
        name,
        tex,
        settings,
    } in cases
    {
        let ctx = Arc::clone(&ctx);
        let tex_for_case = Arc::clone(&tex);
        let settings_for_case = Rc::clone(&settings);

        render_to_string(
            ctx.as_ref(),
            tex_for_case.as_ref(),
            settings_for_case.as_ref(),
        )
        .unwrap_or_else(|err| panic!("failed to prime benchmark {name}: {err}"));

        group.bench_function(name, move |b| {
            let ctx = Arc::clone(&ctx);
            let tex = Arc::clone(&tex);
            let settings = Rc::clone(&settings);

            b.iter(|| {
                black_box(
                    render_to_string(ctx.as_ref(), black_box(tex.as_ref()), settings.as_ref())
                        .unwrap_or_else(|err| panic!("benchmark {name} failed: {err}")),
                );
            });
        });
    }

    group.finish();
}

fn bench_arguments_and_layout(c: &mut Criterion) {
    let ctx = KatexContext::default();
    let settings = Settings::default();
    let mut parse_group = c.benchmark_group("argument_parse");
    let nested = (0..8).fold("x+y".repeat(16), |body, _| format!(r"\frac{{{body}}}{{2}}"));
    let repeated = format!(r"\def\row#1{{{}}}\row{{{}}}", ["#1"; 24].join("+"), "a+b+c");
    for (name, tex) in [
        ("short", r"\frac{x}{2}"),
        ("nested", &nested),
        ("substitution", &repeated),
    ] {
        parse_group.bench_function(name, |b| {
            b.iter(|| black_box(parse(&ctx, black_box(tex), &settings).unwrap()));
        });
    }
    parse_group.finish();

    // The first scan reads from the lexer. Time only scans of groups that
    // are already on the token stack, not lexing, AST construction or drop.
    let tex = format!(
        "{}{}{}",
        "{".repeat(8),
        ["x+y"; 32].join("+"),
        "}".repeat(8)
    );
    c.bench_function("argument_scan/stacked", |b| {
        b.iter_batched_ref(
            || {
                let mut g = MacroExpander::new(&tex, &settings, Mode::Math, &ctx);
                g.scan_argument(false).unwrap();
                g
            },
            |g| {
                for _ in 1..8 {
                    black_box(g.scan_argument(false).unwrap());
                }
            },
            // Each expander exclusively borrows the settings' macro namespace.
            BatchSize::PerIteration,
        );
    });

    let mut layout = c.benchmark_group("spaced_render");
    for terms in [16, 128, 512] {
        let tex = vec!["a"; terms].join("+");
        layout.bench_function(terms.to_string(), |b| {
            b.iter(|| black_box(render_to_string(&ctx, black_box(&tex), &settings).unwrap()));
        });
    }
    layout.finish();
}

criterion_group!(benches, bench_rendering, bench_arguments_and_layout);
criterion_main!(benches);
