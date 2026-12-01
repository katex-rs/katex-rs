//! MacroExpander – the “gullet” that expands macros to tokens
//!
//! Ported from KaTeX/src/MacroExpander.js with adjustments to fit the Rust
//! codebase.

use crate::context::KatexContext;
use crate::lexer::Lexer;
use crate::macros::builtins::BUILTIN_MACROS;
use crate::namespace::{KeyMap, Namespace};
use crate::types::{Mode, ParseError, ParseErrorKind, Settings, SourceLocation, Token};
use alloc::sync::Arc;

use crate::macros::{
    MacroArg, MacroContextInterface, MacroDefinition, MacroExpansion, MacroExpansionResult,
};

/// Map of macro definitions.
pub type MacroMap = KeyMap<String, MacroDefinition>;

/// Commands that act like macros but aren't defined as a macro, function, or
/// symbol
pub const IMPLICIT_COMMANDS: phf::Set<&str> = phf::phf_set! {
    "^",
    "_",
    "\\limits",
    "\\nolimits",
};

/// MacroExpander: expands macros until only non-macro tokens remain
pub struct MacroExpander<'a> {
    settings: &'a Settings,
    expansion_count: usize,
    lexer: Lexer<'a>,
    macros: Namespace<'a, MacroDefinition>,
    stack: Vec<Token>, // tokens in REVERSE order
    mode: Mode,
    /// No global object in Rust; pass context reference around
    ctx: &'a KatexContext,
}

impl<'a> MacroExpander<'a> {
    /// Create a new MacroExpander (also creates a new Lexer)
    #[must_use]
    pub fn new(input: &str, settings: &'a Settings, mode: Mode, ctx: &'a KatexContext) -> Self {
        // Build macros namespace: builtins from context, globals from
        // settings.macros
        let globals = settings.macros.borrow_mut();
        let macros = Namespace::new(&BUILTIN_MACROS, globals);

        Self {
            lexer: Lexer::new(Arc::from(input), settings),
            settings,
            expansion_count: 0,
            macros,
            mode,
            stack: Vec::new(),

            ctx,
        }
    }

    /// Feed a new input string to the same MacroExpander (with existing macros
    /// etc.).
    pub fn feed(&mut self, input: &str) {
        self.lexer = Lexer::new(Arc::from(input), self.settings);
    }

    /// Switches between text and math modes
    pub const fn switch_mode(&mut self, new_mode: Mode) {
        self.mode = new_mode;
    }

    /// Ends all currently nested groups (if any)
    pub fn end_groups(&mut self) {
        self.macros.end_groups();
    }

    /// Sets the category code for a character in the lexer
    pub fn set_catcode(&mut self, char: char, code: u8) {
        self.lexer.set_catcode(char, code);
    }

    pub(crate) fn get_catcode(&self, ch: char) -> Option<u8> {
        self.lexer.get_catcode(ch)
    }

    /// Add a token to the stack
    pub fn push_token(&mut self, token: Token) {
        self.stack.push(token);
    }

    /// Append multiple tokens to the stack
    pub fn push_tokens(&mut self, tokens: Vec<Token>) {
        self.stack.extend(tokens);
    }

    /// Find a macro argument without expanding tokens and append the array of
    /// tokens to the token stack Returns a Token representing the argument
    /// range, or None for missing optional arg
    pub fn scan_argument(&mut self, is_optional: bool) -> Result<Option<Token>, ParseError> {
        self.consume_spaces()?;
        let (start, end, tokens) = if is_optional {
            if self.future_ref()?.text != "[" {
                return Ok(None);
            }
            let start = self.pop_token()?;
            let arg = self.read_argument(Some(&["]".to_owned()]))?;
            (start, arg.end, arg.tokens)
        } else {
            if let Some(range) = self.scan_stacked_group() {
                return Ok(Some(range));
            }
            let arg = self.read_argument(None)?;
            (arg.start, arg.end, arg.tokens)
        };

        self.push_token(Token::new("EOF", end.loc.clone()));
        self.push_tokens(tokens);
        Ok(Some(Token::new(
            "",
            SourceLocation::range(start.loc, end.loc),
        )))
    }

