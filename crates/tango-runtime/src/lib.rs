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
use tango_syntax::{codes, parse, BinaryOp, Diagnostic, Expr, Param, Program, Span, Stmt, UnaryOp};

/// A runtime value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
    Text(String),
    Bool(bool),
    Unit,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Integer(value) => write!(f, "{value}"),
            Value::Text(value) => write!(f, "{value}"),
            Value::Bool(value) => write!(f, "{value}"),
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

/// Maximum iterations of one `while` loop execution. A beginner's
/// infinite loop is a plain diagnostic, not a hang; a game loop
/// will be host-driven, not an unbounded `while` (ADR 0003).
pub const MAX_LOOP_ITERATIONS: usize = 1_000_000;

/// Maximum nested function calls. Runaway recursion is a plain
/// diagnostic, not a stack crash (same pattern as the loop limit).
pub const MAX_CALL_DEPTH: usize = 256;

type Scopes = Vec<HashMap<String, Value>>;

enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
}

struct FunctionDef<'a> {
    params: &'a [Param],
    body: &'a [Stmt],
}

/// Interpreter state: top-level bindings, function definitions,
/// and the current call depth. Function bodies see top-level
/// names and their own locals, never a caller's locals.
struct Interpreter<'a> {
    globals: HashMap<String, Value>,
    functions: HashMap<String, FunctionDef<'a>>,
    depth: usize,
}

/// Execute a checked program.
pub fn execute(program: &Program, host: &mut dyn Host) -> Result<(), Diagnostic> {
    let mut interpreter = Interpreter {
        globals: HashMap::new(),
        functions: HashMap::new(),
        depth: 0,
    };
    let mut scopes: Scopes = vec![HashMap::new()];
    for statement in &program.statements {
        interpreter.execute_statement(statement, &mut scopes, host, true)?;
    }
    Ok(())
}

impl<'a> Interpreter<'a> {
    fn lookup(&self, name: &str, scopes: &Scopes) -> Option<Value> {
        scopes
            .iter()
            .rev()
            .find_map(|inner| inner.get(name))
            .or_else(|| self.globals.get(name))
            .cloned()
    }

    fn call_function(
        &mut self,
        name: &str,
        args: Vec<Value>,
        span: Span,
        host: &mut dyn Host,
    ) -> Result<Value, Diagnostic> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(Diagnostic::new(
                codes::CALL_DEPTH_LIMIT,
                format!(
                    "`{name}` called itself too many times (more than {MAX_CALL_DEPTH} deep) and was stopped — check that the recursion can finish"
                ),
                span,
            ));
        }
        let (params, body): (Vec<String>, &[Stmt]) = match self.functions.get(name) {
            Some(def) => (
                def.params.iter().map(|param| param.name.clone()).collect(),
                def.body,
            ),
            None => {
                return Err(Diagnostic::new(
                    codes::UNKNOWN_NAME,
                    format!("I don't know `{name}` yet"),
                    span,
                ));
            }
        };
        let mut local: HashMap<String, Value> = HashMap::new();
        for (param, value) in params.into_iter().zip(args) {
            local.insert(param, value);
        }
        let mut scopes: Scopes = vec![local];
        self.depth += 1;
        let mut result = Ok(Value::Unit);
        let last = body.len().saturating_sub(1);
        for (index, statement) in body.iter().enumerate() {
            if index == last {
                if let Stmt::Expression(expr) = statement {
                    result = self.evaluate(expr, &scopes, host);
                    break;
                }
            }
            match self.execute_statement(statement, &mut scopes, host, false) {
                Ok(Flow::Return(value)) => {
                    result = Ok(value);
                    break;
                }
                Ok(_) => {}
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        self.depth -= 1;
        result
    }
}

