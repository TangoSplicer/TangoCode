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
    codes, BinaryOp, Diagnostic, Expr, MatchBody, Param, Pattern, Program, Span, Stmt, TypeName,
    UnaryOp,
};

#[derive(Debug, Clone, Eq)]
pub enum Type {
    Int,
    Decimal,
    Float64,
    Text,
    Bool,
    /// The result of doing something (e.g. `show`) rather than
    /// producing a value. It cannot be stored or calculated with.
    Unit,
    Angle,
    List(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Record(String, Vec<(String, Type)>),
    Result(Box<Type>, Box<Type>),
    Option(Box<Type>),
    Task(Box<Type>),
    Duration,
    Function(Vec<Type>, Box<Type>),
}

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Type::Record(a, _), Type::Record(b, _)) => a == b,
            (Type::List(a), Type::List(b)) => a == b,
            (Type::Map(a1, a2), Type::Map(b1, b2)) => a1 == b1 && a2 == b2,
            (Type::Result(a1, a2), Type::Result(b1, b2)) => a1 == b1 && a2 == b2,
            (Type::Option(a), Type::Option(b)) => a == b,
            (Type::Task(a), Type::Task(b)) => a == b,
            (Type::Function(p1, r1), Type::Function(p2, r2)) => p1 == p2 && r1 == r2,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

thread_local! {
    static EXPERIMENTAL_COLLECTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EXPERIMENTAL_TEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EXPERIMENTAL_ASYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RECORDS: std::cell::RefCell<std::collections::HashMap<String, Vec<(String, Type)>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static CHECKED_FUNCTIONS: std::cell::RefCell<std::collections::HashSet<String>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

fn experimental() -> bool {
    EXPERIMENTAL_COLLECTIONS.with(|flag| flag.get())
}

fn require_text(_span: Span) -> Result<(), Diagnostic> {
    let _ = EXPERIMENTAL_TEXT.with(|flag| flag.get());
    Ok(()) // graduated 0.15.0
}
fn require_async(_span: Span) -> Result<(), Diagnostic> {
    // Async graduated in 0.18.0; flag accepted, not required.
    Ok(())
}
fn require_experimental(_span: Span) -> Result<(), Diagnostic> {
    // Collections graduated to stable in 0.11.0 (ADR 0009):
    // the `--experimental collections` flag is still accepted
    // for compatibility but no longer required.
    let _ = experimental();
    Ok(())
}

impl Type {
    pub fn name(&self) -> String {
        match self {
            Type::Int => "Int".to_string(),
            Type::Decimal => "Decimal".to_string(),
            Type::Float64 => "Float64".to_string(),
            Type::Text => "Text".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::Angle => "Angle".to_string(),
            Type::List(inner) => format!("List<{}>", inner.name()),
            Type::Map(key, value) => format!("Map<{}, {}>", key.name(), value.name()),
            Type::Record(name, _) => name.clone(),
            Type::Result(ok, err) => format!("Result<{}, {}>", ok.name(), err.name()),
            Type::Option(inner) => format!("Option<{}>", inner.name()),
            Type::Task(inner) => format!("Task<{}>", inner.name()),
            Type::Duration => "Duration".to_string(),
            Type::Function(params, result) => format!(
                "Function<({}) -> {}>",
                params
                    .iter()
                    .map(|p| p.name())
                    .collect::<Vec<_>>()
                    .join(", "),
                result.name()
            ),
        }
    }
}

#[derive(Debug, Clone)]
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

fn validate_type_name(name: &TypeName, span: Span) -> Result<(), Diagnostic> {
    match name {
        TypeName::Named(record) => {
            let known = RECORDS.with(|records| records.borrow().contains_key(record));
            if known {
                Ok(())
            } else {
                Err(Diagnostic::new(
                    codes::EXPECTED_TYPE,
                    format!("`{record}` is not a type TangoCode knows — declare it with `record {record} {{ ... }}` (experimental collections) or use Int, Decimal, Float64, Text, Bool, Angle"),
                    span,
                ))
            }
        }
        TypeName::List(inner) => validate_type_name(inner, span),
        TypeName::Map(key, value) => {
            validate_type_name(key, span)?;
            validate_type_name(value, span)
        }
        TypeName::Result(a, b) => {
            validate_type_name(a, span)?;
            validate_type_name(b, span)
        }
        TypeName::Option(inner) => validate_type_name(inner, span),
        TypeName::Task(inner) => validate_type_name(inner, span),
        TypeName::Function(params, result) => {
            for param in params {
                validate_type_name(param, span)?;
            }
            validate_type_name(result, span)
        }
        _ => Ok(()),
    }
}

fn type_from_name(name: &TypeName) -> Type {
    match name {
        TypeName::Int => Type::Int,
        TypeName::Decimal => Type::Decimal,
        TypeName::Float64 => Type::Float64,
        TypeName::Text => Type::Text,
        TypeName::Bool => Type::Bool,
        TypeName::Unit => Type::Unit,
        TypeName::Angle => Type::Angle,
        TypeName::List(inner) => Type::List(Box::new(type_from_name(inner))),
        TypeName::Map(key, value) => Type::Map(
            Box::new(type_from_name(key)),
            Box::new(type_from_name(value)),
        ),
        TypeName::Named(name) => {
            let fields =
                RECORDS.with(|records| records.borrow().get(name).cloned().unwrap_or_default());
            Type::Record(name.clone(), fields)
        }
        TypeName::Result(ok, err) => {
            Type::Result(Box::new(type_from_name(ok)), Box::new(type_from_name(err)))
        }
        TypeName::Option(inner) => Type::Option(Box::new(type_from_name(inner))),
        TypeName::Task(inner) => Type::Task(Box::new(type_from_name(inner))),
        TypeName::Function(params, result) => Type::Function(
            params.iter().map(type_from_name).collect(),
            Box::new(type_from_name(result)),
        ),
        TypeName::Duration => Type::Duration,
    }
}

/// Int promotes to Decimal exactly (ADR 0005); nothing else
/// mixes silently.
fn accepts(expected: &Type, actual: &Type) -> bool {
    expected == actual || (*expected == Type::Decimal && *actual == Type::Int)
}

/// Where checking is happening, for `break`/`return` rules.
#[derive(Debug, Clone)]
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
    check_with_experimental(program, false)
}