    /// A nested argument is often already buffered on the reverse-order stack.
    /// Replacing its braces with an EOF marker isolates the body in place. An
    /// incomplete group, including one crossing an earlier argument's EOF, is
    /// left untouched for the normal reader (which can also lex more input).
    fn scan_stacked_group(&mut self) -> Option<Token> {
        let (open, rest) = self.stack.split_last()?;
        if open.text != "{" {
            return None;
        }
        let mut depth = 1usize;
        let close = rest.iter().rposition(|token| match token.text.as_str() {
            "{" => {
                depth += 1;
                false
            }
            "}" => {
                depth -= 1;
                depth == 0
            }
            "EOF" => true,
            _ => false,
        })?;
        if depth != 0 {
            return None; // An EOF marker, not the matching brace.
        }
        let start = self.stack.pop()?;
        let end = &mut self.stack[close];
        let loc = SourceLocation::range(start.loc, end.loc.clone());
        *end = Token::new("EOF", end.loc.take());
        Some(Token::new("", loc))
    }

    /// Read one argument with the stream already positioned at its start.
    /// A delimiter, when present, is nonempty.
    fn read_argument(&mut self, delims: Option<&[String]>) -> Result<MacroArg, ParseError> {
        let mut tokens = Vec::new();
        let start = self.future_mut()?;
        let braced = start.text == "{";
        let mut depth = 0usize;
        let mut matched = 0;
        let end = loop {
            let token = self.pop_token()?;
            let text = token.text.as_str();
            match text {
                "{" => depth += 1,
                "}" if depth == 0 => {
                    return Err(ParseError::with_token(
                        ParseErrorKind::ExtraCloseBrace,
                        &token,
                    ));
                }
                "}" => depth -= 1,
                "EOF" => {
                    let expected = delims.map_or("}", |d| d[matched].as_str());
                    return Err(ParseError::with_token(
                        ParseErrorKind::UnexpectedEndOfMacroArgument {
                            expected: expected.to_owned(),
                        },
                        &token,
                    ));
                }
                _ => {}
            }
            if let Some(d) = delims {
                if (depth == 0 || (depth == 1 && text == "{")) && text == d[matched] {
                    matched += 1;
                    if matched == d.len() {
                        tokens.truncate(tokens.len() + 1 - matched);
                        break token;
                    }
                } else {
                    matched = 0;
                }
            } else if depth == 0 {
                if braced {
                    // The unbuffered closing brace already lives in `token`.
                    tokens.reverse();
                    tokens.pop();
                    return Ok(MacroArg {
                        tokens,
                        start,
                        end: token,
                    });
                }
                tokens.push(token.clone());
                break token;
            }
            tokens.push(token);
        };

        // Delimited parameters also shed a surrounding pair of braces.
        let strip = braced && tokens.last().is_some_and(|t| t.text == "}");
        if strip {
            tokens.pop();
        }
        tokens.reverse();
        if strip {
            tokens.pop();
        }
        Ok(MacroArg { tokens, start, end })
    }

    /// Consume specified number of arguments with optional delimiters
    fn consume_args_with_delims(
        &mut self,
        num_args: usize,
        delimiters: Option<&Vec<Vec<String>>>,
    ) -> Result<Vec<Vec<Token>>, ParseError> {
        if let Some(d) = delimiters {
            if d.len() != num_args + 1 {
                return Err(ParseError::new(
                    ParseErrorKind::MacroDelimiterLengthMismatch,
                ));
            }
            for expected in &d[0] {
                let tok = self.pop_token()?;
                if expected != &tok.text {
                    return Err(ParseError::with_token(
                        ParseErrorKind::MacroDefinitionMismatch,
                        &tok,
                    ));
                }
            }
        }

        let mut args = Vec::new();
        for i in 0..num_args {
            let delims_for_arg = delimiters.as_ref().map(|v| &v[i + 1]);
            let arg = self.consume_arg(delims_for_arg)?;
            args.push(arg.tokens);
        }
        Ok(args)
    }

