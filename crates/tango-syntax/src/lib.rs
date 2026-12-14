//! Lexer, parser, AST and diagnostics for TangoCode.
//!
//! Slice 2a (Work order 2, first slice) implements statements:
//! `define`/`change` bindings, assignment, `show(...)` output
//! (ADR 0002), `Text` literals, integer arithmetic `+ - *` with
//! precedence and unary minus, `#` comments, and newline statement
//! endings (semicolons optional). Division waits for the
//! numeric-types decision. Beginner-friendliness is decided by
//! Jason and Muse against the ADR 0002 principles; the vision is
//! ADR 0003 (simple to mammoth, security/speed/beginner-friendly).
//!
//! Integer literals are checked `i64` values for now. Numeric
//! widths, `Decimal`/`Float64` and literal defaults are still open
//! design questions (see the TangoCode reference).

use std::fmt;

/// A byte range in the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// 1-based (line, column) of the start of this span in `source`.
    /// Column counts Unicode scalar values, not bytes.
    pub fn line_col(&self, source: &str) -> (usize, usize) {
        let mut line = 1usize;
        let mut col = 1usize;
        for (index, ch) in source.char_indices() {
            if index >= self.start {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }
}

/// A user-facing problem with a stable code and a source location.
/// Malformed user programs always produce one of these, never a panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error[{}]: {}", self.code, self.message)
    }
}

impl std::error::Error for Diagnostic {}

/// Diagnostic codes. Stable: tests and users may rely on them.
/// Syntax (TC0xx):
/// - TC001 unexpected character
/// - TC002 integer literal out of range
/// - TC003 expected an expression
/// - TC004 expected the end of the program (Work order 1; retained)
/// - TC005 expected `)`
/// - TC006 expression nested too deeply
/// - TC007 expected a name
/// - TC008 expected `=`
/// - TC009 expected the end of the statement
/// - TC010 text literal is not closed
/// - TC011 unknown escape in text literal
/// - TC012 expected `(` after a name being called / expected `,`
/// - TC013 reserved word not available yet
///
/// Semantics (TC2xx, raised by tango-semantics):
/// - TC201 unknown name
/// - TC202 cannot change a `define` binding
/// - TC203 name already defined
/// - TC204 type mismatch
/// - TC205 `show` needs exactly one value
/// - TC206 tried to call a value
///
/// Runtime (TC1xx):
/// - TC101 integer overflow
pub mod codes {
    pub const UNEXPECTED_CHARACTER: &str = "TC001";
    pub const INTEGER_OUT_OF_RANGE: &str = "TC002";
    pub const EXPECTED_EXPRESSION: &str = "TC003";
    pub const EXPECTED_END: &str = "TC004";
    pub const EXPECTED_CLOSE_PAREN: &str = "TC005";
    pub const TOO_DEEPLY_NESTED: &str = "TC006";
    pub const EXPECTED_NAME: &str = "TC007";
    pub const EXPECTED_EQUALS: &str = "TC008";
    pub const EXPECTED_STATEMENT_END: &str = "TC009";
    pub const UNCLOSED_TEXT: &str = "TC010";
    pub const UNKNOWN_ESCAPE: &str = "TC011";
    pub const EXPECTED_CALL_PAREN: &str = "TC012";
    pub const RESERVED_NOT_YET: &str = "TC013";
    pub const INTEGER_OVERFLOW: &str = "TC101";
    pub const UNKNOWN_NAME: &str = "TC201";
    pub const CANNOT_CHANGE_DEFINE: &str = "TC202";
    pub const ALREADY_DEFINED: &str = "TC203";
    pub const TYPE_MISMATCH: &str = "TC204";
    pub const SHOW_ARITY: &str = "TC205";
    pub const CALLING_A_VALUE: &str = "TC206";
}

