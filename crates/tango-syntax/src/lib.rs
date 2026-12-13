//! Lexer, parser, AST and diagnostics for TangoCode.
//!
//! Work order 1 implements a deliberately tiny, provisional grammar:
//! a program is one integer expression built from integer literals,
//! `+` and parentheses, with an optional trailing semicolon.
//!
//! This is an experiment to prove the pipeline end to end, not the
//! final TangoCode grammar. In particular:
//! - no output keyword (`print`/`show`/…) is invented here, because
//!   Jason decided on 13 December 2026 that new syntax goes through
//!   beginner usability tests first. The CLI prints the value of the
//!   program expression instead.
//! - integer literals are checked `i64` values for now. Numeric
//!   widths, `Decimal`/`Float64` and literal defaults are still open
//!   design questions (see the TangoCode reference).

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
/// - TC001 unexpected character
/// - TC002 integer literal out of range
/// - TC003 expected an expression
/// - TC004 expected the end of the program
/// - TC005 expected `)`
/// - TC006 expression nested too deeply
/// - TC101 integer overflow (raised by the runtime)
pub mod codes {
    pub const UNEXPECTED_CHARACTER: &str = "TC001";
    pub const INTEGER_OUT_OF_RANGE: &str = "TC002";
    pub const EXPECTED_EXPRESSION: &str = "TC003";
    pub const EXPECTED_END: &str = "TC004";
    pub const EXPECTED_CLOSE_PAREN: &str = "TC005";
    pub const TOO_DEEPLY_NESTED: &str = "TC006";
    pub const INTEGER_OVERFLOW: &str = "TC101";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Raw digits; range-checking happens in the parser so the
    /// diagnostic can point at the whole literal.
    Integer(String),
    Plus,
    OpenParen,
    CloseParen,
    Semicolon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Split `source` into tokens. Whitespace (including newlines) is
/// skipped. Any other character is a TC001 diagnostic.
pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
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
            b'+' => {
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::Plus,
                    span: Span::new(start, i),
                });
            }
            b'(' => {
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::OpenParen,
                    span: Span::new(start, i),
                });
            }
            b')' => {
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::CloseParen,
                    span: Span::new(start, i),
                });
            }
            b';' => {
                i += 1;
                tokens.push(Token {
                    kind: TokenKind::Semicolon,
                    span: Span::new(start, i),
                });
            }
            _ => {
                // Advance over one whole character so the span and
                // message are correct for non-ASCII input too.
                let ch = source[i..].chars().next().unwrap_or('\u{fffd}');
                return Err(Diagnostic::new(
                    codes::UNEXPECTED_CHARACTER,
                    format!("unexpected character `{ch}`"),
                    Span::new(start, start + ch.len_utf8()),
                ));
            }
        }
    }
    Ok(tokens)
}

/// The abstract syntax tree for the Work order 1 grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Integer {
        value: i64,
        span: Span,
    },
    Add {
        left: Box<Expr>,
        right: Box<Expr>,
        /// Span of the `+` operator, for overflow diagnostics.
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Integer { span, .. } => *span,
            Expr::Add { span, .. } => *span,
        }
    }
}

/// Maximum parenthesis nesting. Bounds parser recursion so malformed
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

    fn parse_program(&mut self) -> Result<Expr, Diagnostic> {
        let expr = self.parse_expression(0)?;
        // One optional trailing semicolon. Statement termination in
        // the full language is still an open design question.
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
            self.advance();
        }
        if let Some(token) = self.peek() {
            return Err(Diagnostic::new(
                codes::EXPECTED_END,
                "expected the end of the program here",
                token.span,
            ));
        }
        Ok(expr)
    }

    /// expression := primary ( "+" primary )*   — left-associative.
    /// The loop is iterative, so a long addition chain does not
    /// recurse in the parser.
    fn parse_expression(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_primary(depth)?;
        while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Plus)) {
            let plus = self.advance().expect("peeked token exists");
            let right = self.parse_primary(depth)?;
            left = Expr::Add {
                left: Box::new(left),
                right: Box::new(right),
                span: plus.span,
            };
        }
        Ok(left)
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
                let inner = self.parse_expression(depth + 1)?;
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
}

/// Lex and parse a whole program.
pub fn parse(source: &str) -> Result<Expr, Diagnostic> {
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
    fn lexes_integers_and_plus_with_spans() {
        let tokens = lex("2 + 34").unwrap();
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[0].kind, TokenKind::Integer("2".into()));
        assert_eq!(tokens[0].span, Span::new(0, 1));
        assert_eq!(tokens[1].kind, TokenKind::Plus);
        assert_eq!(tokens[2].kind, TokenKind::Integer("34".into()));
        assert_eq!(tokens[2].span, Span::new(4, 6));
    }

    #[test]
    fn parses_addition_left_associatively() {
        let expr = parse("2 + 3 + 4").unwrap();
        match expr {
            Expr::Add { left, right, .. } => {
                assert!(matches!(*left, Expr::Add { .. }));
                assert!(matches!(*right, Expr::Integer { value: 4, .. }));
            }
            other => panic!("expected Add, got {other:?}"),
        }
    }

    #[test]
    fn parses_parentheses_and_trailing_semicolon() {
        assert!(parse("(2 + 3);").is_ok());
        assert!(parse("  2\n+\n3  ").is_ok());
    }

    #[test]
    fn rejects_unexpected_character() {
        assert_eq!(err_code("2 & 3"), codes::UNEXPECTED_CHARACTER);
        assert_eq!(err_code("2 * 3"), codes::UNEXPECTED_CHARACTER);
    }

    #[test]
    fn rejects_missing_operand() {
        assert_eq!(err_code("2 +"), codes::EXPECTED_EXPRESSION);
        assert_eq!(err_code(""), codes::EXPECTED_EXPRESSION);
        assert_eq!(err_code("+ 2"), codes::EXPECTED_EXPRESSION);
    }

    #[test]
    fn rejects_trailing_tokens() {
        assert_eq!(err_code("2 3"), codes::EXPECTED_END);
    }

    #[test]
    fn rejects_missing_close_paren() {
        assert_eq!(err_code("(2 + 3"), codes::EXPECTED_CLOSE_PAREN);
    }

    #[test]
    fn rejects_out_of_range_literal() {
        assert_eq!(err_code("9223372036854775808"), codes::INTEGER_OUT_OF_RANGE);
        assert!(parse("9223372036854775807").is_ok());
    }

    #[test]
    fn bounds_nesting_depth() {
        let deep = format!("{}2{}", "(".repeat(500), ")".repeat(500));
        assert_eq!(err_code(&deep), codes::TOO_DEEPLY_NESTED);
    }

    #[test]
    fn line_col_is_one_based() {
        let source = "2 +\n  &";
        let diagnostic = parse(source).unwrap_err();
        assert_eq!(diagnostic.span.line_col(source), (2, 3));
    }
}
