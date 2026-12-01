//! Build common utilities for KaTeX DOM construction
//!
//! This module provides general functions for constructing DOM tree nodes in
//! KaTeX's math rendering process. It includes utilities for creating symbols
//! and other DOM elements with proper styling and metrics.

use crate::ParseError;
use crate::context::KatexContext;
use crate::dom_tree::{Anchor, DomSpan, HtmlDomFragment, HtmlDomNode, Span, SvgNode, SymbolNode};
use crate::font_metrics::get_character_metrics;
use crate::font_metrics_data::CharacterMetrics;
use crate::namespace::KeyMap;
use crate::options::{FontShape, FontWeight, Options};
use crate::parser::parse_node::AnyParseNode;
use crate::spacing_data::Measurement;
use crate::symbols::{Font, Mode, is_ligature};
use crate::tree::DocumentFragment;
use crate::types::ClassList;
use crate::types::{CssProperty, CssStyle, ParseErrorKind};
use crate::units::make_em;
use crate::wide_character::get_wide_character_font;
use alloc::borrow::Cow;
use bon::bon;
use phf::phf_map;

/// Font mapping for TeX font commands to font names and variants
pub const FONT_MAP: phf::Map<&str, FontMapEntry> = phf_map! {
    "mathbf" => FontMapEntry {
        variant: "bold",
        font_name: "Main-Bold",
    },
    "mathrm" => FontMapEntry {
        variant: "normal",
        font_name: "Main-Regular",
    },
    "textit" => FontMapEntry {
        variant: "italic",
        font_name: "Main-Italic",
    },
    "mathit" => FontMapEntry {
        variant: "italic",
        font_name: "Main-Italic",
    },
    "mathnormal" => FontMapEntry {
        variant: "italic",
        font_name: "Math-Italic",
    },
    "mathbb" => FontMapEntry {
        variant: "double-struck",
        font_name: "AMS-Regular",
    },
    "mathcal" => FontMapEntry {
        variant: "script",
        font_name: "Caligraphic-Regular",
    },
    "mathscr" => FontMapEntry {
        variant: "script",
        font_name: "Script-Regular",
    },
    "mathfrak" => FontMapEntry {
        variant: "fraktur",
        font_name: "Fraktur-Regular",
    },
    "mathsf" => FontMapEntry {
        variant: "sans-serif",
        font_name: "SansSerif-Regular",
    },
    "mathsfit" => FontMapEntry {
        variant: "sans-serif-italic",
        font_name: "SansSerif-Italic",
    },
    "mathtt" => FontMapEntry {
        variant: "monospace",
        font_name: "Typewriter-Regular",
    },
    "boldsymbol" => FontMapEntry {
        variant: "bold-italic",
        font_name: "Math-BoldItalic",
    },
};

/// Font map entry structure
#[derive(Debug, Clone)]
pub struct FontMapEntry {
    /// MathML mathvariant attribute value
    pub variant: &'static str,
    /// Font name for font metrics lookup
    pub font_name: &'static str,
}

/// Result of symbol lookup
#[derive(Debug, Clone)]
pub struct SymbolLookup {
    /// The symbol value (possibly replaced)
    pub value: char,
    /// Character metrics if available
    pub metrics: Option<CharacterMetrics>,
}

/// Element for vertical list
#[derive(Debug, bon::Builder)]
pub struct VListElem {
    /// The HTML DOM node element
    pub elem: HtmlDomNode,
    /// Optional shift amount
    pub shift: Option<f64>,
    /// Optional left margin
    pub margin_left: Option<String>,
    /// Optional right margin
    pub margin_right: Option<String>,
    /// Optional wrapper classes
    pub wrapper_classes: Option<ClassList>,
    /// Optional wrapper style
    pub wrapper_style: Option<CssStyle>,
}

/// Kern element for vertical list
#[derive(Debug, Clone)]
pub struct VListKern {
    /// Size of the kern
    pub size: f64,
}

impl From<f64> for VListKern {
    fn from(size: f64) -> Self {
        Self { size }
    }
}

/// Child element in vertical list (either elem or kern)
#[derive(Debug)]
pub enum VListChild {
    /// Element child
    Elem(Box<VListElem>),
    /// Kern child
    Kern(VListKern),
}

impl From<VListElem> for VListChild {
    fn from(elem: VListElem) -> Self {
        Self::Elem(Box::new(elem))
    }
}

/// Element with shift for individual shift positioning
#[derive(Debug)]
pub struct VListElemAndShift {
    /// The HTML DOM node element
    pub elem: HtmlDomNode,
    /// Shift amount
    pub shift: f64,
    /// Optional left margin
    pub margin_left: Option<String>,
    /// Optional right margin
    pub margin_right: Option<String>,
    /// Optional wrapper classes
    pub wrapper_classes: Option<ClassList>,
    /// Optional wrapper style
    pub wrapper_style: Option<CssStyle>,
}

