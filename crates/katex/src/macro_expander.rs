//! MacroExpander – the “gullet” that expands macros to tokens
//!
//! Ported from KaTeX/src/MacroExpander.js with adjustments to fit the Rust
//! codebase.

use crate::context::KatexContext;
use crate::lexer::Lexer;
use crate::macros::builtins::BUILTIN_MACROS;
use crate::namespace::{KeyMap, Namespace};
use crate::types::{
    MacroExpansionFrame, Mode, ParseError, ParseErrorKind, Settings, SourceLocation, Token,
};
use alloc::sync::Arc;

use crate::macros::{
    MacroArg, MacroContextInterface, MacroDefinition, MacroExpansion, MacroExpansionResult,
};

/// Map of macro definitions.
pub type MacroMap = KeyMap<String, MacroDefinition>;

enum MacroBody {
    Text(Arc<str>),
    Tokens(MacroExpansion),
}

struct TextMacroOrigin {
    // Keep source allocation identities unique until the parse finishes.
    _source: Arc<str>,
    frame: MacroExpansionFrame,
}

fn unexpected_end(token: &Token, expected: &str) -> ParseError {
    ParseError::with_token(
        ParseErrorKind::UnexpectedEndOfMacroArgument {
            expected: expected.to_owned(),
        },
        token,
    )
}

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
    text_macro_origins: KeyMap<usize, TextMacroOrigin>,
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
            text_macro_origins: KeyMap::default(),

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
        if !is_optional {
            return self.scan_required().map(Some);
        }
        if self.future_ref()?.text != "[" {
            return Ok(None);
        }
        let start = self.pop_token()?;
        let arg = self.read_argument(Some(&["]".to_owned()]))?;
        self.push_token(Token::new("EOF", arg.end.loc.clone()));
        self.push_tokens(arg.tokens);
        Ok(Some(Token::new(
            "",
            SourceLocation::range(start.loc, arg.end.loc),
        )))
    }

    /// Isolate an undelimited argument on the stack. If the matching brace is
    /// buffered, neither its body nor the sibling tokens below it move. If
    /// the group extends into the lexer, the entire stack is its prefix: use
    /// that allocation to collect the rest, then reverse to normal stack order.
    fn scan_required(&mut self) -> Result<Token, ParseError> {
        let first = self.pop_token()?;
        match first.text.as_str() {
            "{" => {}
            "}" => {
                return Err(ParseError::with_token(
                    ParseErrorKind::ExtraCloseBrace,
                    &first,
                ));
            }
            "EOF" => return Err(unexpected_end(&first, "}")),
            _ => {
                let range = Token::new("", first.loc.clone());
                self.push_token(Token::new("EOF", first.loc.clone()));
                self.push_token(first);
                return Ok(range);
            }
        }
        let mut depth = 1usize;
        for i in (0..self.stack.len()).rev() {
            let t = &mut self.stack[i];
            match t.text.as_str() {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        let range = Token::new("", SourceLocation::range(first.loc, t.loc.clone()));
                        *t = Token::new("EOF", t.loc.take());
                        return Ok(range);
                    }
                }
                "EOF" => {
                    let error = unexpected_end(t, "}");
                    self.stack.truncate(i);
                    return Err(error);
                }
                _ => {}
            }
        }

        self.stack.reverse();
        loop {
            let token = match self.lexer.lex() {
                Ok(token) => token,
                Err(error) => {
                    self.stack.clear();
                    return Err(error);
                }
            };
            match token.text.as_str() {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        let range =
                            Token::new("", SourceLocation::range(first.loc, token.loc.clone()));
                        self.push_token(Token::new("EOF", token.loc));
                        self.stack.reverse();
                        return Ok(range);
                    }
                }
                "EOF" => {
                    self.stack.clear();
                    return Err(unexpected_end(&token, "}"));
                }
                _ => {}
            }
            self.stack.push(token);
        }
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
                    return Err(unexpected_end(&token, expected));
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

    /// Expand a token already removed from the stack. If it is literal, the
    /// caller still owns it and can return it without a push/pop round trip.
    fn try_expand(
        &mut self,
        top_token: &Token,
        expandable_only: bool,
    ) -> Result<Option<isize>, ParseError> {
        let name = top_token.text.as_str();
        let expansion = if top_token.noexpand == Some(true) {
            None
        } else {
            self.get_expansion(name)
        };

        let expansion = match expansion {
            Some(MacroBody::Text(source)) => {
                self.text_macro_origins.insert(
                    source.as_ptr() as usize,
                    TextMacroOrigin {
                        _source: Arc::clone(&source),
                        frame: MacroExpansionFrame {
                            name: name.to_owned(),
                            invocation: top_token.loc.clone(),
                        },
                    },
                );
                return self
                    .push_text_expansion(source)
                    .map(|count| Some(count as isize))
                    .map_err(|error| self.with_macro_context(error));
            }
            Some(MacroBody::Tokens(exp))
                if !(expandable_only && exp.unexpandable == Some(true)) =>
            {
                exp
            }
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
                        top_token,
                    ));
                }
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
            let mut token = self.pop_token()?;
            if self.try_expand(&token, true)?.is_none() {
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
    fn get_expansion(&mut self, name: &str) -> Option<MacroBody> {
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

        let result = match self.macros.get(name)? {
            MacroDefinition::StaticStr(s) => return Some(MacroBody::Text(Arc::from(*s))),
            MacroDefinition::String(s) => return Some(MacroBody::Text(Arc::from(s.as_str()))),
            MacroDefinition::Expansion(e) => return Some(MacroBody::Tokens(e.clone())),
            MacroDefinition::Function(f) => Arc::clone(f)(self),
            MacroDefinition::StaticFunction(f) => (*f)(self),
        };
        Some(match result.ok()? {
            MacroExpansionResult::String(s) => MacroBody::Text(Arc::from(s.as_str())),
            MacroExpansionResult::Expansion(e) => MacroBody::Tokens(e),
            MacroExpansionResult::Empty => MacroBody::Tokens(MacroExpansion::default()),
        })
    }

    pub(crate) fn with_macro_context(&self, mut error: ParseError) -> ParseError {
        if error.macro_expansions().is_empty() {
            let mut frames = Vec::new();
            let mut location = error.source_location();
            while let Some(origin) =
                location.and_then(|loc| self.text_macro_origins.get(&(loc.input.as_ptr() as usize)))
            {
                frames.push(origin.frame.clone());
                location = origin.frame.invocation.as_ref();
            }
            frames.reverse();
            error.set_macro_expansions(frames);
        }
        error
    }

    fn push_text_expansion(&mut self, expansion: Arc<str>) -> Result<usize, ParseError> {
        let mut num_args = 0usize;
        if expansion.contains('#') {
            let stripped = expansion.replace("##", "");
            while stripped.contains(&format!("#{}", num_args + 1)) {
                num_args += 1;
            }
        }

        // With no placeholders, lex straight onto the stack. Otherwise keep
        // the body separate until its arguments have been read from the stack.
        let mut body = Vec::new();
        let base = self.stack.len();
        let tokens = if num_args == 0 {
            &mut self.stack
        } else {
            &mut body
        };
        let start = tokens.len();
        let mut body_lexer = Lexer::new(expansion, self.settings);
        loop {
            match body_lexer.lex() {
                Ok(tok) if tok.text == "EOF" => break,
                Ok(tok) => tokens.push(tok),
                Err(error) => {
                    tokens.truncate(start);
                    return Err(error);
                }
            }
        }
        tokens[start..].reverse();
        if let Err(error) = self.count_expansion(1) {
            self.stack.truncate(base);
            return Err(error);
        }
        if num_args == 0 {
            Ok(self.stack.len() - base)
        } else {
            let args = self.consume_args_with_delims(num_args, None)?;
            self.push_macro_body(body, args)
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
        let token = self.pop_token()?;
        let count = self.try_expand(&token, expandable_only.unwrap_or(false))?;
        if count.is_none() {
            self.push_token(token);
        }
        Ok(count)
    }

    fn expand_after_future(&mut self) -> Result<Token, ParseError> {
        self.expand_once(None)?;
        self.future_mut()
    }

    fn expand_next_token(&mut self) -> Result<Token, ParseError> {
        loop {
            let mut token = self.pop_token()?;
            if self.try_expand(&token, false)?.is_none() {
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