impl<'a> Interpreter<'a> {
    fn execute_block(
        &mut self,
        statements: &'a [Stmt],
        scopes: &mut Scopes,
        host: &mut dyn Host,
    ) -> Result<Flow, Diagnostic> {
        scopes.push(HashMap::new());
        let mut flow = Flow::Normal;
        let mut result = Ok(());
        for statement in statements {
            match self.execute_statement(statement, scopes, host, false) {
                Ok(Flow::Normal) => {}
                Ok(other) => {
                    flow = other;
                    break;
                }
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        scopes.pop();
        result.map(|_| flow)
    }

    fn execute_statement(
        &mut self,
        statement: &'a Stmt,
        scopes: &mut Scopes,
        host: &mut dyn Host,
        top_level: bool,
    ) -> Result<Flow, Diagnostic> {
        match statement {
            Stmt::Define { name, value, .. } | Stmt::Change { name, value, .. } => {
                let value = self.evaluate(value, scopes, host)?;
                if top_level {
                    self.globals.insert(name.clone(), value);
                } else {
                    scopes
                        .last_mut()
                        .expect("a scope exists")
                        .insert(name.clone(), value);
                }
                Ok(Flow::Normal)
            }
            Stmt::Assign { name, value, .. } => {
                let value = self.evaluate(value, scopes, host)?;
                let mut assigned = false;
                for inner in scopes.iter_mut().rev() {
                    if inner.contains_key(name) {
                        inner.insert(name.clone(), value.clone());
                        assigned = true;
                        break;
                    }
                }
                if !assigned && self.globals.contains_key(name) {
                    self.globals.insert(name.clone(), value);
                }
                Ok(Flow::Normal)
            }
            Stmt::Expression(expr) => {
                self.evaluate(expr, scopes, host)?;
                Ok(Flow::Normal)
            }
            Stmt::Function {
                name, params, body, ..
            } => {
                self.functions
                    .insert(name.clone(), FunctionDef { params, body });
                Ok(Flow::Normal)
            }
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(expr) => self.evaluate(expr, scopes, host)?,
                    None => Value::Unit,
                };
                Ok(Flow::Return(value))
            }
            Stmt::If {
                condition,
                then_block,
                else_block,
            } => {
                if matches!(self.evaluate(condition, scopes, host)?, Value::Bool(true)) {
                    self.execute_block(then_block, scopes, host)
                } else if let Some(else_block) = else_block {
                    self.execute_block(else_block, scopes, host)
                } else {
                    Ok(Flow::Normal)
                }
            }
            Stmt::While {
                condition,
                body,
                span,
            } => {
                let mut iterations = 0usize;
                while matches!(self.evaluate(condition, scopes, host)?, Value::Bool(true)) {
                    iterations += 1;
                    if iterations > MAX_LOOP_ITERATIONS {
                        return Err(Diagnostic::new(
                            codes::LOOP_LIMIT,
                            format!(
                            "this loop ran more than {MAX_LOOP_ITERATIONS} times and was stopped — \
                             check that its condition can become false, or add `break`"
                        ),
                            *span,
                        ));
                    }
                    match self.execute_block(body, scopes, host)? {
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                        Flow::Break => break,
                        Flow::Normal | Flow::Continue => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Break { .. } => Ok(Flow::Break),
            Stmt::Continue { .. } => Ok(Flow::Continue),
        }
    }

    /// Evaluate an expression. Iterative, with an explicit stack, so a
    /// long expression cannot overflow the call stack. Integer
    /// arithmetic is checked: overflow is a TC101 diagnostic, never a
    /// wrap or a panic. Semantic checking has already ruled out type
    /// and name errors; the defensive diagnostics here exist so that
    /// even a bug produces a diagnostic instead of a crash.
    fn evaluate(
        &mut self,
        expr: &Expr,
        scopes: &Scopes,
        host: &mut dyn Host,
    ) -> Result<Value, Diagnostic> {
        enum Work<'a> {
            Visit(&'a Expr),
            Binary(BinaryOp, Span),
            Unary(UnaryOp, Span),
            /// Short-circuit decision for `and`/`or`: the left value
            /// is on the stack; visit the right side only if needed.
            Logic(BinaryOp, &'a Expr, Span),
            Show,
            Call(&'a str, usize, Span),
        }

        let mut stack = vec![Work::Visit(expr)];
        let mut values: Vec<Value> = Vec::new();
        while let Some(work) = stack.pop() {
            match work {
                Work::Visit(Expr::Integer { value, .. }) => values.push(Value::Integer(*value)),
                Work::Visit(Expr::Text { value, .. }) => values.push(Value::Text(value.clone())),
                Work::Visit(Expr::Bool { value, .. }) => values.push(Value::Bool(*value)),
                Work::Visit(Expr::Name { name, span }) => match self.lookup(name, scopes) {
                    Some(value) => values.push(value),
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
                    if matches!(op, BinaryOp::And | BinaryOp::Or) {
                        stack.push(Work::Logic(*op, right, *span));
                        stack.push(Work::Visit(left));
                    } else {
                        stack.push(Work::Binary(*op, *span));
                        stack.push(Work::Visit(right));
                        stack.push(Work::Visit(left));
                    }
                }
                Work::Visit(Expr::Unary { op, inner, span }) => {
                    stack.push(Work::Unary(*op, *span));
                    stack.push(Work::Visit(inner));
                }
                Work::Visit(Expr::Call { name, args, span }) => {
                    if name == "show" && args.len() == 1 {
                        stack.push(Work::Show);
                        stack.push(Work::Visit(&args[0]));
                    } else {
                        stack.push(Work::Call(name, args.len(), *span));
                        for arg in args.iter().rev() {
                            stack.push(Work::Visit(arg));
                        }
                    }
                }
                Work::Call(name, arg_count, span) => {
                    let args: Vec<Value> = values.split_off(values.len() - arg_count);
                    let value = self.call_function(name, args, span, host)?;
                    values.push(value);
                }
                Work::Binary(op, span) => {
                    let right = values.pop().expect("right operand evaluated");
                    let left = values.pop().expect("left operand evaluated");
                    values.push(binary_value(op, left, right, span)?);
                }
                Work::Unary(op, span) => {
                    let inner = values.pop().expect("operand evaluated");
                    match (op, inner) {
                        (UnaryOp::Negate, Value::Integer(value)) => match value.checked_neg() {
                            Some(negated) => values.push(Value::Integer(negated)),
                            None => return Err(overflow(span)),
                        },
                        (UnaryOp::Not, Value::Bool(value)) => values.push(Value::Bool(!value)),
                        _ => return Err(type_error(span)),
                    }
                }
                Work::Logic(op, right, span) => {
                    let left = values.pop().expect("left operand evaluated");
                    match (op, left) {
                        (BinaryOp::And, Value::Bool(false)) => values.push(Value::Bool(false)),
                        (BinaryOp::Or, Value::Bool(true)) => values.push(Value::Bool(true)),
                        (BinaryOp::And, Value::Bool(true)) | (BinaryOp::Or, Value::Bool(false)) => {
                            stack.push(Work::Visit(right));
                        }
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
}

fn binary_value(op: BinaryOp, left: Value, right: Value, span: Span) -> Result<Value, Diagnostic> {
    match (op, left, right) {
        (BinaryOp::Add, Value::Text(mut left), Value::Text(right)) => {
            left.push_str(&right);
            Ok(Value::Text(left))
        }
        (_, Value::Integer(left), Value::Integer(right)) => match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                let result = match op {
                    BinaryOp::Add => left.checked_add(right),
                    BinaryOp::Subtract => left.checked_sub(right),
                    _ => left.checked_mul(right),
                };
                match result {
                    Some(value) => Ok(Value::Integer(value)),
                    None => Err(overflow(span)),
                }
            }
            _ => Ok(Value::Bool(compare(op, left.cmp(&right)))),
        },
        (_, Value::Text(left), Value::Text(right)) => {
            Ok(Value::Bool(compare(op, left.cmp(&right))))
        }
        (BinaryOp::Equal, Value::Bool(left), Value::Bool(right)) => Ok(Value::Bool(left == right)),
        (BinaryOp::NotEqual, Value::Bool(left), Value::Bool(right)) => {
            Ok(Value::Bool(left != right))
        }
        _ => Err(type_error(span)),
    }
}

fn compare(op: BinaryOp, ordering: std::cmp::Ordering) -> bool {
    use std::cmp::Ordering;
    match op {
        BinaryOp::Equal => ordering == Ordering::Equal,
        BinaryOp::NotEqual => ordering != Ordering::Equal,
        BinaryOp::Less => ordering == Ordering::Less,
        BinaryOp::LessOrEqual => ordering != Ordering::Greater,
        BinaryOp::Greater => ordering == Ordering::Greater,
        BinaryOp::GreaterOrEqual => ordering != Ordering::Less,
        _ => false,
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
    fn if_else_picks_a_branch() {
        let (result, lines) = run(
            "change score = 14\nif score >= 10 {\n show(\"You win\")\n} else if score >= 5 {\n show(\"Close\")\n} else {\n show(\"Keep going\")\n}",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["You win"]);
        let (_, lines) =
            run("change score = 3\nif score >= 10 { show(\"win\") } else { show(\"keep going\") }");
        assert_eq!(lines, vec!["keep going"]);
    }

    #[test]
    fn while_counts_down_and_break_continue_work() {
        let (result, lines) = run(
            "change count = 3\nwhile count > 0 {\n show(count)\n count = count - 1\n}\nshow(\"Done\")",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["3", "2", "1", "Done"]);
        let (_, lines) = run(
            "change n = 0\nwhile true {\n n = n + 1\n if n == 2 { continue }\n if n > 3 { break }\n show(n)\n}",
        );
        assert_eq!(lines, vec!["1", "3"]);
    }

    #[test]
    fn logic_short_circuits() {
        // The right side would overflow if evaluated.
        let (result, lines) = run(
            "show(false and 9223372036854775807 + 1 > 0)\nshow(true or 9223372036854775807 + 1 > 0)",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["false", "true"]);
    }

    #[test]
    fn comparisons_and_bool_show() {
        let (result, lines) =
            run("show(1 < 2)\nshow(\"a\" < \"b\")\nshow(not true)\nshow(2 == 2 and 3 != 4)");
        assert!(result.is_ok());
        assert_eq!(lines, vec!["true", "true", "false", "true"]);
    }

    #[test]
    fn shadowing_does_not_touch_the_outer_name() {
        let (result, lines) = run("define x = 1\nif true {\n define x = 2\n show(x)\n}\nshow(x)");
        assert!(result.is_ok());
        assert_eq!(lines, vec!["2", "1"]);
    }

    #[test]
    fn infinite_loop_is_a_diagnostic_not_a_hang() {
        let (result, _) = run("while true { }");
        assert_eq!(result.expect_err("must stop").code, codes::LOOP_LIMIT);
    }

    #[test]
    fn functions_return_final_expression() {
        let (result, lines) =
            run("function double(score: Int) -> Int {\n score * 2\n}\nshow(double(21))");
        assert!(result.is_ok());
        assert_eq!(lines, vec!["42"]);
    }

    #[test]
    fn recursion_and_early_return_work() {
        let (result, lines) = run(
            "function factorial(n: Int) -> Int {\n if n <= 1 { return 1 }\n n * factorial(n - 1)\n}\nshow(factorial(5))\nshow(factorial(0))",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["120", "1"]);
    }

    #[test]
    fn functions_see_globals_not_caller_locals() {
        let (result, lines) = run(
            "define bonus = 10\nfunction add_bonus(score: Int) -> Int { score + bonus }\nshow(add_bonus(5))",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["15"]);
    }

    #[test]
    fn runaway_recursion_is_a_diagnostic_not_a_crash() {
        let (result, _) = run("function f(n: Int) -> Int { f(n + 1) }\nshow(f(0))");
        assert_eq!(result.expect_err("must stop").code, codes::CALL_DEPTH_LIMIT);
    }

    #[test]
    fn empty_program_runs_quietly() {
        let (result, lines) = run("# nothing yet\n");
        assert!(result.is_ok());
        assert!(lines.is_empty());
    }
}
