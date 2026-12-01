//! Exercise spacing before line breaking introduces its `katex-base` spans.
use katex::{
    KatexContext, Settings,
    build_html::{GroupType, build_expression},
    dom_tree::HtmlDomNode,
    options::Options,
    parse,
    types::{CssProperty, StrictMode, StrictSetting, TrustSetting},
};

#[test]
fn root_bases_keep_nobreak_glue_and_leave_newlines_outside() {
    let ctx = KatexContext::default();
    let tree = parse(&ctx, r"a+\nobreak b\\c+d", &Settings::default()).unwrap();
    let HtmlDomNode::DomSpan(html) =
        katex::build_html::build_html(&ctx, &tree, &Options::default()).unwrap()
    else {
        panic!("expected katex-html");
    };
    let lines: Vec<String> = html
        .children
        .iter()
        .map(|node| {
            if node.has_class("katex-newline") {
                return "BR".to_owned();
            }
            let HtmlDomNode::DomSpan(base) = node else {
                panic!("expected base")
            };
            assert!(base.classes.contains("katex-base"));
            assert!(base.children[0].has_class("katex-strut"));
            base.children
                .iter()
                .filter_map(|n| match n {
                    HtmlDomNode::Symbol(s) => Some(s.text.as_str()),
                    _ => None,
                })
                .collect()
        })
        .collect();
    assert_eq!(lines, ["a+b", "BR", "c+", "d"]);
}

// Preserve the parent of every glue node as well as its width. Checking only
// the flattened text would miss glue that wrongly becomes part of a link.
fn shape(nodes: &[HtmlDomNode]) -> String {
    nodes
        .iter()
        .map(|node| match node {
            HtmlDomNode::Symbol(s) => format!("{}:{}", s.classes.first().unwrap(), s.text),
            HtmlDomNode::DomSpan(s) if s.classes.contains("katex-newline") => "BR".into(),
            HtmlDomNode::DomSpan(s) if s.classes.contains("mspace") => {
                s.style.get(CssProperty::MarginRight).unwrap().to_owned()
            }
            HtmlDomNode::DomSpan(s) if s.classes.contains("enclosing") => {
                format!("class[{}]", shape(&s.children))
            }
            HtmlDomNode::DomSpan(s) if s.classes.contains("mord") => {
                format!("group[{}]", shape(&s.children))
            }
            HtmlDomNode::Anchor(a) => format!("link[{}]", shape(&a.children)),
            _ => panic!("unexpected spacing test node: {node:?}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn check_spacing(cases: &[(&str, &str)]) {
    let ctx = KatexContext::default();
    let settings = Settings::builder()
        .trust(TrustSetting::Bool(true))
        .strict(StrictSetting::Mode(StrictMode::Ignore))
        .build();
    for &(expr, expected) in cases {
        let tree = parse(&ctx, expr, &settings).unwrap();
        let nodes = build_expression(
            &ctx,
            &tree,
            &Options::default(),
            GroupType::Root,
            (None, None),
        )
        .unwrap();
        assert_eq!(shape(&nodes), expected, "{expr}");
    }
}

#[test]
fn explicit_spaces_set_the_insertion_point_but_are_not_atoms() {
    check_spacing(&[
        (r"a\,=b", "mord:a 0.1667em 0.2778em mrel:= 0.2778em mord:b"),
        (
            r"a\href{https://x}{\htmlClass{c}{+\,}}b",
            "mord:a 0.2222em link[class[mbin:+ 0.1667em 0.2222em]] mord:b",
        ),
        (
            r"a\href{https://x}{\,}=b",
            "mord:a link[0.1667em 0.2778em] mrel:= 0.2778em mord:b",
        ),
    ]);
}

#[test]
fn empty_wrapper_does_not_steal_glue_from_the_preceding_atom() {
    check_spacing(&[
        (
            r"\href{https://x}{a}\htmlClass{c}{}+\,b",
            "link[mord:a 0.2222em] class[] mbin:+ 0.1667em 0.2222em mord:b",
        ),
        (
            "a+{}+b",
            "mord:a 0.2222em mbin:+ 0.2222em group[] 0.2222em mbin:+ 0.2222em mord:b",
        ),
        (
            r"a+\htmlClass{c}{}+b",
            "mord:a 0.2222em mbin:+ 0.2222em class[] mord:+ mord:b",
        ),
    ]);
}

#[test]
fn bin_cancellation_crosses_wrappers_and_respects_line_boundaries() {
    check_spacing(&[
        (
            r"a\href{https://x}{b+}\,=c",
            "mord:a link[mord:b mord:+] 0.1667em 0.2778em mrel:= 0.2778em mord:c",
        ),
        (r"a+\\+b", "mord:a 0.2222em mbin:+ BR mord:+ mord:b"),
        (
            r"{a+\\+b}",
            "group[mord:a 0.2222em mbin:+ BR 0.2222em mord:+ mord:b]",
        ),
        (
            r"(+x)+y+",
            "mopen:( mord:+ mord:x mclose:) 0.2222em mbin:+ 0.2222em mord:y mord:+",
        ),
    ]);
}