/// Words reserved by the agreed design. `define`/`change`/`show`
/// work in slice 2a; the rest are reserved so programs written now
/// do not break when they arrive, and using one is a plain
/// "not available yet" diagnostic rather than a confusing parse.
pub const RESERVED_WORDS: &[&str] = &[
    "define", "change", "show", "function", "if", "else", "when", "prepare", "start", "await",
    "return", "match", "true", "false",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Raw digits; range-checking happens in the parser so the
    /// diagnostic can point at the whole literal.
    Integer(String),
    /// Decoded text literal contents.
    Text(String),
    Name(String),
    Define,
    Change,
    Show,
    /// A reserved word that is not implemented yet.
    Reserved(String),
    Plus,
    Minus,
    Star,
    Equals,
    OpenParen,
    CloseParen,
    Comma,
    Semicolon,
    Newline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Split `source` into tokens. Spaces/tabs are skipped; newlines
/// are significant (they end statements) and `\r\n`, `\n` and a
/// lone `\r` all count as one newline, so Windows and Linux files
/// behave identically (ADR 0004). `#` starts a comment to the end
/// of the line. Any other unexpected character is TC001.
pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b' ' | b'\t' => {
                i += 1;
            }
            b'\n' => {
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    span: Span::new(start, i),
                });
            }
            b'\r' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'\n' {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    span: Span::new(start, i),
                });
            }
            b'#' => {
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
            }
            b'0'..=b'9' => {
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Integer(source[start..i].to_string()),
                    span: Span::new(start, i),
                });
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &source[start..i];
                let kind = match word {
                    "define" => TokenKind::Define,
                    "change" => TokenKind::Change,
                    "show" => TokenKind::Show,
                    _ if RESERVED_WORDS.contains(&word) => TokenKind::Reserved(word.to_string()),
                    _ => TokenKind::Name(word.to_string()),
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i),
                });
            }
            b'"' => {
                let (text, next) = lex_text(source, start)?;
                i = next;
                tokens.push(Token {
                    kind: TokenKind::Text(text),
                    span: Span::new(start, i),
                });
            }
            b'+' | b'-' | b'*' | b'=' | b'(' | b')' | b',' | b';' => {
                i += 1;
                let kind = match bytes[start] {
                    b'+' => TokenKind::Plus,
                    b'-' => TokenKind::Minus,
                    b'*' => TokenKind::Star,
                    b'=' => TokenKind::Equals,
                    b'(' => TokenKind::OpenParen,
                    b')' => TokenKind::CloseParen,
                    b',' => TokenKind::Comma,
                    _ => TokenKind::Semicolon,
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i),
                });
            }
            _ => {
                let ch = source[i..].chars().next().unwrap_or('\u{fffd}');
                let hint = if ch == '/' {
                    "unexpected character `/` — division is not available yet; \
                     it arrives with the numeric types decision"
                        .to_string()
                } else {
                    format!("unexpected character `{ch}`")
                };
                return Err(Diagnostic::new(
                    codes::UNEXPECTED_CHARACTER,
                    hint,
                    Span::new(start, start + ch.len_utf8()),
                ));
            }
        }
    }
    Ok(tokens)
}