#[bon]
impl VListElemAndShift {
    /// Creates a new VListElemAndShift
    #[builder]
    pub const fn new(
        /// Element for vertical list
        elem: HtmlDomNode,
        /// Shift amount
        shift: f64,
        /// Optional left margin
        margin_left: Option<String>,
        /// Optional right margin
        margin_right: Option<String>,
        /// Optional wrapper classes
        wrapper_classes: Option<ClassList>,
        /// Optional wrapper style
        wrapper_style: Option<CssStyle>,
    ) -> Self {
        Self {
            elem,
            shift,
            margin_left,
            margin_right,
            wrapper_classes,
            wrapper_style,
        }
    }
}

/// Parameters for make_v_list function
#[derive(Debug)]
pub enum VListParam {
    /// Individual shift positioning
    IndividualShift {
        /// The children elements with individual shifts
        children: Vec<VListElemAndShift>,
    },
    /// Top positioning
    Top {
        /// The position data for top alignment
        position_data: f64,
        /// The child elements
        children: Vec<VListChild>,
    },
    /// Bottom positioning
    Bottom {
        /// The position data for bottom alignment
        position_data: f64,
        /// The child elements
        children: Vec<VListChild>,
    },
    /// Shift positioning
    Shift {
        /// The position data for shift alignment
        position_data: f64,
        /// The child elements
        children: Vec<VListChild>,
    },
    /// First baseline positioning
    FirstBaseline {
        /// The child elements
        children: Vec<VListChild>,
    },
}

/// Result of get_v_list_children_and_depth function
#[derive(Debug)]
pub struct VListChildrenAndDepth {
    /// The processed children
    pub children: Vec<VListChild>,
    /// The calculated depth
    pub depth: f64,
}

/// Compute height, depth, and max_font_size of an element based on its children
fn size_element_from_children_dom(node: &mut DomSpan) {
    let (height, depth, max_font_size) = size_properties(&node.children);

    node.height = height;
    node.depth = depth;
    node.max_font_size = max_font_size;
}

/// Create a span with given classes and options
#[must_use]
pub fn make_span<T: Into<ClassList>>(
    classes: T,
    children: Vec<HtmlDomNode>,
    options: Option<&Options>,
    style: Option<CssStyle>,
) -> DomSpan {
    let classes = classes.into();
    // `Span::builder` offers a flexible construction API but it also ends up
    // allocating intermediate buffers on every invocation. The vast majority of
    // `make_span` calls populate just a handful of fields, so we build the span
    // directly instead of going through the builder. This trims a noticeable
    // amount of per-node work in tight rendering loops.

    let mut node = Span::from_parts(children, classes, style, options);

    // Compute height, depth, and max_font_size from children
    size_element_from_children_dom(&mut node);

    node
}

