//! Interpreter and host interface for TangoCode.
//!
//! The interpreter is the first execution engine (bytecode later,
//! native only if measurements justify it). It talks to the outside
//! world only through the [`Host`] trait, so tests can substitute a
//! deterministic fake and the core stays independent of Android,
//! desktop and operating-system APIs (ADR 0003/0004).
//!
//! Slice 2a executes statements: `define`/`change` bindings,
//! assignment, `show(...)` output, `Text` and checked integer
//! arithmetic. Programs are parsed and semantically checked before
//! anything runs, so a type or name error means no output at all,
//! never half a program's output.

use std::collections::HashMap;
use std::fmt;
use tango_syntax::{codes, parse, BinaryOp, Diagnostic, Expr, Program, Span, Stmt};

/// A runtime value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
    Text(String),
    Unit,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Integer(value) => write!(f, "{value}"),
            Value::Text(value) => write!(f, "{value}"),
            Value::Unit => write!(f, "()"),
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

/// Execute a checked program.
pub fn execute(program: &Program, host: &mut dyn Host) -> Result<(), Diagnostic> {
    let mut environment: HashMap<String, Value> = HashMap::new();
    for statement in &program.statements {
        execute_statement(statement, &mut environment, host)?;
    }
    Ok(())
}

fn execute_statement(
    statement: &Stmt,
    environment: &mut HashMap<String, Value>,
    host: &mut dyn Host,
) -> Result<(), Diagnostic> {
    match statement {
        Stmt::Define { name, value, .. } | Stmt::Change { name, value, .. } => {
            let value = evaluate(value, environment, host)?;
            environment.insert(name.clone(), value);
            Ok(())
        }
        Stmt::Assign { name, value, .. } => {
            let value = evaluate(value, environment, host)?;
            environment.insert(name.clone(), value);
            Ok(())
        }
        Stmt::Expression(expr) => {
            evaluate(expr, environment, host)?;
            Ok(())
        }
    }
}

/// Evaluate an expression. Iterative, with an explicit stack, so a
/// long expression cannot overflow the call stack. Integer
/// arithmetic is checked: overflow is a TC101 diagnostic, never a
/// wrap or a panic. Semantic checking has already ruled out type
/// and name errors; the defensive diagnostics here exist so that
/// even a bug produces a diagnostic instead of a crash.
pub fn evaluate(
    expr: &Expr,
    environment: &HashMap<String, Value>,
    host: &mut dyn Host,
) -> Result<Value, Diagnostic> {
    enum Work<'a> {
        Visit(&'a Expr),
        Binary(BinaryOp, Span),
        Negate(Span),
        Show,
    }

    let mut stack = vec![Work::Visit(expr)];
    let mut values: Vec<Value> = Vec::new();
    while let Some(work) = stack.pop() {
        match work {
            Work::Visit(Expr::Integer { value, .. }) => values.push(Value::Integer(*value)),
            Work::Visit(Expr::Text { value, .. }) => values.push(Value::Text(value.clone())),
            Work::Visit(Expr::Name { name, span }) => match environment.get(name) {
                Some(value) => values.push(value.clone()),
                None => {
                    return Err(Diagnostic::new(
                        codes::UNKNOWN_NAME,
                        format!("I don't know `{name}` yet"),
                        *span,
                    ));
                }
            },
            Work::Visit(Expr::Binary {
                op,
                left,
                right,
                span,
            }) => {
                stack.push(Work::Binary(*op, *span));
                stack.push(Work::Visit(right));
                stack.push(Work::Visit(left));
            }
            Work::Visit(Expr::Negate { inner, span }) => {
                stack.push(Work::Negate(*span));
                stack.push(Work::Visit(inner));
            }
            Work::Visit(Expr::Call { name, args, span }) => {
                if name == "show" && args.len() == 1 {
                    stack.push(Work::Show);
                    stack.push(Work::Visit(&args[0]));
                } else {
                    return Err(Diagnostic::new(
                        codes::UNKNOWN_NAME,
                        format!("I don't know `{name}` yet"),
                        *span,
                    ));
                }
            }
            Work::Binary(op, span) => {
                let right = values.pop().expect("right operand evaluated");
                let left = values.pop().expect("left operand evaluated");
                values.push(binary_value(op, left, right, span)?);
            }
            Work::Negate(span) => {
                let inner = values.pop().expect("operand evaluated");
                match inner {
                    Value::Integer(value) => match value.checked_neg() {
                        Some(negated) => values.push(Value::Integer(negated)),
                        None => return Err(overflow(span)),
                    },
                    _ => return Err(type_error(span)),
                }
            }
            Work::Show => {
                let value = values.pop().expect("shown value evaluated");
                host.print_line(&value.to_string());
                values.push(Value::Unit);
            }
        }
    }
    Ok(values.pop().expect("one value remains"))
}

