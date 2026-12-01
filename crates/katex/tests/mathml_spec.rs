#![allow(clippy::non_ascii_literal)]

mod setup;

use katex::types::{Settings, StrictSetting, TrustSetting};
use setup::*;

#[test]
fn mathml_roots_and_adjacent_number_merges() -> TestResult<()> {
    let settings = Settings::default();
    let table = mathml_markup(r"\begin{matrix}1&2\end{matrix}", &settings)?;
    assert!(table.contains("<semantics><mtable "));
    let frac = mathml_markup(r"\frac12", &settings)?;
    assert!(frac.contains("<semantics><mrow><mfrac><mn>1</mn><mn>2</mn></mfrac></mrow>"));
    let line = mathml_markup(r".12^3+45{,}678\not=\text{ab}", &settings)?;
    assert!(line.contains(concat!(
        "<msup><mn>.12</mn><mn>3</mn></msup><mo>+</mo>",
        "<mn>45,678</mn><mo>=\u{0338}</mo><mtext>ab</mtext>"
    )));
    Ok(())
}

#[test]
fn mathml_under_accents_and_text_fonts() -> TestResult<()> {
    let settings = Settings::default();
    for expr in [
        r"\underleftarrow{AB}",
        r"\underrightarrow{AB}",
        r"\utilde{AB}",
    ] {
        let markup = mathml_markup(expr, &settings)?;
        assert!(markup.contains("<munder accentunder=\"true\">"), "{markup}");
    }
    for (expr, expected) in [
        (
            r"\textsf{\text{a}}",
            "<mtext mathvariant=\"sans-serif\">a</mtext>",
        ),
        (
            r"\texttt{\text{a}}",
            "<mtext mathvariant=\"monospace\">a</mtext>",
        ),
        (
            r"\textbf{\text{a}}",
            "<mtext mathvariant=\"bold\">a</mtext>",
        ),
        // Plain \text resets shape, not family or weight, in KaTeX.js.
        (r"\textit{\text{a}}", "<mtext>a</mtext>"),
        (
            r"\textbf{a b}",
            "<mtext mathvariant=\"bold\">a</mtext><mtext>\u{a0}</mtext><mtext mathvariant=\"bold\">b</mtext>",
        ),
        (
            r"\texttt{a b}",
            "<mtext mathvariant=\"monospace\">a</mtext><mtext>\u{a0}</mtext><mtext mathvariant=\"monospace\">b</mtext>",
        ),
        (
            r"\textit{a b}",
            "<mtext mathvariant=\"italic\">a</mtext><mtext>\u{a0}</mtext><mtext mathvariant=\"italic\">b</mtext>",
        ),
    ] {
        let markup = mathml_markup(expr, &settings)?;
        assert!(markup.contains(expected), "{expr}: {markup}");
    }
    Ok(())
}

#[test]
fn named_operators_mathml() -> TestResult<()> {
    for display_mode in [false, true] {
        let settings = Settings::builder().display_mode(display_mode).build();
        for name in ["log", "ln", "sin", "cos", "exp", "lim", "max", "det"] {
            let markup = mathml_markup(&format!(r"\{name} x"), &settings)?;
            assert!(
                markup.contains(&format!("<mi>{name}</mi><mo>\u{2061}</mo>")),
                "{markup}"
            );
        }

        for expr in [r"\log_2 x", r"\sin^2 x", r"\lim_{x\to 0} x"] {
            let markup = mathml_markup(expr, &settings)?;
            assert!(markup.contains("<mrow><mi>"), "{markup}");
            assert!(markup.contains("</mi><mo>\u{2061}</mo></mrow>"), "{markup}");
        }

        let markup = mathml_markup(
            r"D_{KL}(P || Q) = \sum P(x) * \log \frac{P(x)}{Q(x)}",
            &settings,
        )?;
        assert!(markup.contains("<mi>log</mi><mo>\u{2061}</mo>"), "{markup}");
        assert!(markup.contains("<mo>∑</mo>"), "{markup}");
        assert!(!markup.contains(r"<mo>\log</mo>"), "{markup}");
    }
    Ok(())
}