/// Makes a vertical list by stacking elements and kerns on top of each other
/// with complete KaTeX logic including pstrut creation, table layout, and
/// styling
pub fn make_v_list(params: VListParam, _options: &Options) -> Result<DomSpan, ParseError> {
    let VListChildrenAndDepth { children, depth } = get_v_list_children_and_depth(params)?;

    // Create pstrut: a phantom strut taller than any list item
    // This ensures precise baseline positioning without font ascent/line-height
    // interference
    let mut pstrut_size = 0.0f64;
    let mut element_count = 0;
    for child in &children {
        if let VListChild::Elem(elem) = child {
            element_count += 1;
            pstrut_size = pstrut_size
                .max(elem.elem.max_font_size())
                .max(elem.elem.height());
        }
    }
    pstrut_size += 2.0; // Add buffer for safety
    let mut pstrut_style = CssStyle::default();
    pstrut_style.insert_em(CssProperty::Height, pstrut_size);

    // Process children and calculate positioning
    let mut real_children = Vec::with_capacity(element_count);
    let mut min_pos = depth;
    let mut max_pos = depth;
    let mut curr_pos = depth;

    for child in children {
        match child {
            VListChild::Kern(kern) => {
                curr_pos += kern.size;
            }
            VListChild::Elem(child) => {
                let elem = child.elem;
                let classes = child.wrapper_classes.unwrap_or_default();
                let style = child.wrapper_style.unwrap_or_default();

                let elem_height = elem.height();
                let elem_depth = elem.depth();

                // Create wrapper span with pstrut and element
                let strut_style = if real_children.len() + 1 == element_count {
                    core::mem::take(&mut pstrut_style)
                } else {
                    pstrut_style.clone()
                };
                let pstrut = make_span("pstrut", vec![], None, Some(strut_style));
                let mut child_wrap =
                    make_span(classes, vec![pstrut.into(), elem], None, Some(style));

                // Set top positioning for vertical alignment
                child_wrap
                    .style
                    .insert_em(CssProperty::Top, -pstrut_size - curr_pos - elem_depth);

                // Apply margins if specified
                if let Some(margin_left) = child.margin_left {
                    child_wrap
                        .style
                        .insert(CssProperty::MarginLeft, margin_left);
                }
                if let Some(margin_right) = child.margin_right {
                    child_wrap
                        .style
                        .insert(CssProperty::MarginRight, margin_right);
                }

                real_children.push(child_wrap.into());
                curr_pos += elem_height + elem_depth;
            }
        }
        min_pos = min_pos.min(curr_pos);
        max_pos = max_pos.max(curr_pos);
    }

    // Create the main vlist cell with vertical-align: bottom
    let mut vlist = make_span("vlist", real_children, None, None);
    vlist.style.insert_em(CssProperty::Height, max_pos);

    // Handle depth with multiple rows when needed
    let rows: Vec<HtmlDomNode> = if min_pos < 0.0 {
        // Create depth row with proper height
        let empty_span = make_span(ClassList::Empty, vec![], None, None);
        let mut depth_strut = make_span("vlist", vec![empty_span.into()], None, None);
        depth_strut.style.insert_em(CssProperty::Height, -min_pos);

        // Create top row with zero-width space for Safari compatibility
        let top_strut = make_span(
            "vlist-s",
            vec![HtmlDomNode::Symbol(
                SymbolNode::builder().text("\u{200b}").build(),
            )],
            None,
            None,
        );

        vec![
            make_span("vlist-r", vec![vlist.into(), top_strut.into()], None, None).into(),
            make_span("vlist-r", vec![depth_strut.into()], None, None).into(),
        ]
    } else {
        vec![make_span("vlist-r", vec![vlist.into()], None, None).into()]
    };

    // Add vlist-t2 class if depth row is present
    let vtable_classes = if rows.len() == 2 {
        ClassList::Const(&["vlist-t", "vlist-t2"])
    } else {
        ClassList::Const(&["vlist-t"])
    };

    // Create the table structure with vlist-t class
    let mut vtable = make_span(vtable_classes, rows, None, None);

    // Set final height and depth on the table
    vtable.height = max_pos;
    vtable.depth = -min_pos;

    Ok(vtable)
}

/// Computes the updated children list and the overall depth for vertical lists.
///
/// This helper function for make_v_list makes it easier to enforce type safety
/// by allowing early exits (returns) in the logic.
pub fn get_v_list_children_and_depth(
    params: VListParam,
) -> Result<VListChildrenAndDepth, ParseError> {
    match params {
        VListParam::IndividualShift {
            children: old_children,
        } => {
            let mut iter = old_children.into_iter();
            let Some(first_child) = iter.next() else {
                return Ok(VListChildrenAndDepth {
                    children: Vec::new(),
                    depth: 0.0,
                });
            };

            let VListElemAndShift {
                elem,
                shift,
                margin_left,
                margin_right,
                wrapper_classes,
                wrapper_style,
            } = first_child;

            let elem_height = elem.height();
            let elem_depth = elem.depth();
            let depth = -shift - elem_depth;
            let mut curr_pos = depth;
            let mut prev_height = elem_height;
            let mut prev_depth = elem_depth;

            // Every element after the first adds one intervening kern.
            let mut children = Vec::with_capacity(1 + 2 * iter.len());
            children.push(
                VListElem {
                    elem,
                    shift: Some(shift),
                    margin_left,
                    margin_right,
                    wrapper_classes,
                    wrapper_style,
                }
                .into(),
            );

            // Add in kerns to the list of children to get each element to be
            // shifted to the correct specified shift
            for child in iter {
                let VListElemAndShift {
                    elem,
                    shift,
                    margin_left,
                    margin_right,
                    wrapper_classes,
                    wrapper_style,
                } = child;

                let elem_height = elem.height();
                let elem_depth = elem.depth();
                let diff = -shift - curr_pos - elem_depth;
                let size = diff - (prev_height + prev_depth);

                curr_pos += diff;

                children.push(VListChild::Kern(VListKern { size }));
                children.push(
                    VListElem {
                        elem,
                        shift: Some(shift),
                        margin_left,
                        margin_right,
                        wrapper_classes,
                        wrapper_style,
                    }
                    .into(),
                );

                prev_height = elem_height;
                prev_depth = elem_depth;
            }

            Ok(VListChildrenAndDepth { children, depth })
        }
        VListParam::Top {
            position_data,
            children: vlist_children,
        } => {
            // We always start at the bottom, so calculate the bottom by adding
            // up all the sizes
            let mut bottom = position_data;
            for child in &vlist_children {
                bottom -= match child {
                    VListChild::Kern(kern) => kern.size,
                    VListChild::Elem(elem) => elem.elem.height() + elem.elem.depth(),
                };
            }
            let depth = bottom;
            Ok(VListChildrenAndDepth {
                children: vlist_children,
                depth,
            })
        }
        VListParam::Bottom {
            position_data,
            children: vlist_children,
        } => {
            let depth = -position_data;
            Ok(VListChildrenAndDepth {
                children: vlist_children,
                depth,
            })
        }
        VListParam::Shift {
            position_data,
            children: vlist_children,
        } => {
            // Find the first Elem child to calculate depth
            let first_elem = vlist_children.iter().find_map(|child| {
                if let VListChild::Elem(elem) = child {
                    Some(elem)
                } else {
                    None
                }
            });

            let depth = first_elem
                .map_or_else(|| -position_data, |elem| -elem.elem.depth() - position_data);

            Ok(VListChildrenAndDepth {
                children: vlist_children,
                depth,
            })
        }
        VListParam::FirstBaseline {
            children: vlist_children,
        } => {
            // Find the first Elem child to calculate depth
            let first_elem = vlist_children.iter().find_map(|child| {
                if let VListChild::Elem(elem) = child {
                    Some(elem)
                } else {
                    None
                }
            });

            let depth = first_elem.map_or(0.0, |elem| -elem.elem.depth());

            Ok(VListChildrenAndDepth {
                children: vlist_children,
                depth,
            })
        }
    }
}