fn binary_value(op: BinaryOp, left: Value, right: Value, span: Span) -> Result<Value, Diagnostic> {
    match (op, left, right) {
        (BinaryOp::Add, Value::Text(mut left), Value::Text(right)) => {
            left.push_str(&right);
            Ok(Value::Text(left))
        }
        (_, Value::Integer(left), Value::Integer(right)) => {
            let result = match op {
                BinaryOp::Add => left.checked_add(right),
                BinaryOp::Subtract => left.checked_sub(right),
                BinaryOp::Multiply => left.checked_mul(right),
            };
            match result {
                Some(value) => Ok(Value::Integer(value)),
                None => Err(overflow(span)),
            }
        }
        _ => Err(type_error(span)),
    }
}

fn overflow(span: Span) -> Diagnostic {
    Diagnostic::new(
        codes::INTEGER_OVERFLOW,
        "integer arithmetic overflowed — the result is too large for Int",
        span,
    )
}

fn type_error(span: Span) -> Diagnostic {
    Diagnostic::new(
        codes::TYPE_MISMATCH,
        "these values cannot be combined this way",
        span,
    )
}

/// Parse and check a program without running it (`tango check`).
pub fn check_source(source: &str) -> Result<(), Diagnostic> {
    let program = parse(source)?;
    tango_semantics::check(&program)
}

/// Parse, check and run a program (`tango run`). Output happens
/// only through `show(...)`, via `host`.
pub fn run_source(source: &str, host: &mut dyn Host) -> Result<(), Diagnostic> {
    let program = parse(source)?;
    tango_semantics::check(&program)?;
    execute(&program, host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> (Result<(), Diagnostic>, Vec<String>) {
        let mut host = RecordingHost::default();
        let result = run_source(source, &mut host);
        (result, host.lines)
    }

    #[test]
    fn first_real_program_prints_name_and_scores() {
        let (result, lines) = run(
            "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nshow(score)\nscore = score + 1\nshow(score)\n",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["Jason", "14", "15"]);
    }

    #[test]
    fn precedence_parentheses_and_unary_minus() {
        let (result, lines) =
            run("show(2 + 3 * 4)\nshow((2 + 3) * 4)\nshow(10 - 3 - 2)\nshow(-5)\nshow(2 - -3)");
        assert!(result.is_ok());
        assert_eq!(lines, vec!["14", "20", "5", "-5", "5"]);
    }

    #[test]
    fn text_joins_and_shows_without_quotes() {
        let (result, lines) = run("define greeting = \"Hello \" + \"Jason\"\nshow(greeting)");
        assert!(result.is_ok());
        assert_eq!(lines, vec!["Hello Jason"]);
    }

    #[test]
    fn bare_expression_shows_nothing() {
        let (result, lines) = run("2 + 3 + 4");
        assert!(result.is_ok());
        assert!(lines.is_empty(), "output only happens through show");
    }

    #[test]
    fn semantic_error_means_no_output_at_all() {
        let (result, lines) = run("show(\"before\")\ndefine pi = 3\npi = 4");
        assert_eq!(
            result.expect_err("must fail").code,
            codes::CANNOT_CHANGE_DEFINE
        );
        assert!(lines.is_empty(), "checking happens before running");
    }

    #[test]
    fn overflow_is_a_diagnostic_not_a_wrap() {
        for source in [
            "show(9223372036854775807 + 1)",
            "show(-9223372036854775807 - 2)",
            "show(9223372036854775807 * 2)",
        ] {
            let (result, lines) = run(source);
            assert_eq!(
                result.expect_err("overflow must fail").code,
                codes::INTEGER_OVERFLOW,
                "{source}"
            );
            assert!(lines.is_empty());
        }
    }

    #[test]
    fn malformed_source_is_a_diagnostic_not_a_panic() {
        for source in [
            "show(2 +)",
            "show(2 & 3)",
            "show((2 + 3)",
            "define = 3",
            "show(unknown)",
            "show(\"unclosed)",
        ] {
            let (result, lines) = run(source);
            assert!(result.is_err(), "{source:?} should fail");
            assert!(lines.is_empty());
        }
    }

    #[test]
    fn long_addition_chain_does_not_overflow_the_stack() {
        let source = format!("show({})", vec!["1"; 10_000].join(" + "));
        let (result, lines) = run(&source);
        assert!(result.is_ok());
        assert_eq!(lines, vec!["10000".to_string()]);
    }

    #[test]
    fn check_source_checks_without_running() {
        assert!(check_source("show(2 + 3)").is_ok());
        assert!(check_source("show(2 +)").is_err());
        assert!(check_source("define pi = 3\npi = 4").is_err());
    }

    #[test]
    fn empty_program_runs_quietly() {
        let (result, lines) = run("# nothing yet\n");
        assert!(result.is_ok());
        assert!(lines.is_empty());
    }
}
