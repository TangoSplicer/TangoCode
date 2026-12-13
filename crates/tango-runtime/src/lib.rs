//! Interpreter and host interface for TangoCode.
//!
//! The interpreter is the first execution engine (bytecode later,
//! native only if measurements justify it). It talks to the outside
//! world only through the [`Host`] trait, so tests can substitute a
//! deterministic fake and the core stays independent of Android,
//! desktop and operating-system APIs.

use std::fmt;
use tango_syntax::{codes, parse, Diagnostic, Expr};

/// A runtime value. Work order 1 has exactly one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Integer(value) => write!(f, "{value}"),
        }
    }
}

/// Everything the runtime may ask the outside world to do.
/// Later milestones add clock, events, I/O and capabilities here;
/// each addition needs its own design decision and tests.
pub trait Host {
    fn print_line(&mut self, text: &str);
}

/// Host that writes to standard output (used by the CLI).
pub struct StdoutHost;

impl Host for StdoutHost {
    fn print_line(&mut self, text: &str) {
        println!("{text}");
    }
}

/// Host that records lines instead of printing (used in tests).
#[derive(Debug, Default)]
pub struct RecordingHost {
    pub lines: Vec<String>,
}

impl Host for RecordingHost {
    fn print_line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }
}

/// Evaluate an expression. Iterative, with an explicit stack, so a
/// long addition chain cannot overflow the call stack. Addition is
/// checked: overflow is a TC101 diagnostic, never a wrap or a panic.
pub fn evaluate(expr: &Expr) -> Result<Value, Diagnostic> {
    enum Work<'a> {
        Visit(&'a Expr),
        Add(tango_syntax::Span),
    }

    let mut stack = vec![Work::Visit(expr)];
    let mut values: Vec<i64> = Vec::new();
    while let Some(work) = stack.pop() {
        match work {
            Work::Visit(Expr::Integer { value, .. }) => values.push(*value),
            Work::Visit(Expr::Add { left, right, span }) => {
                stack.push(Work::Add(*span));
                stack.push(Work::Visit(right));
                stack.push(Work::Visit(left));
            }
            Work::Add(span) => {
                let right = values.pop().expect("right operand evaluated");
                let left = values.pop().expect("left operand evaluated");
                match left.checked_add(right) {
                    Some(sum) => values.push(sum),
                    None => {
                        return Err(Diagnostic::new(
                            codes::INTEGER_OVERFLOW,
                            "integer addition overflowed",
                            span,
                        ));
                    }
                }
            }
        }
    }
    Ok(Value::Integer(values.pop().expect("one value remains")))
}

/// Parse and check a program without running it (`tango check`).
pub fn check_source(source: &str) -> Result<(), Diagnostic> {
    parse(source).map(|_| ())
}

/// Parse, evaluate and print the program's value through `host`
/// (`tango run`). Returns the value as well as printing it.
pub fn run_source(source: &str, host: &mut dyn Host) -> Result<Value, Diagnostic> {
    let expr = parse(source)?;
    let value = evaluate(&expr)?;
    host.print_line(&value.to_string());
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> (Result<Value, Diagnostic>, Vec<String>) {
        let mut host = RecordingHost::default();
        let result = run_source(source, &mut host);
        (result, host.lines)
    }

    #[test]
    fn adds_integers_and_prints_the_result() {
        let (result, lines) = run("2 + 3 + 4");
        assert_eq!(result.unwrap(), Value::Integer(9));
        assert_eq!(lines, vec!["9".to_string()]);
    }

    #[test]
    fn parentheses_group_addition() {
        let (result, _) = run("(2 + 3) + (4 + 5)");
        assert_eq!(result.unwrap(), Value::Integer(14));
    }

    #[test]
    fn single_literal_is_a_program() {
        let (result, lines) = run("42");
        assert_eq!(result.unwrap(), Value::Integer(42));
        assert_eq!(lines, vec!["42".to_string()]);
    }

    #[test]
    fn overflow_is_a_diagnostic_not_a_wrap() {
        let (result, lines) = run("9223372036854775807 + 1");
        let diagnostic = result.expect_err("overflow must fail");
        assert_eq!(diagnostic.code, codes::INTEGER_OVERFLOW);
        assert!(lines.is_empty(), "nothing is printed on failure");
    }

    #[test]
    fn malformed_source_is_a_diagnostic_not_a_panic() {
        for source in ["", "2 +", "2 & 3", "(2 + 3", "2 3"] {
            let (result, lines) = run(source);
            assert!(result.is_err(), "{source:?} should fail");
            assert!(lines.is_empty());
        }
    }

    #[test]
    fn long_addition_chain_does_not_overflow_the_stack() {
        let source = vec!["1"; 10_000].join(" + ");
        let (result, _) = run(&source);
        assert_eq!(result.unwrap(), Value::Integer(10_000));
    }

    #[test]
    fn check_source_parses_without_printing() {
        assert!(check_source("2 + 3").is_ok());
        assert!(check_source("2 +").is_err());
    }
}