    /// Increment expansion counter and check against max_expand
    fn count_expansion(&mut self, amount: usize) -> Result<(), ParseError> {
        self.expansion_count += amount;
        if self.expansion_count > self.settings.max_expand {
            return Err(ParseError::new(ParseErrorKind::MacroTooManyExpansions));
        }
        Ok(())
    }

    /// Expand the next token only once if possible
    fn expand_once_internal(&mut self, expandable_only: bool) -> Result<Option<isize>, ParseError> {
        let top_token = self.pop_token()?;
        let name = top_token.text.as_str();
        let expansion = if top_token.noexpand == Some(true) {
            None
        } else {
            self.get_expansion(name)
        };

        let expansion = match expansion {
            Some(exp) if !(expandable_only && exp.unexpandable == Some(true)) => exp,
            _ => {
                if expandable_only
                    && expansion.is_none()
                    && name.starts_with('\\')
                    && !self.is_defined(name)
                {
                    return Err(ParseError::with_token(
                        ParseErrorKind::UndefinedControlSequence {
                            name: name.to_owned(),
                        },
                        &top_token,
                    ));
                }
                self.push_token(top_token);
                return Ok(None);
            }
        };

        self.count_expansion(1)?;
        let args =
            self.consume_args_with_delims(expansion.num_args, expansion.delimiters.as_ref())?;
        let count = self.push_macro_body(expansion.tokens, args)?;
        Ok(Some(count as isize))
    }

    /// Append a reverse-order body directly to the token stack. A splice per
    /// placeholder moves an ever longer tail; planning the substitutions in
    /// reading order lets us emit the result in stack order with no shifts.
    fn push_macro_body(
        &mut self,
        body: Vec<Token>,
        mut args: Vec<Vec<Token>>,
    ) -> Result<usize, ParseError> {
        enum Paste {
            Hash,
            Copy(usize),
            Move(usize),
        }

        let mut len = body.len();
        if args.is_empty() {
            self.push_tokens(body);
            return Ok(len);
        }

        let mut plan = Vec::new();
        let mut seen = 0u16;
        let mut i = body.len();
        while i > 0 {
            i -= 1;
            if body[i].text != "#" {
                continue;
            }
            i = i.checked_sub(1).ok_or_else(|| {
                ParseError::with_token(ParseErrorKind::MacroIncompletePlaceholder, &body[i])
            })?;
            let token = &body[i];
            let paste = match token.text.as_str().as_bytes() {
                b"#" => {
                    len -= 1;
                    Paste::Hash
                }
                [digit @ b'1'..=b'9'] if usize::from(digit - b'1') < args.len() => {
                    let index = usize::from(digit - b'1');
                    len = len - 2 + args[index].len();
                    let bit = 1u16 << index;
                    if seen & bit == 0 {
                        // First in reading order is last in stack order.
                        seen |= bit;
                        Paste::Move(index)
                    } else {
                        Paste::Copy(index)
                    }
                }
                _ => {
                    return Err(ParseError::with_token(
                        ParseErrorKind::InvalidMacroArgumentNumber {
                            value: token.text.to_owned_string(),
                        },
                        token,
                    ));
                }
            };
            plan.push((i, paste));
        }

        self.stack.reserve(len);
        let mut body = body.into_iter();
        let mut cursor = 0;
        for (start, paste) in plan.into_iter().rev() {
            self.stack.extend(body.by_ref().take(start - cursor));
            // The pair is reversed on the stack: digit (or literal hash), then
            // '#'.
            let value = body.next();
            body.next();
            match paste {
                Paste::Hash => self.stack.extend(value),
                Paste::Move(index) => self.stack.append(&mut args[index]),
                Paste::Copy(index) => self.stack.extend_from_slice(&args[index]),
            }
            cursor = start + 2;
        }
        self.stack.extend(body);
        Ok(len)
    }