/// Looks up the given symbol in font metrics, after applying any symbol
/// replacements
pub fn lookup_symbol(
    ctx: &KatexContext,
    value: &str,
    font_name: &str,
    mode: Mode,
) -> Result<Option<SymbolLookup>, ParseError> {
    let query = if let Some(char_info) = ctx.symbols.get(mode, value)
        && let Some(replaced) = char_info.replace
    {
        replaced
    } else {
        value
            .chars()
            .next()
            .ok_or_else(|| ParseError::new(ParseErrorKind::EmptyLookupSymbolInput))?
    };

    let metrics = get_character_metrics(ctx, query, font_name, mode)?;
    Ok(Some(SymbolLookup {
        value: query,
        metrics: metrics.copied(),
    }))
}

/// Makes a symbol node after translation via the list of symbols
pub fn make_symbol(
    ctx: &KatexContext,
    value: &str,
    font_name: &str,
    mode: Mode,
    options: Option<&Options>,
    classes: ClassList,
) -> Result<SymbolNode, ParseError> {
    let lookup = lookup_symbol(ctx, value, font_name, mode)?;
    make_symbol_from_lookup(value, font_name, mode, options, classes, lookup)
}

fn make_symbol_from_lookup(
    value: &str,
    font_name: &str,
    mode: Mode,
    options: Option<&Options>,
    classes: ClassList,
    lookup: Option<SymbolLookup>,
) -> Result<SymbolNode, ParseError> {
    let mut utf8 = [0; 4];
    let (metrics, value): (_, &str) = match lookup {
        Some(lookup) => (lookup.metrics, lookup.value.encode_utf8(&mut utf8)),
        None => (None, value),
    };

    if metrics.is_none()
        && let Some(options) = options
    {
        let mode = match mode {
            Mode::Math => "math",
            Mode::Text => "text",
        };
        options.strict.report(
            "symbolNotInFont",
            &format!("No character metrics for '{value}' in style '{font_name}' and mode '{mode}'"),
            None,
        )?;
    }
    let (height, depth, italic, skew, width) = metrics.map_or((0.0, 0.0, 0.0, 0.0, 0.0), |m| {
        let italic = if mode == Mode::Text || options.as_ref().is_some_and(|o| o.font == "mathit") {
            0.0
        } else {
            m.italic
        };

        (m.height, m.depth, italic, m.skew, m.width)
    });

    let mut classes_vec = classes;
    if options.is_some_and(|o| o.style.is_tight()) {
        classes_vec.push("mtight");
    }
    let style = options
        .and_then(Options::get_color)
        .map_or_else(CssStyle::default, |color| {
            let mut style = CssStyle::with_capacity(1);
            style.insert(CssProperty::Color, color);
            style
        });

    let mut symbol = SymbolNode::builder()
        .text(value)
        .height(height)
        .depth(depth)
        .italic(italic)
        .skew(skew)
        .width(width)
        .classes(classes_vec)
        .style(style)
        .build();

    if let Some(options) = options {
        symbol.max_font_size = options.size_multiplier;
    }
    Ok(symbol)
}

/// Makes a symbol in Main-Regular or AMS-Regular for operators
pub fn mathsym(
    ctx: &KatexContext,
    value: &str,
    mode: Mode,
    options: &Options,
    classes: ClassList,
) -> Result<SymbolNode, ParseError> {
    if options.font == "boldsymbol"
        && lookup_symbol(ctx, value, "Main-Bold", mode)?
            .is_some_and(|lookup| lookup.metrics.is_some())
    {
        let mut combined_classes = classes;
        combined_classes.push("mathbf");
        make_symbol(
            ctx,
            value,
            "Main-Bold",
            mode,
            Some(options),
            combined_classes,
        )
    } else if value == "\\"
        || ctx
            .symbols
            .get(mode, value)
            .is_some_and(|info| matches!(info.font, Font::Main))
    {
        make_symbol(ctx, value, "Main-Regular", mode, Some(options), classes)
    } else {
        let mut combined_classes = classes;
        combined_classes.push("amsrm");
        make_symbol(
            ctx,
            value,
            "AMS-Regular",
            mode,
            Some(options),
            combined_classes,
        )
    }
}

