//! Name resolution, mutability and type checking for TangoCode.
//!
//! Slice 2a introduces this crate minimally, on purpose: checks
//! happen here, before anything runs, so runtime-only checking
//! never hardens into the design. Types so far are `Int`, `Text`
//! and `Unit` (the result of `show`). Local inference only; a
//! binding's type is fixed by its first value. No silent lossy
//! conversions and no implicit `Any` (agreed direction).
//!
//! Every diagnostic is written to teach in one plain sentence:
//! what is wrong, and what to do instead.

use std::collections::HashMap;
use tango_syntax::{codes, BinaryOp, Diagnostic, Expr, Program, Span, Stmt, UnaryOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Text,
    Bool,
    /// The result of doing something (e.g. `show`) rather than
    /// producing a value. It cannot be stored or calculated with.
    Unit,
}

impl Type {
    pub fn name(&self) -> &'static str {
        match self {
            Type::Int => "Int",
            Type::Text => "Text",
            Type::Bool => "Bool",
            Type::Unit => "Unit",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Binding {
    mutable: bool,
    ty: Type,
}

/// Check a parsed program. Returns the first problem found, in
/// program order, so a beginner fixes one thing at a time.
/// Lexical scopes, innermost last. A block may define a name
/// that shadows an outer one; assignment resolves to the
/// nearest enclosing binding.
type Scopes = Vec<HashMap<String, Binding>>;

pub fn check(program: &Program) -> Result<(), Diagnostic> {
    let mut scopes: Scopes = vec![HashMap::new()];
    for statement in &program.statements {
        check_statement(statement, &mut scopes, 0)?;
    }
    Ok(())
}

fn check_block(
    statements: &[Stmt],
    scopes: &mut Scopes,
    loop_depth: usize,
) -> Result<(), Diagnostic> {
    scopes.push(HashMap::new());
    let mut result = Ok(());
    for statement in statements {
        result = check_statement(statement, scopes, loop_depth);
        if result.is_err() {
            break;
        }
    }
    scopes.pop();
    result
}

fn check_condition(condition: &Expr, scopes: &Scopes, keyword: &str) -> Result<(), Diagnostic> {
    let ty = type_of(condition, scopes)?;
    if ty != Type::Bool {
        return Err(Diagnostic::new(
            codes::CONDITION_NOT_BOOL,
            format!("the condition after `{keyword}` must be true or false, but this is {}. Compare it, like `{keyword} score > 10`", ty.name()),
            condition.span(),
        ));
    }
    Ok(())
}

fn check_statement(
    statement: &Stmt,
    scope: &mut Scopes,
    loop_depth: usize,
) -> Result<(), Diagnostic> {
    match statement {
        Stmt::Define {
            name,
            name_span,
            value,
        } => define_binding(name, *name_span, value, false, scope),
        Stmt::Change {
            name,
            name_span,
            value,
        } => define_binding(name, *name_span, value, true, scope),
        Stmt::Assign {
            name,
            name_span,
            value,
        } => {
            let binding = lookup(name, *name_span, scope, true)?;
            if !binding.mutable {
                return Err(Diagnostic::new(
                    codes::CANNOT_CHANGE_DEFINE,
                    format!(
                        "`{name}` was defined with `define`, so it cannot change. \
                         Use `change {name} = ...` if it needs to change"
                    ),
                    *name_span,
                ));
            }
            let value_type = type_of(value, scope)?;
            if value_type != binding.ty {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "`{name}` holds {}, but this value is {}. \
                         A name keeps the type of its first value",
                        binding.ty.name(),
                        value_type.name()
                    ),
                    value.span(),
                ));
            }
            Ok(())
        }
        Stmt::Expression(expr) => {
            type_of(expr, scope)?;
            Ok(())
        }
        Stmt::If {
            condition,
            then_block,
            else_block,
        } => {
            check_condition(condition, scope, "if")?;
            check_block(then_block, scope, loop_depth)?;
            if let Some(else_block) = else_block {
                check_block(else_block, scope, loop_depth)?;
            }
            Ok(())
        }
        Stmt::While {
            condition, body, ..
        } => {
            check_condition(condition, scope, "while")?;
            check_block(body, scope, loop_depth + 1)
        }
        Stmt::Break { span } => {
            if loop_depth == 0 {
                return Err(Diagnostic::new(
                    codes::BREAK_OUTSIDE_LOOP,
                    "`break` only works inside a `while` loop",
                    *span,
                ));
            }
            Ok(())
        }
        Stmt::Continue { span } => {
            if loop_depth == 0 {
                return Err(Diagnostic::new(
                    codes::BREAK_OUTSIDE_LOOP,
                    "`continue` only works inside a `while` loop",
                    *span,
                ));
            }
            Ok(())
        }
    }
}