    /// Fully expand the given token stream to forward-order tokens
    fn expand_tokens_internal(&mut self, tokens: Vec<Token>) -> Result<Vec<Token>, ParseError> {
        let mut output: Vec<Token> = Vec::new();
        let old_len = self.stack.len();
        self.push_tokens(tokens);
        while self.stack.len() > old_len {
            if self.expand_once_internal(true)?.is_none() {
                let mut token = self
                    .stack
                    .pop()
                    .ok_or_else(|| ParseError::new(ParseErrorKind::MacroStackUnexpectedlyEmpty))?;
                if token.treat_as_relax == Some(true) {
                    // the expansion of \noexpand is the token itself
                    token.noexpand = Some(false);
                    token.treat_as_relax = Some(false);
                }
                output.push(token);
            }
        }
        self.count_expansion(output.len())?;
        Ok(output)
    }

    /// Compute expansion for a name
    fn get_expansion(&mut self, name: &str) -> Option<MacroExpansion> {
        // If single character has a catcode other than 13 (active), don't
        // expand it
        if name.len() <= 4
            && let Some(ch) = name.chars().next()
            && ch.len_utf8() == name.len()
            && let Some(catcode) = self.lexer.get_catcode(ch)
            && catcode != 13
        {
            return None;
        }

        let definition = self.macros.get(name)?.clone();

        match definition {
            MacroDefinition::Function(f) => match f(self as &mut dyn MacroContextInterface) {
                Ok(MacroExpansionResult::String(s)) => Some(self.string_to_expansion(&s)),
                Ok(MacroExpansionResult::Expansion(e)) => Some(e),
                Ok(MacroExpansionResult::Empty) => Some(MacroExpansion::default()),
                Err(_) => None,
            },
            MacroDefinition::StaticFunction(f) => match f(self as &mut dyn MacroContextInterface) {
                Ok(MacroExpansionResult::String(s)) => Some(self.string_to_expansion(&s)),
                Ok(MacroExpansionResult::Expansion(e)) => Some(e),
                Ok(MacroExpansionResult::Empty) => Some(MacroExpansion::default()),
                Err(_) => None,
            },
            MacroDefinition::StaticStr(s) => Some(self.string_to_expansion(s)),
            MacroDefinition::String(s) => Some(self.string_to_expansion(&s)),
            MacroDefinition::Expansion(e) => Some(e),
        }
    }

    fn string_to_expansion(&self, expansion: &str) -> MacroExpansion {
        let mut num_args = 0usize;
        if expansion.contains('#') {
            let stripped = expansion.replace("##", "");
            while stripped.contains(&format!("#{}", num_args + 1)) {
                num_args += 1;
            }
        }

        let mut body_lexer = Lexer::new(Arc::from(expansion), self.settings);
        let mut tokens: Vec<Token> = Vec::new();
        while let Ok(tok) = body_lexer.lex() {
            if tok.text == "EOF" {
                break;
            }
            tokens.push(tok);
        }
        tokens.reverse();
        MacroExpansion {
            tokens,
            num_args,
            delimiters: None,
            unexpandable: None,
        }
    }

    /// Borrow lookahead when the caller only needs to inspect the next token.
    pub(crate) fn future_ref(&mut self) -> Result<&Token, ParseError> {
        if self.stack.is_empty() {
            let token = self.lexer.lex()?;
            self.stack.push(token);
        }
        self.stack
            .last()
            .ok_or_else(|| ParseError::new(ParseErrorKind::EmptyMacroExpanderStack))
    }
}