/// Takes font options, and returns the appropriate font lookup name
#[must_use]
pub fn retrieve_text_font_name(
    font_family: &str,
    font_weight: &FontWeight,
    font_shape: &FontShape,
) -> String {
    let base_font_name = match font_family {
        "amsrm" => "AMS",
        "textrm" => "Main",
        "textsf" => "SansSerif",
        "texttt" => "Typewriter",
        _ => font_family,
    };

    let font_styles_name = match (font_weight, font_shape) {
        (FontWeight::TextBf, FontShape::TextIt) => "BoldItalic",
        (FontWeight::TextBf, _) => "Bold",
        (_, FontShape::TextIt) => "Italic",
        _ => "Regular",
    };

    format!("{base_font_name}-{font_styles_name}")
}

#[inline]
fn both_single_same_mbin_or_mord(a: &ClassList, b: &ClassList) -> bool {
    let mut a_iter = a.into_iter();
    let mut b_iter = b.into_iter();
    matches!((a_iter.next(), b_iter.next()), (Some("mbin"), Some("mbin")) | (Some("mord"), Some("mord")) if a_iter.next().is_none() && b_iter.next().is_none())
}

#[inline]
fn can_combine_symbols(prev: &SymbolNode, next: &SymbolNode) -> bool {
    if !prev.is_text_ord && both_single_same_mbin_or_mord(&prev.classes, &next.classes) {
        return false;
    }
    if prev.skew != next.skew
        || prev.max_font_size != next.max_font_size
        || (prev.italic != 0.0 && prev.classes.contains("mathnormal"))
    {
        return false;
    }

    if prev.classes != next.classes {
        return false;
    }

    prev.style == next.style
}

/// Push a node into the vector, merging it into the previous symbol when
/// possible.
#[inline]
pub fn push_combine_chars(chars: &mut Vec<HtmlDomNode>, node: HtmlDomNode) {
    match node {
        HtmlDomNode::Symbol(next_sym) => {
            if let Some(HtmlDomNode::Symbol(prev_sym)) = chars.last_mut()
                && can_combine_symbols(prev_sym, &next_sym)
            {
                prev_sym.height = prev_sym.height.max(next_sym.height);
                prev_sym.depth = prev_sym.depth.max(next_sym.depth);
                prev_sym.italic = next_sym.italic;
                prev_sym.text.push_str(&next_sym.text);
            } else {
                chars.push(HtmlDomNode::Symbol(next_sym));
            }
        }
        other => chars.push(other),
    }
}

impl KatexContext {
    /// Create a glue (spacing) node with proper unit conversion
    ///
    /// This method creates a spacing element that matches KaTeX's behavior,
    /// properly converting measurements to CSS ems using the context's
    /// calculate_size method.
    pub fn make_glue<T>(
        &self,
        measurement: &Measurement<T>,
        options: &Options,
    ) -> Result<DomSpan, ParseError>
    where
        T: AsRef<str>,
    {
        // Calculate the size using proper unit conversion
        let mut rule = make_span("mspace", vec![], Some(options), None);
        let size = self.calculate_size(measurement, options)?;
        rule.style.insert_em(CssProperty::MarginRight, size);
        Ok(rule)
    }
}

/// Makes either a mathord or textord in the correct font and color.
/// Corresponds to the JavaScript `makeOrd` function.
pub fn make_ord(
    ctx: &KatexContext,
    node: &AnyParseNode,
    options: &Options,
) -> Result<HtmlDomNode, ParseError> {
    let mut result = make_ord_inner(ctx, node, options)?;
    if matches!(node, AnyParseNode::TextOrd(_) | AnyParseNode::Spacing(_))
        && let HtmlDomNode::Symbol(symbol) = &mut result
    {
        symbol.is_text_ord = true;
    }
    Ok(result)
}