pub fn check_with_experimental(
    program: &Program,
    experimental_collections: bool,
) -> Result<(), Diagnostic> {
    check_with_packs(program, experimental_collections, false, false)
}
pub fn check_with_packs(
    program: &Program,
    experimental_collections: bool,
    experimental_text: bool,
    experimental_async: bool,
) -> Result<(), Diagnostic> {
    EXPERIMENTAL_COLLECTIONS.with(|flag| flag.set(experimental_collections));
    EXPERIMENTAL_TEXT.with(|flag| flag.set(experimental_text));
    EXPERIMENTAL_ASYNC.with(|flag| flag.set(experimental_async));
    RECORDS.with(|records| records.borrow_mut().clear());
    CHECKED_FUNCTIONS.with(|checked| checked.borrow_mut().clear());
    let mut scopes: Scopes = vec![HashMap::new()];
    let mut functions: Functions = HashMap::new();
    let context = Context {
        loop_depth: 0,
        return_type: None,
        top_level: true,
    };
    // Forward references and mutual recursion: register every
    // top-level function signature first, then check bodies.
    for statement in &program.statements {
        if let Stmt::Function {
            name,
            params,
            return_type,
            ..
        } = statement
        {
            functions
                .entry(name.clone())
                .or_insert_with(|| FunctionSig {
                    params: params
                        .iter()
                        .map(|param| (param.name.clone(), type_from_name(&param.ty)))
                        .collect(),
                    return_type: type_from_name(return_type),
                });
        }
    }
    for statement in &program.statements {
        check_statement(statement, &mut scopes, &mut functions, context.clone())?;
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
        result = check_statement(statement, scopes, functions, inner.clone());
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
    let ty = type_of(condition, scopes, functions, None)?;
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
            ..
        } => define_binding(
            name,
            *name_span,
            annotation.clone(),
            value,
            false,
            scope,
            functions,
            context.return_type.as_ref(),
        ),
        Stmt::Change {
            name,
            name_span,
            annotation,
            value,
        } => define_binding(
            name,
            *name_span,
            annotation.clone(),
            value,
            true,
            scope,
            functions,
            context.return_type.as_ref(),
        ),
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
            let value_type = type_of_expected(
                value,
                Some(&binding.ty),
                scope,
                functions,
                context.return_type.as_ref(),
            )?;
            if !accepts(&binding.ty, &value_type) {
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
        Stmt::FieldAssign {
            name,
            name_span,
            field,
            value,
        } => {
            let binding = lookup(name, *name_span, scope, functions, true)?;
            if !binding.mutable {
                return Err(Diagnostic::new(codes::CANNOT_CHANGE_DEFINE,
                    format!("`{name}` was defined with `define`, so its fields cannot change. Use `change {name} = ...`"), *name_span));
            }
            let Type::Record(_, fields) = &binding.ty else {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "only a record has fields, but `{name}` is {}",
                        binding.ty.name()
                    ),
                    *name_span,
                ));
            };
            let Some((_, field_type)) = fields.iter().find(|(n, _)| n == field) else {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!("`{name}` has no field `{field}`"),
                    *name_span,
                ));
            };
            let value_type = type_of_expected(
                value,
                Some(field_type),
                scope,
                functions,
                context.return_type.as_ref(),
            )?;
            if !accepts(field_type, &value_type) {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "field `{field}` holds {}, but this value is {}",
                        field_type.name(),
                        value_type.name()
                    ),
                    value.span(),
                ));
            }
            Ok(())
        }
        Stmt::IndexAssign {
            name,
            name_span,
            index,
            value,
        } => {
            let binding = lookup(name, *name_span, scope, functions, true)?;
            if !binding.mutable {
                return Err(Diagnostic::new(codes::CANNOT_CHANGE_DEFINE,
                    format!("`{name}` was defined with `define`, so its items cannot change. Use `change {name} = ...` if they need to change"), *name_span));
            }
            let Type::List(element) = &binding.ty else {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "only a list can be changed by position, but `{name}` is {}",
                        binding.ty.name()
                    ),
                    *name_span,
                ));
            };
            let index_type = type_of(index, scope, functions, context.return_type.as_ref())?;
            if index_type != Type::Int {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "a list position is a whole number, but this is {}",
                        index_type.name()
                    ),
                    index.span(),
                ));
            }
            let value_type = type_of_expected(
                value,
                Some(element),
                scope,
                functions,
                context.return_type.as_ref(),
            )?;
            if !accepts(element, &value_type) {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "this list holds {}, but this value is {}",
                        element.name(),
                        value_type.name()
                    ),
                    value.span(),
                ));
            }
            Ok(())
        }
        Stmt::Expression(expr) => {
            let ty = type_of(expr, scope, functions, context.return_type.as_ref())?;
            if matches!(ty, Type::Option(_)) {
                return Err(Diagnostic::new(
                    codes::OPTION_DROPPED,
                    "this Option is being ignored — handle both cases with `match` (`some(...)` and `none`)",
                    expr.span(),
                ));
            }
            if matches!(ty, Type::Result(..)) {
                return Err(Diagnostic::new(
                    codes::RESULT_DROPPED,
                    "this Result is being ignored — handle both cases with `match`, or pass the failure on with `try` inside a Result function",
                    expr.span(),
                ));
            }
            Ok(())
        }
        Stmt::Function {
            name,
            name_span,
            params,
            return_type,
            body,
            span,
            ..
        } => check_function(
            name,
            *name_span,
            params,
            return_type.clone(),
            body,
            *span,
            scope,
            functions,
            context,
        ),
        Stmt::Use { .. } => Ok(()), // modules graduated 0.15.0; loader merges
        Stmt::Allow { capability, span } => {
            if capability == "files" {
                Ok(())
            } else {
                Err(Diagnostic::new(
                    codes::TASK_MISUSE,
                    format!("I don't know how to allow `{capability}` yet — try `allow files`"),
                    *span,
                ))
            }
        }
        Stmt::ForEach {
            name,
            iterable,
            body,
            span,
            ..
        } => {
            require_experimental(*span)?;
            let iterable_type = type_of(iterable, scope, functions, context.return_type.as_ref())?;
            let Type::List(element) = iterable_type else {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "`for each` walks a list, but this is {}",
                        iterable_type.name()
                    ),
                    iterable.span(),
                ));
            };
            scope.push(std::collections::HashMap::from([(
                name.clone(),
                Binding {
                    mutable: false,
                    ty: *element,
                    parameter: false,
                },
            )]));
            let result = check_block(
                body,
                scope,
                functions,
                Context {
                    loop_depth: context.loop_depth + 1,
                    ..context.clone()
                },
            );
            scope.pop();
            result
        }
        Stmt::RecordDecl {
            name, fields, span, ..
        } => {
            require_experimental(*span)?;
            let field_types: Vec<(String, Type)> = fields
                .iter()
                .map(|field| (field.name.clone(), type_from_name(&field.ty)))
                .collect();
            RECORDS.with(|records| {
                records.borrow_mut().insert(name.clone(), field_types);
            });
            Ok(())
        }
        Stmt::Return { value, span } => {
            let Some(expected) = context.return_type else {
                return Err(Diagnostic::new(
                    codes::RETURN_OUTSIDE_FUNCTION,
                    "`return` only works inside a `function`",
                    *span,
                ));
            };
            match (value, &expected) {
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
                    let actual =
                        type_of_expected(expr, Some(&expected), scope, functions, Some(&expected))?;
                    if !accepts(&expected, &actual) {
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
            check_block(then_block, scope, functions, context.clone())?;
            if let Some(else_block) = else_block {
                check_block(else_block, scope, functions, context.clone())?;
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
    for param in params {
        validate_type_name(&param.ty, param.name_span)?;
    }
    validate_type_name(&return_type, span)?;
    if !context.top_level {
        return Err(Diagnostic::new(
            codes::RETURN_OUTSIDE_FUNCTION,
            "functions go at the top level of the program for now — move this one out of the block",
            span,
        ));
    }
    let already_checked = CHECKED_FUNCTIONS.with(|checked| checked.borrow().contains(name));
    if already_checked || scope.last().expect("a scope exists").contains_key(name) {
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
        let ty = type_from_name(&param.ty);
        param_scope.insert(
            param.name.clone(),
            Binding {
                mutable: false,
                ty: ty.clone(),
                parameter: true,
            },
        );
        sig_params.push((param.name.clone(), ty));
    }
    let result_type = type_from_name(&return_type);
    // Register before checking the body so the function can
    // call itself. Earlier functions are callable; later ones
    // are not yet known, like names.
    CHECKED_FUNCTIONS.with(|checked| {
        checked.borrow_mut().insert(name.to_string());
    });
    functions.insert(
        name.to_string(),
        FunctionSig {
            params: sig_params,
            return_type: result_type.clone(),
        },
    );
    scope.push(param_scope);
    let body_context = Context {
        loop_depth: 0,
        return_type: Some(result_type.clone()),
        top_level: false,
    };
    let mut result = Ok(());
    for (index, statement) in body.iter().enumerate() {
        // The final expression is the result; it is checked
        // with the expected type below, so a bare success(...)
        // or a Result call there is not "dropped".
        if index + 1 == body.len()
            && matches!(statement, Stmt::Expression(_))
            && result_type != Type::Unit
        {
            continue;
        }
        result = check_statement(statement, scope, functions, body_context.clone());
        if result.is_err() {
            break;
        }
    }
    if result.is_ok() {
        result = check_function_result(name, body, &result_type, scope, functions, span);
    }
    scope.pop();
    result
}

/// A final if/else (or else-if chain) whose branches end
/// in expressions or `return` supplies the result
/// (1.11.0, mirroring tools/runtime.tc tail_if_returns).
fn tail_if_returns(statement: &Stmt) -> bool {
    let Stmt::If {
        then_block,
        else_block: Some(else_block),
        ..
    } = statement
    else {
        return false;
    };
    if !matches!(
        then_block.last(),
        Some(Stmt::Return { .. } | Stmt::Expression(_))
    ) {
        return false;
    }
    match else_block.last() {
        Some(Stmt::Return { .. } | Stmt::Expression(_)) => true,
        Some(nested @ Stmt::If { .. }) => tail_if_returns(nested),
        _ => false,
    }
}

fn check_function_result(
    name: &str,
    body: &[Stmt],
    expected: &Type,
    scope: &Scopes,
    functions: &Functions,
    span: Span,
) -> Result<(), Diagnostic> {
    // A final expression is the result; `return` may also
    // supply it. Unit functions need neither.
    match body.last() {
        Some(Stmt::Expression(expr)) => {
            let actual = type_of_expected(expr, Some(expected), scope, functions, Some(expected))?;
            if !accepts(expected, &actual) {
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
        Some(statement @ Stmt::If { .. }) if tail_if_returns(statement) => Ok(()),
        _ if *expected == Type::Unit => Ok(()),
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

#[allow(clippy::too_many_arguments)]
fn define_binding(
    name: &str,
    name_span: Span,
    annotation: Option<TypeName>,
    value: &Expr,
    mutable: bool,
    scope: &mut Scopes,
    functions: &Functions,
    enclosing_return: Option<&Type>,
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
    let annotated_ty = annotation.as_ref().map(type_from_name);
    let value_ty = type_of_expected(
        value,
        annotated_ty.as_ref(),
        scope,
        functions,
        enclosing_return,
    )?;
    let ty = match annotated_ty {
        Some(annotated) => {
            if !accepts(&annotated, &value_ty) {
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
            return Ok(binding.clone());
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

/// Type of an expression where the expected type is known.
/// `success`/`failure` need that context (ADR 0007 rule 3).
fn type_of_expected(
    expr: &Expr,
    expected: Option<&Type>,
    scope: &Scopes,
    functions: &Functions,
    enclosing_return: Option<&Type>,
) -> Result<Type, Diagnostic> {
    match expr {
        Expr::Success { value, span } | Expr::Failure { value, span } => {
            let is_success = matches!(expr, Expr::Success { .. });
            let Some(Type::Result(ok, err)) = expected else {
                return Err(Diagnostic::new(
                    codes::RESULT_NEEDS_CONTEXT,
                    format!(
                        "`{}` needs to know the full Result type — annotate it, like `define answer: Result<Int, Text> = {}(...)`, or return it from a function declared to return a Result",
                        if is_success { "success" } else { "failure" },
                        if is_success { "success" } else { "failure" }
                    ),
                    *span,
                ));
            };
            let inner_expected = if is_success { ok } else { err };
            let inner = type_of_expected(
                value,
                Some(inner_expected),
                scope,
                functions,
                enclosing_return,
            )?;
            if !accepts(inner_expected, &inner) {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "this {} value is {}, but {} expects {}",
                        if is_success { "success" } else { "failure" },
                        inner.name(),
                        expected.expect("checked").name(),
                        inner_expected.name()
                    ),
                    value.span(),
                ));
            }
            Ok(expected.expect("checked").clone())
        }
        Expr::Some { value, span } => {
            if let Some(other) = expected {
                if !matches!(other, Type::Option(_)) {
                    return Err(Diagnostic::new(
                        codes::TYPE_MISMATCH,
                        format!(
                            "`some(...)` is an Option value, but {} is expected here",
                            other.name()
                        ),
                        *span,
                    ));
                }
            }
            let Some(Type::Option(inner_expected)) = expected else {
                return Err(Diagnostic::new(
                    codes::OPTION_NEEDS_CONTEXT,
                    "`some` needs to know the full Option type — annotate it, like `define answer: Option<Int> = some(...)`, or return it from a function declared to return an Option",
                    *span,
                ));
            };
            let inner = type_of_expected(
                value,
                Some(inner_expected),
                scope,
                functions,
                enclosing_return,
            )?;
            if !accepts(inner_expected, &inner) {
                return Err(Diagnostic::new(
                    codes::TYPE_MISMATCH,
                    format!(
                        "this some value is {}, but {} expects {}",
                        inner.name(),
                        expected.expect("checked").name(),
                        inner_expected.name()
                    ),
                    value.span(),
                ));
            }
            Ok(expected.expect("checked").clone())
        }
        Expr::None { span } => {
            if let Some(other) = expected {
                if !matches!(other, Type::Option(_)) {
                    return Err(Diagnostic::new(
                        codes::TYPE_MISMATCH,
                        format!(
                            "`none` is an Option value, but {} is expected here",
                            other.name()
                        ),
                        *span,
                    ));
                }
            }
            let Some(Type::Option(_)) = expected else {
                return Err(Diagnostic::new(
                    codes::OPTION_NEEDS_CONTEXT,
                    "`none` needs to know the full Option type — annotate it, like `define answer: Option<Int> = none`, or return it from a function declared to return an Option",
                    *span,
                ));
            };
            Ok(expected.expect("checked").clone())
        }
        Expr::Match { .. } => type_of_match(expr, expected, scope, functions, enclosing_return),
        Expr::List { items, .. } => match expected {
            Some(Type::List(element)) => {
                for item in items {
                    let item_type =
                        type_of_expected(item, Some(element), scope, functions, enclosing_return)?;
                    if !accepts(element, &item_type) {
                        return Err(Diagnostic::new(
                            codes::TYPE_MISMATCH,
                            format!(
                                "this list holds {}, but this item is {}",
                                element.name(),
                                item_type.name()
                            ),
                            item.span(),
                        ));
                    }
                }
                Ok(expected.expect("checked").clone())
            }
            _ => type_of(expr, scope, functions, enclosing_return),
        },
        Expr::Map { entries, .. } if entries.is_empty() => match expected {
            Some(Type::Map(..)) => Ok(expected.expect("checked").clone()),
            _ => type_of(expr, scope, functions, enclosing_return),
        },
        _ => type_of(expr, scope, functions, enclosing_return),
    }
}

fn type_of_match(
    expr: &Expr,
    expected: Option<&Type>,
    scope: &Scopes,
    functions: &Functions,
    enclosing_return: Option<&Type>,
) -> Result<Type, Diagnostic> {
    let Expr::Match {
        value,
        branches,
        span,
    } = expr
    else {
        return Err(Diagnostic::new(
            codes::MATCH_NOT_RESULT,
            "`match` needs a Result, Option or record value",
            expr.span(),
        ));
    };
    let value_type = type_of(value, scope, functions, enclosing_return)?;
    if let Type::Record(record_name, fields) = &value_type {
        require_experimental(*span)?;
        let covered = branches.iter().any(|b| {
            matches!(&b.pattern, Pattern::Record { name, .. } if name == record_name)
                || matches!(b.pattern, Pattern::Wildcard(_))
        });
        if !covered {
            return Err(Diagnostic::new(
                codes::MATCH_NOT_EXHAUSTIVE,
                format!("this match forgets the `{record_name}` case — add a `{record_name} {{ ... }} => ...` branch"),
                *span,
            ));
        }
        let mut result_type: Option<Type> = expected.cloned();
        for branch in branches {
            let mut inner_scope = scope.clone();
            let mut frame = HashMap::new();
            if let Pattern::Record {
                name,
                fields: pattern_fields,
                span: pattern_span,
            } = &branch.pattern
            {
                if name != record_name {
                    return Err(Diagnostic::new(
                        codes::TYPE_MISMATCH,
                        format!("this value is `{record_name}`, but the pattern is `{name}`"),
                        *pattern_span,
                    ));
                }
                for (field, binding) in pattern_fields {
                    match fields.iter().find(|(n, _)| n == field) {
                        Some((_, ty)) => {
                            frame.insert(
                                binding.clone(),
                                Binding {
                                    mutable: false,
                                    ty: ty.clone(),
                                    parameter: false,
                                },
                            );
                        }
                        None => {
                            return Err(Diagnostic::new(
                                codes::UNKNOWN_NAME,
                                format!("`{record_name}` has no field `{field}`"),
                                *pattern_span,
                            ))
                        }
                    }
                }
            }
            inner_scope.push(frame);
            let branch_type = match &branch.body {
                MatchBody::Expression(body) => type_of_expected(
                    body,
                    result_type.as_ref(),
                    &inner_scope,
                    functions,
                    enclosing_return,
                )?,
                MatchBody::Block(statements) => {
                    check_block(
                        statements,
                        &mut inner_scope.clone(),
                        &mut functions.clone(),
                        Context {
                            top_level: false,
                            loop_depth: 0,
                            return_type: enclosing_return.cloned(),
                        },
                    )?;
                    Type::Unit
                }
            };
            match &result_type {
                None => result_type = Some(branch_type),
                Some(want) if !accepts(want, &branch_type) => {
                    return Err(Diagnostic::new(
                        codes::TYPE_MISMATCH,
                        format!(
                        "match branches must agree — this branch is {}, earlier branches are {}",
                        branch_type.name(),
                        want.name()
                    ),
                        *span,
                    ))
                }
                _ => {}
            }
        }
        return Ok(result_type.unwrap_or(Type::Unit));
    }
    if let Type::Option(inner) = &value_type {
        for branch in branches {
            if let Pattern::Success(_, pspan) | Pattern::Failure(_, pspan) = &branch.pattern {
                return Err(Diagnostic::new(codes::MATCH_NOT_RESULT,
                    "this is an Option — match it with `some(name)` and `none`, not `success`/`failure`", *pspan));
            }
        }
        let has_some = branches
            .iter()
            .any(|b| matches!(b.pattern, Pattern::Some(..) | Pattern::Wildcard(_)));
        let has_none = branches
            .iter()
            .any(|b| matches!(b.pattern, Pattern::None(_) | Pattern::Wildcard(_)));
        if !has_some || !has_none {
            let missing = if !has_some { "some" } else { "none" };
            let hint = if missing == "some" {
                "some(value)"
            } else {
                "none"
            };
            return Err(Diagnostic::new(
                codes::MATCH_NOT_EXHAUSTIVE,
                format!("this match forgets the `{missing}` case — add a `{hint} => ...` branch so every outcome is handled"),
                *span,
            ));
        }
        let mut result_type: Option<Type> = expected.cloned();
        for branch in branches {
            // Wrong-family patterns are a plain error, not silently ignored.
            match &branch.pattern {
                Pattern::Success(_, pspan) | Pattern::Failure(_, pspan) => {
                    return Err(Diagnostic::new(codes::MATCH_NOT_RESULT,
                        "this is an Option — match it with `some(name)` and `none`, not `success`/`failure`", *pspan));
                }
                Pattern::Record { span: pspan, .. } => {
                    return Err(Diagnostic::new(
                        codes::MATCH_NOT_RESULT,
                        "this is an Option — match it with `some(name)` and `none`",
                        *pspan,
                    ));
                }
                _ => {}
            }
            let mut inner_scope = scope.clone();
            let mut frame = HashMap::new();
            if let Pattern::Some(name, _) = &branch.pattern {
                frame.insert(
                    name.clone(),
                    Binding {
                        mutable: false,
                        ty: (**inner).clone(),
                        parameter: false,
                    },
                );
            }
            inner_scope.push(frame);
            let branch_type = match &branch.body {
                MatchBody::Expression(body) => type_of_expected(
                    body,
                    result_type.as_ref(),
                    &inner_scope,
                    functions,
                    enclosing_return,
                )?,
                MatchBody::Block(statements) => {
                    let mut ms = inner_scope.clone();
                    let mut mf = functions.clone();
                    check_block(
                        statements,
                        &mut ms,
                        &mut mf,
                        Context {
                            loop_depth: 0,
                            return_type: enclosing_return.cloned(),
                            top_level: false,
                        },
                    )?;
                    Type::Unit
                }
            };
            match &result_type {
                None => result_type = Some(branch_type),
                Some(want) => {
                    if !accepts(want, &branch_type) && branch_type != Type::Unit {
                        return Err(Diagnostic::new(codes::TYPE_MISMATCH,
                            format!("match branches must give the same type — this one gives {}, earlier branches give {}", branch_type.name(), want.name()), expr.span()));
                    }
                    if *want == Type::Unit && branch_type != Type::Unit {
                        result_type = Some(branch_type);
                    }
                }
            }
        }
        return Ok(result_type.unwrap_or(Type::Unit));
    }
    let Type::Result(ok, err) = &value_type else {
        return Err(Diagnostic::new(
            codes::MATCH_NOT_RESULT,
            format!(
                "`match` handles a Result, an Option or a record, but this is {} — match the result of a function that can fail",
                value_type.name()
            ),
            value.span(),
        ));
    };
    let has_success = branches
        .iter()
        .any(|b| matches!(b.pattern, Pattern::Success(..) | Pattern::Wildcard(_)));
    let has_failure = branches
        .iter()
        .any(|b| matches!(b.pattern, Pattern::Failure(..) | Pattern::Wildcard(_)));
    if !has_success || !has_failure {
        let missing = if !has_success { "success" } else { "failure" };
        return Err(Diagnostic::new(
            codes::MATCH_NOT_EXHAUSTIVE,
            format!(
                "this match forgets the `{missing}` case — add a `{missing}(...) => ...` branch so every outcome is handled"
            ),
            *span,
        ));
    }
    let mut result_type: Option<Type> = expected.cloned();
    for branch in branches {
        let mut inner_scope = scope.clone();
        if let Pattern::Some(_, pspan) | Pattern::None(pspan) = &branch.pattern {
            return Err(Diagnostic::new(codes::MATCH_NOT_RESULT,
                "this is a Result — match it with `success(name)` and `failure(name)`, not `some`/`none`", *pspan));
        }
        let binding = match &branch.pattern {
            Pattern::Success(name, _) => Some((name.clone(), (**ok).clone())),
            Pattern::Failure(name, _) => Some((name.clone(), (**err).clone())),
            Pattern::Wildcard(_)
            | Pattern::Record { .. }
            | Pattern::Some(..)
            | Pattern::None(_) => None,
        };
        let mut frame = HashMap::new();
        if let Some((name, ty)) = binding {
            frame.insert(
                name,
                Binding {
                    mutable: false,
                    ty,
                    parameter: false,
                },
            );
        }
        inner_scope.push(frame);
        let branch_type = match &branch.body {
            MatchBody::Expression(body) => type_of_expected(
                body,
                result_type.as_ref(),
                &inner_scope,
                functions,
                enclosing_return,
            )?,
            MatchBody::Block(statements) => {
                let mut mutable_scope = inner_scope.clone();
                let mut mutable_functions = functions.clone();
                check_block(
                    statements,
                    &mut mutable_scope,
                    &mut mutable_functions,
                    Context {
                        loop_depth: 0,
                        return_type: enclosing_return.cloned(),
                        top_level: false,
                    },
                )?;
                Type::Unit
            }
        };
        match &result_type {
            None => result_type = Some(branch_type),
            Some(want) => {
                if !accepts(want, &branch_type) && branch_type != Type::Unit {
                    return Err(Diagnostic::new(
                        codes::TYPE_MISMATCH,
                        format!(
                            "match branches must give the same type — this one gives {}, earlier branches give {}",
                            branch_type.name(),
                            want.name()
                        ),
                        expr.span(),
                    ));
                }
                if *want == Type::Unit && branch_type != Type::Unit {
                    result_type = Some(branch_type);
                }
            }
        }
    }
    Ok(result_type.unwrap_or(Type::Unit))
}

/// Type of an expression. Iterative over binary operators so a
/// long expression cannot overflow the stack; nesting is already
/// bounded by the parser.
fn type_of(
    expr: &Expr,
    scope: &Scopes,
    functions: &Functions,
    enclosing_return: Option<&Type>,
) -> Result<Type, Diagnostic> {
    enum Work<'a> {
        Visit(&'a Expr),
        Binary(BinaryOp, Span),
        Unary(UnaryOp, Span),
    }

    let mut stack = vec![Work::Visit(expr)];
    let mut types: Vec<Type> = Vec::new();
    while let Some(work) = stack.pop() {
        match work {
            Work::Visit(
                expr @ (Expr::Success { .. }
                | Expr::Failure { .. }
                | Expr::Some { .. }
                | Expr::None { .. }),
            ) => types.push(type_of_expected(
                expr,
                None,
                scope,
                functions,
                enclosing_return,
            )?),
            Work::Visit(expr @ Expr::Match { .. }) => types.push(type_of_match(
                expr,
                None,
                scope,
                functions,
                enclosing_return,
            )?),
            Work::Visit(Expr::Try { value, span }) => {
                let operand = type_of(value, scope, functions, enclosing_return)?;
                let Type::Result(ok, err) = &operand else {
                    return Err(Diagnostic::new(
                        codes::TRY_MISPLACED,
                        format!("`try` unwraps a Result, but this is {}", operand.name()),
                        *span,
                    ));
                };
                match enclosing_return {
                    Some(Type::Result(_, enclosing_err)) if enclosing_err == err => {
                        types.push((**ok).clone())
                    }
                    Some(Type::Result(_, enclosing_err)) => {
                        return Err(Diagnostic::new(
                            codes::TRY_MISPLACED,
                            format!(
                                "`try` here can fail with {}, but this function returns failures of {} — the error types must match",
                                err.name(),
                                enclosing_err.name()
                            ),
                            *span,
                        ))
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            codes::TRY_MISPLACED,
                            "`try` only works inside a function that returns a Result — elsewhere, handle both cases with `match`",
                            *span,
                        ))
                    }
                }
            }
            Work::Visit(Expr::Closure {
                params,
                return_type,
                body,
                span,
            }) => {
                let mut inner_scope = scope.clone();
                let mut param_scope: HashMap<String, Binding> = HashMap::new();
                let mut param_types = Vec::new();
                for param in params {
                    validate_type_name(&param.ty, param.name_span)?;
                    let ty = type_from_name(&param.ty);
                    param_scope.insert(
                        param.name.clone(),
                        Binding {
                            mutable: false,
                            ty: ty.clone(),
                            parameter: true,
                        },
                    );
                    param_types.push(ty);
                }
                validate_type_name(return_type, *span)?;
                let result_type = type_from_name(return_type);
                inner_scope.push(param_scope);
                let mut inner_functions = functions.clone();
                let context = Context {
                    loop_depth: 0,
                    return_type: Some(result_type.clone()),
                    top_level: false,
                };
                for (index, statement) in body.iter().enumerate() {
                    if index + 1 == body.len()
                        && matches!(statement, Stmt::Expression(_))
                        && result_type != Type::Unit
                    {
                        continue;
                    }
                    check_statement(
                        statement,
                        &mut inner_scope,
                        &mut inner_functions,
                        context.clone(),
                    )?;
                }
                check_function_result(
                    "this function",
                    body,
                    &result_type,
                    &inner_scope,
                    &inner_functions,
                    *span,
                )?;
                types.push(Type::Function(param_types, Box::new(result_type)));
            }
            Work::Visit(Expr::When { source, body, span }) => {
                let valid = matches!(&**source, Expr::Call { name, args, .. } if matches!(name.as_str(), "every" | "after") && args.len() == 1);
                if !valid {
                    return Err(Diagnostic::new(codes::TASK_MISUSE, "write `when every(seconds(1)) { ... }` or `when after(seconds(5)) { ... }`", *span));
                }
                if let Expr::Call { args, .. } = &**source {
                    let arg_type = type_of(&args[0], scope, functions, enclosing_return)?;
                    if arg_type != Type::Duration {
                        return Err(Diagnostic::new(
                            codes::TYPE_MISMATCH,
                            "events need a Duration, like `every(seconds(1))`",
                            args[0].span(),
                        ));
                    }
                }
                let mut inner_scope = scope.clone();
                let mut inner_functions = functions.clone();
                let context = Context {
                    loop_depth: 0,
                    return_type: None,
                    top_level: false,
                };
                check_block(body, &mut inner_scope, &mut inner_functions, context)?;
                types.push(Type::Task(Box::new(Type::Unit)));
            }
            Work::Visit(Expr::Prepare { value, span }) => {
                require_async(*span)?;
                if !matches!(**value, Expr::Call { .. }) {
                    return Err(Diagnostic::new(
                        codes::TASK_MISUSE,
                        "`prepare` takes a function call, like `prepare boil_kettle()`",
                        *span,
                    ));
                }
                let inner = type_of(value, scope, functions, enclosing_return)?;
                types.push(Type::Task(Box::new(inner)));
            }
            Work::Visit(Expr::Start { value, span }) | Work::Visit(Expr::Stop { value, span }) => {
                require_async(*span)?;
                let inner = type_of(value, scope, functions, enclosing_return)?;
                if !matches!(inner, Type::Task(_)) {
                    return Err(Diagnostic::new(
                        codes::TASK_MISUSE,
                        format!("this is {}, not a task — prepare one first", inner.name()),
                        *span,
                    ));
                }
                types.push(Type::Unit);
            }
            Work::Visit(Expr::Await { value, span }) => {
                require_async(*span)?;
                let inner = type_of(value, scope, functions, enclosing_return)?;
                match inner {
                    Type::Task(result) => types.push(Type::Result(result, Box::new(Type::Text))),
                    other => {
                        return Err(Diagnostic::new(
                            codes::TASK_MISUSE,
                            format!("`await` waits for a task, but this is {}", other.name()),
                            *span,
                        ))
                    }
                }
            }
            Work::Visit(Expr::Interpolated { parts, span }) => {
                require_text(*span)?;
                for part in parts {
                    if let tango_syntax::TextPart::Value(value) = part {
                        let ty = type_of(value, scope, functions, enclosing_return)?;
                        if ty == Type::Unit || matches!(ty, Type::Result(..) | Type::Option(_)) {
                            return Err(Diagnostic::new(codes::TYPE_MISMATCH,
                                "this cannot go inside text directly — handle it with `match` first", value.span()));
                        }
                    }
                }
                types.push(Type::Text);
            }
            Work::Visit(Expr::List { items, span }) => {
                require_experimental(*span)?;
                let mut element: Option<Type> = None;
                for item in items {
                    let item_type = type_of(item, scope, functions, enclosing_return)?;
                    match &element {
                        None => element = Some(item_type),
                        Some(want) if !accepts(want, &item_type) => {
                            return Err(Diagnostic::new(
                                codes::TYPE_MISMATCH,
                                format!(
                                    "every item in a list must be the same type — this one is {}, earlier items are {}",
                                    item_type.name(),
                                    want.name()
                                ),
                                item.span(),
                            ))
                        }
                        _ => {}
                    }
                }
                types.push(Type::List(Box::new(element.unwrap_or(Type::Int))));
            }
            Work::Visit(Expr::Map { entries, span }) => {
                require_experimental(*span)?;
                let mut key_type: Option<Type> = None;
                let mut value_type: Option<Type> = None;
                for (key, value) in entries {
                    let kt = type_of(key, scope, functions, enclosing_return)?;
                    if kt != Type::Text && kt != Type::Int {
                        return Err(Diagnostic::new(
                            codes::TYPE_MISMATCH,
                            "map keys must be Text or Int",
                            key.span(),
                        ));
                    }
                    let vt = type_of(value, scope, functions, enclosing_return)?;
                    match (&key_type, &value_type) {
                        (None, None) => {
                            key_type = Some(kt);
                            value_type = Some(vt);
                        }
                        (Some(want_k), Some(want_v)) if kt != *want_k || !accepts(want_v, &vt) => {
                            return Err(Diagnostic::new(
                                codes::TYPE_MISMATCH,
                                "every map entry must have the same key and value types",
                                key.span(),
                            ))
                        }
                        _ => {}
                    }
                }
                types.push(Type::Map(
                    Box::new(key_type.unwrap_or(Type::Text)),
                    Box::new(value_type.unwrap_or(Type::Int)),
                ));
            }
            Work::Visit(Expr::Index {
                target,
                index,
                span,
            }) => {
                require_experimental(*span)?;
                let target_type = type_of(target, scope, functions, enclosing_return)?;
                let index_type = type_of(index, scope, functions, enclosing_return)?;
                match target_type {
                    Type::List(element) => {
                        if index_type != Type::Int {
                            return Err(Diagnostic::new(
                                codes::TYPE_MISMATCH,
                                "a list index must be an Int, like `scores[0]`",
                                index.span(),
                            ));
                        }
                        types.push(*element)
                    }
                    Type::Map(key, value) => {
                        if index_type != *key {
                            return Err(Diagnostic::new(
                                codes::TYPE_MISMATCH,
                                format!(
                                    "this map is keyed by {}, like `ages[\"Jason\"]`",
                                    key.name()
                                ),
                                index.span(),
                            ));
                        }
                        // A missing key is a failure value, never a crash.
                        types.push(Type::Result(value, Box::new(Type::Text)));
                    }
                    other => {
                        return Err(Diagnostic::new(
                            codes::TYPE_MISMATCH,
                            format!(
                                "only a list or map can be indexed, but this is {}",
                                other.name()
                            ),
                            target.span(),
                        ))
                    }
                }
            }
            Work::Visit(Expr::Property {
                target,
                field,
                span,
            }) => {
                // Namespaced module constant: `helpers.limit` is a
                // merged define named "helpers.limit", not a record
                // field. Only when no local binding shadows the
                // namespace name, so record fields keep working.
                if let Expr::Name {
                    name: namespace, ..
                } = target.as_ref()
                {
                    let qualified = format!("{namespace}.{field}");
                    if !scope.iter().any(|s| s.contains_key(namespace))
                        && scope.iter().any(|s| s.contains_key(&qualified))
                    {
                        types.push(lookup(&qualified, *span, scope, functions, false)?.ty);
                        continue;
                    }
                }
                require_experimental(*span)?;
                let target_type = type_of(target, scope, functions, enclosing_return)?;
                match target_type {
                    Type::Record(record_name, fields) => {
                        match fields.iter().find(|(name, _)| name == field) {
                            Some((_, ty)) => types.push(ty.clone()),
                            None => {
                                return Err(Diagnostic::new(
                                    codes::UNKNOWN_NAME,
                                    format!("`{record_name}` has no field `{field}`"),
                                    *span,
                                ))
                            }
                        }
                    }
                    other => {
                        return Err(Diagnostic::new(
                            codes::TYPE_MISMATCH,
                            format!("only a record has fields, but this is {}", other.name()),
                            target.span(),
                        ))
                    }
                }
            }
            Work::Visit(Expr::RecordValue { name, fields, span }) => {
                require_experimental(*span)?;
                let declared = RECORDS.with(|records| records.borrow().get(name).cloned());
                let Some(declared) = declared else {
                    return Err(Diagnostic::new(
                        codes::UNKNOWN_NAME,
                        format!("I don't know a record called `{name}` — declare it first with `record {name} {{ ... }}`"),
                        *span,
                    ));
                };
                for (field_name, expected) in &declared {
                    match fields.iter().find(|(n, _)| n == field_name) {
                        Some((_, value)) => {
                            let actual = type_of_expected(
                                value,
                                Some(expected),
                                scope,
                                functions,
                                enclosing_return,
                            )?;
                            if !accepts(expected, &actual) {
                                return Err(Diagnostic::new(
                                    codes::TYPE_MISMATCH,
                                    format!(
                                        "`{name}.{field_name}` must be {}, but this value is {}",
                                        expected.name(),
                                        actual.name()
                                    ),
                                    value.span(),
                                ));
                            }
                        }
                        None => {
                            return Err(Diagnostic::new(
                                codes::TYPE_MISMATCH,
                                format!("`{name}` needs a `{field_name}` field"),
                                *span,
                            ))
                        }
                    }
                }
                types.push(Type::Record(name.clone(), declared));
            }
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
                types.push(type_of_call(
                    name,
                    args,
                    *span,
                    scope,
                    functions,
                    enclosing_return,
                )?);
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
                        inner.clone(),
                        inner.clone(),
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

/// Values that can be compared with `==`/`!=` (0.101.0).
/// Result/Option compare by contents, recursively. Functions,
/// tasks and Unit have no honest equality: a function/task is an
/// identity, and Unit is not a stored value, so comparing any of
/// them — even nested inside a list/map/record/Result/Option —
/// is a type error rather than a misleading always-false.
fn is_equatable(ty: &Type) -> bool {
    match ty {
        Type::Int
        | Type::Decimal
        | Type::Float64
        | Type::Text
        | Type::Bool
        | Type::Angle
        | Type::Duration => true,
        Type::List(inner) | Type::Option(inner) => is_equatable(inner),
        Type::Map(key, value) | Type::Result(key, value) => {
            is_equatable(key) && is_equatable(value)
        }
        Type::Record(_, fields) => fields.iter().all(|(_, field)| is_equatable(field)),
        Type::Unit | Type::Task(_) | Type::Function(_, _) => false,
    }
}

fn same_record_shape(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (Type::Record(a, af), Type::Record(b, bf)) => {
            a == b
                && af.len() == bf.len()
                && af
                    .iter()
                    .zip(bf)
                    .all(|((an, at), (bn, bt))| an == bn && at == bt)
        }
        _ => left == right,
    }
}

fn binary_type(op: BinaryOp, left: Type, right: Type, span: Span) -> Result<Type, Diagnostic> {
    match (op, left.clone(), right.clone()) {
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
        (BinaryOp::Equal | BinaryOp::NotEqual, _, _)
            if same_record_shape(&left, &right) && is_equatable(&left) =>
        {
            Ok(Type::Bool)
        }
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
    enclosing_return: Option<&Type>,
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
        let arg_type = type_of(&args[0], scope, functions, enclosing_return)?;
        if matches!(arg_type, Type::Option(_)) {
            return Err(Diagnostic::new(
                codes::OPTION_DROPPED,
                "an Option cannot be shown directly — handle both cases with `match` and show the value inside",
                args[0].span(),
            ));
        }
        if matches!(arg_type, Type::Result(..)) {
            return Err(Diagnostic::new(
                codes::RESULT_DROPPED,
                "a Result cannot be shown directly — handle both cases with `match` and show the value inside",
                args[0].span(),
            ));
        }
        if matches!(arg_type, Type::Task(_)) {
            return Err(Diagnostic::new(
                codes::TASK_MISUSE,
                "a task cannot be shown — `await` it and show the result",
                args[0].span(),
            ));
        }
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
        let arg_type = type_of(&args[0], scope, functions, enclosing_return)?;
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
    if matches!(
        name,
        "split" | "join" | "trim" | "upper" | "lower" | "starts_with" | "ends_with" | "parse_int"
    ) && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        require_text(span)?;
        let text_arg = |i: usize| -> Result<(), Diagnostic> {
            if type_of(&args[i], scope, functions, enclosing_return)? == Type::Text {
                Ok(())
            } else {
                Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    format!("`{name}` works on Text"),
                    args[i].span(),
                ))
            }
        };
        match (name, args.len()) {
            ("trim" | "upper" | "lower", 1) => {
                text_arg(0)?;
                return Ok(Type::Text);
            }
            ("parse_int", 1) => {
                text_arg(0)?;
                return Ok(Type::Result(Box::new(Type::Int), Box::new(Type::Text)));
            }
            ("split", 2) => {
                text_arg(0)?;
                text_arg(1)?;
                return Ok(Type::List(Box::new(Type::Text)));
            }
            ("starts_with" | "ends_with", 2) => {
                text_arg(0)?;
                text_arg(1)?;
                return Ok(Type::Bool);
            }
            ("join", 2) => {
                let list = type_of_expected(
                    &args[0],
                    Some(&Type::List(Box::new(Type::Text))),
                    scope,
                    functions,
                    enclosing_return,
                )?;
                if list != Type::List(Box::new(Type::Text)) {
                    return Err(Diagnostic::new(
                        codes::WRONG_ARGUMENTS,
                        "`join` takes a list of Text and a separator",
                        args[0].span(),
                    ));
                }
                text_arg(1)?;
                return Ok(Type::Text);
            }
            _ => {
                return Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    format!("`{name}` — check the values given"),
                    span,
                ))
            }
        }
    }
    // Calculator built-ins (ADR 0008). Plain words; domain
    // errors are failure Results, never crashes.
    if matches!(
        name,
        "length"
            | "append"
            | "contains"
            | "keys"
            | "has"
            | "put"
            | "sort"
            | "replace"
            | "first"
            | "last"
            | "maybe_first"
            | "maybe_last"
            | "reverse"
            | "remove"
    ) && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        require_experimental(span)?;
        if (name == "first" || name == "last") && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::List(element) = actual {
                return Ok(Type::Result(element, Box::new(Type::Text)));
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("`{name}` takes a list and returns a Result"),
                args[0].span(),
            ));
        }
        if (name == "maybe_first" || name == "maybe_last") && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::List(element) = actual {
                return Ok(Type::Option(element));
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("`{name}` takes a list and returns an Option"),
                args[0].span(),
            ));
        }
        if name == "reverse" && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if matches!(actual, Type::List(_)) {
                return Ok(actual);
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`reverse` takes a list",
                args[0].span(),
            ));
        }
        if name == "remove" && args.len() == 2 {
            let list_type = type_of(&args[0], scope, functions, enclosing_return)?;
            let index_type = type_of(&args[1], scope, functions, enclosing_return)?;
            if matches!(list_type, Type::List(_)) && index_type == Type::Int {
                return Ok(Type::Result(Box::new(list_type), Box::new(Type::Text)));
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`remove` takes a list and an Int index and returns a Result",
                span,
            ));
        }
        if name == "sort" && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::List(element) = &actual {
                if matches!(**element, Type::Int | Type::Text | Type::Decimal) {
                    return Ok(actual);
                }
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`sort` orders a list of Int, Decimal or Text",
                args[0].span(),
            ));
        }
        if name == "contains"
            && args.len() == 2
            && type_of(&args[0], scope, functions, enclosing_return)? == Type::Text
        {
            require_text(span)?;
            if type_of(&args[1], scope, functions, enclosing_return)? == Type::Text {
                return Ok(Type::Bool);
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`contains` on Text takes Text to look for",
                args[1].span(),
            ));
        }
        if name == "replace"
            && args.len() == 3
            && type_of(&args[0], scope, functions, enclosing_return)? == Type::Text
        {
            require_text(span)?;
            if type_of(&args[1], scope, functions, enclosing_return)? == Type::Text
                && type_of(&args[2], scope, functions, enclosing_return)? == Type::Text
            {
                return Ok(Type::Text);
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`replace` on Text takes Text to find and Text to use instead",
                span,
            ));
        }
        if name == "replace" && args.len() == 3 {
            let list_type = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::List(element) = &list_type {
                let index_type = type_of(&args[1], scope, functions, enclosing_return)?;
                let value_type = type_of(&args[2], scope, functions, enclosing_return)?;
                if index_type == Type::Int && accepts(element, &value_type) {
                    return Ok(Type::Result(Box::new(list_type), Box::new(Type::Text)));
                }
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`replace` takes a list, an Int index and a value of the list's type — it returns a Result",
                span,
            ));
        }
        if name == "keys" && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::Map(key, _) = actual {
                return Ok(Type::List(key));
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`keys` lists the keys of a map",
                args[0].span(),
            ));
        }
        if (name == "has" || name == "put") && args.len() >= 2 {
            let map_type = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::Map(key, value) = &map_type {
                let actual_key = type_of(&args[1], scope, functions, enclosing_return)?;
                if actual_key != **key {
                    return Err(Diagnostic::new(
                        codes::WRONG_ARGUMENTS,
                        format!("this map is keyed by {}", key.name()),
                        args[1].span(),
                    ));
                }
                if name == "has" && args.len() == 2 {
                    return Ok(Type::Bool);
                }
                if name == "put" && args.len() == 3 {
                    let actual_value = type_of(&args[2], scope, functions, enclosing_return)?;
                    if !accepts(value, &actual_value) {
                        return Err(Diagnostic::new(
                            codes::WRONG_ARGUMENTS,
                            format!("this map holds {}", value.name()),
                            args[2].span(),
                        ));
                    }
                    return Ok(map_type);
                }
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("`{name}` works on a map — check the values given"),
                span,
            ));
        }
        if name == "length" && args.len() == 1 {
            let actual = type_of(&args[0], scope, functions, enclosing_return)?;
            if matches!(actual, Type::List(_) | Type::Map(..)) || actual == Type::Text {
                return Ok(Type::Int);
            }
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`length` counts a list or Text",
                args[0].span(),
            ));
        }
        if args.len() == 2 {
            let list_type = type_of(&args[0], scope, functions, enclosing_return)?;
            if let Type::List(element) = &list_type {
                let actual = type_of(&args[1], scope, functions, enclosing_return)?;
                if !accepts(element, &actual) {
                    return Err(Diagnostic::new(
                        codes::WRONG_ARGUMENTS,
                        format!(
                            "this list holds {}, but this value is {}",
                            element.name(),
                            actual.name()
                        ),
                        args[1].span(),
                    ));
                }
                return Ok(if name == "append" {
                    list_type
                } else {
                    Type::Bool
                });
            }
        }
        return Err(Diagnostic::new(
            codes::WRONG_ARGUMENTS,
            format!("`{name}` works on a list — check the values given"),
            span,
        ));
    }
    if matches!(name, "wait" | "seconds" | "milliseconds")
        && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        require_async(span)?;
    }
    let builtin: Option<(Vec<Type>, Type)> = match name {
        "power" => Some((
            vec![Type::Float64, Type::Float64],
            Type::Result(Box::new(Type::Float64), Box::new(Type::Text)),
        )),
        "square_root" | "log10" | "ln" | "exp" => Some((
            vec![Type::Float64],
            Type::Result(Box::new(Type::Float64), Box::new(Type::Text)),
        )),
        "sin" | "cos" | "tan" => Some((vec![Type::Angle], Type::Float64)),
        "asin" | "acos" | "atan" => Some((
            vec![Type::Float64],
            Type::Result(Box::new(Type::Angle), Box::new(Type::Text)),
        )),
        "round" | "floor" | "absolute" => Some((vec![Type::Float64], Type::Float64)),
        "degrees" | "radians" => Some((vec![Type::Float64], Type::Angle)),
        "in_degrees" | "in_radians" => Some((vec![Type::Angle], Type::Float64)),
        "percent" => Some((vec![Type::Decimal], Type::Decimal)),
        "wait" => Some((vec![Type::Duration], Type::Unit)),
        "seconds" | "milliseconds" => Some((vec![Type::Decimal], Type::Duration)),
        "length" | "append" | "contains" => None, // handled below
        "read_file" => Some((
            vec![Type::Text],
            Type::Result(Box::new(Type::Text), Box::new(Type::Text)),
        )),
        "write_file" | "append_file" => Some((
            vec![Type::Text, Type::Text],
            Type::Result(Box::new(Type::Text), Box::new(Type::Text)),
        )),
        "file_exists" => Some((vec![Type::Text], Type::Bool)),
        "ask" => Some((
            vec![Type::Text],
            Type::Result(Box::new(Type::Text), Box::new(Type::Text)),
        )),
        "parse_decimal" => Some((
            vec![Type::Text],
            Type::Result(Box::new(Type::Decimal), Box::new(Type::Text)),
        )),
        _ => None,
    };
    if let Some((params, result)) = builtin {
        if scope.iter().any(|inner| inner.contains_key(name)) || functions.contains_key(name) {
            // A user definition shadows the built-in.
        } else {
            if args.len() != params.len() {
                return Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    format!(
                        "`{name}` needs {} value(s), but this call has {}",
                        params.len(),
                        args.len()
                    ),
                    span,
                ));
            }
            for (arg, expected) in args.iter().zip(&params) {
                let actual = type_of(arg, scope, functions, enclosing_return)?;
                if !accepts(expected, &actual)
                    && !(*expected == Type::Float64 && matches!(actual, Type::Int | Type::Decimal))
                {
                    let hint = if *expected == Type::Angle {
                        " — write the angle like `degrees(30)` or `radians(pi / 2)`"
                    } else {
                        ""
                    };
                    return Err(Diagnostic::new(
                        codes::WRONG_ARGUMENTS,
                        format!(
                            "`{name}` expects {}, but this value is {}{hint}",
                            expected.name(),
                            actual.name()
                        ),
                        arg.span(),
                    ));
                }
            }
            return Ok(result);
        }
    }
    if name == "text"
        && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                "`text(value)` converts one value to Text",
                span,
            ));
        }
        let actual = type_of(&args[0], scope, functions, enclosing_return)?;
        if actual == Type::Unit || matches!(actual, Type::Result(..) | Type::Option(_)) {
            return Err(Diagnostic::new(
                codes::TYPE_MISMATCH,
                "this cannot become Text directly — handle it with `match` first",
                args[0].span(),
            ));
        }
        return Ok(Type::Text);
    }
    if matches!(name, "filter" | "map")
        && args.len() == 2
        && !scope.iter().any(|inner| inner.contains_key(name))
        && !functions.contains_key(name)
    {
        let list_type = type_of(&args[0], scope, functions, enclosing_return)?;
        let Type::List(element) = list_type else {
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("`{name}` works on a list"),
                args[0].span(),
            ));
        };
        let fn_type = type_of(&args[1], scope, functions, enclosing_return)?;
        let Type::Function(params, result) = fn_type else {
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("`{name}` needs a function, like `function(x: Int) -> Bool {{ x > 2 }}`"),
                args[1].span(),
            ));
        };
        if params.len() != 1 || !accepts(&params[0], &element) {
            return Err(Diagnostic::new(
                codes::WRONG_ARGUMENTS,
                format!("the function must take one {}", element.name()),
                args[1].span(),
            ));
        }
        if name == "filter" {
            if *result != Type::Bool {
                return Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    "`filter` needs a function giving true or false",
                    args[1].span(),
                ));
            }
            return Ok(Type::List(element));
        }
        return Ok(Type::List(result));
    }
    if let Some(binding) = scope.iter().rev().find_map(|inner| inner.get(name)) {
        if let Type::Function(params, result) = &binding.ty {
            if args.len() != params.len() {
                return Err(Diagnostic::new(
                    codes::WRONG_ARGUMENTS,
                    format!(
                        "`{name}` needs {} value(s), but this call has {}",
                        params.len(),
                        args.len()
                    ),
                    span,
                ));
            }
            for (arg, expected) in args.iter().zip(params) {
                let actual =
                    type_of_expected(arg, Some(expected), scope, functions, enclosing_return)?;
                if !accepts(expected, &actual) {
                    return Err(Diagnostic::new(
                        codes::WRONG_ARGUMENTS,
                        format!(
                            "`{name}` expects {}, but this value is {}",
                            expected.name(),
                            actual.name()
                        ),
                        arg.span(),
                    ));
                }
            }
            return Ok((**result).clone());
        }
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
            let actual = type_of_expected(arg, Some(expected), scope, functions, enclosing_return)?;
            if !accepts(expected, &actual) {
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
        return Ok(sig.return_type.clone());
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
    fn result_match_and_try_check() {
        let ok = "function divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {\n if bottom == 0 { return failure(\"no\") }\n success(top / bottom)\n}\nmatch divide(7, 2) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}";
        assert!(check_source(ok).is_ok());
        assert_eq!(
            err("function f() -> Result<Int, Text> { success(1) }\nshow(f())").code,
            codes::RESULT_DROPPED
        );
        assert_eq!(
            err("function f() -> Result<Int, Text> { success(1) }\nf()").code,
            codes::RESULT_DROPPED
        );
        assert_eq!(
            err("function f() -> Result<Int, Text> { success(1) }\nmatch f() { success(x) => show(x) }").code,
            codes::MATCH_NOT_EXHAUSTIVE
        );
        assert_eq!(
            err("define x = success(1)").code,
            codes::RESULT_NEEDS_CONTEXT
        );
        assert_eq!(
            err("function f() -> Result<Int, Text> { success(1) }\nshow(try f())").code,
            codes::TRY_MISPLACED
        );
    }

    #[test]
    fn option_match_and_context_check() {
        let ok = "function find(flag: Bool) -> Option<Int> {\n if flag { return some(42) } else { return none }\n}\nshow(match find(true) { some(v) => v none => 0 })";
        assert!(check_source(ok).is_ok());
        assert!(check_source("define x: Option<Text> = none").is_ok());
        assert!(check_source("define x: Option<Option<Int>> = some(none)").is_ok());
        assert!(check_source("define xs: List<Option<Int>> = [some(1), none]").is_ok());
        assert_eq!(err("define x = some(1)").code, codes::OPTION_NEEDS_CONTEXT);
        assert_eq!(err("define x = none").code, codes::OPTION_NEEDS_CONTEXT);
        assert_eq!(
            err("define x: Option<Int> = some(\"hi\")").code,
            codes::TYPE_MISMATCH
        );
        assert_eq!(err("define x: Int = none").code, codes::TYPE_MISMATCH);
        assert_eq!(
            err("function f() -> Option<Int> { some(1) }\nshow(f())").code,
            codes::OPTION_DROPPED
        );
        assert_eq!(
            err("function f() -> Option<Int> { none }\nf()").code,
            codes::OPTION_DROPPED
        );
        assert_eq!(
            err("function f() -> Option<Int> { none }\nmatch f() { some(x) => show(x) }").code,
            codes::MATCH_NOT_EXHAUSTIVE
        );
        assert_eq!(
            err("function f() -> Option<Int> { none }\nmatch f() { none => show(0) }").code,
            codes::MATCH_NOT_EXHAUSTIVE
        );
        assert_eq!(
            err("show(match 5 { some(x) => x none => 0 })").code,
            codes::MATCH_NOT_RESULT
        );
        assert_eq!(err("function f() -> Option<Int> { none }\nmatch f() { success(x) => show(x) failure(e) => show(0) }").code, codes::MATCH_NOT_RESULT);
    }

    #[test]
    fn result_option_and_value_equality_checks() {
        for source in [
            "define a: Result<Int, Text> = success(1)\ndefine b: Result<Int, Text> = failure(\"no\")\nshow(a == b)",
            "define a: Result<Int, Text> = success(1)\nshow(a != a)",
            "define a: Option<Int> = some(1)\ndefine b: Option<Int> = none\nshow(a == b)",
            "define a: Option<Option<Int>> = some(none)\nshow(a == a)",
            "define a: Result<Option<Int>, Text> = success(some(1))\nshow(a == a)",
            "define a: List<Result<Int, Text>> = [success(1)]\nshow(a == a)",
            "record Person { name: Text }\ndefine a: Option<Person> = some(Person { name: \"Jason\" })\nshow(a == a)",
            "show(degrees(30) == degrees(30))",
            "show(seconds(2) != milliseconds(2000))",
            "show({\"a\": 1, \"b\": 2} == {\"b\": 2, \"a\": 1})",
            "record P { a: Int, b: Int }\nshow(P { b: 2, a: 1 } == P { a: 1, b: 2 })",
        ] {
            assert!(check_source(source).is_ok(), "should check: {source}");
        }
        for source in [
            // Different payload types never compare.
            "define a: Result<Int, Text> = success(1)\ndefine b: Result<Text, Text> = success(\"x\")\nshow(a == b)",
            "define a: Option<Int> = some(1)\ndefine b: Option<Text> = some(\"x\")\nshow(a == b)",
            "define a: Result<Int, Text> = success(1)\ndefine b: Option<Int> = some(1)\nshow(a == b)",
            // No honest equality for functions/tasks/Unit, even nested.
            "define fs = [function(x: Int) -> Int { x }]\nshow(fs == fs)",
            "function work() -> Int { 1 }\ndefine a: Option<Task<Int>> = some(prepare work())\nshow(a == a)",
            "function work() -> Int { 1 }\ndefine a: Result<Task<Int>, Text> = success(prepare work())\nshow(a == a)",
            "show(show(1) == show(1))",
            // Nested numeric mixing is not silently widened: only
            // direct Int/Decimal comparison mixes (spec 0.110.0).
            "show([1] == [1.0])",
            "show({\"a\": 1} == {\"a\": 1.0})",
            "record P { f: Function<(Int) -> Int> }\ndefine a = P { f: function(x: Int) -> Int { x } }\nshow(a == a)",
            "define m: Map<Text, Function<(Int) -> Int>> = {\"f\": function(x: Int) -> Int { x }}\nshow(m == m)",
            // Ordering is still not equality: Result/Option do not order.
            "define a: Option<Int> = some(1)\nshow(a < a)",
        ] {
            assert_eq!(err(source).code, codes::TYPE_MISMATCH, "{source}");
        }
    }

    #[test]
    fn angle_and_calculator_builtins_check() {
        assert!(check_source("show(sin(degrees(30)))").is_ok());
        assert_eq!(err("show(sin(30))").code, codes::WRONG_ARGUMENTS);
        assert!(check_source("define a: Angle = degrees(45)\nshow(in_degrees(a))").is_ok());
    }

    #[test]
    fn collections_need_experimental_flag() {
        // Graduated in 0.11.0: no flag needed any more.
        assert!(check(&parse("define scores = [1, 2, 3]").expect("parses")).is_ok());
        let program = parse(
            "record Person { name: Text, age: Int }\ndefine people = [Person { name: \"Jason\", age: 36 }]\nfor each person in people { show(person.name) }",
        )
        .expect("parses");
        assert!(check_with_experimental(&program, true).is_ok());
    }

    #[test]
    fn collections_hardening_checks() {
        for source in [
            "define xs: List<Text> = []\nshow(length(xs))",
            "define ages: Map<Text, Int> = {}\nshow(length(ages))",
            "define xs = [3, 1, 2]\nshow(sort(xs))\nshow(xs == [3, 1, 2])",
            "record Person { name: Text }\ndefine a = Person { name: \"Jason\" }\nshow(a == a)",
            "define ages = {\"Jason\": 36}\nshow(ages == ages)",
        ] {
            let program = parse(source).expect("parses");
            assert!(
                check_with_experimental(&program, true).is_ok(),
                "should check: {source}"
            );
        }
        for source in [
            "define xs = [1, \"two\"]",
            "define ages = {\"Jason\": 36, 7: 1}",
            "record Person { name: Text }\ndefine a = Person { name: 36 }",
            "record Person { name: Text }\ndefine a = Person { }",
            "define xs = [1, 2]\nshow(xs[\"first\"])",
            "define ages = {\"Jason\": 36}\nshow(ages[36])",
            "for each x in 42 { show(x) }",
        ] {
            let program = parse(source).expect("parses");
            assert!(
                check_with_experimental(&program, true).is_err(),
                "should not check: {source}"
            );
        }
    }

    #[test]
    fn long_expression_checks_without_stack_overflow() {
        let source = format!("show({})", vec!["1"; 10_000].join(" + "));
        assert!(check_source(&source).is_ok());
    }

    #[test]
    fn text_pack_checks() {
        let program =
            parse("define name = \"Jason\"\nshow(\"Hi {name}\")\nshow(split(\"a,b\", \",\"))")
                .unwrap();
        assert!(check_with_packs(&program, false, true, false).is_ok());
        assert!(check_with_packs(&program, false, false, false).is_ok()); // graduated
    }
    #[test]
    fn function_type_annotation_checks() {
        for src in [
            "define f: Function<(Int) -> Int> = function(x: Int) -> Int { x * 2 }\nshow(f(2))",
            "function apply(f: Function<(Int) -> Int>) -> Int { f(2) }\nshow(apply(function(x: Int) -> Int { x + 1 }))",
            "function maker() -> Function<(Int) -> Int> { function(x: Int) -> Int { x } }",
            "define fs: List<Function<(Int) -> Int>> = [function(x: Int) -> Int { x }]",
        ] { assert!(check_source(src).is_ok(), "{src}"); }
        for src in [
            "define f: Function<(Int) -> Text> = function(x: Int) -> Int { x }",
            "define f: Function<(Text) -> Int> = function(x: Int) -> Int { x }",
            "define f: Function<(Int, Int) -> Int> = function(x: Int) -> Int { x }",
            "define f: Function<(Int) -> Int> = 3",
            "function apply(f: Function<(Int) -> Int>) -> Int { f(\"a\") }",
        ] {
            assert!(check_source(src).is_err(), "{src}");
        }
    }
}