impl<'a> MacroContextInterface<'a> for MacroExpander<'a> {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn context(&self) -> &KatexContext {
        self.ctx
    }

    fn macros<'s>(&'s self) -> &'s Namespace<'a, MacroDefinition> {
        &self.macros
    }

    fn macros_mut<'s>(&'s mut self) -> &'s mut Namespace<'a, MacroDefinition> {
        &mut self.macros
    }

    fn future_mut(&mut self) -> Result<Token, ParseError> {
        self.future_ref().cloned()
    }

    fn pop_token(&mut self) -> Result<Token, ParseError> {
        // No lookahead clone is needed when the token is immediately consumed.
        match self.stack.pop() {
            Some(token) => Ok(token),
            None => self.lexer.lex(),
        }
    }

    fn consume_spaces(&mut self) -> Result<(), ParseError> {
        loop {
            let token = self.future_ref()?;
            if token.text == " " {
                self.stack.pop();
            } else {
                break;
            }
        }
        Ok(())
    }

    fn expand_once(&mut self, expandable_only: Option<bool>) -> Result<Option<isize>, ParseError> {
        self.expand_once_internal(expandable_only.unwrap_or(false))
    }

    fn expand_after_future(&mut self) -> Result<Token, ParseError> {
        self.expand_once_internal(false)?;
        self.future_mut()
    }

    fn expand_next_token(&mut self) -> Result<Token, ParseError> {
        loop {
            if self.expand_once_internal(false)?.is_none() {
                let mut token = self
                    .stack
                    .pop()
                    .ok_or_else(|| ParseError::new(ParseErrorKind::MacroStackUnexpectedlyEmpty))?;
                if token.treat_as_relax == Some(true) {
                    token.set_text("\\relax");
                }
                return Ok(token);
            }
        }
    }

    fn expand_macro(&mut self, name: &str) -> Result<Option<Vec<Token>>, ParseError> {
        if self.macros.has(name) {
            let toks = self.expand_tokens_internal(vec![Token::new(name.to_owned(), None)])?;
            Ok(Some(toks))
        } else {
            Ok(None)
        }
    }

    fn expand_macro_as_text(&mut self, name: &str) -> Result<Option<String>, ParseError> {
        self.expand_macro(name)?.map_or(Ok(None), |tokens| {
            let mut s = String::new();
            for t in tokens {
                s.push_str(t.text.as_str());
            }
            Ok(Some(s))
        })
    }

    fn expand_tokens(&mut self, tokens: Vec<Token>) -> Result<Vec<Token>, ParseError> {
        self.expand_tokens_internal(tokens)
    }

    fn consume_arg(&mut self, delims: Option<&Vec<String>>) -> Result<MacroArg, ParseError> {
        let delims = delims.map(Vec::as_slice).filter(|d| !d.is_empty());
        if delims.is_none() {
            self.consume_spaces()?;
        }
        self.read_argument(delims)
    }

    fn consume_args(&mut self, num_args: usize) -> Result<Vec<Vec<Token>>, ParseError> {
        self.consume_args_with_delims(num_args, None)
    }

    fn is_defined(&self, name: &str) -> bool {
        if self.macros.has(name) {
            return true;
        }

        if self.ctx.functions.contains_key(name) {
            return true;
        }

        if IMPLICIT_COMMANDS.contains(name) {
            return true;
        }

        let symbols = &self.ctx.symbols;
        symbols.contains(Mode::Math, name) || symbols.contains(Mode::Text, name)
    }

    fn is_expandable(&self, name: &str) -> bool {
        if let Some(def) = self.macros.get(name) {
            match def {
                MacroDefinition::Expansion(e) => e.unexpandable != Some(true),
                _ => true,
            }
        } else {
            if let Some(md) = self.macros.get(name) {
                return match md {
                    MacroDefinition::Expansion(e) => !e.unexpandable.unwrap_or(false),
                    _ => true,
                };
            }

            self.ctx.functions.contains_key(name) && !self.ctx.functions[name].primitive
        }
    }

    fn begin_group(&mut self) {
        self.macros.begin_group();
    }

    fn end_group(&mut self) -> Result<(), ParseError> {
        self.macros.end_group()
    }
}