fn make_ord_inner(
    ctx: &KatexContext,
    node: &AnyParseNode,
    options: &Options,
) -> Result<HtmlDomNode, ParseError> {
    // Extract mode and text from the node
    let (mode, text, ord_type) = match node {
        AnyParseNode::MathOrd(math_ord) => (math_ord.mode, &math_ord.text, Mode::Math),
        AnyParseNode::TextOrd(text_ord) => (text_ord.mode, &text_ord.text, Mode::Text),
        // Spacing use TextOrd type by default
        AnyParseNode::Spacing(spacing) => (spacing.mode, &spacing.text, Mode::Text),
        _ => {
            return Err(ParseError::new(ParseErrorKind::MakeOrdExpectedNode));
        }
    };

    let classes = ClassList::Static("mord");

    // Math mode or Old font (i.e. \rm)
    let is_font = mode == Mode::Math || (mode == Mode::Text && !options.font.is_empty());
    let font_or_family = if is_font {
        if options.font.is_empty() {
            None
        } else {
            Some(&options.font)
        }
    } else if options.font_family.is_empty() {
        None
    } else {
        Some(&options.font_family)
    };

    // Handle wide characters
    let mut utf16_iter = text.encode_utf16();
    if let Some(code_unit) = utf16_iter.next()
        && code_unit == 0xD835
        && let Ok((font_name, font_class)) = get_wide_character_font(text, mode)
        && !font_name.is_empty()
    {
        let mut combined_classes = classes;
        if !font_class.is_empty() {
            combined_classes.push(font_class);
        }
        return Ok(
            make_symbol(ctx, text, font_name, mode, Some(options), combined_classes)?.into(),
        );
    }

    // Handle font selection
    if let Some(font_or_family) = font_or_family {
        let (font_name, static_class): (Cow<'_, str>, _) = if font_or_family == "boldsymbol" {
            let font = bold_symbol(ctx, text, mode, ord_type)?;
            (font.font_name.into(), Some(font.font_class))
        } else if is_font {
            FONT_MAP.get_entry(font_or_family).map_or_else(
                || (font_or_family.as_str().into(), None),
                |(&class, entry)| (entry.font_name.into(), Some(class)),
            )
        } else {
            let font_name =
                retrieve_text_font_name(font_or_family, &options.font_weight, &options.font_shape);
            (font_name.into(), None)
        };
        // A glyph missing from the selected font normally falls back below,
        // without using any of its font classes.
        let selected_classes = || {
            let mut classes = ClassList::Static("mord");
            if let Some(class) = static_class {
                classes.push(class);
            } else {
                classes.push(font_or_family.clone());
                if !is_font {
                    classes.push(options.font_weight.as_str());
                    classes.push(options.font_shape.as_str());
                }
            }
            classes
        };
        if let Some(found) =
            lookup_symbol(ctx, text, &font_name, mode)?.filter(|found| found.metrics.is_some())
        {
            return Ok(make_symbol_from_lookup(
                text,
                &font_name,
                mode,
                Some(options),
                selected_classes(),
                Some(found),
            )?
            .into());
        }

        // Handle ligature decomposition for monospace fonts
        if font_name.starts_with("Typewriter") && is_ligature(text) {
            let base_classes = selected_classes();

            let mut parts = Vec::new();
            for ch in text.chars() {
                let char_str = ch.to_string();
                let symbol = make_symbol(
                    ctx,
                    &char_str,
                    &font_name,
                    mode,
                    Some(options),
                    base_classes.clone(),
                )?;
                parts.push(symbol.into());
            }
            return Ok(make_fragment(parts).into());
        }
    }

    // Default font handling
    match ord_type {
        Mode::Math => Ok(make_symbol(
            ctx,
            text,
            "Math-Italic",
            mode,
            Some(options),
            ClassList::Const(&["mord", "mathnormal"]),
        )?
        .into()),
        Mode::Text => {
            // Check symbol table for font information
            let symbol_info = ctx.symbols.get(mode, text);
            if let Some(info) = symbol_info {
                match &info.font {
                    Font::Ams => {
                        let font_name = retrieve_text_font_name(
                            "amsrm",
                            &options.font_weight,
                            &options.font_shape,
                        );
                        let mut combined_classes = classes;
                        combined_classes.push("amsrm");
                        combined_classes.push(options.font_weight.as_str());
                        combined_classes.push(options.font_shape.as_str());
                        Ok(make_symbol(
                            ctx,
                            text,
                            &font_name,
                            mode,
                            Some(options),
                            combined_classes,
                        )?
                        .into())
                    }
                    Font::Main => {
                        let font_name = retrieve_text_font_name(
                            "textrm",
                            &options.font_weight,
                            &options.font_shape,
                        );
                        let mut combined_classes = classes;
                        combined_classes.push(options.font_weight.as_str());
                        combined_classes.push(options.font_shape.as_str());
                        Ok(make_symbol(
                            ctx,
                            text,
                            &font_name,
                            mode,
                            Some(options),
                            combined_classes,
                        )?
                        .into())
                    }
                    Font::Custom(font) => {
                        let font_name = retrieve_text_font_name(
                            font,
                            &options.font_weight,
                            &options.font_shape,
                        );
                        let mut combined_classes = classes;
                        combined_classes.push(options.font_weight.as_str());
                        combined_classes.push(options.font_shape.as_str());
                        Ok(make_symbol(
                            ctx,
                            text,
                            &font_name,
                            mode,
                            Some(options),
                            combined_classes,
                        )?
                        .into())
                    }
                }
            } else {
                // Default to main font
                let font_name =
                    retrieve_text_font_name("textrm", &options.font_weight, &options.font_shape);
                let mut combined_classes = classes;
                combined_classes.push(options.font_weight.as_str());
                combined_classes.push(options.font_shape.as_str());
                Ok(
                    make_symbol(ctx, text, &font_name, mode, Some(options), combined_classes)?
                        .into(),
                )
            }
        }
    }
}

