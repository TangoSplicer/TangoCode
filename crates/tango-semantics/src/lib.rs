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
use tango_syntax::{
    codes, BinaryOp, Diagnostic, Expr, Param, Program, Span, Stmt, TypeName, UnaryOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Decimal,
    Float64,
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
            Type::Decimal => "Decimal",
            Type::Float64 => "Float64",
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
    /// True for function parameters, for a plainer diagnostic.
    parameter: bool,
}

#[derive(Debug, Clone)]
struct FunctionSig {
    params: Vec<(String, Type)>,
    return_type: Type,
}

type Functions = HashMap<String, FunctionSig>;

fn type_from_name(name: TypeName) -> Type {
    match name {
        TypeName::Int => Type::Int,
        TypeName::Decimal => Type::Decimal,
        TypeName::Float64 => Type::Float64,
        TypeName::Text => Type::Text,
        TypeName::Bool => Type::Bool,
        TypeName::Unit => Type::Unit,
    }
}

/// Int promotes to Decimal exactly (ADR 0005); nothing else
/// mixes silently.
fn accepts(expected: Type, actual: Type) -> bool {
    expected == actual || (expected == Type::Decimal && actual == Type::Int)
}

/// Where checking is happening, for `break`/`return` rules.
#[derive(Debug, Clone, Copy)]
struct Context {
    loop_depth: usize,
    /// Declared result type of the enclosing function, if any.
    return_type: Option<Type>,
    top_level: bool,
}

/// Check a parsed program. Returns the first problem found, in
/// program order, so a beginner fixes one thing at a time.
/// Lexical scopes, innermost last. A block may define a name
/// that shadows an outer one; assignment resolves to the
/// nearest enclosing binding.
type Scopes = Vec<HashMap<String, Binding>>;

pub fn check(program: &Program) -> Result<(), Diagnostic> {
    let mut scopes: Scopes = vec![HashMap::new()];
    let mut functions: Functions = HashMap::new();
    let context = Context {
        loop_depth: 0,
        return_type: None,
        top_level: true,
    };
    for statement in &program.statements {
        check_statement(statement, &mut scopes, &mut functions, context)?;
    }
    Ok(())
}

fn check_block(
    statements: &[Stmt],
    scopes: &mut Scopes,
    functions: &mut Functions,
    context: Context,
) -> Result<(), Diagnostic> {
    scopes.push(HashMap::new());
    let inner = Context {
        top_level: false,
        ..context
    };
    let mut result = Ok(());
    for statement in statements {
        result = check_statement(statement, scopes, functions, inner);
        if result.is_err() {
            break;
        }
    }
    scopes.pop();
    result
}

