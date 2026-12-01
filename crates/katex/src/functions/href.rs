//! Href function implementations for KaTeX Rust
//!
//! This module handles hyperlink functions in mathematical expressions,
//! migrated from KaTeX's href.js.

use crate::build_common::make_anchor;
use crate::define_function::{FunctionDefSpec, FunctionPropSpec, ord_argument_owned};
use crate::dom_tree::HtmlDomNode;
use crate::mathml_tree::{MathDomNode, MathNode, MathNodeType};
use crate::options::Options;
use crate::parser::parse_node::{
    AnyParseNode, NodeType, ParseNodeHref, ParseNodeText, ParseNodeTextOrd,
};
use crate::types::{ArgType, ParseError, ParseErrorKind, TokenText, TrustContext};
use crate::{build_html, build_mathml};

/// Registers href functions in the KaTeX context
pub fn define_href(ctx: &mut crate::KatexContext) {
    // \href command - creates hyperlink with custom text
    ctx.define_function(FunctionDefSpec {
        node_type: Some(NodeType::Href),
        names: &["\\href"],
        props: FunctionPropSpec {
            num_args: 2,
            arg_types: Some(vec![ArgType::Url, ArgType::Original]),
            allowed_in_text: true,
            ..Default::default()
        },
        handler: Some(|context, mut args, _opt_args| {
            let url_node = &args[0];

            // Extract URL from the url node
            let href = match url_node {
                AnyParseNode::Url(url_node) => url_node.url.clone(),
                _ => {
                    return Err(ParseError::new(ParseErrorKind::ArgumentMustBeUrl {
                        context: "First argument",
                    }));
                }
            };

            let mut trust_ctx = TrustContext {
                command: "\\href".to_owned(),
                url: Some(href.clone()),
                ..Default::default()
            };

            // Check trust settings
            if !context.parser.settings.is_trusted(&mut trust_ctx) {
                return Ok(context.parser.format_unsupported_cmd("\\href").into());
            }

            Ok(AnyParseNode::Href(ParseNodeHref {
                mode: context.parser.mode,
                loc: context.loc(),
                href,
                body: ord_argument_owned(args.swap_remove(1)),
            }))
        }),
        html_builder: Some(html_builder),
        mathml_builder: Some(mathml_builder),
    });

    // \url command - creates hyperlink from URL text
    ctx.define_function(FunctionDefSpec {
        node_type: Some(NodeType::Href),
        names: &["\\url"],
        props: FunctionPropSpec {
            num_args: 1,
            arg_types: Some(vec![ArgType::Url]),
            allowed_in_text: true,
            ..Default::default()
        },
        handler: Some(|context, args, _opt_args| {
            let url_node = &args[0];

            // Extract URL from the url node
            let href = match url_node {
                AnyParseNode::Url(url_node) => url_node.url.clone(),
                _ => {
                    return Err(ParseError::new(ParseErrorKind::ArgumentMustBeUrl {
                        context: "Argument",
                    }));
                }
            };

            let mut trust_ctx = TrustContext {
                command: "\\url".to_owned(),
                url: Some(href.clone()),
                ..Default::default()
            };

            // Check trust settings
            if !context.parser.settings.is_trusted(&mut trust_ctx) {
                return Ok(context.parser.format_unsupported_cmd("\\url").into());
            }

            // Process URL characters, replacing ~ with \textasciitilde
            let mut chars = Vec::new();
            for ch in href.chars() {
                if ch == '~' {
                    // Create \textasciitilde node
                    chars.push(AnyParseNode::Text(ParseNodeText {
                        mode: context.parser.mode,
                        loc: context.loc(),
                        body: vec![AnyParseNode::TextOrd(ParseNodeTextOrd {
                            mode: context.parser.mode,
                            loc: context.loc(),
                            text: TokenText::from("\\textasciitilde"),
                        })],
                        font: None,
                    }));
                } else {
                    chars.push(AnyParseNode::TextOrd(ParseNodeTextOrd {
                        mode: context.parser.mode,
                        loc: context.loc(),
                        text: TokenText::from(ch.to_string()),
                    }));
                }
            }

            // Create text node with monospace font
            let body = AnyParseNode::Text(ParseNodeText {
                mode: context.parser.mode,
                loc: context.loc(),
                body: chars,
                font: Some("\\texttt".to_owned()),
            });

            Ok(AnyParseNode::Href(ParseNodeHref {
                mode: context.parser.mode,
                loc: context.loc(),
                href,
                body: vec![body],
            }))
        }),
        html_builder: Some(html_builder),
        mathml_builder: Some(mathml_builder),
    });
}

/// HTML builder for href nodes
fn html_builder(
    node: &AnyParseNode,
    options: &Options,
    ctx: &crate::KatexContext,
) -> Result<HtmlDomNode, ParseError> {
    let AnyParseNode::Href(href_node) = node else {
        return Err(ParseError::new(ParseErrorKind::ExpectedNode {
            node: NodeType::Href,
        }));
    };

    let body_elements = build_html::build_expression(
        ctx,
        &href_node.body,
        options,
        build_html::GroupType::False,
        (None, None),
    )?;

    // Create anchor element
    Ok(make_anchor(&href_node.href, vec![], body_elements, options).into())
}

/// MathML builder for href nodes
fn mathml_builder(
    node: &AnyParseNode,
    options: &Options,
    ctx: &crate::KatexContext,
) -> Result<MathDomNode, ParseError> {
    let AnyParseNode::Href(href_node) = node else {
        return Err(ParseError::new(ParseErrorKind::ExpectedNode {
            node: NodeType::Href,
        }));
    };

    let body = build_mathml::build_expression_row(ctx, &href_node.body, options, None)?;
    let mut math = match body {
        MathDomNode::Math(node) => node,
        other => MathNode::with_children(MathNodeType::Mrow, vec![other]),
    };
    math.set_attribute("href", &href_node.href);
    Ok(MathDomNode::Math(math))
}