/// Create an SVG span with given classes and SvgNode
pub fn make_svg_span<T: Into<ClassList>>(
    classes: T,
    svg_node: Vec<SvgNode>,
    options: &Options,
) -> DomSpan {
    Span::builder()
        .children(svg_node.into_iter().map(HtmlDomNode::SvgNode).collect())
        .classes(classes.into())
        .build(Some(options))
}

/// W/H of vec
pub const VEC_SVG_DATA: (f64, f64) = (0.471, 0.714);
/// W/H of oiint1
pub const OIINT_SIZE1: (f64, f64) = (0.957, 0.499);
/// W/H of oiint2
pub const OIINT_SIZE2: (f64, f64) = (1.472, 0.659);
/// W/H of oiiint1
pub const OIIINT_SIZE1: (f64, f64) = (1.304, 0.499);
/// W/H of oiiint2
pub const OIIINT_SIZE2: (f64, f64) = (1.98, 0.659);

/// SVG data for static SVG elements
///
/// Equivalent to KaTeX buildCommon.js svgData
/// However, the values slightly differ because they are based on phf_map!
/// Values are `path` => (width, height)
const SVG_DATA: phf::Map<&'static str, (f64, f64)> = phf_map! {
    // values from the font glyph
    "vec" => VEC_SVG_DATA,
    // oval to overlay the integrand
    "oiintSize1" => OIINT_SIZE1,
    "oiintSize2" => OIINT_SIZE2,
    "oiiintSize1" => OIIINT_SIZE1,
    "oiiintSize2" => OIIINT_SIZE2,
};

/// Creates a static SVG span for elements like vec
pub fn static_svg(path_name: &str, options: &Options) -> Result<DomSpan, ParseError> {
    if let Some((width, height)) = SVG_DATA.get(path_name) {
        use crate::build_common::make_svg_span;
        use crate::dom_tree::{PathNode, SvgChildNode};

        let path = PathNode {
            path_name: path_name.to_owned(),
            alternate: None,
        };
        let svg_attributes = [
            ("width".to_owned(), make_em(*width)),
            ("height".to_owned(), make_em(*height)),
            // Override CSS rule `.katex svg { width: 100% }`
            ("style".to_owned(), format!("width:{}", make_em(*width))),
            (
                "viewBox".to_owned(),
                format!("0 0 {} {}", 1000.0 * width, 1000.0 * height),
            ),
            ("preserveAspectRatio".to_owned(), "xMinYMin".to_owned()),
        ]
        .iter()
        .cloned()
        .collect();

        let svg_node = SvgNode::builder()
            .children(vec![SvgChildNode::Path(path)])
            .attributes(svg_attributes)
            .build();
        let mut span = make_svg_span("katex-overlay", vec![svg_node], options);
        span.height = *height;
        span.style.insert_em(CssProperty::Height, *height);
        span.style.insert_em(CssProperty::Width, *width);
        Ok(span)
    } else {
        // Fallback
        use crate::build_common::make_span;
        Ok(make_span(ClassList::Empty, vec![], Some(options), None))
    }
}

/// Result of boldsymbol font selection
#[derive(Debug)]
struct FontData {
    font_name: &'static str,
    font_class: &'static str,
}

/// Determines which font to use for boldsymbol
fn bold_symbol(
    ctx: &KatexContext,
    text: &str,
    mode: Mode,
    ord_type: Mode,
) -> Result<FontData, ParseError> {
    if ord_type != Mode::Text
        && lookup_symbol(ctx, text, "Math-BoldItalic", mode)?
            .is_some_and(|lookup| lookup.metrics.is_some())
    {
        Ok(FontData {
            font_name: "Math-BoldItalic",
            font_class: "boldsymbol",
        })
    } else {
        // Some glyphs do not exist in Math-BoldItalic so we need to use
        // Main-Bold instead.
        Ok(FontData {
            font_name: "Main-Bold",
            font_class: "mathbf",
        })
    }
}