/// Lex a `"..."` literal starting at `start` (the opening quote).
/// Returns the decoded contents and the index just past the
/// closing quote. Escapes: `\n`, `\t`, `\"`, `\\`.
fn lex_text(source: &str, start: usize) -> Result<(String, usize), Diagnostic> {
    let mut text = String::new();
    let mut chars = source[start + 1..].char_indices();
    while let Some((offset, ch)) = chars.next() {
        let index = start + 1 + offset;
        match ch {
            '"' => return Ok((text, index + 1)),
            '\n' | '\r' => {
                return Err(Diagnostic::new(
                    codes::UNCLOSED_TEXT,
                    "this text is not closed — add a `\"` before the end of the line",
                    Span::new(start, index),
                ));
            }
            '\\' => match chars.next() {
                Some((_, 'n')) => text.push('\n'),
                Some((_, 't')) => text.push('\t'),
                Some((_, '"')) => text.push('"'),
                Some((_, '\\')) => text.push('\\'),
                Some((esc_offset, other)) => {
                    return Err(Diagnostic::new(
                        codes::UNKNOWN_ESCAPE,
                        format!(
                            "unknown escape `\\{other}` in text — \
                             use \\\\n, \\\\t, \\\\\" or \\\\\\\\"
                        ),
                        Span::new(
                            start + 1 + esc_offset - 1,
                            start + 1 + esc_offset + other.len_utf8(),
                        ),
                    ));
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::UNCLOSED_TEXT,
                        "this text is not closed — add a `\"` at the end",
                        Span::new(start, source.len()),
                    ));
                }
            },
            _ => text.push(ch),
        }
    }
    Err(Diagnostic::new(
        codes::UNCLOSED_TEXT,
        "this text is not closed — add a `\"` at the end",
        Span::new(start, source.len()),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
}

impl BinaryOp {
    pub fn symbol(&self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Integer {
        value: i64,
        span: Span,
    },
    Text {
        value: String,
        span: Span,
    },
    Name {
        name: String,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        /// Span of the operator, for diagnostics.
        span: Span,
    },
    Negate {
        inner: Box<Expr>,
        span: Span,
    },
    /// A call by name. In slice 2a only `show(...)` is valid;
    /// semantics reports other calls plainly. Parsing calls
    /// generally now means function syntax (slice 2c) does not
    /// change how call sites are written.
    Call {
        name: String,
        args: Vec<Expr>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Integer { span, .. }
            | Expr::Text { span, .. }
            | Expr::Name { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Negate { span, .. }
            | Expr::Call { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Define {
        name: String,
        name_span: Span,
        value: Expr,
    },
    Change {
        name: String,
        name_span: Span,
        value: Expr,
    },
    Assign {
        name: String,
        name_span: Span,
        value: Expr,
    },
    Expression(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

/// Maximum expression nesting. Bounds parser recursion so malformed
/// or hostile input cannot exhaust the stack.
pub const MAX_NESTING: usize = 128;

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    source_len: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_kind(&self) -> Option<&TokenKind> {
        self.peek().map(|t| &t.kind)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn end_span(&self) -> Span {
        Span::new(self.source_len, self.source_len)
    }

    fn skip_terminators(&mut self) {
        while matches!(
            self.peek_kind(),
            Some(TokenKind::Newline) | Some(TokenKind::Semicolon)
        ) {
            self.advance();
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek_kind(), Some(TokenKind::Newline)) {
            self.advance();
        }
    }

    fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        let mut statements = Vec::new();
        loop {
            self.skip_terminators();
            if self.peek().is_none() {
                break;
            }
            statements.push(self.parse_statement()?);
            // A statement ends at a newline, a semicolon, or the
            // end of the program. Anything else on the same line
            // is almost certainly two statements run together.
            match self.peek_kind() {
                None | Some(TokenKind::Newline) | Some(TokenKind::Semicolon) => {}
                Some(_) => {
                    let token = self.peek().expect("peeked token exists").clone();
                    return Err(Diagnostic::new(
                        codes::EXPECTED_STATEMENT_END,
                        "expected the end of the statement here — \
                         put each statement on its own line",
                        token.span,
                    ));
                }
            }
        }
        Ok(Program { statements })
    }

    fn parse_statement(&mut self) -> Result<Stmt, Diagnostic> {
        match self.peek_kind().cloned() {
            Some(TokenKind::Define) => {
                self.advance();
                let (name, name_span) = self.expect_name("define")?;
                self.expect_equals(&name)?;
                let value = self.parse_expression(0)?;
                Ok(Stmt::Define {
                    name,
                    name_span,
                    value,
                })
            }
            Some(TokenKind::Change) => {
                self.advance();
                let (name, name_span) = self.expect_name("change")?;
                self.expect_equals(&name)?;
                let value = self.parse_expression(0)?;
                Ok(Stmt::Change {
                    name,
                    name_span,
                    value,
                })
            }
            Some(TokenKind::Reserved(word)) => {
                let token = self.advance().expect("peeked token exists");
                Err(Diagnostic::new(
                    codes::RESERVED_NOT_YET,
                    format!("`{word}` is a reserved word and is not available yet"),
                    token.span,
                ))
            }
            Some(TokenKind::Name(name)) => {
                // Assignment is `name = expression`; anything else
                // starting with a name is an expression statement.
                let next = self.tokens.get(self.pos + 1).map(|t| &t.kind);
                if matches!(next, Some(TokenKind::Equals)) {
                    let name_token = self.advance().expect("peeked token exists");
                    self.advance(); // `=`
                    self.skip_newlines();
                    let value = self.parse_expression(0)?;
                    Ok(Stmt::Assign {
                        name,
                        name_span: name_token.span,
                        value,
                    })
                } else {
                    Ok(Stmt::Expression(self.parse_expression(0)?))
                }
            }
            _ => Ok(Stmt::Expression(self.parse_expression(0)?)),
        }
    }

    fn expect_name(&mut self, keyword: &str) -> Result<(String, Span), Diagnostic> {
        match self.advance() {
            Some(Token {
                kind: TokenKind::Name(name),
                span,
            }) => Ok((name, span)),
            Some(Token {
                kind: TokenKind::Show,
                span,
            }) => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                "`show` is built in and cannot be used as a name — choose another name",
                span,
            )),
            Some(Token {
                kind: TokenKind::Define | TokenKind::Change | TokenKind::Reserved(_),
                span,
            }) => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                format!(
                    "expected a name after `{keyword}` — that word is reserved, \
                     choose another name"
                ),
                span,
            )),
            Some(token) => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                format!("expected a name after `{keyword}`, like `{keyword} score = 0`"),
                token.span,
            )),
            None => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                format!("expected a name after `{keyword}`, like `{keyword} score = 0`"),
                self.end_span(),
            )),
        }
    }

    fn expect_equals(&mut self, name: &str) -> Result<(), Diagnostic> {
        match self.advance() {
            Some(Token {
                kind: TokenKind::Equals,
                ..
            }) => {
                self.skip_newlines();
                Ok(())
            }
            Some(token) => Err(Diagnostic::new(
                codes::EXPECTED_EQUALS,
                format!("expected `=` after `{name}`, like `define {name} = 0`"),
                token.span,
            )),
            None => Err(Diagnostic::new(
                codes::EXPECTED_EQUALS,
                format!("expected `=` after `{name}`, like `define {name} = 0`"),
                self.end_span(),
            )),
        }
    }

    /// expression := term ( ("+" | "-") term )* — left-associative.
    fn parse_expression(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_term(depth)?;
        loop {
            let op = match self.peek_kind() {
                Some(TokenKind::Plus) => BinaryOp::Add,
                Some(TokenKind::Minus) => BinaryOp::Subtract,
                _ => break,
            };
            let operator = self.advance().expect("peeked token exists");
            self.skip_newlines();
            let right = self.parse_term(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span: operator.span,
            };
        }
        Ok(left)
    }

    /// term := unary ( "*" unary )* — `*` binds tighter than `+`/`-`.
    fn parse_term(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary(depth)?;
        while matches!(self.peek_kind(), Some(TokenKind::Star)) {
            let operator = self.advance().expect("peeked token exists");
            self.skip_newlines();
            let right = self.parse_unary(depth)?;
            left = Expr::Binary {
                op: BinaryOp::Multiply,
                left: Box::new(left),
                right: Box::new(right),
                span: operator.span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        if matches!(self.peek_kind(), Some(TokenKind::Minus)) {
            let operator = self.advance().expect("peeked token exists");
            if depth >= MAX_NESTING {
                return Err(Diagnostic::new(
                    codes::TOO_DEEPLY_NESTED,
                    format!("expression is nested more than {MAX_NESTING} levels deep"),
                    operator.span,
                ));
            }
            let inner = self.parse_unary(depth + 1)?;
            return Ok(Expr::Negate {
                inner: Box::new(inner),
                span: operator.span,
            });
        }
        self.parse_primary(depth)
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        match self.advance() {
            Some(Token {
                kind: TokenKind::Integer(text),
                span,
            }) => match text.parse::<i64>() {
                Ok(value) => Ok(Expr::Integer { value, span }),
                Err(_) => Err(Diagnostic::new(
                    codes::INTEGER_OUT_OF_RANGE,
                    format!("integer literal `{text}` is out of range"),
                    span,
                )),
            },
            Some(Token {
                kind: TokenKind::Text(value),
                span,
            }) => Ok(Expr::Text { value, span }),
            Some(Token {
                kind: TokenKind::Name(name),
                span,
            }) => {
                if matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
                    self.parse_call(name, span, depth)
                } else {
                    Ok(Expr::Name { name, span })
                }
            }
            Some(Token {
                kind: TokenKind::Show,
                span,
            }) => {
                if matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
                    self.parse_call("show".to_string(), span, depth)
                } else {
                    Err(Diagnostic::new(
                        codes::EXPECTED_CALL_PAREN,
                        "`show` needs a value in brackets, like `show(score)`",
                        span,
                    ))
                }
            }
            Some(Token {
                kind: TokenKind::Reserved(word),
                span,
            }) => Err(Diagnostic::new(
                codes::RESERVED_NOT_YET,
                format!("`{word}` is a reserved word and is not available yet"),
                span,
            )),
            Some(Token {
                kind: TokenKind::OpenParen,
                span,
            }) => {
                if depth >= MAX_NESTING {
                    return Err(Diagnostic::new(
                        codes::TOO_DEEPLY_NESTED,
                        format!("expression is nested more than {MAX_NESTING} levels deep"),
                        span,
                    ));
                }
                self.skip_newlines();
                let inner = self.parse_expression(depth + 1)?;
                self.skip_newlines();
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::CloseParen,
                        ..
                    }) => Ok(inner),
                    Some(token) => Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_PAREN,
                        "expected `)` here",
                        token.span,
                    )),
                    None => Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_PAREN,
                        "expected `)` but the program ended",
                        self.end_span(),
                    )),
                }
            }
            Some(token) => Err(Diagnostic::new(
                codes::EXPECTED_EXPRESSION,
                "expected an expression here",
                token.span,
            )),
            None => Err(Diagnostic::new(
                codes::EXPECTED_EXPRESSION,
                "expected an expression but the program ended",
                self.end_span(),
            )),
        }
    }

    /// Parse `(args)` after a call name. The opening bracket is
    /// the next token.
    fn parse_call(&mut self, name: String, span: Span, depth: usize) -> Result<Expr, Diagnostic> {
        if depth >= MAX_NESTING {
            return Err(Diagnostic::new(
                codes::TOO_DEEPLY_NESTED,
                format!("expression is nested more than {MAX_NESTING} levels deep"),
                span,
            ));
        }
        self.advance(); // `(`
        self.skip_newlines();
        let mut args = Vec::new();
        if matches!(self.peek_kind(), Some(TokenKind::CloseParen)) {
            self.advance();
            return Ok(Expr::Call { name, args, span });
        }
        loop {
            args.push(self.parse_expression(depth + 1)?);
            self.skip_newlines();
            match self.advance() {
                Some(Token {
                    kind: TokenKind::Comma,
                    ..
                }) => {
                    self.skip_newlines();
                }
                Some(Token {
                    kind: TokenKind::CloseParen,
                    ..
                }) => break,
                Some(token) => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CALL_PAREN,
                        "expected `,` or `)` here",
                        token.span,
                    ));
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_PAREN,
                        "expected `)` but the program ended",
                        self.end_span(),
                    ));
                }
            }
        }
        Ok(Expr::Call { name, args, span })
    }
}

