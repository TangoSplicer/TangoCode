//! Lexer, parser, AST and diagnostics for TangoCode.
//!
//! Slice 2a implemented statements: `define`/`change` bindings,
//! assignment, `show(...)` output (ADR 0002), `Text` literals,
//! integer arithmetic `+ - *`, `#` comments, newline statement
//! endings. Slice 2b adds `Bool` (`true`/`false`), comparisons,
//! word logic (`and`/`or`/`not`, short-circuiting), `if`/`else`,
//! blocks with lexical scope, and `while` loops with
//! `break`/`continue`. Slice 2c adds `function` definitions with
//! typed parameters and return type, final-expression results,
//! `return`, and recursion. Slice 2d adds numerics per ADR 0005:
//! `Decimal` fractional literals, explicit `Float64`, division
//! and remainder, and checked type annotations. Beginner-friendliness is decided by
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
    /// Module file this span belongs to, when not the main file.
    /// Spans are per-file offsets, so rendering a module error
    /// against the main source points at an innocent line.
    pub file: Option<String>,
    pub file_source: Option<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            message: message.into(),
            span,
            file: None,
            file_source: None,
        }
    }

    pub fn in_file(mut self, file: &str, source: &str) -> Self {
        if self.file.is_none() {
            self.file = Some(file.to_string());
            self.file_source = Some(source.to_string());
        }
        self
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
/// - TC014 expected a block `{ ... }`
/// - TC015 expected `}`
/// - TC016 comparisons cannot be chained
/// - TC017 expected a type name
/// - TC018 expected `:`/`->` in a function header
/// - TC019 malformed number literal
///
/// Semantics (TC2xx, raised by tango-semantics):
/// - TC201 unknown name
/// - TC202 cannot change a `define` binding
/// - TC203 name already defined
/// - TC204 type mismatch
/// - TC205 `show` needs exactly one value
/// - TC206 tried to call a value
/// - TC207 `break`/`continue` outside a loop
/// - TC208 condition is not Bool
/// - TC209 `return`/nested function in the wrong place
/// - TC210 function result missing or wrong type
/// - TC211 wrong arguments in a call
/// - TC212-TC229 Result/Option/match/try, modules, tasks;
///   TC217/TC218/TC221/TC226 retired experimental (see CATALOGUE)
///
/// Runtime (TC1xx):
/// - TC101 integer overflow
/// - TC102 loop iteration limit reached
/// - TC103 call depth limit reached
/// - TC104 division by zero
/// - TC105 non-finite or domain error
/// - TC106 conversion failed
/// - TC107 index out of bounds
/// - TC108 memory limit (list/map/text growth cap)
/// - TC109 internal error (host thread failed; never a panic)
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
    pub const EXPECTED_BLOCK: &str = "TC014";
    pub const EXPECTED_CLOSE_BRACE: &str = "TC015";
    pub const CHAINED_COMPARISON: &str = "TC016";
    pub const EXPECTED_TYPE: &str = "TC017";
    pub const EXPECTED_ARROW: &str = "TC018";
    pub const MALFORMED_NUMBER: &str = "TC019";
    pub const INTEGER_OVERFLOW: &str = "TC101";
    pub const LOOP_LIMIT: &str = "TC102";
    pub const CALL_DEPTH_LIMIT: &str = "TC103";
    pub const DIVISION_BY_ZERO: &str = "TC104";
    pub const NON_FINITE: &str = "TC105";
    pub const CONVERSION_FAILED: &str = "TC106";
    pub const UNKNOWN_NAME: &str = "TC201";
    pub const CANNOT_CHANGE_DEFINE: &str = "TC202";
    pub const ALREADY_DEFINED: &str = "TC203";
    pub const TYPE_MISMATCH: &str = "TC204";
    pub const SHOW_ARITY: &str = "TC205";
    pub const CALLING_A_VALUE: &str = "TC206";
    pub const BREAK_OUTSIDE_LOOP: &str = "TC207";
    pub const CONDITION_NOT_BOOL: &str = "TC208";
    pub const RETURN_OUTSIDE_FUNCTION: &str = "TC209";
    pub const RESULT_MISMATCH: &str = "TC210";
    pub const WRONG_ARGUMENTS: &str = "TC211";
    pub const RESULT_NEEDS_CONTEXT: &str = "TC212";
    pub const MATCH_NOT_RESULT: &str = "TC213";
    pub const MATCH_NOT_EXHAUSTIVE: &str = "TC214";
    pub const RESULT_DROPPED: &str = "TC215";
    pub const TRY_MISPLACED: &str = "TC216";
    pub const EXPERIMENTAL_REQUIRED: &str = "TC217";
    pub const MODULES_EXPERIMENTAL: &str = "TC218";
    pub const MODULE_NOT_FOUND: &str = "TC219";
    pub const MODULE_CYCLE: &str = "TC220";
    pub const TEXT_EXPERIMENTAL: &str = "TC221";
    pub const MODULE_NAME_CLASH: &str = "TC222";
    pub const MODULE_TOP_LEVEL: &str = "TC223";
    pub const USE_NOT_AT_TOP: &str = "TC224";
    pub const MODULE_LIMIT: &str = "TC225";
    pub const ASYNC_EXPERIMENTAL: &str = "TC226";
    pub const TASK_MISUSE: &str = "TC227";
    pub const OPTION_NEEDS_CONTEXT: &str = "TC228";
    pub const OPTION_DROPPED: &str = "TC229";
    pub const INDEX_OUT_OF_BOUNDS: &str = "TC107";
    pub const MEMORY_LIMIT: &str = "TC108";
    pub const INTERNAL_ERROR: &str = "TC109";
    /// Every diagnostic code: (code, short name, plain explanation, retired).
    /// Single source for `tango explain`, docs/errors.md and the spec;
    /// tests keep all three in step. Retired codes stay listed forever
    /// so old messages remain explainable; they are never raised again.
    pub const CATALOGUE: &[(&str, &str, &str, bool)] = &[
        ("TC001", "Unexpected character", "That character is not part of TangoCode here. Remove it or check for a typo.", false),
        ("TC002", "Integer too large", "That whole number is too large. Use a smaller number or Decimal.", false),
        ("TC003", "Expected a value", "A value is missing here, like a number, text or name.", false),
        ("TC004", "Expected end of program", "Extra writing follows the end of the program. Remove it.", false),
        ("TC005", "Expected closing bracket", "A closing bracket ) is missing.", false),
        ("TC006", "Nested too deeply", "This is nested too deeply. Split it into smaller named steps.", false),
        ("TC007", "Expected a name", "A name is missing here.", false),
        ("TC008", "Expected equals", "Use = to give the name its value, like define score = 0.", false),
        ("TC009", "Expected end of statement", "Something extra follows this statement. Check for a missing bracket or operator.", false),
        ("TC010", "Text not closed", "Text needs a closing quote mark.", false),
        ("TC011", "Unknown escape in text", "That backslash escape is not one TangoCode knows. Check the text.", false),
        ("TC012", "Expected call brackets", "Calls use brackets, like show(score), and separate values with commas.", false),
        ("TC013", "Word not available yet", "That word is reserved for later and does not work yet.", false),
        ("TC014", "Expected a block", "A block in braces { ... } is expected here.", false),
        ("TC015", "Expected closing brace", "A closing brace } is missing.", false),
        ("TC016", "Chained comparison", "Comparisons cannot be chained. Write them separately with and.", false),
        ("TC017", "Expected a type", "A type is expected here, like Int, Decimal, Float64, Text or Bool.", false),
        ("TC018", "Expected function header", "A function header needs : types and -> result type.", false),
        ("TC019", "Malformed number", "That number is written in a way TangoCode cannot read. Check it.", false),
        ("TC101", "Integer overflow", "That whole-number answer is too large and was stopped instead of wrapping round.", false),
        ("TC102", "Loop or step limit", "The program took too many steps and was stopped. Check for a loop that never ends.", false),
        ("TC103", "Call depth limit", "Functions called each other too deeply. Check for recursion with no stopping case.", false),
        ("TC104", "Division by zero", "Cannot divide by zero.", false),
        ("TC105", "Maths domain error", "That maths has no real answer here, like the square root of a negative number.", false),
        ("TC106", "Conversion failed", "That value cannot be converted that way. Only numbers convert, and only when they fit.", false),
        ("TC107", "Index out of bounds", "That position is outside the list. Positions start at 0.", false),
        ("TC108", "Memory limit", "A list, map or text grew too large and was stopped to protect memory.", false),
        ("TC109", "Internal error", "Something went wrong inside TangoCode itself. That is a TangoCode bug, not your code.", false),
        ("TC201", "Unknown name", "Check the spelling, or define it first with define name = ... .", false),
        ("TC202", "Cannot change define", "define never changes. Use change if it needs to. tango fix can do this for you.", false),
        ("TC203", "Name already defined", "That name is already defined here. Pick a new name or remove one.", false),
        ("TC204", "Type mismatch", "Types do not match. TangoCode never silently converts; convert explicitly, like Decimal(x).", false),
        ("TC205", "show needs one value", "show needs exactly one value in brackets, like show(score).", false),
        ("TC206", "Calling a value", "Only a function can be called with brackets. That name holds a value.", false),
        ("TC207", "break or continue outside loop", "break and continue only work inside a while or for each loop.", false),
        ("TC208", "Condition is not Bool", "A condition must be true or false, not a number or text.", false),
        ("TC209", "return in wrong place", "return only works inside a function.", false),
        ("TC210", "Function result mismatch", "A function final expression must match its declared -> Type.", false),
        ("TC211", "Wrong call arguments", "Wrong arguments in a call. Check how many values it takes and their types.", false),
        ("TC212", "Result needs context", "success and failure need the full Result type. Annotate it, like define r: Result<Int, Text> = success(1).", false),
        ("TC213", "match needs Result, Option or record", "match needs a Result, Option or record value.", false),
        ("TC214", "match not exhaustive", "A match must cover every case: success and failure, or some and none.", false),
        ("TC215", "Result dropped", "A Result cannot be ignored or shown. match it, or pass it on with try.", false),
        ("TC216", "try in wrong place", "try only works inside a function that returns a Result with the same error type.", false),
        ("TC217", "Retired: experimental pack", "Retired code. That feature is stable now; just run it without trying.", true),
        ("TC218", "Retired: modules experimental", "Retired code. Modules are stable now; just run it.", true),
        ("TC219", "Module not found", "That module file cannot be found. Check the name and that it sits beside the file that uses it.", false),
        ("TC220", "Module cycle", "Modules use each other in a circle. Break the circle.", false),
        ("TC221", "Retired: text experimental", "Retired code. Text features are stable now; just run it.", true),
        ("TC222", "Module name clash", "Two modules provide the same public name. Rename one.", false),
        ("TC223", "Module top level", "A module file may only contain use, function, record and define. Move the rest into your main program.", false),
        ("TC224", "use not at top", "use lines must sit at the top of the file.", false),
        ("TC225", "Module limit", "Too many modules, or modules nested too deeply.", false),
        ("TC226", "Retired: async experimental", "Retired code. Tasks are stable now; just run it.", true),
        ("TC227", "Task misuse", "That task was used in a way tasks do not allow, like awaiting it twice.", false),
        ("TC228", "Option needs context", "some and none need the full Option type. Annotate it, like define answer: Option<Int> = none.", false),
        ("TC229", "Option dropped", "An Option cannot be ignored or shown. match it with some(name) and none.", false),
    ];

    /// Plain explanation for a code, case-insensitive. None if unknown.
    pub fn explain_code(code: &str) -> Option<&'static str> {
        CATALOGUE
            .iter()
            .find(|(c, _, _, _)| c.eq_ignore_ascii_case(code))
            .map(|(_, _, text, _)| *text)
    }
}