fn define_binding(
    name: &str,
    name_span: Span,
    value: &Expr,
    mutable: bool,
    scope: &mut Scopes,
) -> Result<(), Diagnostic> {
    if scope.last().expect("a scope exists").contains_key(name) {
        return Err(Diagnostic::new(
            codes::ALREADY_DEFINED,
            format!(
                "`{name}` is already defined. Choose another name, \
                 or assign to it if it was made with `change`"
            ),
            name_span,
        ));
    }
    let ty = type_of(value, scope)?;
    if ty == Type::Unit {
        return Err(Diagnostic::new(
            codes::TYPE_MISMATCH,
            format!(
                "`{name}` cannot hold the result of `show` — `show` displays \
                 a value, it does not produce one"
            ),
            value.span(),
        ));
    }
    scope
        .last_mut()
        .expect("a scope exists")
        .insert(name.to_string(), Binding { mutable, ty });
    Ok(())
}

fn lookup(
    name: &str,
    span: Span,
    scope: &Scopes,
    for_assignment: bool,
) -> Result<Binding, Diagnostic> {
    for inner in scope.iter().rev() {
        if let Some(binding) = inner.get(name) {
            return Ok(*binding);
        }
    }
    let mut message = if for_assignment {
        format!(
            "I don't know `{name}` yet — make it first with \
             `change {name} = ...` if it needs to change"
        )
    } else {
        format!(
            "I don't know `{name}` yet — define it before using it, \
             like `define {name} = 0`"
        )
    };
    if let Some(suggestion) = closest_name(name, scope) {
        message = format!("I don't know `{name}` — did you mean `{suggestion}`?");
    }
    Err(Diagnostic::new(codes::UNKNOWN_NAME, message, span))
}