/// Lex and parse a whole program.
pub fn parse(source: &str) -> Result<Program, Diagnostic> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        source_len: source.len(),
    };
    parser.parse_program()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err_code(source: &str) -> &'static str {
        parse(source).expect_err("source should not parse").code
    }

    #[test]
    fn lexes_names_keywords_and_operators_with_spans() {
        let tokens = lex("define score = 2").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Define);
        assert_eq!(tokens[1].kind, TokenKind::Name("score".into()));
        assert_eq!(tokens[1].span, Span::new(7, 12));
        assert_eq!(tokens[2].kind, TokenKind::Equals);
        assert_eq!(tokens[3].kind, TokenKind::Integer("2".into()));
    }

    #[test]
    fn parses_the_first_real_program() {
        let program = parse(
            "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nshow(score)\nscore = score + 1\nshow(score)\n",
        )
        .unwrap();
        assert_eq!(program.statements.len(), 6);
        assert!(matches!(program.statements[0], Stmt::Define { .. }));
        assert!(matches!(program.statements[1], Stmt::Change { .. }));
        assert!(matches!(program.statements[4], Stmt::Assign { .. }));
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        let program = parse("show(2 + 3 * 4)").unwrap();
        match &program.statements[0] {
            Stmt::Expression(Expr::Call { args, .. }) => match &args[0] {
                Expr::Binary {
                    op: BinaryOp::Add,
                    right,
                    ..
                } => assert!(matches!(
                    **right,
                    Expr::Binary {
                        op: BinaryOp::Multiply,
                        ..
                    }
                )),
                other => panic!("expected Add at top, got {other:?}"),
            },
            other => panic!("expected show call, got {other:?}"),
        }
    }

    #[test]
    fn subtraction_and_unary_minus_parse() {
        assert!(parse("show(10 - 3 - 2)").is_ok());
        assert!(parse("show(-5)").is_ok());
        assert!(parse("show(-(2 + 3))").is_ok());
        assert!(parse("show(2 - -3)").is_ok());
    }

    #[test]
    fn comments_semicolons_and_blank_lines_are_fine() {
        let program = parse("# heading\n\nshow(1); show(2) # trailing\n").unwrap();
        assert_eq!(program.statements.len(), 2);
    }

    #[test]
    fn crlf_and_lf_behave_identically() {
        let lf = parse("define x = 1\nshow(x)\n").unwrap();
        let crlf = parse("define x = 1\r\nshow(x)\r\n").unwrap();
        assert_eq!(lf.statements.len(), crlf.statements.len());
    }

    #[test]
    fn expression_may_continue_after_an_operator() {
        assert!(parse("show(2 +\n3)").is_ok());
        assert!(parse("define total =\n  40 + 2\nshow(total)").is_ok());
    }

    #[test]
    fn text_literals_decode_escapes() {
        let tokens = lex(r#"show("a\nb\t\"c\\")"#).unwrap();
        assert_eq!(tokens[2].kind, TokenKind::Text("a\nb\t\"c\\".into()));
    }

    #[test]
    fn rejects_unclosed_text_and_bad_escapes() {
        assert_eq!(err_code("show(\"hello)"), codes::UNCLOSED_TEXT);
        assert_eq!(err_code("show(\"hello\n\")"), codes::UNCLOSED_TEXT);
        assert_eq!(err_code(r#"show("a\qb")"#), codes::UNKNOWN_ESCAPE);
    }

    #[test]
    fn rejects_missing_name_equals_and_statement_end() {
        assert_eq!(err_code("define = 3"), codes::EXPECTED_NAME);
        assert_eq!(err_code("define show = 3"), codes::EXPECTED_NAME);
        assert_eq!(err_code("define score 3"), codes::EXPECTED_EQUALS);
        assert_eq!(err_code("show(1) show(2)"), codes::EXPECTED_STATEMENT_END);
    }

    #[test]
    fn rejects_unexpected_character_and_division_for_now() {
        assert_eq!(err_code("show(2 & 3)"), codes::UNEXPECTED_CHARACTER);
        let diagnostic = parse("show(6 / 2)").unwrap_err();
        assert_eq!(diagnostic.code, codes::UNEXPECTED_CHARACTER);
        assert!(diagnostic.message.contains("division is not available yet"));
    }

    #[test]
    fn reserved_words_are_plain_diagnostics() {
        assert_eq!(err_code("if true"), codes::RESERVED_NOT_YET);
        assert_eq!(err_code("define if = 3"), codes::EXPECTED_NAME);
    }

    #[test]
    fn show_without_brackets_teaches_the_form() {
        let diagnostic = parse("show score").unwrap_err();
        assert_eq!(diagnostic.code, codes::EXPECTED_CALL_PAREN);
        assert!(diagnostic.message.contains("show(score)"));
    }

    #[test]
    fn rejects_missing_operand_and_close_paren() {
        assert_eq!(err_code("show(2 +)"), codes::EXPECTED_EXPRESSION);
        assert_eq!(err_code("show((2 + 3)"), codes::EXPECTED_CLOSE_PAREN);
        assert_eq!(err_code("define x ="), codes::EXPECTED_EXPRESSION);
    }

    #[test]
    fn rejects_out_of_range_literal() {
        assert_eq!(
            err_code("show(9223372036854775808)"),
            codes::INTEGER_OUT_OF_RANGE
        );
        assert!(parse("show(9223372036854775807)").is_ok());
    }

    #[test]
    fn bounds_nesting_depth() {
        let deep = format!("show({}2{})", "(".repeat(500), ")".repeat(500));
        assert_eq!(err_code(&deep), codes::TOO_DEEPLY_NESTED);
        let negated = format!("show({}2)", "-".repeat(500));
        assert_eq!(err_code(&negated), codes::TOO_DEEPLY_NESTED);
    }

    #[test]
    fn empty_and_comment_only_programs_parse() {
        assert_eq!(parse("").unwrap().statements.len(), 0);
        assert_eq!(parse("# nothing yet\n").unwrap().statements.len(), 0);
    }

    #[test]
    fn line_col_is_one_based() {
        let source = "show(2 +\n  &)";
        let diagnostic = parse(source).unwrap_err();
        assert_eq!(diagnostic.span.line_col(source), (2, 3));
    }
}