/// Words reserved by the agreed design. `define`/`change`/`show`
/// work in slice 2a; the rest are reserved so programs written now
/// do not break when they arrive, and using one is a plain
/// "not available yet" diagnostic rather than a confusing parse.
pub const RESERVED_WORDS: &[&str] = &[
    "define", "change", "show", "if", "else", "while", "and", "or", "not", "break", "continue",
    "true", "false", "function", "when", "prepare", "start", "await", "return", "match", "try",
    "success", "failure", "for", "record", "use", "public", "stop", "some", "none",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Raw digits; range-checking happens in the parser so the
    /// diagnostic can point at the whole literal.
    Integer(String),
    /// Raw decimal literal text; parsed in the parser.
    Decimal(String),
    /// Decoded text literal contents.
    Text(String),
    Name(String),
    Bool(bool),
    Define,
    Change,
    Show,
    If,
    Else,
    While,
    And,
    Or,
    Not,
    Break,
    Continue,
    Function,
    Match,
    Try,
    For,
    Record,
    Use,
    Public,
    Return,
    Colon,
    Arrow,
    Slash,
    Percent,
    FatArrow,
    /// A reserved word that is not implemented yet.
    Reserved(String),
    Plus,
    Minus,
    Star,
    Equals,
    EqEq,
    NotEq,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    OpenParen,
    CloseParen,
    OpenBrace,
    OpenBracket,
    CloseBracket,
    Dot,
    CloseBrace,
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
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
            }
            b'0'..=b'9' => {
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
                let mut is_decimal = false;
                if i < bytes.len() && bytes[i] == b'.' {
                    // A dot must be followed by digits: `1.` is a
                    // malformed number, not 1 then something else.
                    if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                        is_decimal = true;
                        i += 1;
                        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                            i += 1;
                        }
                    } else {
                        return Err(Diagnostic::new(
                            codes::MALFORMED_NUMBER,
                            "this number looks unfinished — write digits after the `.`, like `1.5`, or remove the dot",
                            Span::new(start, i + 1),
                        ));
                    }
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let mut j = i + 1;
                    if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j].is_ascii_digit() {
                        is_decimal = true;
                        i = j;
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    } else {
                        return Err(Diagnostic::new(
                            codes::MALFORMED_NUMBER,
                            "this number looks unfinished — write digits after the `e`, like `1.5e3`",
                            Span::new(start, j),
                        ));
                    }
                }
                let text = source[start..i].replace('_', "");
                tokens.push(Token {
                    kind: if is_decimal {
                        TokenKind::Decimal(text)
                    } else {
                        TokenKind::Integer(text)
                    },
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
                    "if" => TokenKind::If,
                    "else" => TokenKind::Else,
                    "while" => TokenKind::While,
                    "and" => TokenKind::And,
                    "or" => TokenKind::Or,
                    "not" => TokenKind::Not,
                    "break" => TokenKind::Break,
                    "continue" => TokenKind::Continue,
                    "function" => TokenKind::Function,
                    "match" => TokenKind::Match,
                    "try" => TokenKind::Try,
                    "for" => TokenKind::For,
                    "record" => TokenKind::Record,
                    "use" => TokenKind::Use,
                    "public" => TokenKind::Public,
                    "return" => TokenKind::Return,
                    "true" => TokenKind::Bool(true),
                    "false" => TokenKind::Bool(false),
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
            b'+' | b'*' | b'/' | b'%' | b'(' | b')' | b'{' | b'}' | b',' | b';' | b':' | b'['
            | b']' | b'.' => {
                i += 1;
                let kind = match bytes[start] {
                    b'+' => TokenKind::Plus,
                    b'/' => TokenKind::Slash,
                    b'%' => TokenKind::Percent,
                    b':' => TokenKind::Colon,
                    b'*' => TokenKind::Star,
                    b'(' => TokenKind::OpenParen,
                    b')' => TokenKind::CloseParen,
                    b'{' => TokenKind::OpenBrace,
                    b'[' => TokenKind::OpenBracket,
                    b']' => TokenKind::CloseBracket,
                    b'.' => TokenKind::Dot,
                    b'}' => TokenKind::CloseBrace,
                    b',' => TokenKind::Comma,
                    _ => TokenKind::Semicolon,
                };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i),
                });
            }
            b'-' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    i += 2;
                    tokens.push(Token {
                        kind: TokenKind::Arrow,
                        span: Span::new(start, i),
                    });
                } else {
                    i += 1;
                    tokens.push(Token {
                        kind: TokenKind::Minus,
                        span: Span::new(start, i),
                    });
                }
            }
            b'=' | b'!' | b'<' | b'>' => {
                // Two-character operators first: == != <= >=
                if bytes[start] == b'=' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    tokens.push(Token {
                        kind: TokenKind::FatArrow,
                        span: Span::new(start, start + 2),
                    });
                    i += 2;
                    continue;
                }
                let two = i + 1 < bytes.len() && bytes[i + 1] == b'=';
                let kind = match (bytes[start], two) {
                    (b'=', true) => TokenKind::EqEq,
                    (b'=', false) => TokenKind::Equals,
                    (b'!', true) => TokenKind::NotEq,
                    (b'<', true) => TokenKind::LessEq,
                    (b'<', false) => TokenKind::Less,
                    (b'>', true) => TokenKind::GreaterEq,
                    (b'>', false) => TokenKind::Greater,
                    _ => {
                        return Err(Diagnostic::new(
                            codes::UNEXPECTED_CHARACTER,
                            "unexpected character `!` — use `not` for logic, or `!=` for not equal",
                            Span::new(start, start + 1),
                        ));
                    }
                };
                i += if two { 2 } else { 1 };
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i),
                });
            }
            _ => {
                let ch = source[i..].chars().next().unwrap_or('\u{fffd}');
                let hint = if ch == '&' || ch == '|' {
                    format!("unexpected character `{ch}` — TangoCode uses the words `and` and `or`")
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
/// closing quote. Escapes: `\n`, `\r`, `\t`, `\"`, `\\`
/// (`\r` added 0.113.0 so tools can name a carriage return).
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
                Some((_, 'r')) => text.push('\r'),
                Some((_, 't')) => text.push('\t'),
                Some((_, '"')) => text.push('"'),
                Some((_, '\\')) => text.push('\\'),
                Some((esc_offset, other)) => {
                    return Err(Diagnostic::new(
                        codes::UNKNOWN_ESCAPE,
                        format!(
                            "unknown escape `\\{other}` in text — \
                             use \\\\n, \\\\r, \\\\t, \\\\\" or \\\\\\\\"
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
            '{' => {
                if matches!(chars.clone().next(), Some((_, '{'))) {
                    chars.next();
                    text.push('{');
                } else {
                    text.push('\u{1}');
                }
            }
            '}' => {
                if matches!(chars.clone().next(), Some((_, '}'))) {
                    chars.next();
                    text.push('}');
                } else {
                    text.push('\u{2}');
                }
            }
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
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

impl BinaryOp {
    pub fn symbol(&self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Remainder => "%",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessOrEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterOrEqual => ">=",
            BinaryOp::And => "and",
            BinaryOp::Or => "or",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Integer {
        value: i64,
        span: Span,
    },
    Decimal {
        /// Coefficient; value is coefficient / 10^scale.
        coefficient: i128,
        scale: i32,
        span: Span,
    },
    Text {
        value: String,
        span: Span,
    },
    Interpolated {
        parts: Vec<TextPart>,
        span: Span,
    },
    Bool {
        value: bool,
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
    Unary {
        op: UnaryOp,
        inner: Box<Expr>,
        span: Span,
    },
    /// A call by name. In slice 2a only `show(...)` is valid;
    /// semantics reports other calls plainly. Parsing calls
    /// generally now means function syntax (slice 2c) does not
    /// change how call sites are written.
    Success {
        value: Box<Expr>,
        span: Span,
    },
    Failure {
        value: Box<Expr>,
        span: Span,
    },
    Some {
        value: Box<Expr>,
        span: Span,
    },
    None {
        span: Span,
    },
    Try {
        value: Box<Expr>,
        span: Span,
    },
    Prepare {
        value: Box<Expr>,
        span: Span,
    },
    Start {
        value: Box<Expr>,
        span: Span,
    },
    Stop {
        value: Box<Expr>,
        span: Span,
    },
    Await {
        value: Box<Expr>,
        span: Span,
    },
    Match {
        value: Box<Expr>,
        branches: Vec<MatchBranch>,
        span: Span,
    },
    List {
        items: Vec<Expr>,
        span: Span,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    Property {
        target: Box<Expr>,
        field: String,
        span: Span,
    },
    Map {
        entries: Vec<(Expr, Expr)>,
        span: Span,
    },
    RecordValue {
        name: String,
        fields: Vec<(String, Expr)>,
        span: Span,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        span: Span,
    },
    Closure {
        params: Vec<Param>,
        return_type: TypeName,
        body: Vec<Stmt>,
        span: Span,
    },
    When {
        source: Box<Expr>,
        body: Vec<Stmt>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextPart {
    Literal(String),
    Value(Box<Expr>),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Integer { span, .. }
            | Expr::Decimal { span, .. }
            | Expr::Text { span, .. }
            | Expr::Interpolated { span, .. }
            | Expr::Name { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Bool { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Success { span, .. }
            | Expr::Failure { span, .. }
            | Expr::Some { span, .. }
            | Expr::None { span }
            | Expr::Try { span, .. }
            | Expr::Prepare { span, .. }
            | Expr::Start { span, .. }
            | Expr::Stop { span, .. }
            | Expr::Await { span, .. }
            | Expr::Match { span, .. }
            | Expr::List { span, .. }
            | Expr::Index { span, .. }
            | Expr::Property { span, .. }
            | Expr::Map { span, .. }
            | Expr::RecordValue { span, .. }
            | Expr::Call { span, .. }
            | Expr::Closure { span, .. }
            | Expr::When { span, .. } => *span,
        }
    }
}

/// A type written in source, e.g. a parameter or return type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeName {
    Int,
    Decimal,
    Float64,
    Text,
    Bool,
    Unit,
    Angle,
    List(Box<TypeName>),
    Map(Box<TypeName>, Box<TypeName>),
    Named(String),
    Result(Box<TypeName>, Box<TypeName>),
    Option(Box<TypeName>),
    Task(Box<TypeName>),
    Function(Vec<TypeName>, Box<TypeName>),
    Duration,
}

impl TypeName {
    pub fn name(&self) -> String {
        match self {
            TypeName::Int => "Int".to_string(),
            TypeName::Decimal => "Decimal".to_string(),
            TypeName::Float64 => "Float64".to_string(),
            TypeName::Text => "Text".to_string(),
            TypeName::Bool => "Bool".to_string(),
            TypeName::Unit => "Unit".to_string(),
            TypeName::Angle => "Angle".to_string(),
            TypeName::List(inner) => format!("List<{}>", inner.name()),
            TypeName::Map(key, value) => format!("Map<{}, {}>", key.name(), value.name()),
            TypeName::Named(name) => name.clone(),
            TypeName::Result(ok, err) => format!("Result<{}, {}>", ok.name(), err.name()),
            TypeName::Option(inner) => format!("Option<{}>", inner.name()),
            TypeName::Task(inner) => format!("Task<{}>", inner.name()),
            TypeName::Function(params, result) => format!(
                "Function<({}) -> {}>",
                params
                    .iter()
                    .map(|p| p.name())
                    .collect::<Vec<_>>()
                    .join(", "),
                result.name()
            ),
            TypeName::Duration => "Duration".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Success(String, Span),
    Failure(String, Span),
    Some(String, Span),
    None(Span),
    Record {
        name: String,
        fields: Vec<(String, String)>,
        span: Span,
    },
    Wildcard(Span),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchBody {
    Expression(Expr),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchBranch {
    pub pattern: Pattern,
    pub body: MatchBody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub name_span: Span,
    pub ty: TypeName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Define {
        public: bool,
        name: String,
        name_span: Span,
        annotation: Option<TypeName>,
        value: Expr,
    },
    Change {
        name: String,
        name_span: Span,
        annotation: Option<TypeName>,
        value: Expr,
    },
    Assign {
        name: String,
        name_span: Span,
        value: Expr,
    },
    IndexAssign {
        name: String,
        name_span: Span,
        index: Expr,
        value: Expr,
    },
    FieldAssign {
        name: String,
        name_span: Span,
        field: String,
        value: Expr,
    },
    Expression(Expr),
    If {
        condition: Expr,
        then_block: Vec<Stmt>,
        else_block: Option<Vec<Stmt>>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Function {
        public: bool,
        name: String,
        name_span: Span,
        params: Vec<Param>,
        return_type: TypeName,
        body: Vec<Stmt>,
        span: Span,
    },
    Use {
        path: String,
        alias: Option<String>,
        span: Span,
    },
    Allow {
        capability: String,
        span: Span,
    },
    ForEach {
        name: String,
        name_span: Span,
        iterable: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    RecordDecl {
        public: bool,
        name: String,
        name_span: Span,
        fields: Vec<Param>,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Define { name_span, .. }
            | Stmt::Change { name_span, .. }
            | Stmt::Assign { name_span, .. }
            | Stmt::IndexAssign { name_span, .. }
            | Stmt::FieldAssign { name_span, .. }
            | Stmt::ForEach { name_span, .. } => *name_span,
            Stmt::Expression(expr) => expr.span(),
            Stmt::Allow { span, .. } => *span,
            Stmt::If { condition, .. } => condition.span(),
            Stmt::While { span, .. }
            | Stmt::Function { span, .. }
            | Stmt::Use { span, .. }
            | Stmt::RecordDecl { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::Break { span }
            | Stmt::Continue { span } => *span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

/// Maximum expression nesting. Bounds parser recursion so malformed
/// or hostile input cannot exhaust the stack.
pub const MAX_NESTING: usize = 128;

fn parse_interpolated(value: String, span: Span) -> Result<Expr, Diagnostic> {
    if !value.contains('\u{1}') {
        if value.contains('\u{2}') {
            return Err(Diagnostic::new(
                codes::UNCLOSED_TEXT,
                "this text has a `}` without a matching `{` — write `}}` for a literal brace",
                span,
            ));
        }
        return Ok(Expr::Text { value, span });
    }
    let mut parts = Vec::new();
    let mut rest = value.as_str();
    loop {
        match rest.find('\u{1}') {
            None => {
                if !rest.is_empty() {
                    parts.push(TextPart::Literal(rest.replace('\u{2}', "}")));
                }
                break;
            }
            Some(open) => {
                if open > 0 {
                    parts.push(TextPart::Literal(rest[..open].to_string()));
                }
                let after = &rest[open + 1..];
                let Some(close) = after.find('\u{2}') else {
                    return Err(Diagnostic::new(codes::UNCLOSED_TEXT,
                        "this text has a `{` without a matching `}` — write `{{` for a literal brace", span));
                };
                let inner = &after[..close];
                if inner.trim().is_empty() {
                    return Err(Diagnostic::new(
                        codes::UNCLOSED_TEXT,
                        "write a value inside the braces, like `\"Hello {name}\"`",
                        span,
                    ));
                }
                let tokens = lex(inner)?;
                let mut parser = Parser {
                    tokens,
                    pos: 0,
                    source_len: inner.len(),
                };
                parser.skip_newlines();
                let expr = parser.parse_expression(0)?;
                parser.skip_terminators();
                if parser.peek().is_some() {
                    return Err(Diagnostic::new(
                        codes::UNCLOSED_TEXT,
                        "write one value inside the braces, like `\"Hello {name}\"`",
                        span,
                    ));
                }
                parts.push(TextPart::Value(Box::new(expr)));
                rest = &after[close + 1..];
            }
        }
    }
    Ok(Expr::Interpolated { parts, span })
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    source_len: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_span(&self) -> Span {
        self.tokens
            .get(self.pos)
            .map(|token| token.span)
            .unwrap_or_else(|| self.end_span())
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
            Some(TokenKind::Use) => self.parse_use(),
            Some(TokenKind::Public) => {
                self.advance();
                match self.peek_kind().cloned() {
                    Some(TokenKind::Function) => self.parse_function(true),
                    Some(TokenKind::Record) => self.parse_record(true),
                    Some(TokenKind::Define) => self.parse_define(true),
                    _ => Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "`public` goes before a function, record or define, like `public define limit = 10`",
                        self.peek_span(),
                    )),
                }
            }
            Some(TokenKind::For) => {
                let keyword = self.advance().expect("peeked");
                // `for each item in scores { ... }`
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::Name(word),
                        ..
                    }) if word == "each" => {}
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_NAME,
                            "write the loop like `for each item in scores { show(item) }`",
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_NAME,
                            "write the loop like `for each item in scores { show(item) }`",
                            self.end_span(),
                        ))
                    }
                }
                let (name, name_span) = self.expect_name("for each")?;
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::Name(word),
                        ..
                    }) if word == "in" => {}
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_NAME,
                            "write the loop like `for each item in scores { show(item) }`",
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_NAME,
                            "write the loop like `for each item in scores { show(item) }`",
                            self.end_span(),
                        ))
                    }
                }
                let iterable = self.parse_expression(0)?;
                let body = self.parse_block("for each")?;
                Ok(Stmt::ForEach {
                    name,
                    name_span,
                    iterable,
                    body,
                    span: keyword.span,
                })
            }
            Some(TokenKind::Record) => self.parse_record(false),
            Some(TokenKind::Define) => self.parse_define(false),
            Some(TokenKind::Change) => {
                self.advance();
                let (name, name_span) = self.expect_name("change")?;
                let annotation = if matches!(self.peek_kind(), Some(TokenKind::Colon)) {
                    self.advance();
                    Some(self.parse_type_name(false)?)
                } else {
                    None
                };
                self.expect_equals(&name)?;
                let value = self.parse_expression(0)?;
                Ok(Stmt::Change {
                    name,
                    name_span,
                    annotation,
                    value,
                })
            }
            Some(TokenKind::If) => self.parse_if(),
            Some(TokenKind::While) => {
                let keyword = self.advance().expect("peeked token exists");
                let condition = self.parse_expression(0)?;
                let body = self.parse_block("while")?;
                Ok(Stmt::While {
                    condition,
                    body,
                    span: keyword.span,
                })
            }
            Some(TokenKind::Function)
                if matches!(
                    self.tokens.get(self.pos + 1).map(|t| &t.kind),
                    Some(TokenKind::OpenParen)
                ) =>
            {
                Ok(Stmt::Expression(self.parse_expression(0)?))
            }
            Some(TokenKind::Function) => self.parse_function(false),
            Some(TokenKind::Return) => {
                let token = self.advance().expect("peeked token exists");
                let value = match self.peek_kind() {
                    None
                    | Some(TokenKind::Newline)
                    | Some(TokenKind::Semicolon)
                    | Some(TokenKind::CloseBrace) => None,
                    Some(_) => Some(self.parse_expression(0)?),
                };
                Ok(Stmt::Return {
                    value,
                    span: token.span,
                })
            }
            Some(TokenKind::Break) => {
                let token = self.advance().expect("peeked token exists");
                Ok(Stmt::Break { span: token.span })
            }
            Some(TokenKind::Continue) => {
                let token = self.advance().expect("peeked token exists");
                Ok(Stmt::Continue { span: token.span })
            }
            Some(TokenKind::Reserved(word))
                if matches!(
                    word.as_str(),
                    "success"
                        | "failure"
                        | "some"
                        | "none"
                        | "prepare"
                        | "start"
                        | "stop"
                        | "await"
                        | "when"
                ) =>
            {
                Ok(Stmt::Expression(self.parse_expression(0)?))
            }
            Some(TokenKind::Reserved(word)) => {
                let token = self.advance().expect("peeked token exists");
                Err(Diagnostic::new(
                    codes::RESERVED_NOT_YET,
                    format!("`{word}` is a reserved word and is not available yet"),
                    token.span,
                ))
            }
            Some(TokenKind::Name(name)) if name == "allow" => {
                let keyword = self.advance().expect("peeked");
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::Name(capability),
                        ..
                    }) => Ok(Stmt::Allow {
                        capability,
                        span: keyword.span,
                    }),
                    Some(token) => Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write what to allow, like `allow files`",
                        token.span,
                    )),
                    None => Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write what to allow, like `allow files`",
                        self.end_span(),
                    )),
                }
            }
            Some(TokenKind::Name(name)) => {
                // Assignment is `name = expression`; anything else
                // starting with a name is an expression statement.
                let next = self.tokens.get(self.pos + 1).map(|t| &t.kind);
                if matches!(next, Some(TokenKind::Dot)) {
                    let saved = self.pos;
                    let name_token = self.advance().expect("name token");
                    self.advance(); // .
                    if let Some(TokenKind::Name(field)) = self.peek_kind().cloned() {
                        self.advance();
                        if matches!(self.peek_kind(), Some(TokenKind::Equals)) {
                            self.advance();
                            self.skip_newlines();
                            let value = self.parse_expression(0)?;
                            return Ok(Stmt::FieldAssign {
                                name,
                                name_span: name_token.span,
                                field,
                                value,
                            });
                        }
                    }
                    self.pos = saved;
                    Ok(Stmt::Expression(self.parse_expression(0)?))
                } else if matches!(next, Some(TokenKind::OpenBracket)) {
                    // Could be xs[0] = value; try, else expression.
                    let saved = self.pos;
                    let name_token = self.advance().expect("peeked");
                    self.advance(); // [
                    let index = self.parse_expression(0)?;
                    if matches!(self.peek_kind(), Some(TokenKind::CloseBracket)) {
                        self.advance();
                        if matches!(self.peek_kind(), Some(TokenKind::Equals)) {
                            self.advance();
                            self.skip_newlines();
                            let value = self.parse_expression(0)?;
                            return Ok(Stmt::IndexAssign {
                                name,
                                name_span: name_token.span,
                                index,
                                value,
                            });
                        }
                    }
                    self.pos = saved;
                    Ok(Stmt::Expression(self.parse_expression(0)?))
                } else if matches!(next, Some(TokenKind::Equals)) {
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

    fn parse_use(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance().expect("peeked");
        let path = if matches!(self.peek_kind(), Some(TokenKind::Name(name)) if name == "stdlib") {
            self.advance();
            match self.advance() {
                Some(Token {
                    kind: TokenKind::Name(module),
                    ..
                }) => format!("stdlib:{module}"),
                Some(token) => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the standard library module like `use stdlib text`",
                        token.span,
                    ))
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the standard library module like `use stdlib text`",
                        self.end_span(),
                    ))
                }
            }
        } else {
            match self.advance() {
                Some(Token {
                    kind: TokenKind::Text(path),
                    ..
                }) => path,
                Some(token) => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the module like `use \"helpers.tc\"`",
                        token.span,
                    ))
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the module like `use \"helpers.tc\"`",
                        self.end_span(),
                    ))
                }
            }
        };
        // Optional namespace: `use "helpers.tc" as helpers`, then
        // public names are helpers.double / helpers.limit. Plain
        // `as` is a normal English word; no new symbol to learn.
        let alias = if matches!(self.peek_kind(), Some(TokenKind::Name(name)) if name == "as") {
            self.advance();
            match self.advance() {
                Some(Token {
                    kind: TokenKind::Name(name),
                    ..
                }) => Some(name),
                Some(token) => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the namespace like `use \"helpers.tc\" as helpers`",
                        token.span,
                    ))
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_NAME,
                        "write the namespace like `use \"helpers.tc\" as helpers`",
                        self.end_span(),
                    ))
                }
            }
        } else {
            None
        };
        Ok(Stmt::Use {
            path,
            alias,
            span: keyword.span,
        })
    }

    fn parse_define(&mut self, public: bool) -> Result<Stmt, Diagnostic> {
        self.advance(); // define
        let (name, name_span) = self.expect_name("define")?;
        let annotation = if matches!(self.peek_kind(), Some(TokenKind::Colon)) {
            self.advance();
            Some(self.parse_type_name(false)?)
        } else {
            None
        };
        self.expect_equals(&name)?;
        let value = self.parse_expression(0)?;
        Ok(Stmt::Define {
            public,
            name,
            name_span,
            annotation,
            value,
        })
    }

    fn parse_record(&mut self, public: bool) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance().expect("peeked");
        let (name, name_span) = self.expect_name("record")?;
        self.skip_newlines();
        match self.advance() {
            Some(Token {
                kind: TokenKind::OpenBrace,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    "write the record like `record Person { name: Text }`",
                    token.span,
                ))
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    "write the record like `record Person { name: Text }`",
                    self.end_span(),
                ))
            }
        }
        let mut fields = Vec::new();
        loop {
            self.skip_terminators();
            if matches!(self.peek_kind(), Some(TokenKind::CloseBrace)) {
                self.advance();
                break;
            }
            let (field, field_span) = self.expect_name("record")?;
            if !matches!(self.peek_kind(), Some(TokenKind::Colon)) {
                return Err(Diagnostic::new(
                    codes::EXPECTED_TYPE,
                    format!("write the field type like `{field}: Text`"),
                    self.peek_span(),
                ));
            }
            self.advance();
            let ty = self.parse_type_name(false)?;
            fields.push(Param {
                name: field,
                name_span: field_span,
                ty,
            });
            if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                self.advance();
            }
        }
        Ok(Stmt::RecordDecl {
            public,
            name,
            name_span,
            fields,
            span: keyword.span,
        })
    }

    fn parse_function(&mut self, public: bool) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance().expect("peeked token exists");
        let (name, name_span) = self.expect_name("function")?;
        match self.advance() {
            Some(Token { kind: TokenKind::OpenParen, .. }) => {}
            Some(token) => return Err(Diagnostic::new(codes::EXPECTED_CALL_PAREN,
                format!("expected `(` after the function name, like `function {name}(score: Int) -> Int {{ score * 2 }}`"), token.span)),
            None => return Err(Diagnostic::new(codes::EXPECTED_CALL_PAREN,
                format!("expected `(` after the function name, like `function {name}(score: Int) -> Int {{ score * 2 }}`"), self.end_span())),
        }
        self.skip_newlines();
        let mut params = Vec::new();
        if matches!(self.peek_kind(), Some(TokenKind::CloseParen)) {
            self.advance();
        } else {
            loop {
                let (param_name, param_span) = self.expect_name("function parameter")?;
                match self.advance() {
                    Some(Token { kind: TokenKind::Colon, .. }) => {}
                    Some(token) => return Err(Diagnostic::new(codes::EXPECTED_ARROW,
                        format!("expected `:` and a type after `{param_name}`, like `{param_name}: Int`"), token.span)),
                    None => return Err(Diagnostic::new(codes::EXPECTED_ARROW,
                        format!("expected `:` and a type after `{param_name}`, like `{param_name}: Int`"), self.end_span())),
                }
                let ty = self.parse_type_name(false)?;
                params.push(Param {
                    name: param_name,
                    name_span: param_span,
                    ty,
                });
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
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            "expected `)` but the program ended",
                            self.end_span(),
                        ))
                    }
                }
            }
        }
        match self.advance() {
            Some(Token {
                kind: TokenKind::Arrow,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_ARROW,
                    format!(
                    "expected `->` and the result type, like `function {name}(score: Int) -> Int`"
                ),
                    token.span,
                ))
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_ARROW,
                    format!(
                    "expected `->` and the result type, like `function {name}(score: Int) -> Int`"
                ),
                    self.end_span(),
                ))
            }
        }
        let return_type = self.parse_type_name(true)?;
        let body = self.parse_block("function")?;
        Ok(Stmt::Function {
            public,
            name,
            name_span,
            params,
            return_type,
            body,
            span: keyword.span,
        })
    }

    fn parse_type_name(&mut self, allow_unit: bool) -> Result<TypeName, Diagnostic> {
        match self.advance() {
            Some(Token {
                kind: TokenKind::Name(word),
                span,
            }) => match word.as_str() {
                "Result" => {
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "write the Result types like `Result<Decimal, Text>`",
                            span,
                        ));
                    }
                    self.advance();
                    let ok = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "write the Result types like `Result<Decimal, Text>` — success type, comma, failure type",
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    let err = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "close the Result type with `>`, like `Result<Decimal, Text>`",
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    Ok(TypeName::Result(Box::new(ok), Box::new(err)))
                }
                "Option" => {
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, "write the Option type like `Option<Int>`", span));
                    }
                    self.advance();
                    let inner = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, "close the Option type with `>`, like `Option<Int>`", self.peek_span()));
                    }
                    self.advance();
                    Ok(TypeName::Option(Box::new(inner)))
                }
                "Function" => {
                    let example = "write the function type like `Function<(Int) -> Int>`";
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, example, span));
                    }
                    self.advance();
                    if !matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, example, self.peek_span()));
                    }
                    self.advance();
                    let mut params = Vec::new();
                    if !matches!(self.peek_kind(), Some(TokenKind::CloseParen)) {
                        loop {
                            params.push(self.parse_type_name(false)?);
                            if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                                self.advance();
                            } else { break; }
                        }
                    }
                    if !matches!(self.peek_kind(), Some(TokenKind::CloseParen)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, example, self.peek_span()));
                    }
                    self.advance();
                    if !matches!(self.peek_kind(), Some(TokenKind::Arrow)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, example, self.peek_span()));
                    }
                    self.advance();
                    let result = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, "close the function type with `>`, like `Function<(Int) -> Int>`", self.peek_span()));
                    }
                    self.advance();
                    Ok(TypeName::Function(params, Box::new(result)))
                }
                "Int" => Ok(TypeName::Int),
                "Decimal" => Ok(TypeName::Decimal),
                "Float64" => Ok(TypeName::Float64),
                "Text" => Ok(TypeName::Text),
                "Bool" => Ok(TypeName::Bool),
                "Angle" => Ok(TypeName::Angle),
                "Duration" => Ok(TypeName::Duration),
                "Task" => {
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, "write the task type like `Task<Text>`", span));
                    }
                    self.advance();
                    let inner = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(codes::EXPECTED_TYPE, "close the task type with `>`, like `Task<Text>`", self.peek_span()));
                    }
                    self.advance();
                    Ok(TypeName::Task(Box::new(inner)))
                }
                "List" => {
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "write the list type like `List<Int>`",
                            span,
                        ));
                    }
                    self.advance();
                    let inner = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "close the list type with `>`, like `List<Int>`",
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    Ok(TypeName::List(Box::new(inner)))
                }
                "Unit" if allow_unit => Ok(TypeName::Unit),
                "Unit" => Err(Diagnostic::new(
                    codes::EXPECTED_TYPE,
                    "a parameter cannot be Unit — use Int, Decimal, Float64, Text or Bool",
                    span,
                )),
                "Map" => {
                    if !matches!(self.peek_kind(), Some(TokenKind::Less)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "write the map type like `Map<Text, Int>`",
                            span,
                        ));
                    }
                    self.advance();
                    let key = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "write the map type like `Map<Text, Int>`",
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    let value = self.parse_type_name(true)?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Greater)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            "close the map type with `>`, like `Map<Text, Int>`",
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    Ok(TypeName::Map(Box::new(key), Box::new(value)))
                }
                _ if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) => {
                    Ok(TypeName::Named(word.clone()))
                }
                // Namespaced record type: helpers.Person
                _ if matches!(self.peek_kind(), Some(TokenKind::Dot))
                    && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokenKind::Name(member)) if member.chars().next().is_some_and(|c| c.is_ascii_uppercase())) =>
                {
                    self.advance(); // dot
                    let member = self.expect_name("type")?.0;
                    Ok(TypeName::Named(format!("{word}.{member}")))
                }
                _ => Err(Diagnostic::new(
                    codes::EXPECTED_TYPE,
                    format!(
                        "`{word}` is not a type TangoCode knows yet — use Int, Decimal, Float64, Text or Bool{}",
                        if allow_unit {
                            " (or Unit for no result)"
                        } else {
                            ""
                        }
                    ),
                    span,
                )),
            },
            Some(token) => Err(Diagnostic::new(
                codes::EXPECTED_TYPE,
                "expected a type here — Int, Decimal, Float64, Text or Bool",
                token.span,
            )),
            None => Err(Diagnostic::new(
                codes::EXPECTED_TYPE,
                "expected a type here — Int, Decimal, Float64, Text or Bool",
                self.end_span(),
            )),
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, Diagnostic> {
        self.advance(); // `if`
        let condition = self.parse_expression(0)?;
        let then_block = self.parse_block("if")?;
        // `else` may sit on the next line, as beginners often
        // write it there; look past newlines only if an `else`
        // actually follows, otherwise leave them as terminators.
        let saved = self.pos;
        self.skip_newlines();
        let else_block = if matches!(self.peek_kind(), Some(TokenKind::Else)) {
            self.advance();
            if matches!(self.peek_kind(), Some(TokenKind::If)) {
                // `else if` chains as a nested if in the else block.
                Some(vec![self.parse_if()?])
            } else {
                Some(self.parse_block("else")?)
            }
        } else {
            self.pos = saved;
            None
        };
        Ok(Stmt::If {
            condition,
            then_block,
            else_block,
        })
    }

    /// Parse `{ statements }`. The opening brace may be on the
    /// same line or the next.
    fn parse_block(&mut self, keyword: &str) -> Result<Vec<Stmt>, Diagnostic> {
        self.skip_newlines();
        match self.advance() {
            Some(Token {
                kind: TokenKind::OpenBrace,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    if keyword == "function" {
                        "expected a block `{ ... }` for the function body".to_string()
                    } else {
                        format!("expected a block after `{keyword} ...`, like `{keyword} score > 10 {{ show(\"You win\") }}`")
                    },
                    token.span,
                ));
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    format!("expected a block `{{ ... }}` after `{keyword} ...`"),
                    self.end_span(),
                ));
            }
        }
        let mut statements = Vec::new();
        loop {
            self.skip_terminators();
            match self.peek_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.advance();
                    break;
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_BRACE,
                        "expected `}` to close this block, but the program ended",
                        self.end_span(),
                    ));
                }
                _ => {
                    statements.push(self.parse_statement()?);
                    match self.peek_kind() {
                        None
                        | Some(TokenKind::Newline)
                        | Some(TokenKind::Semicolon)
                        | Some(TokenKind::CloseBrace) => {}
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
            }
        }
        Ok(statements)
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
                kind:
                    TokenKind::Define
                    | TokenKind::Change
                    | TokenKind::If
                    | TokenKind::Else
                    | TokenKind::While
                    | TokenKind::And
                    | TokenKind::Or
                    | TokenKind::Not
                    | TokenKind::Break
                    | TokenKind::Continue
                    | TokenKind::Function
                    | TokenKind::Return
                    | TokenKind::Bool(_)
                    | TokenKind::Reserved(_),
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

    /// expression := or
    /// or         := and ("or" and)*
    /// and        := not ("and" not)*
    /// not        := "not" not | comparison
    /// comparison := additive (comp-op additive)?  (not chainable)
    /// additive   := term (("+" | "-") term)*
    /// Word logic binds looser than comparisons, so
    /// `score > 10 and lives > 0` reads as a beginner expects,
    /// and `not score > 10` means `not (score > 10)`.
    fn parse_expression(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        self.parse_or(depth)
    }

    fn parse_or(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and(depth)?;
        while matches!(self.peek_kind(), Some(TokenKind::Or)) {
            let operator = self.advance().expect("peeked token exists");
            self.skip_newlines();
            let right = self.parse_and(depth)?;
            left = Expr::Binary {
                op: BinaryOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                span: operator.span,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_not(depth)?;
        while matches!(self.peek_kind(), Some(TokenKind::And)) {
            let operator = self.advance().expect("peeked token exists");
            self.skip_newlines();
            let right = self.parse_not(depth)?;
            left = Expr::Binary {
                op: BinaryOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span: operator.span,
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        if matches!(self.peek_kind(), Some(TokenKind::Not)) {
            let operator = self.advance().expect("peeked token exists");
            if depth >= MAX_NESTING {
                return Err(Diagnostic::new(
                    codes::TOO_DEEPLY_NESTED,
                    format!("expression is nested more than {MAX_NESTING} levels deep"),
                    operator.span,
                ));
            }
            let inner = self.parse_not(depth + 1)?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                inner: Box::new(inner),
                span: operator.span,
            });
        }
        self.parse_comparison(depth)
    }

    fn parse_comparison(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let left = self.parse_additive(depth)?;
        let op = match self.peek_kind() {
            Some(TokenKind::EqEq) => BinaryOp::Equal,
            Some(TokenKind::NotEq) => BinaryOp::NotEqual,
            Some(TokenKind::Less) => BinaryOp::Less,
            Some(TokenKind::LessEq) => BinaryOp::LessOrEqual,
            Some(TokenKind::Greater) => BinaryOp::Greater,
            Some(TokenKind::GreaterEq) => BinaryOp::GreaterOrEqual,
            _ => return Ok(left),
        };
        let operator = self.advance().expect("peeked token exists");
        self.skip_newlines();
        let right = self.parse_additive(depth)?;
        // `1 < 2 < 3` does not mean what it looks like; say so
        // and teach the `and` form instead of guessing.
        if matches!(
            self.peek_kind(),
            Some(TokenKind::EqEq)
                | Some(TokenKind::NotEq)
                | Some(TokenKind::Less)
                | Some(TokenKind::LessEq)
                | Some(TokenKind::Greater)
                | Some(TokenKind::GreaterEq)
        ) {
            let token = self.peek().expect("peeked token exists").clone();
            return Err(Diagnostic::new(
                codes::CHAINED_COMPARISON,
                "comparisons cannot be chained — write them separately with `and`, like `x > 1 and x < 3`",
                token.span,
            ));
        }
        Ok(Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: operator.span,
        })
    }

    fn parse_additive(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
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

    /// term := unary ( ("*"|"/"|"%") unary )*
    fn parse_term(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary(depth)?;
        loop {
            let op = match self.peek_kind() {
                Some(TokenKind::Star) => BinaryOp::Multiply,
                Some(TokenKind::Slash) => BinaryOp::Divide,
                Some(TokenKind::Percent) => BinaryOp::Remainder,
                _ => break,
            };
            let operator = self.advance().expect("peeked token exists");
            self.skip_newlines();
            let right = self.parse_unary(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span: operator.span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        if let Some(Token {
            kind: TokenKind::Reserved(word),
            span,
        }) = self.peek().cloned()
        {
            if matches!(word.as_str(), "prepare" | "start" | "stop" | "await") {
                self.advance();
                let inner = self.parse_unary(depth + 1)?;
                return Ok(match word.as_str() {
                    "prepare" => Expr::Prepare {
                        value: Box::new(inner),
                        span,
                    },
                    "start" => Expr::Start {
                        value: Box::new(inner),
                        span,
                    },
                    "stop" => Expr::Stop {
                        value: Box::new(inner),
                        span,
                    },
                    _ => Expr::Await {
                        value: Box::new(inner),
                        span,
                    },
                });
            }
        }
        if matches!(self.peek_kind(), Some(TokenKind::Try)) {
            let operator = self.advance().expect("peeked token exists");
            let inner = self.parse_unary(depth + 1)?;
            return Ok(Expr::Try {
                value: Box::new(inner),
                span: operator.span,
            });
        }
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
            return Ok(Expr::Unary {
                op: UnaryOp::Negate,
                inner: Box::new(inner),
                span: operator.span,
            });
        }
        let mut expr = self.parse_primary(depth)?;
        loop {
            match self.peek_kind().cloned() {
                Some(TokenKind::OpenBracket) => {
                    let bracket = self.advance().expect("peeked");
                    self.skip_newlines();
                    let index = self.parse_expression(depth + 1)?;
                    self.skip_newlines();
                    match self.advance() {
                        Some(Token {
                            kind: TokenKind::CloseBracket,
                            ..
                        }) => {}
                        Some(token) => {
                            return Err(Diagnostic::new(
                                codes::EXPECTED_CLOSE_PAREN,
                                "expected `]` to close the index",
                                token.span,
                            ))
                        }
                        None => {
                            return Err(Diagnostic::new(
                                codes::EXPECTED_CLOSE_PAREN,
                                "expected `]` to close the index",
                                self.end_span(),
                            ))
                        }
                    }
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        span: bracket.span,
                    };
                }
                Some(TokenKind::Dot) => {
                    let dot = self.advance().expect("peeked");
                    let (field, _) = self.expect_name("property")?;
                    expr = Expr::Property {
                        target: Box::new(expr),
                        field,
                        span: dot.span,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_match(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        let keyword = self.advance().expect("match peeked");
        let value = self.parse_expression(depth + 1)?;
        self.skip_newlines();
        match self.advance() {
            Some(Token {
                kind: TokenKind::OpenBrace,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    "expected `{ ... }` with the match branches",
                    token.span,
                ))
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_BLOCK,
                    "expected `{ ... }` with the match branches",
                    self.end_span(),
                ))
            }
        }
        let mut branches = Vec::new();
        loop {
            self.skip_terminators();
            match self.peek_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.advance();
                    break;
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_BRACE,
                        "expected `}` to close the match",
                        self.end_span(),
                    ))
                }
                _ => {}
            }
            let pattern = self.parse_pattern()?;
            self.skip_newlines();
            match self.advance() {
                Some(Token {
                    kind: TokenKind::FatArrow,
                    ..
                }) => {}
                Some(token) => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_ARROW,
                        "expected `=>` after the pattern, like `success(answer) => show(answer)`",
                        token.span,
                    ))
                }
                None => {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_ARROW,
                        "expected `=>` after the pattern",
                        self.end_span(),
                    ))
                }
            }
            self.skip_newlines();
            let body = if matches!(self.peek_kind(), Some(TokenKind::OpenBrace)) {
                MatchBody::Block(self.parse_block("match")?)
            } else {
                MatchBody::Expression(self.parse_expression(depth + 1)?)
            };
            branches.push(MatchBranch { pattern, body });
        }
        Ok(Expr::Match {
            value: Box::new(value),
            branches,
            span: keyword.span,
        })
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        match self.advance() {
            Some(Token {
                kind: TokenKind::Name(name),
                span,
            }) if name == "_" => Ok(Pattern::Wildcard(span)),
            Some(Token {
                kind: TokenKind::Reserved(word),
                span,
            }) if word == "none" => Ok(Pattern::None(span)),
            Some(Token {
                kind: TokenKind::Reserved(word),
                span,
            }) if word == "success" || word == "failure" || word == "some" => {
                if !matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CALL_PAREN,
                        format!("write the pattern like `{word}(answer)`"),
                        span,
                    ));
                }
                self.advance();
                let (name, name_span) = self.expect_name("match")?;
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::CloseParen,
                        ..
                    }) => {}
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            "expected `)` to close the pattern",
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            "expected `)` to close the pattern",
                            self.end_span(),
                        ))
                    }
                }
                Ok(match word.as_str() {
                    "success" => Pattern::Success(name, name_span),
                    "some" => Pattern::Some(name, name_span),
                    _ => Pattern::Failure(name, name_span),
                })
            }
            Some(Token {
                kind: TokenKind::Name(name),
                span,
            }) if (name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    && matches!(self.peek_kind(), Some(TokenKind::OpenBrace)))
                || (matches!(self.peek_kind(), Some(TokenKind::Dot))
                    && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokenKind::Name(member)) if member.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                    && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind),
                        Some(TokenKind::OpenBrace))) =>
            {
                let name = if matches!(self.peek_kind(), Some(TokenKind::Dot)) {
                    self.advance();
                    format!("{name}.{}", self.expect_name("match")?.0)
                } else { name };
                self.advance();
                let mut fields = Vec::new();
                loop {
                    self.skip_terminators();
                    if matches!(self.peek_kind(), Some(TokenKind::CloseBrace)) {
                        self.advance();
                        break;
                    }
                    let (field, _) = self.expect_name("match")?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Colon)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            format!("write the pattern field like `{field}: value`"),
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    let (binding, _) = self.expect_name("match")?;
                    fields.push((field, binding));
                    if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                        self.advance();
                    }
                }
                Ok(Pattern::Record { name, fields, span })
            }
            Some(token) => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                "a match branch starts with `success(name)`, `failure(name)`, `some(name)`, `none`, a record pattern or `_`",
                token.span,
            )),
            None => Err(Diagnostic::new(
                codes::EXPECTED_NAME,
                "a match branch starts with `success(name)`, `failure(name)`, `some(name)`, `none` or `_`",
                self.end_span(),
            )),
        }
    }

    fn parse_closure(&mut self) -> Result<Expr, Diagnostic> {
        let keyword = self.advance().expect("peeked function");
        match self.advance() {
            Some(Token {
                kind: TokenKind::OpenParen,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_CALL_PAREN,
                    "expected `(` like `function(x: Int) -> Int { x * 2 }`",
                    token.span,
                ))
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_CALL_PAREN,
                    "expected `(`",
                    self.end_span(),
                ))
            }
        }
        self.skip_newlines();
        let mut params = Vec::new();
        if matches!(self.peek_kind(), Some(TokenKind::CloseParen)) {
            self.advance();
        } else {
            loop {
                let (param_name, param_span) = self.expect_name("function parameter")?;
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::Colon,
                        ..
                    }) => {}
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_ARROW,
                            format!("expected `:` and a type after `{param_name}`"),
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_ARROW,
                            "expected `:`",
                            self.end_span(),
                        ))
                    }
                }
                let ty = self.parse_type_name(false)?;
                params.push(Param {
                    name: param_name,
                    name_span: param_span,
                    ty,
                });
                self.skip_newlines();
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::Comma,
                        ..
                    }) => self.skip_newlines(),
                    Some(Token {
                        kind: TokenKind::CloseParen,
                        ..
                    }) => break,
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CALL_PAREN,
                            "expected `,` or `)` here",
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            "expected `)`",
                            self.end_span(),
                        ))
                    }
                }
            }
        }
        match self.advance() {
            Some(Token {
                kind: TokenKind::Arrow,
                ..
            }) => {}
            Some(token) => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_ARROW,
                    "expected `->` and the result type",
                    token.span,
                ))
            }
            None => {
                return Err(Diagnostic::new(
                    codes::EXPECTED_ARROW,
                    "expected `->`",
                    self.end_span(),
                ))
            }
        }
        let return_type = self.parse_type_name(true)?;
        let body = self.parse_block("function")?;
        Ok(Expr::Closure {
            params,
            return_type,
            body,
            span: keyword.span,
        })
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr, Diagnostic> {
        if matches!(self.peek_kind(), Some(TokenKind::Function)) {
            return self.parse_closure();
        }
        if let Some(Token {
            kind: TokenKind::Reserved(word),
            span,
        }) = self.peek().cloned()
        {
            if word == "when" {
                self.advance();
                let source = self.parse_unary(depth + 1)?;
                let body = self.parse_block("when")?;
                return Ok(Expr::When {
                    source: Box::new(source),
                    body,
                    span,
                });
            }
        }
        if matches!(self.peek_kind(), Some(TokenKind::Match)) {
            return self.parse_match(depth);
        }
        if matches!(self.peek_kind(), Some(TokenKind::OpenBrace)) {
            let brace = self.advance().expect("peeked");
            let mut entries = Vec::new();
            loop {
                self.skip_terminators();
                if matches!(self.peek_kind(), Some(TokenKind::CloseBrace)) {
                    self.advance();
                    break;
                }
                let key = self.parse_expression(depth + 1)?;
                if !matches!(self.peek_kind(), Some(TokenKind::Colon)) {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_TYPE,
                        "write a map entry like `\"Jason\": 36`",
                        self.peek_span(),
                    ));
                }
                self.advance();
                self.skip_newlines();
                let value = self.parse_expression(depth + 1)?;
                entries.push((key, value));
                if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                    self.advance();
                }
            }
            return Ok(Expr::Map {
                entries,
                span: brace.span,
            });
        }
        if matches!(self.peek_kind(), Some(TokenKind::OpenBracket)) {
            let bracket = self.advance().expect("peeked");
            let mut items = Vec::new();
            loop {
                self.skip_newlines();
                if matches!(self.peek_kind(), Some(TokenKind::CloseBracket)) {
                    self.advance();
                    break;
                }
                items.push(self.parse_expression(depth + 1)?);
                self.skip_newlines();
                if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                    self.advance();
                } else if matches!(self.peek_kind(), Some(TokenKind::CloseBracket)) {
                    self.advance();
                    break;
                } else {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CLOSE_PAREN,
                        "expected `,` or `]` in the list",
                        self.peek_span(),
                    ));
                }
            }
            return Ok(Expr::List {
                items,
                span: bracket.span,
            });
        }
        if let Some(Token {
            kind: TokenKind::Name(name),
            span,
        }) = self.peek().cloned()
        {
            let next_is_brace = matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokenKind::OpenBrace)
            );
            let qualified_record = matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokenKind::Dot)
            ) && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind),
                    Some(TokenKind::Name(member)) if member.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                && matches!(
                    self.tokens.get(self.pos + 3).map(|t| &t.kind),
                    Some(TokenKind::OpenBrace)
                );
            if qualified_record
                || (next_is_brace && name.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
            {
                self.advance();
                let name = if qualified_record {
                    self.advance(); // dot
                    format!("{name}.{}", self.expect_name("record value")?.0)
                } else {
                    name
                };
                self.advance();
                let mut fields = Vec::new();
                loop {
                    self.skip_terminators();
                    if matches!(self.peek_kind(), Some(TokenKind::CloseBrace)) {
                        self.advance();
                        break;
                    }
                    let (field, _) = self.expect_name("record value")?;
                    if !matches!(self.peek_kind(), Some(TokenKind::Colon)) {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_TYPE,
                            format!("write the field like `{field}: value`"),
                            self.peek_span(),
                        ));
                    }
                    self.advance();
                    self.skip_newlines();
                    let value = self.parse_expression(depth + 1)?;
                    fields.push((field, value));
                    if matches!(self.peek_kind(), Some(TokenKind::Comma)) {
                        self.advance();
                    }
                }
                return Ok(Expr::RecordValue { name, fields, span });
            }
        }
        if let Some(Token {
            kind: TokenKind::Reserved(word),
            span,
        }) = self.peek().cloned()
        {
            if word == "none" {
                self.advance();
                return Ok(Expr::None { span });
            }
            if word == "success" || word == "failure" || word == "some" {
                self.advance();
                if !matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
                    return Err(Diagnostic::new(
                        codes::EXPECTED_CALL_PAREN,
                        format!("write `{word}(value)` with brackets"),
                        span,
                    ));
                }
                self.advance();
                self.skip_newlines();
                let value = self.parse_expression(depth + 1)?;
                self.skip_newlines();
                match self.advance() {
                    Some(Token {
                        kind: TokenKind::CloseParen,
                        ..
                    }) => {}
                    Some(token) => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            format!("expected `)` to close `{word}(...)`"),
                            token.span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_CLOSE_PAREN,
                            format!("expected `)` to close `{word}(...)`"),
                            self.end_span(),
                        ))
                    }
                }
                return Ok(match word.as_str() {
                    "success" => Expr::Success {
                        value: Box::new(value),
                        span,
                    },
                    "some" => Expr::Some {
                        value: Box::new(value),
                        span,
                    },
                    _ => Expr::Failure {
                        value: Box::new(value),
                        span,
                    },
                });
            }
        }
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
                kind: TokenKind::Decimal(text),
                span,
            }) => parse_decimal_literal(&text, span),
            Some(Token {
                kind: TokenKind::Text(value),
                span,
            }) => parse_interpolated(value, span),
            Some(Token {
                kind: TokenKind::Bool(value),
                span,
            }) => Ok(Expr::Bool { value, span }),
            Some(Token {
                kind: TokenKind::Name(name),
                span,
            }) => {
                let namespaced = matches!(self.peek_kind(), Some(TokenKind::Dot))
                    && matches!(
                        self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokenKind::Name(_))
                    )
                    && matches!(
                        self.tokens.get(self.pos + 2).map(|t| &t.kind),
                        Some(TokenKind::OpenParen)
                    );
                if namespaced {
                    self.advance(); // dot
                    let Some(Token {
                        kind: TokenKind::Name(member),
                        ..
                    }) = self.advance()
                    else {
                        return Err(Diagnostic::new(
                            codes::EXPECTED_NAME,
                            "expected a name after `.`, like `text.shout(...)`",
                            span,
                        ));
                    };
                    self.parse_call(format!("{name}.{member}"), span, depth)
                } else if matches!(self.peek_kind(), Some(TokenKind::OpenParen)) {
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

/// Parse a decimal literal into coefficient/scale (ADR 0005:
/// at most 28 significant digits, exact).
fn parse_decimal_literal(text: &str, span: Span) -> Result<Expr, Diagnostic> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exp)) => (mantissa, exp.parse::<i32>().unwrap_or(i32::MAX)),
        None => (text, 0),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (mantissa, ""),
    };
    let digits = format!("{whole}{fraction}");
    let significant = digits.trim_start_matches('0');
    if significant.len() > 28 {
        return Err(Diagnostic::new(
            codes::INTEGER_OUT_OF_RANGE,
            "this Decimal has more than 28 significant digits — TangoCode Decimal keeps 28",
            span,
        ));
    }
    let coefficient: i128 = if significant.is_empty() {
        0
    } else {
        significant.parse().map_err(|_| {
            Diagnostic::new(
                codes::INTEGER_OUT_OF_RANGE,
                "this Decimal is out of range",
                span,
            )
        })?
    };
    let scale = fraction.len() as i32 - exponent;
    if !(-100..=100).contains(&scale) {
        return Err(Diagnostic::new(
            codes::INTEGER_OUT_OF_RANGE,
            "this Decimal is out of range",
            span,
        ));
    }
    Ok(Expr::Decimal {
        coefficient,
        scale,
        span,
    })
}

