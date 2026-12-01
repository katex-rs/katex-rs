//! Horizontal reflection for a text box or a math expression.
use crate::build_common::make_span;
use crate::define_function::{FunctionDefSpec, FunctionPropSpec};
use crate::parser::parse_node::{NodeType, ParseNode, ParseNodeReflectbox};
use crate::types::{ArgType, Mode, ParseErrorKind};
use crate::{KatexContext, build_html, build_mathml};

/// Register the text and math forms with common HTML and MathML builders.
pub fn define_reflectbox(ctx: &mut KatexContext) {
    for (names, argument, allowed_in_text) in [
        (&["\\reflectbox"], ArgType::Hbox, true),
        (&["\\mathreflectbox"], ArgType::Mode(Mode::Math), false),
    ] {
        ctx.define_function(FunctionDefSpec {
            node_type: Some(NodeType::Reflectbox),
            names,
            props: FunctionPropSpec {
                num_args: 1,
                arg_types: Some(vec![argument]),
                allowed_in_text,
                ..Default::default()
            },
            handler: Some(|context, mut args, _opt_args| {
                Ok(ParseNode::Reflectbox(ParseNodeReflectbox {
                    mode: context.parser.mode,
                    loc: context.loc(),
                    body: Box::new(args.remove(0)),
                }))
            }),
            html_builder: Some(|node, options, ctx| {
                let ParseNode::Reflectbox(group) = node else {
                    return Err(ParseErrorKind::ExpectedNode {
                        node: NodeType::Reflectbox,
                    }
                    .into());
                };
                let body = build_html::build_group(ctx, &group.body, options, None)?;
                Ok(make_span(
                    ["mord", "reflectbox"].as_slice(),
                    vec![body],
                    Some(options),
                    None,
                )
                .into())
            }),
            mathml_builder: Some(|node, options, ctx| {
                let ParseNode::Reflectbox(group) = node else {
                    return Err(ParseErrorKind::ExpectedNode {
                        node: NodeType::Reflectbox,
                    }
                    .into());
                };
                build_mathml::build_group(ctx, &group.body, options)
            }),
        });
    }
}