/// A small edit-distance suggestion for mistyped names. Beginner
/// friendliness is often just naming the likely intent.
fn closest_name(name: &str, scope: &Scopes) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for candidate in scope.iter().flat_map(|inner| inner.keys()) {
        let distance = edit_distance(name, candidate);
        let threshold = if name.len() <= 4 { 1 } else { 2 };
        if distance <= threshold && best.as_ref().is_none_or(|(d, _)| distance < *d) {
            best = Some((distance, candidate.clone()));
        }
    }
    best.map(|(_, candidate)| candidate)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        current[0] = i;
        for j in 1..=b.len() {
            let substitution = previous[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            current[j] = substitution.min(previous[j] + 1).min(current[j - 1] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

/// Type of an expression. Iterative over binary operators so a
/// long expression cannot overflow the stack; nesting is already
/// bounded by the parser.
fn type_of(expr: &Expr, scope: &Scopes) -> Result<Type, Diagnostic> {
    enum Work<'a> {
        Visit(&'a Expr),
        Binary(BinaryOp, Span),
        Unary(UnaryOp, Span),
    }

    let mut stack = vec![Work::Visit(expr)];
    let mut types: Vec<Type> = Vec::new();
    while let Some(work) = stack.pop() {
        match work {
            Work::Visit(Expr::Integer { .. }) => types.push(Type::Int),
            Work::Visit(Expr::Text { .. }) => types.push(Type::Text),
            Work::Visit(Expr::Bool { .. }) => types.push(Type::Bool),
            Work::Visit(Expr::Name { name, span }) => {
                types.push(lookup(name, *span, scope, false)?.ty);
            }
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
            Work::Visit(Expr::Unary { op, inner, span }) => {
                stack.push(Work::Unary(*op, *span));
                stack.push(Work::Visit(inner));
            }
            Work::Visit(Expr::Call { name, args, span }) => {
                types.push(type_of_call(name, args, *span, scope)?);
            }
            Work::Binary(op, span) => {
                let right = types.pop().expect("right operand typed");
                let left = types.pop().expect("left operand typed");
                types.push(binary_type(op, left, right, span)?);
            }
            Work::Unary(op, span) => {
                let inner = types.pop().expect("operand typed");
                let (expected, result, message) = match op {
                    UnaryOp::Negate => (
                        Type::Int,
                        Type::Int,
                        format!(
                            "cannot put `-` in front of {} — only Int can be negative",
                            inner.name()
                        ),
                    ),
                    UnaryOp::Not => (
                        Type::Bool,
                        Type::Bool,
                        format!("`not` needs true or false, but this is {}", inner.name()),
                    ),
                };
                if inner != expected {
                    return Err(Diagnostic::new(codes::TYPE_MISMATCH, message, span));
                }
                types.push(result);
            }
        }
    }
    Ok(types.pop().expect("one type remains"))
}

fn binary_type(op: BinaryOp, left: Type, right: Type, span: Span) -> Result<Type, Diagnostic> {
    match (op, left, right) {
        (BinaryOp::And | BinaryOp::Or, Type::Bool, Type::Bool) => Ok(Type::Bool),
        (BinaryOp::Equal | BinaryOp::NotEqual, Type::Int, Type::Int)
        | (BinaryOp::Equal | BinaryOp::NotEqual, Type::Text, Type::Text)
        | (BinaryOp::Equal | BinaryOp::NotEqual, Type::Bool, Type::Bool) => Ok(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessOrEqual | BinaryOp::Greater | BinaryOp::GreaterOrEqual,
            Type::Int,
            Type::Int,
        )
        | (
            BinaryOp::Less | BinaryOp::LessOrEqual | BinaryOp::Greater | BinaryOp::GreaterOrEqual,
            Type::Text,
            Type::Text,
        ) => Ok(Type::Bool),
        (BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply, Type::Int, Type::Int) => {
            Ok(Type::Int)
        }
        // Joining text with `+` is what a beginner expects, and
        // it is unambiguous. Other text arithmetic is an error.
        (BinaryOp::Add, Type::Text, Type::Text) => Ok(Type::Text),
        _ => Err(Diagnostic::new(
            codes::TYPE_MISMATCH,
            format!(
                "cannot {} {} and {} with `{}`{}",
                match op {
                    BinaryOp::Add => "add",
                    BinaryOp::Subtract => "subtract",
                    BinaryOp::Multiply => "multiply",
                    BinaryOp::Equal | BinaryOp::NotEqual => "compare",
                    BinaryOp::Less
                    | BinaryOp::LessOrEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterOrEqual => "order",
                    BinaryOp::And | BinaryOp::Or => "combine",
                },
                left.name(),
                right.name(),
                op.symbol(),
                if left == Type::Unit || right == Type::Unit {
                    " — `show` displays a value, it does not produce one to calculate with"
                } else if op == BinaryOp::Add {
                    " — show them separately, or make both the same type"
                } else {
                    ""
                }
            ),
            span,
        )),
    }
}

fn type_of_call(name: &str, args: &[Expr], span: Span, scope: &Scopes) -> Result<Type, Diagnostic> {
    if name == "show" {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                codes::SHOW_ARITY,
                format!(
                    "`show` needs exactly one value, like `show(score)` — \
                     this call has {}",
                    args.len()
                ),
                span,
            ));
        }
        let arg_type = type_of(&args[0], scope)?;
        if arg_type == Type::Unit {
            return Err(Diagnostic::new(
                codes::TYPE_MISMATCH,
                "`show` needs a value to display — the result of another \
                 `show` is not a value",
                args[0].span(),
            ));
        }
        return Ok(Type::Unit);
    }
    if scope.iter().any(|inner| inner.contains_key(name)) {
        return Err(Diagnostic::new(
            codes::CALLING_A_VALUE,
            format!(
                "`{name}` is a value, not something you can call. \
                 To display it, use `show({name})`"
            ),
            span,
        ));
    }
    // Unknown function: report as an unknown name, with the same
    // suggestion machinery. Functions arrive in slice 2c.
    lookup(name, span, scope, false).map(|binding| binding.ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tango_syntax::parse;

    fn check_source(source: &str) -> Result<(), Diagnostic> {
        let program = parse(source).expect("test source should parse");
        check(&program)
    }

    fn err(source: &str) -> Diagnostic {
        check_source(source).expect_err("source should not check")
    }

    #[test]
    fn first_real_program_checks() {
        assert!(check_source(
            "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nshow(score)\nscore = score + 1\nshow(score)\n"
        )
        .is_ok());
    }

    #[test]
    fn reassigning_a_define_teaches_change() {
        let diagnostic = err("define pi = 3\npi = 4");
        assert_eq!(diagnostic.code, codes::CANNOT_CHANGE_DEFINE);
        assert!(diagnostic.message.contains("defined with `define`"));
        assert!(diagnostic.message.contains("change pi"));
    }

    #[test]
    fn unknown_name_suggests_the_close_one() {
        let diagnostic = err("change score = 0\nshow(scroe)");
        assert_eq!(diagnostic.code, codes::UNKNOWN_NAME);
        assert!(diagnostic.message.contains("did you mean `score`"));
    }

    #[test]
    fn unknown_name_without_suggestion_teaches_define() {
        let diagnostic = err("show(total)");
        assert_eq!(diagnostic.code, codes::UNKNOWN_NAME);
        assert!(diagnostic.message.contains("define total"));
    }

    #[test]
    fn assigning_an_unknown_name_teaches_change() {
        let diagnostic = err("score = 10");
        assert_eq!(diagnostic.code, codes::UNKNOWN_NAME);
        assert!(diagnostic.message.contains("change score"));
    }

    #[test]
    fn duplicate_definition_is_an_error() {
        let diagnostic = err("define x = 1\nchange x = 2");
        assert_eq!(diagnostic.code, codes::ALREADY_DEFINED);
    }

    #[test]
    fn use_before_define_is_unknown() {
        assert_eq!(err("show(x)\ndefine x = 1").code, codes::UNKNOWN_NAME);
        assert_eq!(
            err("define x = x + 1").code,
            codes::UNKNOWN_NAME,
            "a binding is not in scope in its own value"
        );
    }

    #[test]
    fn assignment_must_keep_the_type() {
        let diagnostic = err("change score = 0\nscore = \"lots\"");
        assert_eq!(diagnostic.code, codes::TYPE_MISMATCH);
        assert!(diagnostic.message.contains("holds Int"));
        assert!(diagnostic.message.contains("value is Text"));
    }

    #[test]
    fn text_joins_with_plus_but_nothing_else() {
        assert!(check_source("show(\"Hello \" + \"Jason\")").is_ok());
        assert_eq!(err("show(\"a\" - \"b\")").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(\"a\" * 3)").code, codes::TYPE_MISMATCH);
        let diagnostic = err("show(\"Score: \" + 10)");
        assert_eq!(diagnostic.code, codes::TYPE_MISMATCH);
        assert!(diagnostic.message.contains("show them separately"));
    }

    #[test]
    fn show_needs_exactly_one_value() {
        assert_eq!(err("show()").code, codes::SHOW_ARITY);
        assert_eq!(err("show(1, 2)").code, codes::SHOW_ARITY);
    }

    #[test]
    fn show_result_is_not_a_value() {
        assert_eq!(err("define x = show(1)").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(show(1))").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(show(1) + 2)").code, codes::TYPE_MISMATCH);
    }

    #[test]
    fn calling_a_value_teaches_show() {
        let diagnostic = err("change score = 0\nscore()");
        assert_eq!(diagnostic.code, codes::CALLING_A_VALUE);
        assert!(diagnostic.message.contains("show(score)"));
    }

    #[test]
    fn negating_text_is_a_type_error() {
        assert_eq!(err("show(-\"a\")").code, codes::TYPE_MISMATCH);
        assert!(check_source("show(-5)").is_ok());
    }

    #[test]
    fn conditions_must_be_bool() {
        assert!(check_source("if true { show(1) }").is_ok());
        assert!(
            check_source("change score = 1\nif score > 0 { show(score) } else { show(0) }").is_ok()
        );
        let diagnostic = err("if 1 { show(1) }");
        assert_eq!(diagnostic.code, codes::CONDITION_NOT_BOOL);
        assert!(diagnostic.message.contains("true or false"));
        assert_eq!(
            err("while \"yes\" { break }").code,
            codes::CONDITION_NOT_BOOL
        );
    }

    #[test]
    fn comparisons_and_logic_typecheck() {
        assert!(check_source("show(1 < 2 and not false or 3 >= 3)").is_ok());
        assert!(check_source("show(\"a\" < \"b\")").is_ok());
        assert!(check_source("show(true == false)").is_ok());
        assert_eq!(err("show(1 == \"1\")").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(1 and true)").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(not 1)").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(true + false)").code, codes::TYPE_MISMATCH);
    }

    #[test]
    fn block_scope_and_shadowing() {
        assert!(
            check_source("define x = 1\nif true {\n  define x = 2\n  show(x)\n}\nshow(x)").is_ok()
        );
        assert_eq!(
            err("if true { define y = 2 }\nshow(y)").code,
            codes::UNKNOWN_NAME
        );
        assert!(check_source("change score = 0\nwhile score < 3 { score = score + 1 }").is_ok());
        assert_eq!(
            err("if true { define y = 1\ndefine y = 2 }").code,
            codes::ALREADY_DEFINED
        );
    }

    #[test]
    fn break_and_continue_need_a_loop() {
        assert!(check_source("while true { break }").is_ok());
        assert!(check_source("while true { if true { continue } }").is_ok());
        assert_eq!(err("break").code, codes::BREAK_OUTSIDE_LOOP);
        assert_eq!(err("if true { continue }").code, codes::BREAK_OUTSIDE_LOOP);
    }

    #[test]
    fn long_expression_checks_without_stack_overflow() {
        let source = format!("show({})", vec!["1"; 10_000].join(" + "));
        assert!(check_source(&source).is_ok());
    }
}