/// Makes a line span with the given className, options, and thickness
///
/// Creates a span element designed to represent a horizontal line (rule) in
/// mathematical expressions. The line's height is determined by the thickness
/// parameter or falls back to the font's default rule thickness, with a minimum
/// of the minimum rule thickness.
///
/// This function corresponds to the JavaScript `makeLineSpan` function in
/// buildCommon.js.
///
/// # Arguments
/// * `class_name` - CSS class name to apply to the line span
/// * `options` - KaTeX options containing font metrics and styling information
/// * `thickness` - Optional thickness of the line in em units. If None, uses
///   default rule thickness
///
/// # Returns
/// A DomSpan configured as a horizontal line element
#[must_use]
pub fn make_line_span(
    class_name: &'static str,
    options: &Options,
    thickness: Option<f64>,
) -> DomSpan {
    let mut line = make_span(class_name, vec![], Some(options), None);

    // Calculate line height: use thickness, or default rule thickness, with
    // minimum threshold
    let default_thickness = options.font_metrics().default_rule_thickness;
    let line_thickness = thickness.unwrap_or(default_thickness);
    line.height = line_thickness.max(options.min_rule_thickness);

    // Set border-bottom-width style to create the visual line
    line.style
        .insert_em(CssProperty::BorderBottomWidth, line.height);

    // Set maximum font size to 1.0 for consistent sizing
    line.max_font_size = 1.0;

    line
}

/// Makes an anchor element with the given href, classes, children, and options
///
/// Creates an HTML anchor (`<a>`) element that can contain other DOM nodes as
/// children. The anchor's size properties (height, depth, maxFontSize) are
/// automatically calculated based on its children.
///
/// This function corresponds to the JavaScript `makeAnchor` function in
/// buildCommon.js.
///
/// # Arguments
/// * `href` - URL or reference for the anchor's href attribute
/// * `classes` - CSS classes to apply to the anchor
/// * `children` - Child DOM nodes to be contained within the anchor
/// * `options` - KaTeX options for styling and configuration
///
/// # Returns
/// An Anchor element properly sized based on its children
#[must_use]
pub fn make_anchor<T: Into<ClassList>>(
    href: &str,
    classes: T,
    children: Vec<HtmlDomNode>,
    options: &Options,
) -> Anchor {
    // Create attributes map with href
    let mut attributes = KeyMap::default();
    attributes.insert("href".to_owned(), href.to_owned());

    let mut anchor = Anchor::builder()
        .children(children)
        .attributes(attributes)
        .classes(classes.into())
        .height(0.0)
        .depth(0.0)
        .max_font_size(options.size_multiplier)
        .build(Some(options));

    // Calculate size properties based on children
    let (height, depth, max_font_size) = size_properties(&anchor.children);
    anchor.height = height;
    anchor.depth = depth;
    anchor.max_font_size = max_font_size;

    anchor
}

/// Makes a document fragment with the given list of children
///
/// Creates an HTML document fragment that can contain multiple DOM nodes
/// without creating a wrapper element. The fragment's size properties are
/// automatically calculated based on its children.
///
/// This function corresponds to the JavaScript `makeFragment` function in
/// buildCommon.js.
///
/// # Arguments
/// * `children` - Child DOM nodes to be contained within the fragment
///
/// # Returns
/// An HtmlDocumentFragment properly sized based on its children
#[must_use]
pub fn make_fragment(children: Vec<HtmlDomNode>) -> HtmlDomFragment {
    let mut fragment = DocumentFragment::new(children);

    // Calculate size properties based on children
    let (height, depth, max_font_size) = size_properties(&fragment.children);
    fragment.height = height;
    fragment.depth = depth;
    fragment.max_font_size = max_font_size;

    fragment
}

/// Wraps a group in a span if it's a document fragment
///
/// If the input node is a DocumentFragment, wraps it in a span to allow classes
/// and styles to be applied. Otherwise, returns the node unchanged.
///
/// This function corresponds to the JavaScript `wrapFragment` function in
/// buildCommon.js.
///
/// # Arguments
/// * `group` - The DOM node that might need wrapping
/// * `options` - KaTeX options for styling the wrapper span if needed
///
/// # Returns
/// Either the original node (if not a fragment) or a span containing the
/// fragment
#[must_use]
pub fn wrap_fragment(group: HtmlDomNode, options: &Options) -> HtmlDomNode {
    match group {
        HtmlDomNode::Fragment(fragment) => {
            // Wrap the fragment in a span
            let span = make_span(
                ClassList::Empty,
                vec![HtmlDomNode::Fragment(fragment)],
                Some(options),
                None,
            );
            HtmlDomNode::DomSpan(span)
        }
        _ => group, // Return the node unchanged if it's not a fragment
    }
}

fn size_properties(children: &[HtmlDomNode]) -> (f64, f64, f64) {
    let mut height = 0.0;
    let mut depth = 0.0;
    let mut max_font_size = 0.0;

    for child in children {
        if child.height() > height {
            height = child.height();
        }
        if child.depth() > depth {
            depth = child.depth();
        }
        if child.max_font_size() > max_font_size {
            max_font_size = child.max_font_size();
        }
    }

    (height, depth, max_font_size)
}