/// Lex and parse a whole program.
pub fn parse(source: &str) -> Result<Program, Diagnostic> {
    // Parse on a thread with a generous stack: the nesting limit
    // must produce TC006, never a host stack overflow. Parser
    // frames grew with collections/records and overflowed
    // default test-thread stacks in CI run #68.
    let owned = source.to_string();
    let internal = || {
        Diagnostic::new(
            codes::INTERNAL_ERROR,
            "something went wrong inside TangoCode while reading this program — this is a TangoCode bug, not your code",
            Span::new(0, 0),
        )
    };
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let tokens = lex(&owned)?;
                let mut parser = Parser {
                    tokens,
                    pos: 0,
                    source_len: owned.len(),
                };
                parser.parse_program()
            })
            .map_err(|_| internal())?;
        handle.join().map_err(|_| internal())?
    })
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
    fn rejects_unexpected_character() {
        assert_eq!(err_code("show(2 & 3)"), codes::UNEXPECTED_CHARACTER);
        assert!(parse("show(6 / 2)").is_ok(), "division arrived in slice 2d");
    }

    #[test]
    fn reserved_words_are_plain_diagnostics() {
        assert!(
            parse("when every(seconds(1)) { show(1) }").is_ok(),
            "when arrived in 0.20.0"
        );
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
    fn parses_if_else_and_else_if() {
        let program = parse(
            "change score = 14\nif score >= 10 {\n show(\"You win\")\n} else if score >= 5 {\n show(\"Close\")\n} else {\n show(\"Keep going\")\n}\n",
        )
        .unwrap();
        assert_eq!(program.statements.len(), 2);
        assert!(matches!(program.statements[1], Stmt::If { .. }));
    }

    #[test]
    fn parses_while_break_and_continue() {
        let program =
            parse("change count = 3\nwhile count > 0 {\n count = count - 1\n if count == 1 { continue }\n show(count)\n}\n")
                .unwrap();
        assert!(matches!(program.statements[1], Stmt::While { .. }));
        assert!(parse("while true { break }").is_ok());
    }

    #[test]
    fn logic_words_bind_looser_than_comparisons() {
        // `not score > 10 and lives > 0` is
        // `(not (score > 10)) and (lives > 0)`.
        let program = parse("show(not score > 10 and lives > 0)").unwrap();
        match &program.statements[0] {
            Stmt::Expression(Expr::Call { args, .. }) => match &args[0] {
                Expr::Binary {
                    op: BinaryOp::And,
                    left,
                    ..
                } => assert!(matches!(
                    **left,
                    Expr::Unary {
                        op: UnaryOp::Not,
                        ..
                    }
                )),
                other => panic!("expected And at top, got {other:?}"),
            },
            other => panic!("expected show call, got {other:?}"),
        }
    }

    #[test]
    fn rejects_chained_comparisons_with_teaching() {
        let diagnostic = parse("show(1 < 2 < 3)").unwrap_err();
        assert_eq!(diagnostic.code, codes::CHAINED_COMPARISON);
        assert!(diagnostic.message.contains("and"));
    }

    #[test]
    fn rejects_missing_block_and_close_brace() {
        assert_eq!(err_code("if true show(1)"), codes::EXPECTED_BLOCK);
        assert_eq!(
            err_code("while true { show(1)"),
            codes::EXPECTED_CLOSE_BRACE
        );
    }

    #[test]
    fn symbol_logic_teaches_word_logic() {
        let diagnostic = parse("show(true && false)").unwrap_err();
        assert_eq!(diagnostic.code, codes::UNEXPECTED_CHARACTER);
        assert!(diagnostic.message.contains("and"));
        let diagnostic = parse("show(!true)").unwrap_err();
        assert!(diagnostic.message.contains("not"));
    }

    #[test]
    fn parses_function_and_return() {
        let program =
            parse("function double(score: Int) -> Int {\n score * 2\n}\nshow(double(21))")
                .expect("should parse");
        match &program.statements[0] {
            Stmt::Function {
                public: false,
                name,
                params,
                return_type,
                ..
            } => {
                assert_eq!(name, "double");
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].ty, TypeName::Int);
                assert_eq!(*return_type, TypeName::Int);
            }
            other => panic!("expected function, got {other:?}"),
        }
        assert!(parse("function f(n: Int) -> Int { if n > 0 { return n }\n 0 }").is_ok());
        assert!(parse("function greet() -> Unit { show(\"hi\") }").is_ok());
    }

    #[test]
    fn rejects_bad_function_headers() {
        assert_eq!(
            err_code("function f(score) -> Int { score }"),
            codes::EXPECTED_ARROW
        );
        assert_eq!(
            err_code("function f(score: Int) Int { score }"),
            codes::EXPECTED_ARROW
        );
        assert_eq!(
            err_code("function f(score: number) -> Int { score }"),
            codes::EXPECTED_TYPE
        );
        assert_eq!(
            err_code("function f(score: Unit) -> Int { 1 }"),
            codes::EXPECTED_TYPE
        );
        assert_eq!(
            err_code("function show(x: Int) -> Int { x }"),
            codes::EXPECTED_NAME
        );
    }

    #[test]
    fn parses_decimal_division_and_annotation() {
        let program = parse(
            "define price: Decimal = 0.1 + 0.2\nshow(7 / 2)\nshow(7 % 2)\nshow(1_000 + 1.5e3)",
        )
        .expect("should parse");
        assert_eq!(program.statements.len(), 4);
        assert_eq!(err_code("show(1.)"), codes::MALFORMED_NUMBER);
        assert_eq!(err_code("show(1.5e)"), codes::MALFORMED_NUMBER);
    }

    #[test]
    fn parses_result_match_and_try() {
        let program = parse(
            "function divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {\n if bottom == 0 { return failure(\"no\") }\n success(top / bottom)\n}\nmatch divide(7, 2) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}",
        )
        .expect("should parse");
        assert_eq!(program.statements.len(), 2);
    }

    #[test]
    fn parses_collections_and_records() {
        let program = parse(
            "record Person { name: Text, age: Int }\ndefine people = [Person { name: \"Jason\", age: 36 }]\nfor each person in people { show(person.name) }\nshow(people[0].age)",
        )
        .expect("should parse");
        assert_eq!(program.statements.len(), 4);
    }

    #[test]
    fn parses_maps_and_record_patterns() {
        let program = parse(
            "define ages = {\"Jason\": 36}\nmatch person { Person { name: n } => show(n) _ => show(\"unknown\") }",
        )
        .expect("should parse");
        assert_eq!(program.statements.len(), 2);
    }

    #[test]
    fn parses_use_and_public() {
        let program =
            parse("use \"helpers.tc\"\npublic function double(score: Int) -> Int { score * 2 }")
                .expect("should parse");
        assert_eq!(program.statements.len(), 2);
    }

    #[test]
    fn parses_public_define_and_namespace_alias() {
        // 0.104 modules minimum: public constants + opt-in
        // namespace. Flat use stays valid (back compatible).
        let program = parse(
            "use \"helpers.tc\" as helpers\nuse stdlib text as words\npublic define limit: Int = 10\ndefine secret = 1",
        )
        .expect("should parse");
        assert!(matches!(&program.statements[0],
            Stmt::Use { alias: Some(alias), .. } if alias == "helpers"));
        assert!(matches!(&program.statements[1],
            Stmt::Use { alias: Some(alias), .. } if alias == "words"));
        assert!(matches!(&program.statements[2],
            Stmt::Define { public: true, name, .. } if name == "limit"));
        assert!(matches!(&program.statements[3],
            Stmt::Define { public: false, name, .. } if name == "secret"));
        for bad in [
            "public change x = 1",
            "use \"helpers.tc\" as",
            "use \"helpers.tc\" as 5",
        ] {
            assert!(parse(bad).is_err(), "expected diagnostic: {bad}");
        }
    }

    #[test]
    fn line_col_is_one_based() {
        let source = "show(2 +\n  &)";
        let diagnostic = parse(source).unwrap_err();
        assert_eq!(diagnostic.span.line_col(source), (2, 3));
    }

    #[test]
    fn parses_interpolation() {
        let program = parse("show(\"Hi {name} {{x}}\")").unwrap();
        assert!(format!("{:?}", program).contains("Interpolated"));
        assert!(parse("show(\"Hi {name\")").is_err());
    }

    #[test]
    fn seeded_fuzz_never_panics() {
        // Deterministic LCG, no deps: random token soup + random bytes.
        let mut state: u64 = 0x5441_4e47_4f00_0102;
        let mut next = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        let pieces = [
            "show(",
            "define x = ",
            "function f(a: Int) -> Int {",
            "}",
            "(",
            ")",
            "[",
            "]",
            "{",
            "match",
            "=>",
            "\"text {x}\"",
            "123",
            "1.5",
            "+",
            "-",
            "*",
            "/",
            "==",
            "if true {",
            "else",
            "for each i in [1] {",
            "#c\n",
            "//c\n",
            "success(",
            "some(",
            "none",
            "allow files",
            "use stdlib text",
            "@",
            "\\",
            "\u{1f600}",
            "999999999999999999999999999",
        ];
        for _ in 0..4000 {
            let n = next() % 24;
            let mut src = String::new();
            for _ in 0..n {
                src.push_str(pieces[next() % pieces.len()]);
                src.push(' ');
            }
            let _ = lex(&src);
            let _ = parse(&src); // diagnostic or program, never panic/hang
        }
        for _ in 0..2000 {
            let bytes: Vec<u8> = (0..next() % 64).map(|_| (next() % 128) as u8).collect();
            let src = String::from_utf8_lossy(&bytes);
            let _ = parse(&src);
        }
    }
    #[test]
    fn error_catalogue_is_complete_plain_and_in_docs() {
        let mut seen = std::collections::HashSet::new();
        for (code, name, text, retired) in codes::CATALOGUE {
            assert!(seen.insert(*code), "duplicate {code}");
            assert!(!name.is_empty() && text.len() > 20, "{code} wording");
            assert!(text.ends_with('.'), "{code} one plain sentence ending");
            assert_eq!(codes::explain_code(&code.to_lowercase()), Some(*text));
            if *retired {
                assert!(name.starts_with("Retired"), "{code} retired marked");
            }
        }
        assert_eq!(codes::CATALOGUE.len(), 57);
        assert_eq!(codes::explain_code("TC999"), None);
        // Docs stay in step: every code catalogued in errors.md + spec.
        let errors = include_str!("../../../docs/errors.md");
        let spec = include_str!("../../../docs/spec/language.md");
        for (code, _, _, _) in codes::CATALOGUE {
            assert!(errors.contains(code), "{code} missing from docs/errors.md");
            assert!(spec.contains(code), "{code} missing from spec");
        }
    }
    #[test]
    fn parses_function_type_annotation() {
        for src in [
            "define f: Function<(Int) -> Int> = function(x: Int) -> Int { x }",
            "define f: Function<() -> Unit> = function() -> Unit { show(1) }",
            "function apply(f: Function<(Int, Text) -> Bool>) -> Bool { f(1, \"a\") }",
            "define fs: List<Function<(Int) -> Int>> = []",
            "define f: Function<(Function<(Int) -> Int>) -> Int> = function(g: Function<(Int) -> Int>) -> Int { g(1) }",
        ] { assert!(parse(src).is_ok(), "{src}"); }
        for src in [
            "define f: Function = function(x: Int) -> Int { x }",
            "define f: Function<Int -> Int> = function(x: Int) -> Int { x }",
            "define f: Function<(Int) Int> = function(x: Int) -> Int { x }",
            "define f: Function<(Unit) -> Int> = function(x: Int) -> Int { x }",
            "define f: Function<(Int) -> Int = function(x: Int) -> Int { x }",
        ] {
            assert_eq!(err_code(src), codes::EXPECTED_TYPE, "{src}");
        }
    }

    #[test]
    fn coverage_diagnostic_op_symbol_type_and_spans() {
        let d = Diagnostic::new(codes::EXPECTED_NAME, "plain problem", Span::new(2, 5));
        assert_eq!(
            format!("{d}"),
            format!("error[{}]: plain problem", codes::EXPECTED_NAME)
        );
        let d = d.in_file("helpers.tc", "define x = 1");
        assert_eq!(d.file.as_deref(), Some("helpers.tc"));
        // Second in_file must not overwrite the first attribution.
        let d = d.in_file("other.tc", "define y = 2");
        assert_eq!(d.file.as_deref(), Some("helpers.tc"));
        let _: &dyn std::error::Error = &d;
        for (op, sym) in [
            (BinaryOp::Add, "+"),
            (BinaryOp::Subtract, "-"),
            (BinaryOp::Multiply, "*"),
            (BinaryOp::Divide, "/"),
            (BinaryOp::Remainder, "%"),
            (BinaryOp::Equal, "=="),
            (BinaryOp::NotEqual, "!="),
            (BinaryOp::Less, "<"),
            (BinaryOp::LessOrEqual, "<="),
            (BinaryOp::Greater, ">"),
            (BinaryOp::GreaterOrEqual, ">="),
            (BinaryOp::And, "and"),
            (BinaryOp::Or, "or"),
        ] {
            assert_eq!(op.symbol(), sym);
        }
        let types = [
            (TypeName::Int, "Int"),
            (TypeName::Decimal, "Decimal"),
            (TypeName::Float64, "Float64"),
            (TypeName::Text, "Text"),
            (TypeName::Bool, "Bool"),
            (TypeName::Unit, "Unit"),
            (TypeName::Angle, "Angle"),
            (TypeName::Duration, "Duration"),
            (TypeName::List(Box::new(TypeName::Int)), "List<Int>"),
            (
                TypeName::Map(Box::new(TypeName::Text), Box::new(TypeName::Int)),
                "Map<Text, Int>",
            ),
            (TypeName::Named("Person".into()), "Person"),
            (
                TypeName::Result(Box::new(TypeName::Int), Box::new(TypeName::Text)),
                "Result<Int, Text>",
            ),
            (TypeName::Option(Box::new(TypeName::Bool)), "Option<Bool>"),
            (TypeName::Task(Box::new(TypeName::Text)), "Task<Text>"),
            (
                TypeName::Function(
                    vec![TypeName::Int, TypeName::Text],
                    Box::new(TypeName::Bool),
                ),
                "Function<(Int, Text) -> Bool>",
            ),
        ];
        for (t, name) in types {
            assert_eq!(t.name(), name);
        }
        // Every statement/expression span accessor.
        let prog = parse("allow files\ndefine xs = [1]\nchange n = 0\nn = 1\nxs[0] = 2\nfor each x in xs { show(x) }\nwhile n < 3 { break }\nif n == 1 { continue }\nfunction f() -> Int { return 1 }\nrecord P { age: Int }\nshow(n)\n").unwrap();
        for stmt in &prog.statements {
            assert!(stmt.span().end >= stmt.span().start);
        }
        let prog = parse("define p = P { age: 3 }\np.age = 4\n").unwrap();
        assert!(matches!(prog.statements[1], Stmt::FieldAssign { .. }));
        assert!(prog.statements[1].span().end > 0);
    }

    #[test]
    fn coverage_valid_constructs_table() {
        let valid = [
            "show(true or false and not false)",
            "show(1 <= 2)\nshow(3 != 4)\nshow(5 >= 5)",
            "define t = \"a\\rb\\tc\\\"d\\\\e\"\nshow(t)",
            "public record Person { name: Text, age: Int }",
            "change n: Int = 0",
            "define a: Float64 = Float64(1)\ndefine b: Angle = degrees(30)\ndefine c: Duration = seconds(2)",
            "define a: Option<Int> = some(1)\ndefine b: Task<Text> = prepare greet()",
            "define m: Map<Text, List<Int>> = {}\ndefine r: Result<Int, Text> = success(1)",
            "define p: helpers.Person = helpers.make()",
            "use stdlib text as words\nshow(words.shout(\"hi\"))",
            "define job = prepare boil()\nstart job\nstop job\nshow(await job)",
            "function f() -> Result<Int, Text> { define x = try g()\n success(x) }",
            "match r { success(v) => { show(v) } failure(e) => show(e) }",
            "match o { some(v) => show(v) none => show(0) }",
            "match p { Person { name: n, age: a } => show(n) _ => show(0) }",
            "match p { helpers.Person { name: n } => show(n) _ => show(0) }",
            "define p = helpers.Person { name: \"Jo\" }",
            "define f = function(x: Int,\n y: Int) -> Int { x + y }",
            "define xs = [1, 2]\nshow(xs[0])\nshow(text.shout(\"a\"))",
            "show(\"{{literal}} {name} end\")",
            "define d = 1.5e3\ndefine e = 2_000.25\ndefine f = 0.001",
            "while true { if true { break } else { continue } }",
            "define ticker = when every(milliseconds(30)) { show(1) }",
            "show(success(1))\nshow(failure(\"x\"))\nshow(some(2))\nshow(none)",
        ];
        for src in valid {
            let prog = parse(src).unwrap_or_else(|e| panic!("{src:?}: {e}"));
            assert!(!prog.statements.is_empty(), "{src}");
            for stmt in &prog.statements {
                let _ = stmt.span();
            }
        }
        // Lexer kinds for words/operators not in the first lex test.
        let kinds: Vec<_> = lex("or try false <= >= != == => ->")
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(kinds.len(), 9);
    }

    #[test]
    fn coverage_error_branches_table() {
        // Each entry must be a plain diagnostic, never a panic; the
        // message must teach the correct form (non-empty, no debug dump).
        let bad = [
            "show(\"}\")",
            "show(\"{\")",
            "show(\"{}\")",
            "show(\"{a b}\")",
            "for x in xs { show(x) }",
            "for each 1 in xs { show(1) }",
            "for each x xs { show(x) }",
            "for each x in",
            "allow 1",
            "allow",
            "when",
            "use stdlib 1",
            "use stdlib",
            "use 1",
            "use",
            "record Person name: Text",
            "record Person",
            "record P { age Int }",
            "function f x: Int) -> Int { x }",
            "function f(",
            "function f(x) -> Int { x }",
            "function f(x: Int y: Int) -> Int { x }",
            "function f(x: Int",
            "function f(x: Int) Int { x }",
            "function f(x: Int)",
            "define a: Result<Int> = success(1)",
            "define a: Result<Int Text> = success(1)",
            "define a: Result<Int, Text = success(1)",
            "define a: Option = none",
            "define a: Option<Int = none",
            "define a: Task = prepare f()",
            "define a: Task<Int = prepare f()",
            "define a: List = []",
            "define a: List<Int = []",
            "define a: Map = {}",
            "define a: Map<Text Int> = {}",
            "define a: Map<Text, Int = {}",
            "define a: 1 = 2",
            "define a:",
            "if true show(1)",
            "while true",
            "define",
            "define x",
            "show(xs[0)",
            "match r { success(v) => show(v)",
            "match r { success(v) show(v) }",
            "match r { success(v)",
            "match r { success v => show(v) }",
            "match r { success(v] => show(v) }",
            "match r { success(v",
            "match p { Person { name n } => show(n) }",
            "match r { 1 => show(1) }",
            "match r {",
            "define f = function",
            "define f = function(x) -> Int { x }",
            "define f = function(x:",
            "define f = function(x: Int y: Int) -> Int { x }",
            "define f = function(x: Int",
            "define f = function(x: Int) Int { x }",
            "define f = function(x: Int)",
            "define p = Person { name \"Jo\" }",
            "show(success 1)",
            "show(text.1)",
            "show(when)",
            "define d = 12345678901234567890123456789.1",
            "define d = 9999999999999999999999999999.9",
            "define d = 1e999",
            "define d = 1e-999",
        ];
        for src in bad {
            let err = parse(src).unwrap_err();
            assert!(!err.message.is_empty(), "{src}");
            assert!(err.code.starts_with("TC"), "{src}: {}", err.code);
        }
        // Deep not / call nesting hits the bound, not the stack.
        let deep_not = format!("show({}true)", "not ".repeat(200));
        assert_eq!(err_code(&deep_not), codes::TOO_DEEPLY_NESTED);
        let deep_call = format!("show({}1{})", "f(".repeat(200), ")".repeat(200));
        assert_eq!(err_code(&deep_call), codes::TOO_DEEPLY_NESTED);
    }
}