fn check_condition(
    condition: &Expr,
    scopes: &Scopes,
    functions: &Functions,
    keyword: &str,
) -> Result<(), Diagnostic> {
    let ty = type_of(condition, scopes, functions)?;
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
    functions: &mut Functions,
    context: Context,
) -> Result<(), Diagnostic> {
    match statement {
        Stmt::Define {
            name,
            name_span,
            annotation,
            value,
        } => define_binding(
            name,
            *name_span,
            *annotation,
            value,
            false,
            scope,
            functions,
        ),
        Stmt::Change {
            name,
            name_span,
            annotation,
            value,
        } => define_binding(name, *name_span, *annotation, value, true, scope, functions),
        Stmt::Assign {
            name,
            name_span,
            value,
        } => {
            if functions.contains_key(name) && !scope.iter().any(|s| s.contains_key(name)) {
                return Err(Diagnostic::new(
                    codes::CANNOT_CHANGE_DEFINE,
                    format!("`{name}` is a function, so it cannot be assigned to"),
                    *name_span,
                ));
            }
            let binding = lookup(name, *name_span, scope, functions, true)?;
            if !binding.mutable {
                let message = if binding.parameter {
                    format!("`{name}` is a function parameter, so it cannot change. Make a `change` copy if it needs to change")
                } else {
                    format!("`{name}` was defined with `define`, so it cannot change. Use `change {name} = ...` if it needs to change")
                };
                return Err(Diagnostic::new(
                    codes::CANNOT_CHANGE_DEFINE,
                    message,
                    *name_span,
                ));
            }
            let value_type = type_of(value, scope, functions)?;
            if !accepts(binding.ty, value_type) {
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
            type_of(expr, scope, functions)?;
            Ok(())
        }
        Stmt::Function {
            name,
            name_span,
            params,
            return_type,
            body,
            span,
        } => check_function(
            name,
            *name_span,
            params,
            *return_type,
            body,
            *span,
            scope,
            functions,
            context,
        ),
        Stmt::Return { value, span } => {
            let Some(expected) = context.return_type else {
                return Err(Diagnostic::new(
                    codes::RETURN_OUTSIDE_FUNCTION,
                    "`return` only works inside a `function`",
                    *span,
                ));
            };
            match (value, expected) {
                (None, Type::Unit) => Ok(()),
                (None, _) => Err(Diagnostic::new(
                    codes::RESULT_MISMATCH,
                    format!(
                        "this function must return {}, like `return ...` with a value",
                        expected.name()
                    ),
                    *span,
                )),
                (Some(_), Type::Unit) => Err(Diagnostic::new(
                    codes::RESULT_MISMATCH,
                    "this function returns Unit (no result), so `return` takes no value here",
                    *span,
                )),
                (Some(expr), _) => {
                    let actual = type_of(expr, scope, functions)?;
                    if !accepts(expected, actual) {
                        return Err(Diagnostic::new(
                            codes::RESULT_MISMATCH,
                            format!(
                                "this function must return {}, but this value is {}",
                                expected.name(),
                                actual.name()
                            ),
                            expr.span(),
                        ));
                    }
                    Ok(())
                }
            }
        }
        Stmt::If {
            condition,
            then_block,
            else_block,
        } => {
            check_condition(condition, scope, functions, "if")?;
            check_block(then_block, scope, functions, context)?;
            if let Some(else_block) = else_block {
                check_block(else_block, scope, functions, context)?;
            }
            Ok(())
        }
        Stmt::While {
            condition, body, ..
        } => {
            check_condition(condition, scope, functions, "while")?;
            check_block(
                body,
                scope,
                functions,
                Context {
                    loop_depth: context.loop_depth + 1,
                    ..context
                },
            )
        }
        Stmt::Break { span } => {
            if context.loop_depth == 0 {
                return Err(Diagnostic::new(
                    codes::BREAK_OUTSIDE_LOOP,
                    "`break` only works inside a `while` loop",
                    *span,
                ));
            }
            Ok(())
        }
        Stmt::Continue { span } => {
            if context.loop_depth == 0 {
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

#[allow(clippy::too_many_arguments)]
fn check_function(
    name: &str,
    name_span: Span,
    params: &[Param],
    return_type: TypeName,
    body: &[Stmt],
    span: Span,
    scope: &mut Scopes,
    functions: &mut Functions,
    context: Context,
) -> Result<(), Diagnostic> {
    if !context.top_level {
        return Err(Diagnostic::new(
            codes::RETURN_OUTSIDE_FUNCTION,
            "functions go at the top level of the program for now — move this one out of the block",
            span,
        ));
    }
    if functions.contains_key(name) || scope.last().expect("a scope exists").contains_key(name) {
        return Err(Diagnostic::new(
            codes::ALREADY_DEFINED,
            format!("`{name}` is already defined. Choose another name for this function"),
            name_span,
        ));
    }
    let mut param_scope: HashMap<String, Binding> = HashMap::new();
    let mut sig_params = Vec::new();
    for param in params {
        if param_scope.contains_key(&param.name) {
            return Err(Diagnostic::new(
                codes::ALREADY_DEFINED,
                format!(
                    "`{}` is used twice as a parameter. Give each parameter its own name",
                    param.name
                ),
                param.name_span,
            ));
        }
        let ty = type_from_name(param.ty);
        param_scope.insert(
            param.name.clone(),
            Binding {
                mutable: false,
                ty,
                parameter: true,
            },
        );
        sig_params.push((param.name.clone(), ty));
    }
    let result_type = type_from_name(return_type);
    // Register before checking the body so the function can
    // call itself. Earlier functions are callable; later ones
    // are not yet known, like names.
    functions.insert(
        name.to_string(),
        FunctionSig {
            params: sig_params,
            return_type: result_type,
        },
    );
    scope.push(param_scope);
    let body_context = Context {
        loop_depth: 0,
        return_type: Some(result_type),
        top_level: false,
    };
    let mut result = Ok(());
    for statement in body {
        result = check_statement(statement, scope, functions, body_context);
        if result.is_err() {
            break;
        }
    }
    if result.is_ok() {
        result = check_function_result(name, body, result_type, scope, functions, span);
    }
    scope.pop();
    result
}

fn check_function_result(
    name: &str,
    body: &[Stmt],
    expected: Type,
    scope: &Scopes,
    functions: &Functions,
    span: Span,
) -> Result<(), Diagnostic> {
    // A final expression is the result; `return` may also
    // supply it. Unit functions need neither.
    match body.last() {
        Some(Stmt::Expression(expr)) => {
            let actual = type_of(expr, scope, functions)?;
            if !accepts(expected, actual) {
                return Err(Diagnostic::new(
                    codes::RESULT_MISMATCH,
                    format!(
                        "`{name}` must return {}, but its final expression is {}",
                        expected.name(),
                        actual.name()
                    ),
                    expr.span(),
                ));
            }
            Ok(())
        }
        Some(Stmt::Return { .. }) => Ok(()),
        _ if expected == Type::Unit => Ok(()),
        _ => Err(Diagnostic::new(
            codes::RESULT_MISMATCH,
            format!(
                "`{name}` must return {} — end it with an expression of that type, or use `return`",
                expected.name()
            ),
            span,
        )),
    }
}

fn define_binding(
    name: &str,
    name_span: Span,
    annotation: Option<TypeName>,
    value: &Expr,
    mutable: bool,
    scope: &mut Scopes,
    functions: &Functions,
) -> Result<(), Diagnostic> {
    if functions.contains_key(name) && scope.len() == 1 {
        return Err(Diagnostic::new(
            codes::ALREADY_DEFINED,
            format!("`{name}` is already a function. Choose another name"),
            name_span,
        ));
    }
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
    let value_ty = type_of(value, scope, functions)?;
    let ty = match annotation {
        Some(annotated) => {
            let annotated = type_from_name(annotated);
            if !accepts(annotated, value_ty) {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "`{name}` is marked {}, but this value is {}",
                        annotated.name(),
                        value_ty.name()
                    ),
                    value.span(),
                ));
            }
            annotated
        }
        None => value_ty,
    };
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
    scope.last_mut().expect("a scope exists").insert(
        name.to_string(),
        Binding {
            mutable,
            ty,
            parameter: false,
        },
    );
    Ok(())
}

fn lookup(
    name: &str,
    span: Span,
    scope: &Scopes,
    functions: &Functions,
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
    if let Some(suggestion) = closest_name(name, scope, functions) {
        message = format!("I don't know `{name}` — did you mean `{suggestion}`?");
    }
    Err(Diagnostic::new(codes::UNKNOWN_NAME, message, span))
}

/// A small edit-distance suggestion for mistyped names. Beginner
/// friendliness is often just naming the likely intent.
fn closest_name(name: &str, scope: &Scopes, functions: &Functions) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for candidate in scope
        .iter()
        .flat_map(|inner| inner.keys())
        .chain(functions.keys())
    {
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
fn type_of(expr: &Expr, scope: &Scopes, functions: &Functions) -> Result<Type, Diagnostic> {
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
            Work::Visit(Expr::Decimal { .. }) => types.push(Type::Decimal),
            Work::Visit(Expr::Text { .. }) => types.push(Type::Text),
            Work::Visit(Expr::Bool { .. }) => types.push(Type::Bool),
            Work::Visit(Expr::Name { name, span }) => {
                if !scope.iter().any(|s| s.contains_key(name))
                    && !functions.contains_key(name)
                    && (name == "pi" || name == "e")
                {
                    types.push(Type::Float64);
                    continue;
                }
                if !scope.iter().any(|s| s.contains_key(name)) && functions.contains_key(name) {
                    return Err(Diagnostic::new(
                        codes::CALLING_A_VALUE,
                        format!(
                            "`{name}` is a function — call it with brackets, like `{name}(...)`"
                        ),
                        *span,
                    ));
                }
                types.push(lookup(name, *span, scope, functions, false)?.ty);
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
                types.push(type_of_call(name, args, *span, scope, functions)?);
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
                        inner,
                        inner,
                        format!(
                            "cannot put `-` in front of {} — only numbers can be negative",
                            inner.name()
                        ),
                    ),
                    UnaryOp::Not => (
                        Type::Bool,
                        Type::Bool,
                        format!("`not` needs true or false, but this is {}", inner.name()),
                    ),
                };
                let ok = match op {
                    UnaryOp::Negate => matches!(inner, Type::Int | Type::Decimal | Type::Float64),
                    UnaryOp::Not => inner == expected,
                };
                if !ok {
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
        // Numerics (ADR 0005): Int/Decimal mix gives Decimal,
        // division always Decimal, Float64 only with Float64.
        (BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply, Type::Decimal, Type::Decimal)
        | (BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply, Type::Decimal, Type::Int)
        | (BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply, Type::Int, Type::Decimal)
        | (BinaryOp::Divide, Type::Int, Type::Int)
        | (BinaryOp::Divide, Type::Decimal, Type::Decimal)
        | (BinaryOp::Divide, Type::Decimal, Type::Int)
        | (BinaryOp::Divide, Type::Int, Type::Decimal) => Ok(Type::Decimal),
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
            Type::Float64,
            Type::Float64,
        ) => Ok(Type::Float64),
        (BinaryOp::Remainder, Type::Int, Type::Int) => Ok(Type::Int),
        (
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual,
            Type::Decimal,
            Type::Decimal,
        )
        | (
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual,
            Type::Decimal,
            Type::Int,
        )
        | (
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual,
            Type::Int,
            Type::Decimal,
        )
        | (
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual,
            Type::Float64,
            Type::Float64,
        ) => Ok(Type::Bool),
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
                    BinaryOp::Divide => "divide",
                    BinaryOp::Remainder => "take the remainder of",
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

fn type_of_call(
    name: &str,
    args: &[Expr],
    span: Span,
    scope: &Scopes,
    functions: &Functions,
) -> Result<Type, Diagnostic> {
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
        let arg_type = type_of(&args[0], scope, functions)?;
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
    if matches!(name, "Int" | "Decimal" | "Float64")
        && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!(
                    "`{name}(...)` converts one value, like `{name}(score)` — this call has {}",
                    args.len()
                ),
                span,
            ));
        }
        let arg_type = type_of(&args[0], scope, functions)?;
        if !matches!(arg_type, Type::Int | Type::Decimal | Type::Float64) {
            return Err(Diagnostic::new(
                codes::TYPE_MISMATCH,
                format!(
                    "cannot convert {} to {name} — only numbers convert",
                    arg_type.name()
                ),
                args[0].span(),
            ));
        }
        return Ok(match name {
            "Int" => Type::Int,
            "Decimal" => Type::Decimal,
            _ => Type::Float64,
        });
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
    if let Some(sig) = functions.get(name) {
        if args.len() != sig.params.len() {
            let expected = sig
                .params
                .iter()
                .map(|(param, ty)| format!("{param}: {}", ty.name()))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!(
                    "`{name}` needs {} value(s) ({expected}), but this call has {}",
                    sig.params.len(),
                    args.len()
                ),
                span,
            ));
        }
        for (arg, (param, expected)) in args.iter().zip(&sig.params) {
            let actual = type_of(arg, scope, functions)?;
            if !accepts(*expected, actual) {
                return Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    format!(
                        "`{name}` expects {param} to be {}, but this value is {}",
                        expected.name(),
                        actual.name()
                    ),
                    arg.span(),
                ));
            }
        }
        return Ok(sig.return_type);
    }
    lookup(name, span, scope, functions, false).map(|binding| binding.ty)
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
            check_source("define x = 1\nif true {\n define x = 2\n show(x)\n}\nshow(x)").is_ok()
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
    fn functions_check_and_recurse() {
        assert!(check_source(
            "function factorial(n: Int) -> Int {\n if n <= 1 { return 1 }\n n * factorial(n - 1)\n}\nshow(factorial(5))"
        ).is_ok());
        assert!(check_source(
            "function greet(name: Text) -> Text { \"Hello \" + name }\nshow(greet(\"Jason\"))"
        )
        .is_ok());
        assert!(check_source("function hi() -> Unit { show(\"hi\") }\nhi()").is_ok());
    }

    #[test]
    fn function_call_errors_teach() {
        let src = "function double(score: Int) -> Int { score * 2 }\n";
        assert_eq!(
            err(&format!("{src}show(double())")).code,
            codes::WRONG_ARGUMENTS
        );
        assert_eq!(
            err(&format!("{src}show(double(1, 2))")).code,
            codes::WRONG_ARGUMENTS
        );
        let diagnostic = err(&format!("{src}show(double(\"lots\"))"));
        assert_eq!(diagnostic.code, codes::WRONG_ARGUMENTS);
        assert!(diagnostic.message.contains("expects score to be Int"));
        assert_eq!(
            err(&format!("{src}show(double)")).code,
            codes::CALLING_A_VALUE
        );
        assert_eq!(
            err(&format!("{src}double = 3")).code,
            codes::CANNOT_CHANGE_DEFINE
        );
    }

    #[test]
    fn function_result_errors_teach() {
        assert_eq!(
            err("function f() -> Int { \"text\" }").code,
            codes::RESULT_MISMATCH
        );
        assert_eq!(
            err("function f() -> Int { show(1) }").code,
            codes::RESULT_MISMATCH
        );
        assert_eq!(
            err("function f() -> Int { return \"text\" }").code,
            codes::RESULT_MISMATCH
        );
        assert_eq!(err("return 1").code, codes::RETURN_OUTSIDE_FUNCTION);
        assert_eq!(
            err("if true { function f() -> Int { 1 } }").code,
            codes::RETURN_OUTSIDE_FUNCTION
        );
        assert_eq!(
            err("function f(x: Int, x: Int) -> Int { x }").code,
            codes::ALREADY_DEFINED
        );
        assert_eq!(
            err("function f(x: Int) -> Int { x = 2\n x }").code,
            codes::CANNOT_CHANGE_DEFINE
        );
    }

    #[test]
    fn numerics_typecheck_per_adr_0005() {
        assert!(check_source("show(0.1 + 0.2)").is_ok());
        assert!(check_source("show(7 / 2)").is_ok());
        assert!(check_source("show(7 % 2)").is_ok());
        assert!(check_source("show(1 + 0.5)").is_ok());
        assert!(check_source("show(Float64(1) + pi)").is_ok());
        assert!(check_source("define price: Decimal = 2\nshow(price)").is_ok());
        assert_eq!(err("show(0.1 + Float64(1))").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(1.5 % 1)").code, codes::TYPE_MISMATCH);
        assert_eq!(err("define x: Int = 1.5").code, codes::TYPE_MISMATCH);
        assert_eq!(err("show(Int(\"text\"))").code, codes::TYPE_MISMATCH);
    }

    #[test]
    fn long_expression_checks_without_stack_overflow() {
        let source = format!("show({})", vec!["1"; 10_000].join(" + "));
        assert!(check_source(&source).is_ok());
    }
}