#[test]
fn a_mathml_builder() {
    it("should generate the right types of nodes", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\sin{x}+1\;\text{a}", &settings)?;
        insta::assert_snapshot!("mathml_spec__right_types_of_nodes", markup);
        Ok(())
    });

    it("should concatenate digits into single <mn>", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\sin{\alpha}=0.34=.34^1", &settings)?;
        insta::assert_snapshot!("mathml_spec__concatenate_digits", markup);
        let markup = mathml_markup(r"1{,}000{,}000", &settings)?;
        insta::assert_snapshot!("mathml_spec__concatenate_digits_commas", markup);
        Ok(())
    });

    it("should make prime operators into <mo> nodes", || {
        let settings = Settings::default();
        let markup = mathml_markup("f'", &settings)?;
        insta::assert_snapshot!("mathml_spec__prime_operator", markup);
        Ok(())
    });

    it("should generate <mphantom> nodes for \\phantom", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\phantom{x}", &settings)?;
        insta::assert_snapshot!("mathml_spec__phantom", markup);
        Ok(())
    });

    it("should use <munderover> for large operators", || {
        let mut settings = Settings::default();
        settings.display_mode = true;
        let markup = mathml_markup(r"\displaystyle\sum_a^b", &settings)?;
        insta::assert_snapshot!("mathml_spec__munderover_large_operators", markup);
        Ok(())
    });

    it("should use <msupsub> for integrals", || {
        let mut settings = Settings::default();
        settings.display_mode = true;
        let markup = mathml_markup(
            r"\displaystyle\int_a^b + \oiint_a^b + \oiiint_a^b",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__msupsub_integrals", markup);
        Ok(())
    });

    it("should use <msupsub> for regular operators", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\textstyle\sum_a^b", &settings)?;
        insta::assert_snapshot!("mathml_spec__msupsub_regular_operators", markup);
        Ok(())
    });

    it(
        "should output \\limsup_{x \\rightarrow \\infty} correctly in \\textstyle",
        || {
            let settings = Settings::default();
            let markup = mathml_markup(r"\limsup_{x \rightarrow \infty}", &settings)?;
            insta::assert_snapshot!("mathml_spec__limsup_textstyle", markup);
            Ok(())
        },
    );

    it(
        "should output \\limsup_{x \\rightarrow \\infty} in displaymode correctly",
        || {
            let settings = Settings::builder().display_mode(true).build();
            let markup = mathml_markup(r"\limsup_{x \rightarrow \infty}", &settings)?;
            insta::assert_snapshot!("mathml_spec__limsup_displaymode", markup);
            Ok(())
        },
    );

    it("should use <mpadded> for raisebox", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\raisebox{0.25em}{b}", &settings)?;
        insta::assert_snapshot!("mathml_spec__raisebox", markup);
        Ok(())
    });

    it("should size delimiters correctly", || {
        let settings = Settings::default();
        let markup = mathml_markup(
            r"(M) \big(M\big) \Big(M\Big) \bigg(M\bigg) \Bigg(M\Bigg)",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__sized_delimiters", markup);
        Ok(())
    });

    it("should use <menclose> for colorbox", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\colorbox{red}{b}", &settings)?;
        insta::assert_snapshot!("mathml_spec__menclose_colorbox", markup);
        Ok(())
    });

    it("should build the CD environment properly", || {
        let settings = Settings::builder()
            .display_mode(true)
            .strict(StrictSetting::Bool(false))
            .build();
        let markup = mathml_markup(
            r"\begin{CD} A @>a>> B\\ @VVbV @VVcV\\ C @>d>> D \end{CD}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__cd_environment", markup);
        Ok(())
    });

    it("should set href attribute for href appropriately", || {
        let settings = Settings::builder().trust(TrustSetting::Bool(true)).build();
        let markup = mathml_markup(r"\href{http://example.org}{\alpha}", &settings)?;
        insta::assert_snapshot!("mathml_spec__href_trusted", markup);

        let default_settings = Settings::default();
        let _ = mathml_markup(
            r"p \Vdash \beta \href{http://example.org}{+ \alpha} \times \gamma",
            &default_settings,
        )?;
        Ok(())
    });

    it("should render mathchoice as if there was nothing", || {
        let settings = Settings::default();
        let markup = mathml_markup(
            r"\displaystyle\mathchoice{\sum_{k = 0}^{\infty} x^k}{T}{S}{SS}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__mathchoice_display", markup);
        let markup = mathml_markup(
            r"\mathchoice{D}{\sum_{k = 0}^{\infty} x^k}{S}{SS}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__mathchoice_inline", markup);
        let markup = mathml_markup(
            r"x_{\mathchoice{D}{T}{\sum_{k = 0}^{\infty} x^k}{SS}}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__mathchoice_subscript", markup);
        let markup = mathml_markup(
            r"x_{y_{\mathchoice{D}{T}{S}{\sum_{k = 0}^{\infty} x^k}}}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__mathchoice_nested", markup);
        Ok(())
    });

    it(
        "should render boldsymbol with the correct mathvariants",
        || {
            let settings = Settings::default();
            let markup = mathml_markup(r"\boldsymbol{Ax2k\omega\Omega\imath+}", &settings)?;
            insta::assert_snapshot!("mathml_spec__boldsymbol_mathvariants", markup);
            Ok(())
        },
    );

    it(
        "accents turn into <mover accent=\"true\"> in MathML",
        || {
            let settings = Settings::builder()
                .strict(StrictSetting::Bool(false))
                .build();
            let markup = mathml_markup("über fiancée", &settings)?;
            insta::assert_snapshot!("mathml_spec__accent_mover", markup);
            Ok(())
        },
    );

    it("tags use <mlabeledtr>", || {
        let settings = Settings::builder().display_mode(true).build();
        let markup = mathml_markup(r"\tag{hi} x+y^2", &settings)?;
        insta::assert_snapshot!("mathml_spec__tag_mlabeledtr", markup);
        Ok(())
    });

    it("normal spaces render normally", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\kern1em\kern1ex", &settings)?;
        insta::assert_snapshot!("mathml_spec__normal_spaces", markup);
        Ok(())
    });

    it("special spaces render specially", || {
        let settings = Settings::default();
        let markup = mathml_markup(
            r"\,\thinspace\:\>\medspace\;\thickspace\!\negthinspace\negmedspace\negthickspace\mkern1mu\mkern3mu\mkern4mu\mkern5mu\mkern-1mu\mkern-3mu\mkern-4mu\mkern-5mu",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__special_spaces", markup);
        Ok(())
    });

    it("ligatures render properly", || {
        let settings = Settings::default();
        let markup = mathml_markup(
            r"\text{```Hi----'''}`--\texttt{```Hi----'''}`\text{\tt ```Hi----'''}`",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__ligatures", markup);
        Ok(())
    });

    it("\\text fonts become mathvariant", || {
        let settings = Settings::default();
        let markup = mathml_markup(
            r"\text{roman\textit{italic\textbf{bold italic}}\textbf{bold}\textsf{ss\textit{italic\textbf{bold italic}}\textbf{bold}}\texttt{tt\textit{italic\textbf{bold italic}}\textbf{bold}}}",
            &settings,
        )?;
        insta::assert_snapshot!("mathml_spec__text_fonts_mathvariant", markup);
        Ok(())
    });

    it("\\html@mathml makes clean symbols", || {
        let settings = Settings::default();
        let markup = mathml_markup(r"\copyright\neq\notin\u2258\KaTeX", &settings)?;
        insta::assert_snapshot!("mathml_spec__htmlmathml_clean_symbols", markup);
        Ok(())
    });
}
