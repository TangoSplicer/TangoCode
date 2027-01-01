//! Thin Rust host plus bootstrap interpreter for TangoCode.
//!
//! User programs are NOT executed by this Rust interpreter any
//! more. The public source APIs ([`run_source`], [`check_source`],
//! [`Session`], [`run_tap`]) go through the driver in
//! `driver.rs`: Rust runs the embedded `tools/runtime.tc` — the
//! TangoCode front end, checker and runtime — on the bootstrap
//! interpreter below, and only forwards framed output, answers
//! protocol `ask`s (modules, user input, sandboxed files,
//! session events) and reconstructs diagnostics. There is no
//! Rust fallback for a user program anywhere in this crate, the
//! CLI or the shell.
//!
//! The Rust interpreter remains as the bootstrap engine: it runs
//! embedded TangoCode tools (`tools/runtime.tc` itself, and the
//! CLI's format/test/cli tools via [`run_source_bootstrap`]) and
//! nothing else. [`execute`]/[`load_program`] are bootstrap-only
//! building blocks for that, not a user-program path.
//!
//! Everything talks to the outside world only through the
//! [`Host`] trait, so tests can substitute a deterministic fake
//! and the core stays independent of Android, desktop and
//! operating-system APIs (ADR 0003/0004). Programs are parsed
//! and semantically checked (in TangoCode) before anything
//! runs, so a type or name error means no output at all, never
//! half a program's output.

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
mod driver;
pub mod memory;
pub use driver::{prewarm, snapshot_source, Session};
use tango_syntax::{
    codes, parse, BinaryOp, Diagnostic, Expr, MatchBody, Param, Pattern, Program, Span, Stmt,
    TypeName, UnaryOp,
};

/// Exact decimal: coefficient / 10^scale, at most 28
/// significant digits, rounding half-to-even (ADR 0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    coefficient: i128,
    scale: i32,
}

fn digit_count(value: i128) -> usize {
    let mut count = 1;
    let mut value = value.unsigned_abs();
    while value >= 10 {
        value /= 10;
        count += 1;
    }
    count
}

fn pow10(exp: u32) -> Option<i128> {
    10i128.checked_pow(exp)
}

impl Decimal {
    pub fn new(coefficient: i128, scale: i32) -> Self {
        Self { coefficient, scale }.normalized()
    }

    pub fn from_int(value: i64) -> Self {
        Self {
            coefficient: value as i128,
            scale: 0,
        }
    }

    fn normalized(mut self) -> Self {
        if self.coefficient == 0 {
            return Self {
                coefficient: 0,
                scale: 0,
            };
        }
        while self.scale > 0 && self.coefficient % 10 == 0 {
            self.coefficient /= 10;
            self.scale -= 1;
        }
        // Round to 28 significant digits, half-to-even.
        let digits = digit_count(self.coefficient);
        if digits > 28 {
            let drop = (digits - 28) as u32;
            let divisor = pow10(drop).expect("drop is small");
            let quotient = self.coefficient / divisor;
            let remainder = (self.coefficient % divisor).abs();
            let half = divisor / 2;
            let rounded = if remainder > half || (remainder == half && quotient % 2 != 0) {
                quotient + self.coefficient.signum()
            } else {
                quotient
            };
            self.coefficient = rounded;
            self.scale = self.scale.saturating_sub(drop as i32);
            return self.normalized();
        }
        self
    }

    fn aligned(self, target_scale: i32) -> Option<i128> {
        let diff = target_scale as i64 - self.scale as i64;
        if diff >= 0 {
            self.coefficient
                .checked_mul(pow10(u32::try_from(diff).ok()?)?)
        } else {
            Some(self.coefficient / pow10(u32::try_from(-diff).ok()?)?)
        }
    }

    pub fn plus(self, other: Self) -> Option<Self> {
        let scale = self.scale.max(other.scale);
        // A difference beyond 28 digits cannot affect the
        // 28-digit result.
        if (self.scale as i64 - other.scale as i64).abs() > 30 {
            return Some(
                if self.scale < other.scale {
                    self
                } else {
                    other
                }
                .normalized(),
            );
        }
        let left = self.aligned(scale)?;
        let right = other.aligned(scale)?;
        Some(Self::new(left.checked_add(right)?, scale))
    }

    pub fn subtract(self, other: Self) -> Option<Self> {
        self.plus(Self {
            coefficient: other.coefficient.checked_neg()?,
            scale: other.scale,
        })
    }

    pub fn multiply(self, other: Self) -> Option<Self> {
        match self.coefficient.checked_mul(other.coefficient) {
            Some(coefficient) => Some(Self::new(coefficient, self.scale.checked_add(other.scale)?)),
            None => {
                // Pre-round both to 14 digits and retry; the
                // result is then rounded to 28 by normalized().
                let a = Self::new(self.coefficient, self.scale).rounded_to(14);
                let b = Self::new(other.coefficient, other.scale).rounded_to(14);
                let coefficient = a.coefficient.checked_mul(b.coefficient)?;
                Some(Self::new(coefficient, a.scale.checked_add(b.scale)?))
            }
        }
    }

    fn rounded_to(self, digits: usize) -> Self {
        let current = digit_count(self.coefficient);
        if current <= digits {
            return self;
        }
        let drop = (current - digits) as u32;
        let divisor = pow10(drop).expect("drop is small");
        let quotient = self.coefficient / divisor;
        let remainder = (self.coefficient % divisor).abs();
        let half = divisor / 2;
        let rounded = if remainder > half || (remainder == half && quotient % 2 != 0) {
            quotient + self.coefficient.signum()
        } else {
            quotient
        };
        Self {
            coefficient: rounded,
            scale: self.scale.saturating_sub(drop as i32),
        }
        .normalized()
    }

    pub fn divide(self, other: Self) -> Option<Self> {
        if other.coefficient == 0 {
            return None;
        }
        if self.coefficient == 0 {
            return Some(Self::new(0, 0));
        }
        let sign = self.coefficient.signum() * other.coefficient.signum();
        let numerator = self.coefficient.abs();
        let denominator = other.coefficient.abs();
        // value = (numerator/denominator) * 10^(other.scale-self.scale)
        let shift = other.scale.checked_sub(self.scale)?;
        let mut digits = String::new();
        let mut scale: i32 = 0;
        let integer_part = numerator / denominator;
        let mut remainder = numerator % denominator;
        if integer_part > 0 {
            digits = integer_part.to_string();
        }
        while digits.len() < 29 && remainder != 0 {
            remainder *= 10;
            let digit = remainder / denominator;
            remainder %= denominator;
            scale += 1;
            if digits.is_empty() && digit == 0 {
                continue;
            }
            digits.push_str(&digit.to_string());
        }
        let sticky = remainder != 0;
        let mut coefficient: i128 = digits.parse().ok()?;
        // Round the 29th digit half-to-even into 28.
        if digits.len() > 28 {
            let last = coefficient % 10;
            coefficient /= 10;
            scale -= 1;
            if last > 5 || (last == 5 && (sticky || coefficient % 2 != 0)) {
                coefficient += 1;
            }
        }
        Some(Self::new(sign * coefficient, scale.checked_sub(shift)?))
    }

    pub fn compare(self, other: Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let left_sign = self.coefficient.signum();
        let right_sign = other.coefficient.signum();
        if left_sign != right_sign {
            return left_sign.cmp(&right_sign);
        }
        if left_sign == 0 {
            return Ordering::Equal;
        }
        // Adjusted exponent: position of the decimal point.
        let left_exp = digit_count(self.coefficient) as i64 - self.scale as i64;
        let right_exp = digit_count(other.coefficient) as i64 - other.scale as i64;
        if left_exp != right_exp {
            return if left_sign > 0 {
                left_exp.cmp(&right_exp)
            } else {
                right_exp.cmp(&left_exp)
            };
        }
        let scale = self.scale.max(other.scale);
        match (self.aligned(scale), other.aligned(scale)) {
            (Some(left), Some(right)) => left.cmp(&right),
            _ => Ordering::Equal,
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, fraction) = match rest.split_once('.') {
            Some((whole, fraction)) => (whole, fraction),
            None => (rest, ""),
        };
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        if !whole.chars().all(|c| c.is_ascii_digit())
            || !fraction.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let digits = format!("{whole}{fraction}");
        let coefficient: i128 = digits.parse().ok()?;
        Some(Self::new(
            if negative { -coefficient } else { coefficient },
            fraction.len() as i32,
        ))
    }

    pub fn to_f64(self) -> f64 {
        self.coefficient as f64 / 10f64.powi(self.scale)
    }

    pub fn to_int_exact(self) -> Option<i64> {
        let value = self.normalized();
        if value.scale > 0 {
            return None;
        }
        let scaled = value
            .coefficient
            .checked_mul(pow10(u32::try_from(value.scale.checked_neg()?).ok()?)?)?;
        i64::try_from(scaled).ok()
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.normalized();
        if value.coefficient == 0 {
            return write!(f, "0");
        }
        let sign = if value.coefficient < 0 { "-" } else { "" };
        let digits = value.coefficient.abs().to_string();
        if value.scale.abs() > 1000 {
            // Repeated multiplication can push scale far out;
            // show scientific form instead of allocating a
            // string of millions of zeros (memory budget).
            let exponent = digits.len() as i64 - 1 - value.scale as i64;
            let fraction = digits[1..].trim_end_matches('0');
            return if !fraction.is_empty() {
                write!(f, "{sign}{}.{fraction}e{exponent}", &digits[..1])
            } else {
                write!(f, "{sign}{}e{exponent}", &digits[..1])
            };
        }
        if value.scale <= 0 {
            write!(f, "{sign}{digits}{}", "0".repeat((-value.scale) as usize))
        } else if (digits.len() as i32) > value.scale {
            let split = digits.len() - value.scale as usize;
            write!(f, "{sign}{}.{}", &digits[..split], &digits[split..])
        } else {
            write!(
                f,
                "{sign}0.{}{digits}",
                "0".repeat(value.scale as usize - digits.len())
            )
        }
    }
}

/// A runtime value.
#[derive(Debug, Clone)]
pub enum Value {
    Integer(i64),
    Decimal(Decimal),
    Float(f64),
    /// Shared text (1.16.0 FPS pass): cloning a value
    /// (every variable lookup) used to copy the whole
    /// string — draw lines and cached segments included.
    Text(std::sync::Arc<str>),
    Bool(bool),
    Unit,
    Success(Box<Value>),
    Failure(Box<Value>),
    Some(Box<Value>),
    None,
    /// An angle, stored as radians (ADR 0008). Constructed only
    /// via degrees()/radians(), so no hidden mode exists.
    Angle(f64),
    List(Arc<Vec<Value>>),
    Record(String, Vec<(String, Value)>),
    Map(Vec<(Value, Value)>),
    Duration(u64),
    Task(Arc<TaskState>),
    Closure {
        params: Vec<tango_syntax::Param>,
        return_type: TypeName,
        body: Vec<Stmt>,
        captured: Scopes,
    },
}

pub struct TaskState {
    name: String,
    args: Mutex<Option<Vec<Value>>>,
    started: AtomicBool,
    stopped: AtomicBool,
    awaited: AtomicBool,
    cancel: Arc<AtomicBool>,
    receiver: Mutex<Option<mpsc::Receiver<Result<Value, Diagnostic>>>>,
}
impl fmt::Debug for TaskState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task({})", self.name)
    }
}
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Task(a), Value::Task(b)) => Arc::ptr_eq(a, b),
            (Value::Integer(a), Value::Integer(b)) => a == b,
            (Value::Decimal(a), Value::Decimal(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Unit, Value::Unit) => true,
            (Value::Success(a), Value::Success(b)) => a == b,
            (Value::Failure(a), Value::Failure(b)) => a == b,
            (Value::Some(a), Value::Some(b)) => a == b,
            (Value::None, Value::None) => true,
            (Value::Angle(a), Value::Angle(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            // Record field order and map entry order are writing
            // order, not meaning (0.110.0): compare by name/key.
            (Value::Record(n1, f1), Value::Record(n2, f2)) => {
                n1 == n2
                    && f1.len() == f2.len()
                    && f1.iter().all(|(name, value)| {
                        f2.iter()
                            .find(|(other_name, _)| other_name == name)
                            .is_some_and(|(_, other)| value == other)
                    })
            }
            (Value::Map(a), Value::Map(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(key, value)| {
                        b.iter()
                            .find(|(other_key, _)| other_key == key)
                            .is_some_and(|(_, other)| value == other)
                    })
            }
            (Value::Duration(a), Value::Duration(b)) => a == b,
            _ => false,
        }
    }
}

/// Friendly Float64 display: 12 significant digits, trimmed.
/// sin(30 degrees) shows 0.5, not 0.49999999999999994. The stored
/// value is unchanged; Decimal remains the exact-money type.
fn format_float(value: f64) -> String {
    if value == 0.0 {
        return "0.0".to_string();
    }
    let text = format!("{value:.12e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    if (-6..=15).contains(&exponent) {
        let plain = format!("{value:.10}");
        let plain = plain.trim_end_matches('0');
        if plain.ends_with('.') {
            format!("{plain}0")
        } else {
            plain.to_string()
        }
    } else {
        format!("{mantissa}e{exponent}")
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Integer(value) => write!(f, "{value}"),
            Value::Decimal(value) => write!(f, "{value}"),
            Value::Float(value) => write!(f, "{}", format_float(*value)),
            Value::Text(value) => write!(f, "{value}"),
            Value::Bool(value) => write!(f, "{value}"),
            Value::Success(value) => write!(f, "success({value})"),
            Value::Failure(value) => write!(f, "failure({value})"),
            Value::Some(value) => write!(f, "some({value})"),
            Value::None => write!(f, "none"),
            Value::Angle(radians) => write!(f, "{} degrees", format_float(radians.to_degrees())),
            Value::List(items) => {
                write!(f, "[")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "]")
            }
            Value::Map(entries) => {
                write!(f, "{{")?;
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, " {key}: {value}")?;
                }
                write!(f, " }}")
            }
            Value::Record(name, fields) => {
                write!(f, "{name} {{")?;
                for (index, (field, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, " {field}: {value}")?;
                }
                write!(f, " }}")
            }
            Value::Duration(ms) => {
                if *ms >= 1000 && ms % 1000 == 0 {
                    write!(f, "{} seconds", ms / 1000)
                } else {
                    write!(f, "{} milliseconds", ms)
                }
            }
            Value::Task(task) => write!(f, "task({})", task.name),
            Value::Closure { .. } => write!(f, "a function"),
            Value::Unit => write!(f, "()"),
        }
    }
}

/// Everything the runtime may ask the outside world to do.
/// Later milestones add clock, events, I/O and capabilities here;
/// each addition needs its own design decision and tests.
pub trait Host {
    fn print_line(&mut self, text: &str);
    /// First input capability (ADR 0008): ask the user a
    /// question, get one line back. None means input ended.
    fn ask(&mut self, _prompt: &str) -> Option<String> {
        None
    }
    /// File capability (ADR 0016): denied unless the host grants
    /// it after the program declares `allow files` and the user agrees.
    fn allow_files(&self) -> bool {
        false
    }
    /// Folder file access is sandboxed to. Hosts running a
    /// program file set this to that program's folder.
    fn file_root(&self) -> std::path::PathBuf {
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    }
}

/// Host that writes to standard output (used by the CLI).
#[derive(Default)]
pub struct StdoutHost {
    pub allow_files: bool,
    pub file_root: Option<std::path::PathBuf>,
}

impl Host for StdoutHost {
    fn allow_files(&self) -> bool {
        self.allow_files
    }
    fn file_root(&self) -> std::path::PathBuf {
        self.file_root
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()))
    }
    fn print_line(&mut self, text: &str) {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{text}"); // broken pipe is not a crash
    }
    fn ask(&mut self, prompt: &str) -> Option<String> {
        use std::io::Write;
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        use std::io::{BufRead, Read};
        let mut bounded = std::io::stdin().lock().take((MAX_TEXT_BYTES + 2) as u64);
        match bounded.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        }
    }
}

/// Host that records lines instead of printing (used in tests).
#[derive(Debug, Default)]
pub struct RecordingHost {
    pub lines: Vec<String>,
    pub answers: std::collections::VecDeque<String>,
}

impl Host for RecordingHost {
    fn print_line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }
    fn ask(&mut self, _prompt: &str) -> Option<String> {
        self.answers.pop_front()
    }
}

/// Maximum iterations of one `while` loop execution. A beginner's
/// infinite loop is a plain diagnostic, not a hang; a game loop
/// will be host-driven, not an unbounded `while` (ADR 0003).
pub const MAX_LOOP_ITERATIONS: usize = 1_000_000;
/// Fuel budget: total statements per run. Runaway programs stop
/// with a plain message instead of hanging (threat model).
pub const MAX_STATEMENTS: usize = 50_000_000;
/// Memory budget (0.85.0): one list/map may hold at most this
/// many items, one text at most this many bytes. Growth past
/// the cap is TC108, a plain diagnostic — never an OOM kill.
/// Aligns with the 1,000,000 loop limit; nested structures can
/// still sum past this, so it is a growth guard, not a total
/// heap budget (documented limitation).
pub const MAX_LIST_ITEMS: usize = 1_000_000;
pub const MAX_TEXT_BYTES: usize = 10_000_000;
/// Maximum nested function calls. Runaway recursion is a plain
/// diagnostic, not a stack crash (same pattern as the loop limit).
pub const MAX_CALL_DEPTH: usize = 256;

/// The caps one bootstrap execution runs under.
///
/// `BOOTSTRAP` is the user-program contract above: it is what
/// `tools/runtime.tc` enforces on the user program it runs, and
/// what the bootstrap interpreter enforces when it runs a
/// TangoCode tool directly ([`run_source_bootstrap`]).
///
/// `DRIVER` is the scaled outer budget for the one execution
/// that runs `tools/runtime.tc` itself as the user program's
/// front end/checker/runtime. Every user statement, value and
/// call is represented by many meta statements, values and
/// calls in TangoCode, so the outer caps must sit far above
/// the inner ones or the host would kill a legal program
/// (or pre-empt the plain user diagnostic `runtime.tc` is
/// about to produce) with an internal error. Protection for
/// the user program therefore rests on the inner caps
/// `runtime.tc` enforces — 50M fuel, 1M loop, 256 depth,
/// 1M items, 10MB text, 256MiB retained — plus the session
/// watchdog in the driver; these outer numbers are a
/// last-ditch backstop against a `runtime.tc` bug looping or
/// allocating without counting user fuel, deliberately set
/// too high to ever bind first on a legal program:
///
/// - fuel x1000 (50B): a tree-walking meta interpreter spends
///   plausibly hundreds of meta statements per user statement
///   (dispatch, environment lookups, encoded-AST indexing);
///   x1000 leaves headroom over that while still ending a
///   truly uncounted meta loop eventually.
/// - loop x100 (100M): one meta `while` may scan a 10MB text
///   char by char, walk a 1M-item user list, or sort it
///   (comparisons in the tens of millions) in a single
///   execution; 100M covers those shapes.
/// - call depth x32 (8192): each user call is several meta
///   calls deep (evaluate -> call -> block -> statement ->
///   evaluate ...), and the parser/checker recurse over
///   nesting the user caps allow; 32 meta frames per user
///   frame is generous. The driver thread's 128MiB stack
///   allows ~16KiB of Rust frames per meta level at this
///   depth, far above the real frame size.
/// - list items x16 (16M): token/AST lists for a large source
///   and the meta representation of a maximum user list both
///   exceed 1M entries; the heap budget binds real memory
///   long before 16M slots could be filled.
/// - text bytes x8 (80MB): the bundle carrying the source, a
///   framed maximum user text, and a framed maximum file
///   content each exceed 10MB by their framing alone, and a
///   source file itself may be larger than the user text cap.
/// - retained heap x8 (2GiB): a user value is several meta
///   values (tag, payload, environment entry), so retaining
///   the full 256MiB user budget costs several times that in
///   meta representation, on top of the AST/environment the
///   checker already peaks at ~64MiB for (ADR 0032). x8 keeps
///   a maximum-size legal program runnable; the inner
///   256MiB cap is the memory protection, this only stops a
///   meta leak from growing without bound.
///
/// Hitting a DRIVER cap is never shown to the user as their
/// error: the driver converts any bootstrap diagnostic into
/// TC109 (a TangoCode bug), because by construction a legal
/// user program cannot reach these numbers.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) fuel: usize,
    pub(crate) loop_iterations: usize,
    pub(crate) call_depth: usize,
    pub(crate) list_items: usize,
    pub(crate) text_bytes: usize,
    pub(crate) heap_bytes: usize,
}

impl Limits {
    pub(crate) const BOOTSTRAP: Limits = Limits {
        fuel: MAX_STATEMENTS,
        loop_iterations: MAX_LOOP_ITERATIONS,
        call_depth: MAX_CALL_DEPTH,
        list_items: MAX_LIST_ITEMS,
        text_bytes: MAX_TEXT_BYTES,
        heap_bytes: memory::MAX_TOTAL_HEAP_BYTES,
    };
    pub(crate) const DRIVER: Limits = Limits {
        fuel: MAX_STATEMENTS * 1_000,
        loop_iterations: MAX_LOOP_ITERATIONS * 100,
        call_depth: MAX_CALL_DEPTH * 32,
        list_items: MAX_LIST_ITEMS * 16,
        text_bytes: MAX_TEXT_BYTES * 8,
        heap_bytes: memory::MAX_TOTAL_HEAP_BYTES * 8,
    };
}

thread_local! {
    static FUEL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LIMITS: std::cell::Cell<Limits> = const { std::cell::Cell::new(Limits::BOOTSTRAP) };
    static PROGRESS: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicU64>>> =
        const { std::cell::RefCell::new(None) };
}

/// Session progress heartbeat (CI #635): the watchdog used to
/// see only output/ready frames, so a frame tap computing
/// silently under coverage instrumentation + parallel-test
/// contention looked identical to a hang and was poisoned
/// TC109 after 10s. The driver installs this counter on its
/// thread; every 4096 bootstrap statements flush to it, and
/// the watchdog resets its inactivity deadline only when the
/// counter actually advances — a genuinely stuck program
/// (wait, deadlock, no statements executing) still fires.
pub(crate) struct ProgressGuard(Option<std::sync::Arc<std::sync::atomic::AtomicU64>>);

pub(crate) fn install_progress(
    counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> ProgressGuard {
    PROGRESS.with(|cell| ProgressGuard(cell.borrow_mut().replace(counter)))
}

impl Drop for ProgressGuard {
    fn drop(&mut self) {
        PROGRESS.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

fn note_progress(fuel: usize) {
    if fuel.is_multiple_of(4096) {
        PROGRESS.with(|cell| {
            if let Some(counter) = cell.borrow().as_ref() {
                counter.fetch_add(4096, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
}

/// Caps for the bootstrap execution on this thread. Task and
/// `when` threads are seeded from the interpreter that spawned
/// them (see `Interpreter::limits`), so a meta execution keeps
/// its scaled caps on every thread it creates, and a direct
/// tool execution keeps the normal caps everywhere.
pub(crate) fn limits() -> Limits {
    LIMITS.with(|cell| cell.get())
}

/// Install `next` on this thread until dropped, restoring the
/// previous caps. Nested bootstrap executions (a tool run
/// inside a driver thread, in tests) cannot leak scaled caps
/// into each other.
pub(crate) struct LimitsGuard(Limits);

pub(crate) fn install_limits(next: Limits) -> LimitsGuard {
    LIMITS.with(|cell| LimitsGuard(cell.replace(next)))
}

impl Drop for LimitsGuard {
    fn drop(&mut self) {
        LIMITS.with(|cell| cell.set(self.0));
    }
}

/// Resolve a program-supplied file path inside `root`, or None
/// if it escapes. Plain relative names/subfolders only: no
/// absolute, drive, UNC, backslash or `..` forms, and no symlink
/// component is followed (a link inside the folder pointing out
/// was an escape before 0.107.0). Residual risk: a local attacker
/// swapping a path for a link between check and open (TOCTOU) —
/// documented in the threat model, not claimed solved.
pub(crate) fn sandbox_path(root: &std::path::Path, path: &str) -> Option<std::path::PathBuf> {
    if path.is_empty() || path.contains(['\\', '\0', ':']) {
        return None;
    }
    let mut parts = Vec::new();
    for component in std::path::Path::new(path).components() {
        match component {
            std::path::Component::Normal(part) => parts.push(part.to_os_string()),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let mut candidate = root.clone();
    for part in &parts {
        candidate.push(part);
        if let Ok(meta) = std::fs::symlink_metadata(&candidate) {
            if meta.file_type().is_symlink() {
                return None;
            }
        }
    }
    if let Ok(real) = candidate.canonicalize() {
        if !real.starts_with(&root) {
            return None;
        }
    }
    Some(candidate)
}

/// The exact TC108 wording for a per-value growth cap, shared
/// by the bootstrap interpreter and the driver's file protocol
/// (which must answer with the same failure text the Rust
/// built-ins produced). `caps` is the budget that bound: user
/// caps for user-facing text, scaled caps only inside a meta
/// execution whose diagnostics become TC109 anyway.
pub(crate) fn memory_limit_message(what: &str, caps: Limits) -> String {
    format!(
        "this {what} grew too large and was stopped to protect memory — lists and maps hold at most {} items, text at most {} bytes",
        caps.list_items, caps.text_bytes
    )
}

fn memory_limit(span: Span, what: &str) -> Diagnostic {
    Diagnostic::new(
        codes::MEMORY_LIMIT,
        memory_limit_message(what, limits()),
        span,
    )
}

/// Fast hasher for name maps (1.11.0 frame speed): the
/// bootstrap interpreter looks up a name for nearly every
/// meta statement, and SipHash on short names was a real
/// share of frame time. Keys are program identifiers from
/// our own embedded tools, not untrusted input, so a
/// simple multiply-rotate hash is the right trade.
#[derive(Default)]
#[doc(hidden)]
pub struct FastHasher(u64);
impl Hasher for FastHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(byte)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
type Scopes = Vec<FastMap<String, Value>>;

/// Evaluation can stop with a diagnostic, or unwind via `try`
/// returning a failure from the enclosing function (ADR 0007).
enum EvalError {
    Diagnostic(Diagnostic),
    Return(Value),
}

impl From<Diagnostic> for EvalError {
    fn from(diagnostic: Diagnostic) -> Self {
        EvalError::Diagnostic(diagnostic)
    }
}

enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
}

struct FunctionDef {
    params: Vec<Param>,
    return_type: TypeName,
    body: Vec<Stmt>,
}
type SharedHost<'a> = Arc<Mutex<&'a mut (dyn Host + Send)>>;

/// One `when every/after` subscription in deterministic mode.
struct Timer<'e> {
    deadline_ms: u64,
    period_ms: Option<u64>,
    sequence: u64,
    body: Vec<Stmt>,
    captured: Scopes,
    globals: Arc<Mutex<FastMap<String, Value>>>,
    functions: Arc<FastMap<String, Arc<FunctionDef>>>,
    host: SharedHost<'e>,
    cancel: Arc<AtomicBool>,
}

/// One started task waiting to run in deterministic mode.
struct PendingTask<'e> {
    name: String,
    args: Vec<Value>,
    span: Span,
    sender: mpsc::Sender<Result<Value, Diagnostic>>,
    globals: Arc<Mutex<FastMap<String, Value>>>,
    functions: Arc<FastMap<String, Arc<FunctionDef>>>,
    host: SharedHost<'e>,
    cancel: Arc<AtomicBool>,
}

struct SchedulerState<'e> {
    now_ms: u64,
    next_sequence: u64,
    timers: Vec<Timer<'e>>,
    pending: std::collections::VecDeque<PendingTask<'e>>,
}

/// How time and tasks move. Real mode (the default) is the
/// thread-per-task behaviour programs run with: `wait`
/// sleeps, `when` handlers run on their own threads, a
/// started task runs immediately. Deterministic mode is
/// for tests: no threads and no real sleeping. A virtual
/// clock starts at 0; `wait` advances it, firing due
/// `when` handlers in deadline order (registration order
/// for ties) on the waiting thread; a started task is
/// queued and runs, in start order, when something awaits
/// (awaiting pumps the queue until that task's result is
/// ready). Stopping a queued task means it never runs.
/// Timers or tasks still pending at program end are
/// cancelled, as in real mode. The same program therefore
/// produces the same output and the same tick counts on
/// every run, however long its waits say they are.
struct Scheduler<'e> {
    deterministic: bool,
    state: Mutex<SchedulerState<'e>>,
}

impl<'e> Scheduler<'e> {
    fn real() -> Arc<Self> {
        Arc::new(Self {
            deterministic: false,
            state: Mutex::new(SchedulerState {
                now_ms: 0,
                next_sequence: 0,
                timers: Vec::new(),
                pending: std::collections::VecDeque::new(),
            }),
        })
    }
    fn deterministic() -> Arc<Self> {
        Arc::new(Self {
            deterministic: true,
            state: Mutex::new(SchedulerState {
                now_ms: 0,
                next_sequence: 0,
                timers: Vec::new(),
                pending: std::collections::VecDeque::new(),
            }),
        })
    }
}

/// Interpreter state: top-level bindings, function definitions,
/// and the current call depth. Function bodies see top-level
/// names and their own locals, never a caller's locals.
struct Interpreter<'s, 'e> {
    globals: Arc<Mutex<FastMap<String, Value>>>,
    functions: Arc<FastMap<String, Arc<FunctionDef>>>,
    depth: usize,
    cancel: Arc<AtomicBool>,
    tasks: Vec<Arc<TaskState>>,
    scope: &'s std::thread::Scope<'s, 'e>,
    scheduler: Arc<Scheduler<'e>>,
    budget: memory::MemoryBudget,
    /// Exact retained charge plus the approximate store
    /// accounting that decides when to re-walk exactly
    /// (see `memory::HeapAccounting`); shared with every
    /// task/`when` thread so they spend one budget.
    retained: Arc<Mutex<(memory::Reservation, memory::HeapAccounting)>>,
    /// Caps for this execution, carried into every task/`when`
    /// thread it spawns so thread-local caps match everywhere.
    limits: Limits,
}

/// Execute a checked program on the bootstrap interpreter.
///
/// Bootstrap-only: this runs embedded TangoCode tools, never a
/// user program. User programs go through [`run_source`], which
/// hands them to `tools/runtime.tc` via the driver. There is no
/// Rust fallback path for user code.
pub fn execute(program: &Program, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
    execute_with_limits(program, host, Limits::BOOTSTRAP, false)
}

/// Execute a checked program under the deterministic
/// scheduler (virtual clock, queued tasks; see
/// `run_source_deterministic`). Bootstrap-only, for tests of
/// the bootstrap engine itself.
pub fn execute_deterministic(
    program: &Program,
    host: &mut (dyn Host + Send),
) -> Result<(), Diagnostic> {
    execute_with_limits(program, host, Limits::BOOTSTRAP, true)
}

/// Bootstrap execution under explicit caps. The driver uses
/// this with [`Limits::DRIVER`] to run `tools/runtime.tc`;
/// everything else uses [`Limits::BOOTSTRAP`].
pub(crate) fn execute_with_limits(
    program: &Program,
    host: &mut (dyn Host + Send),
    caps: Limits,
    deterministic: bool,
) -> Result<(), Diagnostic> {
    FUEL.with(|f| f.set(0));
    let scheduler = if deterministic {
        Scheduler::deterministic()
    } else {
        Scheduler::real()
    };
    execute_with_globals_scheduled(
        program,
        host,
        Arc::new(Mutex::new(FastMap::default())),
        scheduler,
        caps,
    )
}

fn execute_with_globals_scheduled<'a>(
    program: &Program,
    host: &'a mut (dyn Host + Send),
    globals: Arc<Mutex<FastMap<String, Value>>>,
    scheduler: Arc<Scheduler<'a>>,
    caps: Limits,
) -> Result<(), Diagnostic> {
    // Thread-local caps for the free-function built-ins; the
    // guard restores the caller's caps afterwards, and spawned
    // task/`when` threads install the same caps themselves.
    let _caps_guard = install_limits(caps);
    let mut functions: FastMap<String, Arc<FunctionDef>> = FastMap::default();
    for statement in &program.statements {
        if let Stmt::Function {
            name,
            params,
            return_type,
            body,
            ..
        } = statement
        {
            functions.insert(
                name.clone(),
                Arc::new(FunctionDef {
                    params: params.clone(),
                    return_type: return_type.clone(),
                    body: body.clone(),
                }),
            );
        }
    }
    let functions = Arc::new(functions);
    let host: SharedHost = Arc::new(Mutex::new(host));
    std::thread::scope(|scope| {
        let budget = memory::MemoryBudget::with_limit(caps.heap_bytes);
        let retained = Arc::new(Mutex::new((
            budget.try_reserve(0, "program").expect("zero reservation"),
            memory::HeapAccounting::new(),
        )));
        let mut interpreter = Interpreter {
            globals,
            functions,
            depth: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            tasks: Vec::new(),
            scope,
            scheduler,
            budget,
            retained,
            limits: caps,
        };
        let mut scopes: Scopes = vec![FastMap::default()];
        let mut result = Ok(());
        for statement in &program.statements {
            if let Err(error) = interpreter.execute_statement(statement, &mut scopes, &host, true) {
                result = Err(error);
                break;
            }
        }
        // Cancel-at-exit (ADR 0012): stop anything still running.
        for task in &interpreter.tasks {
            task.cancel.store(true, Ordering::SeqCst);
            task.stopped.store(true, Ordering::SeqCst);
        }
        result
    })
}

impl<'s, 'e> Interpreter<'s, 'e> {
    fn lookup(&self, name: &str, scopes: &Scopes) -> Option<Value> {
        scopes
            .iter()
            .rev()
            .find_map(|inner| inner.get(name).cloned())
            .or_else(|| {
                self.globals
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(name)
                    .cloned()
            })
    }

    fn estimate_value(
        value: &Value,
        seen: &mut std::collections::HashSet<usize>,
        cap: usize,
    ) -> usize {
        let mut total = 0usize;
        let mut stack = vec![value.clone()];
        while let Some(v) = stack.pop() {
            total = total.saturating_add(std::mem::size_of::<Value>());
            if total > cap {
                return total;
            }
            match v {
                Value::Text(t) => total = total.saturating_add(t.len()),
                Value::List(items) => {
                    if seen.insert(Arc::as_ptr(&items) as usize) {
                        stack.extend(items.iter().cloned());
                    }
                }
                Value::Record(name, fields) => {
                    total = total.saturating_add(name.len());
                    for (n, f) in fields {
                        total = total.saturating_add(n.len());
                        stack.push(f);
                    }
                }
                Value::Map(entries) => {
                    for (k, val) in entries {
                        stack.push(k);
                        stack.push(val);
                    }
                }
                Value::Success(x) | Value::Failure(x) | Value::Some(x) => stack.push(*x),
                Value::Closure { captured, .. } => {
                    for scope in captured {
                        for (_, f) in scope {
                            stack.push(f);
                        }
                    }
                }
                _ => {}
            }
        }
        total
    }
    fn check_retained(&self, scopes: &Scopes, span: Span) -> Result<(), Diagnostic> {
        let cap = self.budget.limit();
        let mut seen = std::collections::HashSet::new();
        let mut total = 0usize;
        {
            let globals = self.globals.lock().unwrap_or_else(|e| e.into_inner());
            for v in globals.values() {
                total = total.saturating_add(Self::estimate_value(v, &mut seen, cap));
                if total > cap {
                    break;
                }
            }
        }
        if total <= cap {
            for scope in scopes {
                for v in scope.values() {
                    total = total.saturating_add(Self::estimate_value(v, &mut seen, cap));
                    if total > cap {
                        break;
                    }
                }
            }
        }
        let mut retained = self.retained.lock().unwrap_or_else(|e| e.into_inner());
        retained.1.reset_exact(total);
        retained
            .0
            .resize(total, "program")
            .map_err(|e| Diagnostic::new(codes::MEMORY_LIMIT, e.to_string(), span))
    }

    /// Charge one store (define/change/assign, append-to-self
    /// item, index/field assign) against the aggregate heap
    /// budget. Every store is charged, however small: only
    /// charging single values over 1 MB let many retained
    /// values just under that size bypass the budget until
    /// an unrelated large store triggered an exact walk.
    /// The deep estimate already ran on every store before
    /// this fix, so charging it is one lock and two adds;
    /// the O(retained) exact walk runs only when the
    /// approximate total crosses the limit with more than
    /// `memory::EXACT_CHECK_INTERVAL_BYTES` charged since
    /// the last walk (see `memory::HeapAccounting`).
    fn check_if_large(&self, value: &Value, scopes: &Scopes, span: Span) -> Result<(), Diagnostic> {
        // Fast path (1.11.0): most stores are scalars or
        // text; a HashSet + deep walk per store taxed every
        // meta statement in a game frame.
        let est = match value {
            Value::Text(text) => std::mem::size_of::<Value>() + text.len(),
            Value::List(_)
            | Value::Map(_)
            | Value::Record(_, _)
            | Value::Success(_)
            | Value::Failure(_)
            | Value::Some(_)
            | Value::Closure { .. } => {
                let mut seen = std::collections::HashSet::new();
                Self::estimate_value(value, &mut seen, self.budget.limit())
            }
            _ => std::mem::size_of::<Value>(),
        };
        let decision = self
            .retained
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .charge(est, self.budget.limit());
        if decision == memory::ChargeDecision::ExactCheck {
            self.check_retained(scopes, span)?;
        }
        Ok(())
    }

    /// Deterministic `wait`: advance the virtual clock,
    /// firing due timers in deadline/registration order.
    /// A handler that itself waits advances the clock
    /// further; the outer wait then finishes at whichever
    /// time is later. Firing counts against the statement
    /// fuel so `every(milliseconds(1))` plus a huge wait
    /// stops with a diagnostic instead of hanging.
    fn virtual_wait(&mut self, millis: u64, span: Span) -> Result<(), Diagnostic> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(Diagnostic::new(
                codes::TASK_MISUSE,
                "this task was stopped",
                span,
            ));
        }
        let target = {
            let state = self
                .scheduler
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            state.now_ms.saturating_add(millis)
        };
        loop {
            let due = {
                let mut state = self
                    .scheduler
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                state
                    .timers
                    .retain(|timer| !timer.cancel.load(Ordering::SeqCst));
                let next = state
                    .timers
                    .iter()
                    .enumerate()
                    .filter(|(_, timer)| timer.deadline_ms <= target)
                    .min_by_key(|(_, timer)| (timer.deadline_ms, timer.sequence))
                    .map(|(index, _)| index);
                match next {
                    Some(index) => {
                        let timer = state.timers.remove(index);
                        state.now_ms = state.now_ms.max(timer.deadline_ms);
                        Some(timer)
                    }
                    None => {
                        state.now_ms = state.now_ms.max(target);
                        None
                    }
                }
            };
            let Some(timer) = due else { break };
            let fuel = FUEL.with(|f| {
                let n = f.get() + 1;
                f.set(n);
                n
            });
            if fuel > self.limits.fuel {
                return Err(Diagnostic::new(
                    codes::LOOP_LIMIT,
                    "this program ran too long and was stopped",
                    span,
                ));
            }
            let mut handler = Interpreter {
                globals: timer.globals.clone(),
                functions: timer.functions.clone(),
                depth: 0,
                cancel: timer.cancel.clone(),
                tasks: Vec::new(),
                scope: self.scope,
                scheduler: self.scheduler.clone(),
                budget: self.budget.clone(),
                retained: self.retained.clone(),
                limits: self.limits,
            };
            let mut handler_scopes = timer.captured.clone();
            let fired = handler.execute_block(&timer.body, &mut handler_scopes, &timer.host);
            // A faulting handler ends its subscription, as
            // in real mode; a stopped one does not repeat.
            if fired.is_ok() {
                if let Some(period) = timer.period_ms {
                    if !timer.cancel.load(Ordering::SeqCst) {
                        let mut timer = timer;
                        timer.deadline_ms = timer.deadline_ms.saturating_add(period);
                        self.scheduler
                            .state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .timers
                            .push(timer);
                    }
                }
            }
            if self.cancel.load(Ordering::SeqCst) {
                return Err(Diagnostic::new(
                    codes::TASK_MISUSE,
                    "this task was stopped",
                    span,
                ));
            }
        }
        Ok(())
    }

    /// Run the oldest queued deterministic task, if any.
    /// Returns whether one ran.
    fn pump_pending_task(&mut self) -> bool {
        let pending = {
            let mut state = self
                .scheduler
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            state.pending.pop_front()
        };
        let Some(pending) = pending else { return false };
        let result = if pending.cancel.load(Ordering::SeqCst) {
            Err(Diagnostic::new(
                codes::TASK_MISUSE,
                "this task was stopped",
                pending.span,
            ))
        } else {
            let mut task = Interpreter {
                globals: pending.globals.clone(),
                functions: pending.functions.clone(),
                depth: 0,
                cancel: pending.cancel.clone(),
                tasks: Vec::new(),
                scope: self.scope,
                scheduler: self.scheduler.clone(),
                budget: self.budget.clone(),
                retained: self.retained.clone(),
                limits: self.limits,
            };
            task.call_function(
                &pending.name,
                pending.args.clone(),
                pending.span,
                &pending.host,
            )
        };
        let _ = pending.sender.send(result);
        true
    }

    /// Execute a function/closure body: the final expression
    /// is the result, and a final if/else whose branches end
    /// in expressions is too (checker-accepted shape; 1.11.0
    /// fix — it silently gave Unit, Wordfall's letter became
    /// ()). Mirrors rt_exec_body in tools/runtime.tc.
    fn exec_body_tail(
        &mut self,
        body: &[Stmt],
        scopes: &mut Scopes,
        host: &SharedHost<'e>,
    ) -> Result<Value, Diagnostic> {
        let last = body.len().saturating_sub(1);
        for (index, statement) in body.iter().enumerate() {
            if index == last {
                match statement {
                    Stmt::Expression(expr) => {
                        return match self.evaluate(expr, scopes, host) {
                            Ok(value) => Ok(value),
                            Err(EvalError::Return(value)) => Ok(value),
                            Err(EvalError::Diagnostic(diagnostic)) => Err(diagnostic),
                        };
                    }
                    Stmt::If {
                        condition,
                        then_block,
                        else_block,
                    } => {
                        let condition = match self.evaluate(condition, scopes, host) {
                            Ok(value) => value,
                            Err(EvalError::Return(value)) => return Ok(value),
                            Err(EvalError::Diagnostic(diagnostic)) => return Err(diagnostic),
                        };
                        let branch = if matches!(condition, Value::Bool(true)) {
                            Some(then_block)
                        } else {
                            else_block.as_ref()
                        };
                        return match branch {
                            Some(branch) => {
                                scopes.push(FastMap::default());
                                let result = self.exec_body_tail(branch, scopes, host);
                                scopes.pop();
                                result
                            }
                            None => Ok(Value::Unit),
                        };
                    }
                    _ => {}
                }
            }
            match self.execute_statement(statement, scopes, host, false) {
                Ok(Flow::Return(value)) => return Ok(value),
                Ok(_) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Value::Unit)
    }

    fn call_closure(
        &mut self,
        closure: &Value,
        args: Vec<Value>,
        span: Span,
        host: &SharedHost<'e>,
    ) -> Result<Value, Diagnostic> {
        let Value::Closure {
            params,
            return_type,
            body,
            captured,
        } = closure
        else {
            return Err(type_error(span));
        };
        if self.depth >= self.limits.call_depth {
            return Err(Diagnostic::new(
                codes::CALL_DEPTH_LIMIT,
                "called too many times deep and was stopped",
                span,
            ));
        }
        let mut scopes = captured.clone();
        let mut local: FastMap<String, Value> = FastMap::default();
        for (param, value) in params.iter().zip(args) {
            local.insert(param.name.clone(), promote(value, param.ty.clone()));
        }
        scopes.push(local);
        self.depth += 1;
        let result = self.exec_body_tail(body, &mut scopes, host);
        self.depth -= 1;
        result.map(|value| promote(value, return_type.clone()))
    }
    fn call_function(
        &mut self,
        name: &str,
        args: Vec<Value>,
        span: Span,
        host: &SharedHost<'e>,
    ) -> Result<Value, Diagnostic> {
        if self.depth >= self.limits.call_depth {
            return Err(Diagnostic::new(
                codes::CALL_DEPTH_LIMIT,
                format!(
                    "`{name}` called itself too many times (more than {} deep) and was stopped — check that the recursion can finish",
                    self.limits.call_depth
                ),
                span,
            ));
        }
        // Borrow the definition through its Arc instead of
        // cloning params and the whole body on every call:
        // call-heavy programs (the TangoCode front end
        // parsing itself) spent a large share of their time
        // copying statement trees that never change.
        let def = match self.functions.get(name) {
            Some(def) => def.clone(),
            None => {
                return Err(Diagnostic::new(
                    codes::UNKNOWN_NAME,
                    format!("I don't know `{name}` yet"),
                    span,
                ));
            }
        };
        let mut local: FastMap<String, Value> = FastMap::default();
        for (param, value) in def.params.iter().zip(args) {
            local.insert(param.name.clone(), promote(value, param.ty.clone()));
        }
        let mut scopes: Scopes = vec![local];
        self.depth += 1;
        let result = self.exec_body_tail(&def.body, &mut scopes, host);
        self.depth -= 1;
        result.map(|value| promote(value, def.return_type.clone()))
    }
}

/// Int promotes to Decimal exactly where Decimal is expected.
fn promote(value: Value, expected: TypeName) -> Value {
    match (value, expected) {
        (Value::Integer(int), TypeName::Decimal) => Value::Decimal(Decimal::from_int(int)),
        (Value::Success(inner), TypeName::Result(ok, _)) => {
            Value::Success(Box::new(promote(*inner, *ok)))
        }
        (Value::Failure(inner), TypeName::Result(_, err)) => {
            Value::Failure(Box::new(promote(*inner, *err)))
        }
        (Value::Some(inner), TypeName::Option(inner_ty)) => {
            Value::Some(Box::new(promote(*inner, *inner_ty)))
        }
        (value, _) => value,
    }
}

impl<'s, 'e> Interpreter<'s, 'e> {
    fn execute_block(
        &mut self,
        statements: &[Stmt],
        scopes: &mut Scopes,
        host: &SharedHost<'e>,
    ) -> Result<Flow, Diagnostic> {
        scopes.push(FastMap::default());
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
        statement: &Stmt,
        scopes: &mut Scopes,
        host: &SharedHost<'e>,
        top_level: bool,
    ) -> Result<Flow, Diagnostic> {
        let fuel = FUEL.with(|f| {
            let n = f.get() + 1;
            f.set(n);
            n
        });
        if fuel > self.limits.fuel {
            return Err(Diagnostic::new(
                codes::LOOP_LIMIT,
                "this program ran too long and was stopped",
                statement.span(),
            ));
        }
        // Relaxed: a stop flag, checked every statement;
        // seeing it a few statements late is harmless.
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Diagnostic::new(
                codes::TASK_MISUSE,
                "this task was stopped",
                statement.span(),
            ));
        }
        note_progress(fuel);
        match statement {
            Stmt::Define {
                name,
                annotation,
                value,
                ..
            }
            | Stmt::Change {
                name,
                annotation,
                value,
                ..
            } => {
                let value = match self.evaluate(value, scopes, host) {
                    Ok(value) => value,
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(diagnostic)) => return Err(diagnostic),
                };
                let value = match annotation {
                    Some(ty) => promote(value, ty.clone()),
                    None => value,
                };
                let large = value.clone();
                if top_level {
                    self.globals
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(name.clone(), value);
                } else {
                    scopes
                        .last_mut()
                        .expect("a scope exists")
                        .insert(name.clone(), value);
                }
                self.check_if_large(&large, scopes, statement.span())?;
                Ok(Flow::Normal)
            }
            Stmt::Assign {
                name,
                name_span,
                value,
            } => {
                // Fast path: `items = append(items, x)` where nothing
                // else shares the list — grow it in place instead of
                // copying every time (benchmark fix, 0.23.0).
                if let Expr::Call {
                    name: call_name,
                    args,
                    ..
                } = value
                {
                    if call_name == "append" && args.len() == 2 {
                        if let Expr::Name { name: arg_name, .. } = &args[0] {
                            if arg_name == name {
                                let item = match self.evaluate(&args[1], scopes, host) {
                                    Ok(item) => item,
                                    Err(EvalError::Return(value)) => {
                                        return Ok(Flow::Return(value))
                                    }
                                    Err(EvalError::Diagnostic(diagnostic)) => {
                                        return Err(diagnostic)
                                    }
                                };
                                let mut done = false;
                                for inner in scopes.iter_mut().rev() {
                                    if let Some(Value::List(list)) = inner.get_mut(name) {
                                        if list.len() >= limits().list_items {
                                            return Err(memory_limit(*name_span, "list"));
                                        }
                                        if let Some(vec) = Arc::get_mut(list) {
                                            vec.push(item.clone());
                                            done = true;
                                        }
                                        break;
                                    }
                                }
                                if !done {
                                    let mut globals =
                                        self.globals.lock().unwrap_or_else(|e| e.into_inner());
                                    if let Some(Value::List(list)) = globals.get_mut(name) {
                                        if list.len() >= limits().list_items {
                                            return Err(memory_limit(*name_span, "list"));
                                        }
                                        if let Some(vec) = Arc::get_mut(list) {
                                            vec.push(item.clone());
                                            done = true;
                                        }
                                    }
                                }
                                if done {
                                    self.check_if_large(&item, scopes, *name_span)?;
                                    return Ok(Flow::Normal);
                                }
                                // Shared with an alias: fall through to
                                // the copying path so aliases never change.
                            }
                        }
                    }
                }
                let value = match self.evaluate(value, scopes, host) {
                    Ok(value) => value,
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(diagnostic)) => return Err(diagnostic),
                };
                let mut assigned = false;
                for inner in scopes.iter_mut().rev() {
                    if let Some(existing) = inner.get(name) {
                        let value = if matches!(existing, Value::Decimal(_)) {
                            promote(value.clone(), TypeName::Decimal)
                        } else {
                            value.clone()
                        };
                        inner.insert(name.clone(), value);
                        assigned = true;
                        break;
                    }
                }
                if !assigned {
                    let existing = self
                        .globals
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(name)
                        .cloned();
                    if let Some(existing) = existing {
                        let value = if matches!(existing, Value::Decimal(_)) {
                            promote(value.clone(), TypeName::Decimal)
                        } else {
                            value.clone()
                        };
                        self.globals
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(name.clone(), value);
                    }
                }
                self.check_if_large(&value, scopes, *name_span)?;
                Ok(Flow::Normal)
            }
            Stmt::FieldAssign {
                name, field, value, ..
            } => {
                let new_value = match self.evaluate(value, scopes, host) {
                    Ok(value) => value,
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(d)) => return Err(d),
                };
                let mut done = false;
                for inner in scopes.iter_mut().rev() {
                    if let Some(Value::Record(_, fields)) = inner.get_mut(name) {
                        if let Some((_, slot)) = fields.iter_mut().find(|(n, _)| n == field) {
                            *slot = new_value.clone();
                        }
                        done = true;
                        break;
                    }
                }
                if !done {
                    let mut globals = self.globals.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(Value::Record(_, fields)) = globals.get_mut(name) {
                        if let Some((_, slot)) = fields.iter_mut().find(|(n, _)| n == field) {
                            *slot = new_value.clone();
                        }
                    }
                }
                self.check_if_large(&new_value, scopes, statement.span())?;
                Ok(Flow::Normal)
            }
            Stmt::IndexAssign {
                name,
                name_span,
                index,
                value,
            } => {
                let at = match self.evaluate(index, scopes, host) {
                    Ok(Value::Integer(at)) => at,
                    Ok(_) => return Err(type_error(*name_span)),
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(d)) => return Err(d),
                };
                let new_value = match self.evaluate(value, scopes, host) {
                    Ok(value) => value,
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(d)) => return Err(d),
                };
                let mut done = false;
                for inner in scopes.iter_mut().rev() {
                    if let Some(Value::List(list)) = inner.get_mut(name) {
                        if at < 0 || at as usize >= list.len() {
                            return Err(Diagnostic::new(codes::INDEX_OUT_OF_BOUNDS,
                                format!("index {at} is outside this list of {} item(s) — indexes start at 0", list.len()), *name_span));
                        }
                        Arc::make_mut(list)[at as usize] = new_value.clone();
                        done = true;
                        break;
                    }
                }
                if !done {
                    let mut globals = self.globals.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(Value::List(list)) = globals.get_mut(name) {
                        if at < 0 || at as usize >= list.len() {
                            return Err(Diagnostic::new(codes::INDEX_OUT_OF_BOUNDS,
                                format!("index {at} is outside this list of {} item(s) — indexes start at 0", list.len()), *name_span));
                        }
                        Arc::make_mut(list)[at as usize] = new_value.clone();
                    }
                }
                self.check_if_large(&new_value, scopes, *name_span)?;
                Ok(Flow::Normal)
            }
            Stmt::Expression(expr) => match self.evaluate(expr, scopes, host) {
                Ok(_) => Ok(Flow::Normal),
                Err(EvalError::Return(value)) => Ok(Flow::Return(value)),
                Err(EvalError::Diagnostic(diagnostic)) => Err(diagnostic),
            },
            Stmt::Function { .. } => Ok(Flow::Normal), // pre-collected
            Stmt::ForEach {
                name,
                iterable,
                body,
                span,
                ..
            } => {
                let iterable = match self.evaluate(iterable, scopes, host) {
                    Ok(value) => value,
                    Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                    Err(EvalError::Diagnostic(diagnostic)) => return Err(diagnostic),
                };
                let Value::List(items) = iterable else {
                    return Err(type_error(*span));
                };
                for item in items.iter().cloned() {
                    scopes.push([(name.clone(), item)].into_iter().collect());
                    let result = self.execute_block(body, scopes, host);
                    scopes.pop();
                    match result? {
                        Flow::Normal | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::RecordDecl { .. } | Stmt::Use { .. } | Stmt::Allow { .. } => Ok(Flow::Normal),
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(expr) => match self.evaluate(expr, scopes, host) {
                        Ok(value) => value,
                        Err(EvalError::Return(value)) => return Ok(Flow::Return(value)),
                        Err(EvalError::Diagnostic(diagnostic)) => return Err(diagnostic),
                    },
                    None => Value::Unit,
                };
                Ok(Flow::Return(value))
            }
            Stmt::If {
                condition,
                then_block,
                else_block,
            } => {
                if matches!(
                    self.evaluate(condition, scopes, host)
                        .map_err(|e| match e {
                            EvalError::Diagnostic(d) => d,
                            EvalError::Return(_) => type_error(condition.span()),
                        })?,
                    Value::Bool(true)
                ) {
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
                while matches!(
                    self.evaluate(condition, scopes, host)
                        .map_err(|e| match e {
                            EvalError::Diagnostic(d) => d,
                            EvalError::Return(_) => type_error(condition.span()),
                        })?,
                    Value::Bool(true)
                ) {
                    iterations += 1;
                    if iterations > self.limits.loop_iterations {
                        return Err(Diagnostic::new(
                            codes::LOOP_LIMIT,
                            format!(
                                "this loop ran more than {} times and was stopped — \
                             check that its condition can become false, or add `break`",
                                self.limits.loop_iterations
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
    fn evaluate<'x>(
        &mut self,
        expr: &'x Expr,
        scopes: &mut Scopes,
        host: &SharedHost<'e>,
    ) -> Result<Value, EvalError> {
        enum Work<'x> {
            Visit(&'x Expr),
            Binary(BinaryOp, Span),
            Unary(UnaryOp, Span),
            /// Short-circuit decision for `and`/`or`: the left value
            /// is on the stack; visit the right side only if needed.
            Logic(BinaryOp, &'x Expr, Span),
            Show,
            Success,
            Failure,
            SomeValue,
            Try(Span),
            Convert(&'x str, Span),
            Builtin(&'x str, usize, Span),
            Call(&'x str, usize, Span),
        }

        let mut stack = vec![Work::Visit(expr)];
        let mut values: Vec<Value> = Vec::new();
        while let Some(work) = stack.pop() {
            match work {
                Work::Visit(Expr::Integer { value, .. }) => values.push(Value::Integer(*value)),
                Work::Visit(Expr::Decimal {
                    coefficient, scale, ..
                }) => values.push(Value::Decimal(Decimal::new(*coefficient, *scale))),
                Work::Visit(Expr::Text { value, .. }) => {
                    values.push(Value::Text(std::sync::Arc::from(value.as_str())))
                }
                Work::Visit(Expr::Bool { value, .. }) => values.push(Value::Bool(*value)),
                Work::Visit(Expr::Name { name, span }) => match self.lookup(name, scopes) {
                    Some(value) => values.push(value),
                    None if name == "pi" => values.push(Value::Float(std::f64::consts::PI)),
                    None if name == "e" => values.push(Value::Float(std::f64::consts::E)),
                    None => {
                        return Err(Diagnostic::new(
                            codes::UNKNOWN_NAME,
                            format!("I don't know `{name}` yet"),
                            *span,
                        )
                        .into());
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
                Work::Visit(Expr::Success { value, .. }) => {
                    stack.push(Work::Success);
                    stack.push(Work::Visit(value));
                }
                Work::Visit(Expr::Failure { value, .. }) => {
                    stack.push(Work::Failure);
                    stack.push(Work::Visit(value));
                }
                Work::Visit(Expr::Some { value, .. }) => {
                    stack.push(Work::SomeValue);
                    stack.push(Work::Visit(value));
                }
                Work::Visit(Expr::None { .. }) => values.push(Value::None),
                Work::Visit(Expr::Try { value, span }) => {
                    stack.push(Work::Try(*span));
                    stack.push(Work::Visit(value));
                }
                Work::Visit(Expr::Match {
                    value, branches, ..
                }) => {
                    let matched = self.evaluate(value, scopes, host)?;
                    let mut chosen = None;
                    for branch in branches {
                        let bindings: Vec<(String, Value)> = match (&branch.pattern, &matched) {
                            (Pattern::Success(name, _), Value::Success(inner)) => {
                                vec![(name.clone(), (**inner).clone())]
                            }
                            (Pattern::Failure(name, _), Value::Failure(inner)) => {
                                vec![(name.clone(), (**inner).clone())]
                            }
                            (Pattern::Some(name, _), Value::Some(inner)) => {
                                vec![(name.clone(), (**inner).clone())]
                            }
                            (Pattern::None(_), Value::None) => Vec::new(),
                            (
                                Pattern::Record {
                                    name: pattern_name,
                                    fields: pattern_fields,
                                    ..
                                },
                                Value::Record(record_name, record_fields),
                            ) if pattern_name == record_name => pattern_fields
                                .iter()
                                .filter_map(|(field, binding)| {
                                    record_fields
                                        .iter()
                                        .find(|(n, _)| n == field)
                                        .map(|(_, v)| (binding.clone(), v.clone()))
                                })
                                .collect(),
                            (Pattern::Wildcard(_), _) => Vec::new(),
                            _ => continue,
                        };
                        chosen = Some((branch, bindings));
                        break;
                    }
                    let Some((branch, bindings)) = chosen else {
                        return Err(type_error(value.span()).into());
                    };
                    let mut frame = FastMap::default();
                    for (name, inner) in bindings {
                        frame.insert(name, inner);
                    }
                    scopes.push(frame);
                    let result = match &branch.body {
                        MatchBody::Expression(body) => self.evaluate(body, scopes, host),
                        MatchBody::Block(statements) => {
                            match self.execute_block(statements, scopes, host) {
                                Ok(Flow::Return(value)) => Err(EvalError::Return(value)),
                                Ok(_) => Ok(Value::Unit),
                                Err(diagnostic) => Err(diagnostic.into()),
                            }
                        }
                    };
                    scopes.pop();
                    values.push(result?);
                }
                Work::Visit(Expr::Closure {
                    params,
                    return_type,
                    body,
                    ..
                }) => {
                    values.push(Value::Closure {
                        params: params.clone(),
                        return_type: return_type.clone(),
                        body: body.clone(),
                        captured: scopes.clone(),
                    });
                }
                Work::Visit(Expr::When { source, body, span }) => {
                    let Expr::Call { name, args, .. } = &**source else {
                        return Err(type_error(*span).into());
                    };
                    let repeat = name == "every";
                    let millis = match self.evaluate(&args[0], scopes, host)? {
                        Value::Duration(ms) => ms,
                        _ => return Err(type_error(*span).into()),
                    };
                    let task = Arc::new(TaskState {
                        name: "when".to_string(),
                        args: Mutex::new(None),
                        started: AtomicBool::new(true),
                        stopped: AtomicBool::new(false),
                        awaited: AtomicBool::new(false),
                        cancel: Arc::new(AtomicBool::new(false)),
                        receiver: Mutex::new(None),
                    });
                    self.tasks.push(task.clone());
                    let globals = self.globals.clone();
                    let functions = self.functions.clone();
                    let host2 = host.clone();
                    let cancel = task.cancel.clone();
                    let scope = self.scope;
                    let body = body.clone();
                    let captured = scopes.clone();
                    if self.scheduler.deterministic {
                        let mut state = self
                            .scheduler
                            .state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let sequence = state.next_sequence;
                        state.next_sequence += 1;
                        let deadline_ms = state.now_ms.saturating_add(millis);
                        state.timers.push(Timer {
                            deadline_ms,
                            // A zero period would fire forever
                            // at one virtual instant; 1ms is
                            // the deterministic floor.
                            period_ms: repeat.then(|| millis.max(1)),
                            sequence,
                            body,
                            captured,
                            globals,
                            functions,
                            host: host2,
                            cancel,
                        });
                        values.push(Value::Task(task));
                        continue;
                    }
                    let scheduler = self.scheduler.clone();
                    let budget = self.budget.clone();
                    let retained = self.retained.clone();
                    let caps = self.limits;
                    scope.spawn(move || {
                        let _caps_guard = install_limits(caps);
                        loop {
                            let mut waited = 0u64;
                            while waited < millis {
                                if cancel.load(Ordering::SeqCst) {
                                    return;
                                }
                                let step = (millis - waited).min(5);
                                std::thread::sleep(std::time::Duration::from_millis(step));
                                waited += step;
                            }
                            if cancel.load(Ordering::SeqCst) {
                                return;
                            }
                            let mut interpreter = Interpreter {
                                globals: globals.clone(),
                                functions: functions.clone(),
                                depth: 0,
                                cancel: cancel.clone(),
                                tasks: Vec::new(),
                                scope,
                                scheduler: scheduler.clone(),
                                budget: budget.clone(),
                                retained: retained.clone(),
                                limits: caps,
                            };
                            let mut handler_scopes = captured.clone();
                            if interpreter
                                .execute_block(&body, &mut handler_scopes, &host2)
                                .is_err()
                            {
                                return;
                            }
                            if !repeat {
                                return;
                            }
                        }
                    });
                    values.push(Value::Task(task));
                }
                Work::Visit(Expr::Prepare { value, span }) => {
                    let Expr::Call { name, args, .. } = &**value else {
                        return Err(Diagnostic::new(
                            codes::TASK_MISUSE,
                            "`prepare` takes a function call",
                            *span,
                        )
                        .into());
                    };
                    let mut evaluated = Vec::new();
                    for arg in args {
                        evaluated.push(self.evaluate(arg, scopes, host)?);
                    }
                    let task = Arc::new(TaskState {
                        name: name.clone(),
                        args: Mutex::new(Some(evaluated)),
                        started: AtomicBool::new(false),
                        stopped: AtomicBool::new(false),
                        awaited: AtomicBool::new(false),
                        cancel: Arc::new(AtomicBool::new(false)),
                        receiver: Mutex::new(None),
                    });
                    self.tasks.push(task.clone());
                    values.push(Value::Task(task));
                }
                Work::Visit(Expr::Start { value, span }) => {
                    let task = match self.evaluate(value, scopes, host)? {
                        Value::Task(task) => task,
                        _ => return Err(type_error(*span).into()),
                    };
                    if task.started.swap(true, Ordering::SeqCst) {
                        return Err(Diagnostic::new(
                            codes::TASK_MISUSE,
                            "this task was already started",
                            *span,
                        )
                        .into());
                    }
                    let (sender, receiver) = mpsc::channel();
                    *task.receiver.lock().unwrap_or_else(|e| e.into_inner()) = Some(receiver);
                    if task.stopped.load(Ordering::SeqCst) {
                        let _ = sender.send(Err(Diagnostic::new(
                            codes::TASK_MISUSE,
                            "this task was stopped",
                            *span,
                        )));
                    } else {
                        let args = task
                            .args
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .take()
                            .unwrap_or_default();
                        let name = task.name.clone();
                        let globals = self.globals.clone();
                        let functions = self.functions.clone();
                        let host = host.clone();
                        let cancel = task.cancel.clone();
                        let scope = self.scope;
                        let span = *span;
                        if self.scheduler.deterministic {
                            self.scheduler
                                .state
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .pending
                                .push_back(PendingTask {
                                    name,
                                    args,
                                    span,
                                    sender,
                                    globals,
                                    functions,
                                    host,
                                    cancel,
                                });
                        } else {
                            let scheduler = self.scheduler.clone();
                            let budget = self.budget.clone();
                            let retained = self.retained.clone();
                            let caps = self.limits;
                            scope.spawn(move || {
                                let _caps_guard = install_limits(caps);
                                let mut interpreter = Interpreter {
                                    globals,
                                    functions,
                                    depth: 0,
                                    cancel,
                                    tasks: Vec::new(),
                                    scope,
                                    scheduler,
                                    budget,
                                    retained,
                                    limits: caps,
                                };
                                let result = interpreter.call_function(&name, args, span, &host);
                                let _ = sender.send(result);
                            });
                        }
                    }
                    values.push(Value::Unit);
                }
                Work::Visit(Expr::Stop { value, span }) => {
                    match self.evaluate(value, scopes, host)? {
                        Value::Task(task) => {
                            task.cancel.store(true, Ordering::SeqCst);
                            task.stopped.store(true, Ordering::SeqCst);
                        }
                        _ => return Err(type_error(*span).into()),
                    }
                    values.push(Value::Unit);
                }
                Work::Visit(Expr::Await { value, span }) => {
                    let task = match self.evaluate(value, scopes, host)? {
                        Value::Task(task) => task,
                        _ => return Err(type_error(*span).into()),
                    };
                    let failure = |message: &str| {
                        Value::Failure(Box::new(Value::Text(std::sync::Arc::from(message))))
                    };
                    if task.awaited.swap(true, Ordering::SeqCst) {
                        values.push(failure(
                            "this task's result was already taken — a task can be awaited once",
                        ));
                    } else if !task.started.load(Ordering::SeqCst) {
                        values.push(failure(
                            "this task was never started — use `start` before `await`",
                        ));
                    } else {
                        let receiver = task
                            .receiver
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .take();
                        let received = if self.scheduler.deterministic {
                            // Pump queued tasks in start order
                            // until this task's result is
                            // ready; an empty queue with no
                            // result means it ended without
                            // one, never a block.
                            let mut received = None;
                            if let Some(receiver) = receiver {
                                loop {
                                    match receiver.try_recv() {
                                        Ok(result) => {
                                            received = Some(result);
                                            break;
                                        }
                                        Err(mpsc::TryRecvError::Empty) => {
                                            if !self.pump_pending_task() {
                                                break;
                                            }
                                        }
                                        Err(mpsc::TryRecvError::Disconnected) => break,
                                    }
                                }
                            }
                            received
                        } else {
                            receiver.and_then(|r| r.recv().ok())
                        };
                        match received {
                            Some(Ok(value)) => values.push(Value::Success(Box::new(value))),
                            Some(Err(diagnostic)) if task.stopped.load(Ordering::SeqCst) => {
                                values.push(failure("this task was stopped"));
                                let _ = diagnostic;
                            }
                            Some(Err(diagnostic)) => values.push(failure(&diagnostic.message)),
                            None => values.push(failure("this task ended without a result")),
                        }
                    }
                }
                Work::Visit(Expr::Interpolated { parts, span }) => {
                    let mut out = String::new();
                    for part in parts {
                        match part {
                            tango_syntax::TextPart::Literal(text) => out.push_str(text),
                            tango_syntax::TextPart::Value(value) => {
                                out.push_str(&self.evaluate(value, scopes, host)?.to_string());
                            }
                        }
                        if out.len() > limits().text_bytes {
                            return Err(memory_limit(*span, "text").into());
                        }
                    }
                    values.push(Value::Text(std::sync::Arc::from(out)));
                }
                Work::Visit(Expr::Map { entries, .. }) => {
                    let mut values_entries: Vec<(Value, Value)> = Vec::new();
                    for (key, value) in entries {
                        let key = self.evaluate(key, scopes, host)?;
                        let value = self.evaluate(value, scopes, host)?;
                        if let Some(existing) = values_entries.iter_mut().find(|(k, _)| *k == key) {
                            existing.1 = value;
                        } else {
                            values_entries.push((key, value));
                        }
                    }
                    values.push(Value::Map(values_entries));
                }
                Work::Visit(Expr::List { items, .. }) => {
                    let mut values_list = Vec::new();
                    for item in items {
                        values_list.push(self.evaluate(item, scopes, host)?);
                    }
                    values.push(Value::List(Arc::new(values_list)));
                }
                Work::Visit(Expr::Index {
                    target,
                    index,
                    span,
                }) => {
                    let target = self.evaluate(target, scopes, host)?;
                    let index = self.evaluate(index, scopes, host)?;
                    match (target, index) {
                        (Value::List(items), Value::Integer(at)) => {
                            if at < 0 || at as usize >= items.len() {
                                return Err(Diagnostic::new(
                                    codes::INDEX_OUT_OF_BOUNDS,
                                    format!(
                                        "index {at} is outside this list of {} item(s) — indexes start at 0",
                                        items.len()
                                    ),
                                    *span,
                                )
                                .into());
                            }
                            values.push(items[at as usize].clone());
                        }
                        (Value::Map(entries), key) => {
                            match entries.iter().find(|(k, _)| *k == key) {
                                Some((_, value)) => {
                                    values.push(Value::Success(Box::new(value.clone())))
                                }
                                None => values.push(Value::Failure(Box::new(Value::Text(
                                    std::sync::Arc::from(format!("no entry for {key} in this map")),
                                )))),
                            }
                        }
                        _ => return Err(type_error(*span).into()),
                    }
                }
                Work::Visit(Expr::Property {
                    target,
                    field,
                    span,
                }) => {
                    // Namespaced module constant (helpers.limit):
                    // merged define, not a record field. A local
                    // binding with the namespace name shadows it.
                    if let Expr::Name {
                        name: namespace, ..
                    } = target.as_ref()
                    {
                        let qualified = format!("{namespace}.{field}");
                        let shadowed = scopes.iter().any(|s| s.contains_key(namespace));
                        if !shadowed {
                            if let Some(value) = self.lookup(&qualified, scopes) {
                                values.push(value);
                                continue;
                            }
                        }
                    }
                    let target = self.evaluate(target, scopes, host)?;
                    match target {
                        Value::Record(_, fields) => {
                            match fields.iter().find(|(name, _)| name == field) {
                                Some((_, value)) => values.push(value.clone()),
                                None => return Err(type_error(*span).into()),
                            }
                        }
                        _ => return Err(type_error(*span).into()),
                    }
                }
                Work::Visit(Expr::RecordValue { name, fields, .. }) => {
                    let mut values_fields = Vec::new();
                    for (field, value) in fields {
                        values_fields.push((field.clone(), self.evaluate(value, scopes, host)?));
                    }
                    values.push(Value::Record(name.clone(), values_fields));
                }
                Work::Visit(Expr::Call { name, args, span }) => {
                    if name == "show" && args.len() == 1 {
                        stack.push(Work::Show);
                        stack.push(Work::Visit(&args[0]));
                    } else if is_builtin(name) && !self.functions.contains_key(name) {
                        stack.push(Work::Builtin(name, args.len(), *span));
                        for arg in args.iter().rev() {
                            stack.push(Work::Visit(arg));
                        }
                    } else if matches!(name.as_str(), "Int" | "Decimal" | "Float64")
                        && args.len() == 1
                        && !self.functions.contains_key(name)
                    {
                        stack.push(Work::Convert(name, *span));
                        stack.push(Work::Visit(&args[0]));
                    } else {
                        stack.push(Work::Call(name, args.len(), *span));
                        for arg in args.iter().rev() {
                            stack.push(Work::Visit(arg));
                        }
                    }
                }
                Work::Success => {
                    let value = values.pop().expect("success value evaluated");
                    values.push(Value::Success(Box::new(value)));
                }
                Work::Failure => {
                    let value = values.pop().expect("failure value evaluated");
                    values.push(Value::Failure(Box::new(value)));
                }
                Work::SomeValue => {
                    let value = values.pop().expect("some value evaluated");
                    values.push(Value::Some(Box::new(value)));
                }
                Work::Try(span) => {
                    let value = values.pop().expect("try value evaluated");
                    match value {
                        Value::Success(inner) => values.push(*inner),
                        Value::Failure(_) => return Err(EvalError::Return(value)),
                        _ => return Err(type_error(span).into()),
                    }
                }
                Work::Builtin(name, arg_count, span) => {
                    let args: Vec<Value> = values.split_off(values.len() - arg_count);
                    if name == "wait" && self.scheduler.deterministic {
                        let Value::Duration(millis) = args[0] else {
                            return Err(type_error(span).into());
                        };
                        self.virtual_wait(millis, span)?;
                        values.push(Value::Unit);
                    } else {
                        values.push(builtin(name, args, span, host, &self.cancel)?);
                    }
                }
                Work::Convert(name, span) => {
                    let value = values.pop().expect("converted value evaluated");
                    values.push(convert(name, value, span)?);
                }
                Work::Call(name, arg_count, span) => {
                    let args: Vec<Value> = values.split_off(values.len() - arg_count);
                    let value = if (name == "filter" || name == "map") && args.len() == 2 {
                        let (Value::List(items), closure) = (args[0].clone(), args[1].clone())
                        else {
                            return Err(type_error(span).into());
                        };
                        let mut out = Vec::new();
                        for item in items.iter().cloned() {
                            let result =
                                self.call_closure(&closure, vec![item.clone()], span, host)?;
                            if name == "map" {
                                out.push(result);
                            } else if result == Value::Bool(true) {
                                out.push(item);
                            }
                        }
                        Value::List(Arc::new(out))
                    } else if let Some(closure) = scopes
                        .iter()
                        .rev()
                        .find_map(|inner| inner.get(name))
                        .cloned()
                        .or_else(|| {
                            self.globals
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .get(name)
                                .cloned()
                        })
                        .filter(|v| matches!(v, Value::Closure { .. }))
                    {
                        self.call_closure(&closure, args, span, host)?
                    } else {
                        self.call_function(name, args, span, host)?
                    };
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
                            None => return Err(overflow(span).into()),
                        },
                        (UnaryOp::Negate, Value::Decimal(value)) => values.push(Value::Decimal(
                            Decimal::new(-value.coefficient, value.scale),
                        )),
                        (UnaryOp::Negate, Value::Float(value)) => values.push(Value::Float(-value)),
                        (UnaryOp::Not, Value::Bool(value)) => values.push(Value::Bool(!value)),
                        _ => return Err(type_error(span).into()),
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
                        _ => return Err(type_error(span).into()),
                    }
                }
                Work::Show => {
                    let value = values.pop().expect("shown value evaluated");
                    host.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .print_line(&value.to_string());
                    values.push(Value::Unit);
                }
            }
        }
        Ok(values.pop().expect("one value remains"))
    }
}

fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "power"
            | "square_root"
            | "log10"
            | "ln"
            | "exp"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "round"
            | "floor"
            | "absolute"
            | "degrees"
            | "radians"
            | "in_degrees"
            | "in_radians"
            | "percent"
            | "ask"
            | "parse_decimal"
            | "text"
            | "length"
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
            | "split"
            | "join"
            | "trim"
            | "upper"
            | "lower"
            | "starts_with"
            | "ends_with"
            | "parse_int"
            | "wait"
            | "seconds"
            | "milliseconds"
            | "read_file"
            | "write_file"
            | "append_file"
            | "file_exists"
    )
}

fn as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Float(v) => Some(*v),
        Value::Integer(v) => Some(*v as f64),
        Value::Decimal(v) => Some(v.to_f64()),
        _ => None,
    }
}

fn success_float(value: f64, problem: &str) -> Value {
    if value.is_finite() {
        Value::Success(Box::new(Value::Float(value)))
    } else {
        Value::Failure(Box::new(Value::Text(std::sync::Arc::from(problem))))
    }
}

fn builtin<'e>(
    name: &str,
    args: Vec<Value>,
    span: Span,
    host: &SharedHost<'e>,
    cancel: &Arc<AtomicBool>,
) -> Result<Value, Diagnostic> {
    let float = |index: usize| as_float(&args[index]).unwrap_or(f64::NAN);
    let failure =
        |message: &str| Value::Failure(Box::new(Value::Text(std::sync::Arc::from(message))));
    Ok(match name {
        "power" => success_float(float(0).powf(float(1)), "that power has no real answer"),
        "square_root" => {
            if float(0) < 0.0 {
                failure("cannot take the square root of a negative number")
            } else {
                success_float(float(0).sqrt(), "that square root has no real answer")
            }
        }
        "log10" => {
            if float(0) <= 0.0 {
                failure("log10 needs a number above zero")
            } else {
                success_float(float(0).log10(), "that log10 has no real answer")
            }
        }
        "ln" => {
            if float(0) <= 0.0 {
                failure("ln needs a number above zero")
            } else {
                success_float(float(0).ln(), "that ln has no real answer")
            }
        }
        "exp" => success_float(float(0).exp(), "that exp is too large"),
        "sin" | "cos" | "tan" => {
            let Value::Angle(radians) = args[0] else {
                return Err(type_error(span));
            };
            let value = match name {
                "sin" => radians.sin(),
                "cos" => radians.cos(),
                _ => radians.tan(),
            };
            if value.is_finite() {
                Value::Float(value)
            } else {
                return Err(Diagnostic::new(
                    codes::NON_FINITE,
                    "that trig result is not a finite number",
                    span,
                ));
            }
        }
        "asin" | "acos" | "atan" => {
            let value = match name {
                "asin" => float(0).asin(),
                "acos" => float(0).acos(),
                _ => float(0).atan(),
            };
            if value.is_finite() {
                Value::Success(Box::new(Value::Angle(value)))
            } else {
                failure("that inverse trig input is outside its range")
            }
        }
        "round" => Value::Float(float(0).round()),
        "floor" => Value::Float(float(0).floor()),
        "absolute" => Value::Float(float(0).abs()),
        "degrees" => Value::Angle(float(0).to_radians()),
        "radians" => Value::Angle(float(0)),
        "in_degrees" | "in_radians" => {
            let Value::Angle(radians) = args[0] else {
                return Err(type_error(span));
            };
            Value::Float(if name == "in_degrees" {
                radians.to_degrees()
            } else {
                radians
            })
        }
        "percent" => match &args[0] {
            Value::Decimal(value) => {
                Value::Decimal(value.divide(Decimal::from_int(100)).unwrap_or(*value))
            }
            Value::Integer(value) => Value::Decimal(
                Decimal::from_int(*value)
                    .divide(Decimal::from_int(100))
                    .unwrap_or(Decimal::from_int(0)),
            ),
            _ => return Err(type_error(span)),
        },
        "read_file" | "write_file" | "append_file" | "file_exists" => {
            let (allowed, root) = {
                let host = host.lock().unwrap_or_else(|e| e.into_inner());
                (host.allow_files(), host.file_root())
            };
            if !allowed {
                let message = "files are not allowed — add `allow files` at the top of the program and agree when asked";
                if name == "file_exists" {
                    return Ok(Value::Bool(false));
                }
                return Ok(failure(message));
            }
            let Value::Text(path) = &args[0] else {
                return Err(type_error(span));
            };
            let Some(resolved) = sandbox_path(&root, path) else {
                if name == "file_exists" {
                    return Ok(Value::Bool(false));
                }
                return Ok(failure(
                    "files must stay in this program's folder — use a plain file name, with no links out",
                ));
            };
            match name {
                "file_exists" => Value::Bool(
                    std::fs::metadata(&resolved)
                        .map(|m| m.is_file())
                        .unwrap_or(false),
                ),
                "read_file" => {
                    use std::io::Read;
                    let opened = std::fs::File::open(&resolved).and_then(|file| {
                        if file.metadata().map(|m| m.len()).unwrap_or(0)
                            > limits().text_bytes as u64
                        {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "too large",
                            ));
                        }
                        let mut bytes = Vec::new();
                        file.take((limits().text_bytes + 1) as u64)
                            .read_to_end(&mut bytes)?;
                        String::from_utf8(bytes).map_err(|_| {
                            std::io::Error::new(std::io::ErrorKind::InvalidData, "not text")
                        })
                    });
                    match opened {
                        Ok(text) if text.len() > limits().text_bytes => {
                            failure("that file is too large to read into memory")
                        }
                        Ok(text) => {
                            Value::Success(Box::new(Value::Text(std::sync::Arc::from(text))))
                        }
                        Err(error) if error.to_string() == "too large" => {
                            failure("that file is too large to read into memory")
                        }
                        Err(error) => failure(&format!("could not read `{path}`: {error}")),
                    }
                }
                _ => {
                    let Value::Text(text) = &args[1] else {
                        return Err(type_error(span));
                    };
                    if text.len() > limits().text_bytes {
                        return Err(memory_limit(span, "text"));
                    }
                    if name == "append_file" {
                        let existing = std::fs::metadata(&resolved).map(|m| m.len()).unwrap_or(0);
                        if existing.saturating_add(text.len() as u64) > limits().text_bytes as u64 {
                            return Ok(failure("that file would grow too large"));
                        }
                    }
                    let result = if name == "write_file" {
                        std::fs::write(&resolved, &**text)
                    } else {
                        use std::io::Write;
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&resolved)
                            .and_then(|mut file| file.write_all(text.as_bytes()))
                    };
                    match result {
                        Ok(()) => {
                            Value::Success(Box::new(Value::Text(std::sync::Arc::from("saved"))))
                        }
                        Err(error) => failure(&format!("could not save `{path}`: {error}")),
                    }
                }
            }
        }
        "ask" => {
            let Value::Text(prompt) = &args[0] else {
                return Err(type_error(span));
            };
            match host.lock().unwrap_or_else(|e| e.into_inner()).ask(prompt) {
                Some(answer) if answer.len() > limits().text_bytes => {
                    failure("that answer is too large")
                }
                Some(answer) => Value::Success(Box::new(Value::Text(std::sync::Arc::from(answer)))),
                None => failure("input ended"),
            }
        }
        "parse_decimal" => {
            let Value::Text(text) = &args[0] else {
                return Err(type_error(span));
            };
            match text.trim().parse::<f64>() {
                Ok(value) if value.is_finite() => match Decimal::from_text(text.trim()) {
                    Some(decimal) => Value::Success(Box::new(Value::Decimal(decimal))),
                    None => failure("that is not a number I can read"),
                },
                _ => failure("that is not a number I can read"),
            }
        }
        "seconds" | "milliseconds" => {
            let amount = match &args[0] {
                Value::Integer(n) => *n as f64,
                Value::Decimal(d) => d.to_f64(),
                _ => return Err(type_error(span)),
            };
            let ms = if name == "seconds" {
                amount * 1000.0
            } else {
                amount
            };
            Value::Duration(if ms.is_finite() && ms > 0.0 {
                ms as u64
            } else {
                0
            })
        }
        "wait" => {
            let Value::Duration(ms) = args[0] else {
                return Err(type_error(span));
            };
            let mut remaining = ms;
            while remaining > 0 {
                if cancel.load(Ordering::SeqCst) {
                    return Err(Diagnostic::new(
                        codes::TASK_MISUSE,
                        "this task was stopped",
                        span,
                    ));
                }
                let slice = remaining.min(5);
                std::thread::sleep(std::time::Duration::from_millis(slice));
                remaining -= slice;
            }
            if cancel.load(Ordering::SeqCst) {
                return Err(Diagnostic::new(
                    codes::TASK_MISUSE,
                    "this task was stopped",
                    span,
                ));
            }
            Value::Unit
        }
        "text" => {
            let text = args[0].to_string();
            if text.len() > limits().text_bytes {
                return Err(memory_limit(span, "text"));
            }
            Value::Text(std::sync::Arc::from(text))
        }
        "length" => match &args[0] {
            Value::List(items) => Value::Integer(items.len() as i64),
            Value::Map(entries) => Value::Integer(entries.len() as i64),
            Value::Text(text) => Value::Integer(text.chars().count() as i64),
            _ => return Err(type_error(span)),
        },
        "append" => match args[0].clone() {
            Value::List(mut items) => {
                if items.len() >= limits().list_items {
                    return Err(memory_limit(span, "list"));
                }
                Arc::make_mut(&mut items).push(args[1].clone());
                Value::List(items)
            }
            _ => return Err(type_error(span)),
        },
        "first" | "last" => match &args[0] {
            Value::List(items) => {
                let picked = if name == "first" {
                    items.first()
                } else {
                    items.last()
                };
                match picked {
                    Some(value) => Value::Success(Box::new(value.clone())),
                    None => Value::Failure(Box::new(Value::Text(std::sync::Arc::from(
                        "this list is empty",
                    )))),
                }
            }
            _ => return Err(type_error(span)),
        },
        "maybe_first" | "maybe_last" => match &args[0] {
            Value::List(items) => {
                let picked = if name == "maybe_first" {
                    items.first()
                } else {
                    items.last()
                };
                match picked {
                    Some(value) => Value::Some(Box::new(value.clone())),
                    None => Value::None,
                }
            }
            _ => return Err(type_error(span)),
        },
        "reverse" => match &args[0] {
            Value::List(items) => {
                let mut next = (**items).clone();
                next.reverse();
                Value::List(Arc::new(next))
            }
            _ => return Err(type_error(span)),
        },
        "remove" => match (&args[0], &args[1]) {
            (Value::List(items), Value::Integer(at)) => {
                if *at < 0 || *at as usize >= items.len() {
                    Value::Failure(Box::new(Value::Text(std::sync::Arc::from(format!(
                        "index {at} is outside this list of {} item(s)",
                        items.len()
                    )))))
                } else {
                    let mut next = (**items).clone();
                    next.remove(*at as usize);
                    Value::Success(Box::new(Value::List(Arc::new(next))))
                }
            }
            _ => return Err(type_error(span)),
        },
        "sort" => match &args[0] {
            Value::List(items) => {
                let mut sorted = (**items).clone();
                sorted.sort_by(|a, b| match (a, b) {
                    (Value::Integer(x), Value::Integer(y)) => x.cmp(y),
                    (Value::Text(x), Value::Text(y)) => x.cmp(y),
                    (Value::Decimal(x), Value::Decimal(y)) => x.compare(*y),
                    _ => std::cmp::Ordering::Equal,
                });
                Value::List(Arc::new(sorted))
            }
            _ => return Err(type_error(span)),
        },
        "replace" => match (&args[0], &args[1]) {
            (Value::Text(text), Value::Text(from)) => match &args[2] {
                Value::Text(to) => {
                    if !from.is_empty() && to.len() > from.len() {
                        let hits = text.matches(&**from).count();
                        let grown = text
                            .len()
                            .saturating_add(hits.saturating_mul(to.len() - from.len()));
                        if grown > limits().text_bytes {
                            return Err(memory_limit(span, "text"));
                        }
                    }
                    Value::Text(if from.is_empty() {
                        text.clone()
                    } else {
                        std::sync::Arc::from(text.replace(&**from, to))
                    })
                }
                _ => return Err(type_error(span)),
            },
            (Value::List(items), Value::Integer(at)) => {
                if *at < 0 || *at as usize >= items.len() {
                    Value::Failure(Box::new(Value::Text(std::sync::Arc::from(format!(
                        "index {at} is outside this list of {} item(s)",
                        items.len()
                    )))))
                } else {
                    let mut next = (**items).clone();
                    next[*at as usize] = args[2].clone();
                    Value::Success(Box::new(Value::List(Arc::new(next))))
                }
            }
            _ => return Err(type_error(span)),
        },
        "keys" => match &args[0] {
            Value::Map(entries) => {
                Value::List(Arc::new(entries.iter().map(|(k, _)| k.clone()).collect()))
            }
            _ => return Err(type_error(span)),
        },
        "has" => match &args[0] {
            Value::Map(entries) => Value::Bool(entries.iter().any(|(k, _)| *k == args[1])),
            _ => return Err(type_error(span)),
        },
        "put" => match &args[0] {
            Value::Map(entries) => {
                let mut next = entries.clone();
                if let Some(existing) = next.iter_mut().find(|(k, _)| *k == args[1]) {
                    existing.1 = args[2].clone();
                } else {
                    if next.len() >= limits().list_items {
                        return Err(memory_limit(span, "map"));
                    }
                    next.push((args[1].clone(), args[2].clone()));
                }
                Value::Map(next)
            }
            _ => return Err(type_error(span)),
        },
        "split" => match (&args[0], &args[1]) {
            (Value::Text(text), Value::Text(sep)) => {
                let count = if sep.is_empty() {
                    text.chars().count()
                } else {
                    text.matches(&**sep).count() + 1
                };
                if count > limits().list_items {
                    return Err(memory_limit(span, "list"));
                }
                Value::List(Arc::new(if sep.is_empty() {
                    text.chars()
                        .map(|c| Value::Text(std::sync::Arc::from(c.to_string())))
                        .collect()
                } else {
                    text.split(&**sep)
                        .map(|p| Value::Text(std::sync::Arc::from(p)))
                        .collect()
                }))
            }
            _ => return Err(type_error(span)),
        },
        "join" => match (&args[0], &args[1]) {
            (Value::List(items), Value::Text(sep)) => {
                let parts: Vec<String> = items.iter().map(|v| v.to_string()).collect();
                let total = parts
                    .iter()
                    .map(|part| part.len())
                    .fold(0usize, |acc, len| acc.saturating_add(len))
                    .saturating_add(sep.len().saturating_mul(parts.len().saturating_sub(1)));
                if total > limits().text_bytes {
                    return Err(memory_limit(span, "text"));
                }
                Value::Text(std::sync::Arc::from(parts.join(sep)))
            }
            _ => return Err(type_error(span)),
        },
        "trim" | "upper" | "lower" => match &args[0] {
            Value::Text(text) => Value::Text(std::sync::Arc::from(match name {
                "trim" => text.trim().to_string(),
                "upper" => text.to_uppercase(),
                _ => text.to_lowercase(),
            })),
            _ => return Err(type_error(span)),
        },
        "starts_with" | "ends_with" => match (&args[0], &args[1]) {
            (Value::Text(text), Value::Text(part)) => Value::Bool(if name == "starts_with" {
                text.starts_with(&**part)
            } else {
                text.ends_with(&**part)
            }),
            _ => return Err(type_error(span)),
        },
        "parse_int" => match &args[0] {
            Value::Text(text) => match text.trim().parse::<i64>() {
                Ok(n) => Value::Success(Box::new(Value::Integer(n))),
                Err(_) => failure("that is not a whole number I can read"),
            },
            _ => return Err(type_error(span)),
        },
        "contains" => match &args[0] {
            Value::Text(text) => match &args[1] {
                Value::Text(part) => Value::Bool(text.contains(&**part)),
                _ => return Err(type_error(span)),
            },
            Value::List(items) => Value::Bool(items.contains(&args[1])),
            _ => return Err(type_error(span)),
        },
        _ => return Err(type_error(span)),
    })
}

fn convert(name: &str, value: Value, span: Span) -> Result<Value, Diagnostic> {
    let failed = |message: String| Diagnostic::new(codes::CONVERSION_FAILED, message, span);
    match (name, value) {
        ("Int", Value::Integer(value)) => Ok(Value::Integer(value)),
        ("Int", Value::Decimal(value)) => {
            value.to_int_exact().map(Value::Integer).ok_or_else(|| {
                failed(format!(
                    "{value} is not a whole number in Int range, so it cannot become Int"
                ))
            })
        }
        ("Int", Value::Float(value)) => {
            if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
                Ok(Value::Integer(value as i64))
            } else {
                Err(failed(format!(
                    "{value:?} is not a whole number in Int range, so it cannot become Int"
                )))
            }
        }
        ("Decimal", Value::Integer(value)) => Ok(Value::Decimal(Decimal::from_int(value))),
        ("Decimal", Value::Decimal(value)) => Ok(Value::Decimal(value)),
        ("Decimal", Value::Float(value)) => {
            // Via the shortest text form, so Decimal(0.1) is 0.1.
            let text = format!("{value:?}");
            match parse_decimal_text(&text) {
                Some(decimal) => Ok(Value::Decimal(decimal)),
                None => Err(failed(format!("{text} cannot become Decimal"))),
            }
        }
        ("Float64", Value::Integer(value)) => Ok(Value::Float(value as f64)),
        ("Float64", Value::Decimal(value)) => Ok(Value::Float(value.to_f64())),
        ("Float64", Value::Float(value)) => Ok(Value::Float(value)),
        _ => Err(type_error(span)),
    }
}

fn parse_decimal_text(text: &str) -> Option<Decimal> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exp)) => (mantissa, exp.parse::<i32>().ok()?),
        None => (text, 0),
    };
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => (-1i128, rest),
        None => (1i128, mantissa),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (mantissa, ""),
    };
    let digits = format!("{whole}{fraction}");
    let coefficient: i128 = digits.trim_start_matches('0').parse().unwrap_or(0);
    Some(Decimal::new(
        sign * coefficient,
        (fraction.len() as i32).checked_sub(exponent)?,
    ))
}

fn as_decimal(value: &Value) -> Option<Decimal> {
    match value {
        Value::Integer(int) => Some(Decimal::from_int(*int)),
        Value::Decimal(decimal) => Some(*decimal),
        _ => None,
    }
}

fn binary_value(op: BinaryOp, left: Value, right: Value, span: Span) -> Result<Value, Diagnostic> {
    // Text joining and comparisons of Text/Bool first.
    match (&left, &right) {
        (Value::Text(_), Value::Text(_)) if op == BinaryOp::Add => {
            if let (Value::Text(left), Value::Text(right)) = (left, right) {
                if left.len().saturating_add(right.len()) > limits().text_bytes {
                    return Err(memory_limit(span, "text"));
                }
                let mut joined = String::with_capacity(left.len() + right.len());
                joined.push_str(&left);
                joined.push_str(&right);
                return Ok(Value::Text(std::sync::Arc::from(joined)));
            }
            return Err(type_error(span));
        }
        (Value::Text(left), Value::Text(right)) => {
            return Ok(Value::Bool(compare(op, left.cmp(right))));
        }
        (Value::Bool(left), Value::Bool(right)) => {
            return match op {
                BinaryOp::Equal => Ok(Value::Bool(left == right)),
                BinaryOp::NotEqual => Ok(Value::Bool(left != right)),
                _ => Err(type_error(span)),
            };
        }
        // Equality-only value types (0.101.0): Result/Option
        // compare by contents across variants (success vs
        // failure, some vs none); Angle/Duration by amount.
        // Semantics has already rejected functions/tasks/Unit
        // nested inside, so Value equality is honest here.
        (Value::List(_), Value::List(_))
        | (Value::Map(_), Value::Map(_))
        | (Value::Record(..), Value::Record(..))
        | (Value::Success(_), Value::Success(_))
        | (Value::Success(_), Value::Failure(_))
        | (Value::Failure(_), Value::Success(_))
        | (Value::Failure(_), Value::Failure(_))
        | (Value::Some(_), Value::Some(_))
        | (Value::Some(_), Value::None)
        | (Value::None, Value::Some(_))
        | (Value::None, Value::None)
        | (Value::Angle(_), Value::Angle(_))
        | (Value::Duration(_), Value::Duration(_)) => {
            return match op {
                BinaryOp::Equal => Ok(Value::Bool(left == right)),
                BinaryOp::NotEqual => Ok(Value::Bool(left != right)),
                _ => Err(type_error(span)),
            };
        }
        _ => {}
    }
    // Float64 arithmetic, checked finite.
    if let (Value::Float(left), Value::Float(right)) = (&left, &right) {
        let (left, right) = (*left, *right);
        return match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide => {
                if op == BinaryOp::Divide && right == 0.0 {
                    return Err(Diagnostic::new(
                        codes::DIVISION_BY_ZERO,
                        "cannot divide by zero",
                        span,
                    ));
                }
                let result = match op {
                    BinaryOp::Add => left + right,
                    BinaryOp::Subtract => left - right,
                    BinaryOp::Multiply => left * right,
                    _ => left / right,
                };
                if result.is_finite() {
                    Ok(Value::Float(result))
                } else {
                    Err(Diagnostic::new(
                        codes::NON_FINITE,
                        "this calculation overflowed Float64",
                        span,
                    ))
                }
            }
            _ => Ok(Value::Bool(compare(
                op,
                left.partial_cmp(&right)
                    .unwrap_or(std::cmp::Ordering::Equal),
            ))),
        };
    }
    // Int arithmetic stays Int, except division.
    if let (Value::Integer(left), Value::Integer(right)) = (&left, &right) {
        let (left, right) = (*left, *right);
        match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                let result = match op {
                    BinaryOp::Add => left.checked_add(right),
                    BinaryOp::Subtract => left.checked_sub(right),
                    _ => left.checked_mul(right),
                };
                return match result {
                    Some(value) => Ok(Value::Integer(value)),
                    None => Err(overflow(span)),
                };
            }
            BinaryOp::Remainder => {
                if right == 0 {
                    return Err(Diagnostic::new(
                        codes::DIVISION_BY_ZERO,
                        "cannot divide by zero",
                        span,
                    ));
                }
                return match left.checked_rem(right) {
                    Some(value) => Ok(Value::Integer(value)),
                    None => Err(overflow(span)),
                };
            }
            BinaryOp::Divide => {}
            _ => return Ok(Value::Bool(compare(op, left.cmp(&right)))),
        }
    }
    // Decimal (Int promoted).
    if let (Some(left), Some(right)) = (as_decimal(&left), as_decimal(&right)) {
        return match op {
            BinaryOp::Add => left
                .plus(right)
                .map(Value::Decimal)
                .ok_or_else(|| overflow(span)),
            BinaryOp::Subtract => left
                .subtract(right)
                .map(Value::Decimal)
                .ok_or_else(|| overflow(span)),
            BinaryOp::Multiply => left
                .multiply(right)
                .map(Value::Decimal)
                .ok_or_else(|| overflow(span)),
            BinaryOp::Divide => {
                if right.coefficient == 0 {
                    Err(Diagnostic::new(
                        codes::DIVISION_BY_ZERO,
                        "cannot divide by zero",
                        span,
                    ))
                } else {
                    left.divide(right)
                        .map(Value::Decimal)
                        .ok_or_else(|| overflow(span))
                }
            }
            _ => Ok(Value::Bool(compare(op, left.compare(right)))),
        };
    }
    Err(type_error(span))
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

/// Embedded standard-library module source by name (`text`,
/// `screen`, ...), or None for a name that is not stdlib.
/// Single table shared by the bootstrap module loader below
/// and the driver's protocol module supply, so a user program
/// sees exactly the same stdlib whichever side asks. Note
/// `stdlib/demo.tc` is deliberately not embedded, as before.
pub(crate) fn embedded_stdlib_source(name: &str) -> Option<&'static str> {
    Some(match name {
        "text" => include_str!("../../../stdlib/text.tc"),
        "collections" => include_str!("../../../stdlib/collections.tc"),
        "maths" => include_str!("../../../stdlib/maths.tc"),
        "screen" => include_str!("../../../stdlib/screen.tc"),
        "game" => include_str!("../../../stdlib/game.tc"),
        "engine" => include_str!("../../../stdlib/engine.tc"),
        "physics" => include_str!("../../../stdlib/physics.tc"),
        "json" => include_str!("../../../stdlib/json.tc"),
        "dates" => include_str!("../../../stdlib/dates.tc"),
        "random" => include_str!("../../../stdlib/random.tc"),
        "testing" => include_str!("../../../stdlib/testing.tc"),
        "gui" => include_str!("../../../stdlib/gui.tc"),
        "assets" => include_str!("../../../stdlib/assets.tc"),
        "physics3d" => include_str!("../../../stdlib/physics3d.tc"),
        "bytecode" => include_str!("../../../stdlib/bytecode.tc"),
        "corpus" => include_str!("../../../stdlib/corpus.tc"),
        "connected" => include_str!("../../../stdlib/connected.tc"),
        _ => return None,
    })
}

/// Load `use "file.tc"` modules (ADR 0010) for a bootstrap
/// execution. `loader` returns a module's source by path.
/// Private module functions/records are renamed internally so
/// importing code cannot call them; `public` ones keep their
/// names.
///
/// Bootstrap-only: user programs are loaded by
/// `tools/runtime.tc` through the driver protocol, which
/// supplies module sources (embedded stdlib above, then the
/// caller's loader) without Rust parsing or renaming anything.
pub fn load_program(
    source: &str,
    loader: &dyn Fn(&str) -> Option<String>,
) -> Result<tango_syntax::Program, Diagnostic> {
    fn resolve(dir: &str, path: &str) -> String {
        let joined = if dir.is_empty() || path.starts_with('/') {
            path.to_string()
        } else {
            format!("{dir}/{path}")
        };
        let mut parts: Vec<&str> = Vec::new();
        for part in joined.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                other => parts.push(other),
            }
        }
        parts.join("/")
    }
    // Returns merged statements plus this file's own public names.
    // Transitive publics are renamed by the importer, so a module
    // never silently re-exports what it merely uses.
    #[allow(clippy::too_many_arguments)] // loader state threaded explicitly
    fn load(
        source: &str,
        label: Option<&str>,
        dir: &str,
        is_module: bool,
        loader: &dyn Fn(&str) -> Option<String>,
        stack: &mut Vec<String>,
        loaded: &mut Vec<String>,
        counter: &mut usize,
    ) -> Result<(Vec<Stmt>, Vec<String>), Diagnostic> {
        let program = parse(source).map_err(|d| match label {
            Some(file) => d.in_file(file, source),
            None => d,
        })?;
        let mut merged = Vec::new();
        let mut own_public = Vec::new();
        let mut seen_other = false;
        for statement in program.statements {
            match statement {
                Stmt::Use { path, alias, span } => {
                    if seen_other {
                        return Err(Diagnostic::new(
                            codes::USE_NOT_AT_TOP,
                            "put `use` lines at the top of the file, before anything else",
                            span,
                        ));
                    }
                    let resolved = resolve(dir, &path);
                    if stack.contains(&resolved) {
                        return Err(Diagnostic::new(
                            codes::MODULE_CYCLE,
                            format!(
                                "modules use each other in a circle: {} -> {resolved}",
                                stack.join(" -> ")
                            ),
                            span,
                        ));
                    }
                    // Same file under a different namespace is a
                    // separate copy (a.double and b.double); same
                    // file + same namespace merges once (diamond).
                    let stdlib_name = path.strip_prefix("stdlib:").map(|name| name.to_string());
                    let namespace = alias.clone().or_else(|| stdlib_name.clone());
                    let load_key = format!("{resolved}\0{}", namespace.as_deref().unwrap_or(""));
                    if loaded.contains(&load_key) {
                        continue;
                    }
                    if loaded.len() >= 100 || stack.len() >= 32 {
                        return Err(Diagnostic::new(
                            codes::MODULE_LIMIT,
                            "too many modules — a program may use at most 100 module files",
                            span,
                        ));
                    }
                    let embedded = stdlib_name
                        .as_deref()
                        .and_then(embedded_stdlib_source)
                        .map(|source| source.to_string());
                    let Some(module_source) = embedded.or_else(|| loader(&resolved)) else {
                        return Err(Diagnostic::new(codes::MODULE_NOT_FOUND,
                            format!("I cannot find the module `{path}` — check the file name and that it sits beside the file that uses it"), span));
                    };
                    loaded.push(load_key);
                    let module_dir = resolved
                        .rsplit_once('/')
                        .map(|(d, _)| d.to_string())
                        .unwrap_or_default();
                    let module_label = resolved.clone();
                    stack.push(resolved);
                    let (mut module_statements, module_public) = load(
                        &module_source,
                        Some(&module_label),
                        &module_dir,
                        true,
                        loader,
                        stack,
                        loaded,
                        counter,
                    )?;
                    stack.pop();
                    *counter += 1;
                    let prefix = format!("module{}$", counter);
                    // Rename everything except the used module's own
                    // publics: its privates and anything it merely
                    // used from elsewhere stay hidden.
                    let private: Vec<String> = module_statements
                        .iter()
                        .filter_map(|stmt| match stmt {
                            Stmt::Function { name, .. }
                            | Stmt::RecordDecl { name, .. }
                            | Stmt::Define { name, .. }
                                if !module_public.contains(name) =>
                            {
                                Some(name.clone())
                            }
                            _ => None,
                        })
                        .collect();
                    for stmt in &mut module_statements {
                        rename_private(stmt, &private, &prefix, &mut Vec::new(), true);
                    }
                    if let Some(namespace) = &namespace {
                        // Namespace publics: text.shout, helpers.limit.
                        // Internal references rename too, so module
                        // code keeps working and names never clash.
                        for stmt in &mut module_statements {
                            rename_private(
                                stmt,
                                &module_public,
                                &format!("{namespace}."),
                                &mut Vec::new(),
                                true,
                            );
                        }
                    }
                    merged.extend(module_statements);
                }
                other => {
                    if !matches!(other, Stmt::Allow { .. }) {
                        seen_other = true;
                    }
                    if is_module
                        && !matches!(
                            other,
                            Stmt::Function { .. } | Stmt::RecordDecl { .. } | Stmt::Define { .. }
                        )
                    {
                        let diagnostic = Diagnostic::new(codes::MODULE_TOP_LEVEL,
                            "a module file may only contain `use`, `function`, `record` and `define` — move this into your main program",
                            other.span());
                        return Err(match label {
                            Some(file) => diagnostic.in_file(file, source),
                            None => diagnostic,
                        });
                    }
                    match &other {
                        Stmt::Function {
                            public: true, name, ..
                        }
                        | Stmt::RecordDecl {
                            public: true, name, ..
                        }
                        | Stmt::Define {
                            public: true, name, ..
                        } => own_public.push(name.clone()),
                        _ => {}
                    }
                    merged.push(other);
                }
            }
        }
        Ok((merged, own_public))
    }
    let mut stack = Vec::new();
    let mut loaded = Vec::new();
    let mut counter = 0;
    let (statements, _) = load(
        source,
        None,
        "",
        false,
        loader,
        &mut stack,
        &mut loaded,
        &mut counter,
    )?;
    // Public name clashes get a plain diagnostic, not a confusing
    // duplicate-definition from merged code the user never wrote.
    let mut seen: Vec<String> = Vec::new();
    for stmt in &statements {
        let (name, span) = match stmt {
            Stmt::Function { name, span, .. }
            | Stmt::RecordDecl { name, span, .. }
            | Stmt::Define {
                name,
                name_span: span,
                ..
            } => (name, span),
            _ => continue,
        };
        if name.contains('$') {
            continue;
        }
        if seen.contains(name) {
            return Err(Diagnostic::new(codes::MODULE_NAME_CLASH,
                format!("`{name}` is defined more than once across your program and its modules — rename one of them"), *span));
        }
        seen.push(name.clone());
    }
    Ok(tango_syntax::Program { statements })
}

fn rename_name(name: &mut String, private: &[String], prefix: &str, shadowed: &[String]) {
    if private.contains(name) && !shadowed.iter().any(|s| s == name) {
        *name = format!("{prefix}{name}");
    }
}

fn rename_type(ty: &mut tango_syntax::TypeName, private: &[String], prefix: &str) {
    match ty {
        tango_syntax::TypeName::Named(name) => rename_name(name, private, prefix, &[]),
        tango_syntax::TypeName::List(inner) => rename_type(inner, private, prefix),
        tango_syntax::TypeName::Map(key, value) => {
            rename_type(key, private, prefix);
            rename_type(value, private, prefix);
        }
        tango_syntax::TypeName::Result(ok, err) => {
            rename_type(ok, private, prefix);
            rename_type(err, private, prefix);
        }
        tango_syntax::TypeName::Option(inner) => rename_type(inner, private, prefix),
        tango_syntax::TypeName::Task(inner) => rename_type(inner, private, prefix),
        tango_syntax::TypeName::Function(params, result) => {
            for param in params {
                rename_type(param, private, prefix);
            }
            rename_type(result, private, prefix);
        }
        _ => {}
    }
}

fn rename_block(stmts: &mut [Stmt], private: &[String], prefix: &str, shadowed: &mut Vec<String>) {
    let base = shadowed.len();
    for stmt in stmts {
        rename_private(stmt, private, prefix, shadowed, false);
        // A local define/change shadows a module name of the same
        // spelling for the rest of this block.
        match stmt {
            Stmt::Define { name, .. } | Stmt::Change { name, .. } => shadowed.push(name.clone()),
            _ => {}
        }
    }
    shadowed.truncate(base);
}

fn rename_expr(expr: &mut Expr, private: &[String], prefix: &str, shadowed: &mut Vec<String>) {
    match expr {
        Expr::Name { name, .. } => rename_name(name, private, prefix, shadowed),
        Expr::Call { name, args, .. } => {
            rename_name(name, private, prefix, shadowed);
            for arg in args {
                rename_expr(arg, private, prefix, shadowed);
            }
        }
        Expr::RecordValue { name, fields, .. } => {
            rename_name(name, private, prefix, &[]);
            for (_, value) in fields {
                rename_expr(value, private, prefix, shadowed);
            }
        }
        Expr::Binary { left, right, .. } => {
            rename_expr(left, private, prefix, shadowed);
            rename_expr(right, private, prefix, shadowed);
        }
        Expr::Unary { inner, .. } => rename_expr(inner, private, prefix, shadowed),
        Expr::Interpolated { parts, .. } => {
            for part in parts {
                if let tango_syntax::TextPart::Value(value) = part {
                    rename_expr(value, private, prefix, shadowed);
                }
            }
        }
        Expr::Try { value, .. }
        | Expr::Prepare { value, .. }
        | Expr::Start { value, .. }
        | Expr::Stop { value, .. }
        | Expr::Await { value, .. } => rename_expr(value, private, prefix, shadowed),
        Expr::Closure {
            params,
            return_type,
            body,
            ..
        } => {
            for param in params.iter_mut() {
                rename_type(&mut param.ty, private, prefix);
            }
            rename_type(return_type, private, prefix);
            let base = shadowed.len();
            shadowed.extend(params.iter().map(|param| param.name.clone()));
            rename_block(body, private, prefix, shadowed);
            shadowed.truncate(base);
        }
        Expr::When { source, body, .. } => {
            rename_expr(source, private, prefix, shadowed);
            rename_block(body, private, prefix, shadowed);
        }
        Expr::List { items, .. } => {
            for item in items {
                rename_expr(item, private, prefix, shadowed);
            }
        }
        Expr::Map { entries, .. } => {
            for (key, value) in entries {
                rename_expr(key, private, prefix, shadowed);
                rename_expr(value, private, prefix, shadowed);
            }
        }
        Expr::Index { target, index, .. } => {
            rename_expr(target, private, prefix, shadowed);
            rename_expr(index, private, prefix, shadowed);
        }
        Expr::Property {
            target,
            field,
            span,
        } => {
            // Transitive namespaced constant (b.limit used inside a
            // module that is itself imported): becomes one mangled
            // name, since Property cannot hold the prefix.
            let qualified = match target.as_ref() {
                Expr::Name { name, .. } if !shadowed.iter().any(|s| s == name) => {
                    Some(format!("{name}.{field}"))
                }
                _ => None,
            };
            if let Some(qualified) = qualified.filter(|q| private.contains(q)) {
                *expr = Expr::Name {
                    name: format!("{prefix}{qualified}"),
                    span: *span,
                };
            } else {
                rename_expr(target, private, prefix, shadowed);
            }
        }
        Expr::Success { value, .. } | Expr::Failure { value, .. } | Expr::Some { value, .. } => {
            rename_expr(value, private, prefix, shadowed)
        }
        Expr::Match {
            value, branches, ..
        } => {
            rename_expr(value, private, prefix, shadowed);
            for branch in branches {
                let base = shadowed.len();
                match &mut branch.pattern {
                    Pattern::Record { name, fields, .. } => {
                        rename_name(name, private, prefix, &[]);
                        shadowed.extend(fields.iter().map(|(_, binding)| binding.clone()));
                    }
                    Pattern::Success(binding, _)
                    | Pattern::Failure(binding, _)
                    | Pattern::Some(binding, _) => shadowed.push(binding.clone()),
                    _ => {}
                }
                match &mut branch.body {
                    MatchBody::Expression(body) => rename_expr(body, private, prefix, shadowed),
                    MatchBody::Block(statements) => {
                        rename_block(statements, private, prefix, shadowed)
                    }
                }
                shadowed.truncate(base);
            }
        }
        _ => {}
    }
}

fn rename_private(
    stmt: &mut Stmt,
    private: &[String],
    prefix: &str,
    shadowed: &mut Vec<String>,
    top: bool,
) {
    match stmt {
        Stmt::Function {
            name,
            params,
            return_type,
            body,
            ..
        } => {
            if top {
                rename_name(name, private, prefix, &[]);
            }
            for param in params.iter_mut() {
                rename_type(&mut param.ty, private, prefix);
            }
            rename_type(return_type, private, prefix);
            let base = shadowed.len();
            shadowed.extend(params.iter().map(|param| param.name.clone()));
            rename_block(body, private, prefix, shadowed);
            shadowed.truncate(base);
        }
        Stmt::RecordDecl { name, fields, .. } => {
            if top {
                rename_name(name, private, prefix, &[]);
            }
            for field in fields {
                rename_type(&mut field.ty, private, prefix);
            }
        }
        Stmt::Define {
            name,
            annotation,
            value,
            ..
        } => {
            if let Some(ty) = annotation {
                rename_type(ty, private, prefix);
            }
            rename_expr(value, private, prefix, shadowed);
            if top {
                rename_name(name, private, prefix, &[]);
            }
        }
        Stmt::Change {
            annotation, value, ..
        } => {
            if let Some(ty) = annotation {
                rename_type(ty, private, prefix);
            }
            rename_expr(value, private, prefix, shadowed);
        }
        Stmt::Assign { name, value, .. } => {
            rename_name(name, private, prefix, shadowed);
            rename_expr(value, private, prefix, shadowed);
        }
        Stmt::FieldAssign { name, value, .. } => {
            rename_name(name, private, prefix, shadowed);
            rename_expr(value, private, prefix, shadowed);
        }
        Stmt::IndexAssign {
            name, index, value, ..
        } => {
            rename_name(name, private, prefix, shadowed);
            rename_expr(index, private, prefix, shadowed);
            rename_expr(value, private, prefix, shadowed);
        }
        Stmt::Expression(expr) => rename_expr(expr, private, prefix, shadowed),
        Stmt::If {
            condition,
            then_block,
            else_block,
        } => {
            rename_expr(condition, private, prefix, shadowed);
            rename_block(then_block, private, prefix, shadowed);
            if let Some(block) = else_block {
                rename_block(block, private, prefix, shadowed);
            }
        }
        Stmt::While {
            condition, body, ..
        } => {
            rename_expr(condition, private, prefix, shadowed);
            rename_block(body, private, prefix, shadowed);
        }
        Stmt::ForEach {
            name,
            iterable,
            body,
            ..
        } => {
            rename_expr(iterable, private, prefix, shadowed);
            let base = shadowed.len();
            shadowed.push(name.clone());
            rename_block(body, private, prefix, shadowed);
            shadowed.truncate(base);
        }
        Stmt::Return {
            value: Some(value), ..
        } => rename_expr(value, private, prefix, shadowed),
        _ => {}
    }
}

/// Parse and check a user program without running it
/// (`tango check`), in TangoCode: the driver hands the source
/// to `tools/runtime.tc` in check mode. Rust does not parse,
/// check or fall back for user code.
pub fn check_source(source: &str) -> Result<(), Diagnostic> {
    check_source_experimental(source, false)
}

pub fn check_source_experimental(
    source: &str,
    experimental_modules: bool,
) -> Result<(), Diagnostic> {
    check_source_with_loader(source, experimental_modules, &|_| None)
}

pub fn check_source_with_loader(
    source: &str,
    experimental_modules: bool,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    check_source_with_loader_packs(source, experimental_modules, false, false, loader)
}

/// The experimental-pack flags are graduated/no-op, exactly as
/// before the switch-over: modules, text and async are stable
/// language, so the flags are accepted and ignored rather than
/// passed to `tools/runtime.tc` (the driver protocol has no
/// pack field, and must not grow one for retired flags).
pub fn check_source_with_loader_packs(
    source: &str,
    experimental_modules: bool,
    experimental_text: bool,
    experimental_async: bool,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    let _ = (experimental_modules, experimental_text, experimental_async);
    driver::check(source, loader)
}

/// Parse, check and run a user program (`tango run`), in
/// TangoCode: the driver hands the source to
/// `tools/runtime.tc`, forwards its framed `show` output to
/// `host` as it happens, and answers its protocol requests
/// (modules, user `ask`, sandboxed files under the consent in
/// `host.allow_files()`/`host.file_root()`). No Rust execution
/// of user code, and no fallback if the TangoCode runtime
/// fails: that is TC109, a TangoCode bug.
pub fn run_source(source: &str, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
    run_source_experimental(source, host, false)
}

/// Run a user program under the deterministic scheduler: a
/// virtual clock instead of real sleeping, `when` handlers
/// fired by `wait` in deadline/registration order, and
/// started tasks queued and run in start order when
/// awaited. No real waits, identical output and tick counts
/// on every run — for tests of async programs, however long
/// their waits say they are. Program end cancels pending
/// timers/tasks, as in real mode. This is test support, not
/// a language mode: the CLI and shell always run real time.
/// The deterministic flag travels in the driver bundle, and
/// the bootstrap scheduler running `tools/runtime.tc` is
/// deterministic too, so neither layer really sleeps.
pub fn run_source_deterministic(
    source: &str,
    host: &mut (dyn Host + Send),
) -> Result<(), Diagnostic> {
    driver::run(source, host, &|_| None, true)
}

pub fn run_source_experimental(
    source: &str,
    host: &mut (dyn Host + Send),
    experimental_modules: bool,
) -> Result<(), Diagnostic> {
    run_source_with_loader(source, host, experimental_modules, &|_| None)
}

pub fn run_source_with_loader(
    source: &str,
    host: &mut (dyn Host + Send),
    experimental_modules: bool,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    run_source_with_loader_packs(source, host, experimental_modules, false, false, loader)
}

/// As [`check_source_with_loader_packs`]: pack flags graduated,
/// accepted and ignored.
pub fn run_source_with_loader_packs(
    source: &str,
    host: &mut (dyn Host + Send),
    experimental_modules: bool,
    experimental_text: bool,
    experimental_async: bool,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    let _ = (experimental_modules, experimental_text, experimental_async);
    driver::run(source, host, loader, false)
}

/// Run an embedded TangoCode *tool* on the Rust bootstrap
/// interpreter under the normal caps: `tools/format.tc`,
/// `tools/test.tc`, `tools/cli.tc`, and the parity tests for
/// `tools/frontend.tc`/`tools/checker.tc`.
///
/// This is the one remaining Rust execution path and it is
/// for trusted embedded tools only — never for a user
/// program, which must go through [`run_source`] so the
/// TangoCode front end/checker/runtime actually run it.
/// (The driver runs `tools/runtime.tc` itself through the
/// same bootstrap engine, under scaled caps; see `Limits`.)
pub fn run_source_bootstrap(source: &str, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
    run_source_bootstrap_with_loader(source, host, &|_| None)
}

/// [`run_source_bootstrap`] with a module loader for the tool.
///
/// Caps are the user-program contract (`Limits::BOOTSTRAP`:
/// 1M loop, 256 depth, 50M fuel), never the scaled driver
/// caps. This path is the parity reference for
/// `tools/runtime.tc`, so scaling it (1.18.0, ADR 0047) made
/// the reference accept loops to 100M that the user runtime
/// correctly stops at 1M — CI #805. Spine tools that carry
/// the whole lexer/parser/checker use
/// the scaled spine-tool entry point instead.
pub fn run_source_bootstrap_with_loader(
    source: &str,
    host: &mut (dyn Host + Send),
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    run_bootstrap_with_limits(source, host, loader, Limits::BOOTSTRAP)
}

/// Run a generated spine tool (`tools/frontend.tc`,
/// `tools/checker.tc`) on the bootstrap interpreter under
/// driver-scaled caps, like `tools/runtime.tc` itself
/// (ADR 0047): the tool splits a whole program AST into
/// characters and recurses over nesting the user caps
/// allow, so user caps would kill it on legal input.
/// Trusted embedded tools only — never a user program,
/// and never the parity reference for user caps.
#[cfg(test)]
pub(crate) fn run_spine_tool_bootstrap(
    source: &str,
    host: &mut (dyn Host + Send),
) -> Result<(), Diagnostic> {
    run_bootstrap_with_limits(source, host, &|_| None, Limits::DRIVER)
}

fn run_bootstrap_with_limits(
    source: &str,
    host: &mut (dyn Host + Send),
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
    caps: Limits,
) -> Result<(), Diagnostic> {
    // Run on a thread with a generous stack: the 256 call-depth
    // limit must produce TC103, never a host stack overflow.
    // Frame sizes grew with Decimal/Float64 values in slice 2d
    // and overflowed default test-thread stacks on ARM64 and
    // Windows (CI run #43).
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let program = load_program(source, loader)?;
                tango_semantics::check(&program)?;
                execute_with_limits(&program, host, caps, false)
            })
            .map_err(|_| driver::internal_error("could not start the tool thread"))?;
        handle
            .join()
            .map_err(|_| driver::internal_error("the tool thread panicked"))?
    })
}

/// Bridge routing: run a user program, then call its
/// `on_tap(label)` function if it defines one. The shell
/// sends page taps here; the program decides what a tap
/// means, in TangoCode. Goes through the switched
/// [`run_source`] like every other user-program path; the
/// persistent shell path is [`Session`], which keeps state
/// across taps inside `tools/runtime.tc` instead of
/// re-running the program.
pub fn run_tap(source: &str, label: &str, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
    if source.contains("function on_tap") {
        let escaped = label.replace('\\', "\\\\").replace('"', "\\\"");
        let combined = format!("{source}\non_tap(\"{escaped}\")\n");
        run_source(&combined, host)
    } else {
        run_source(source, host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> (Result<(), Diagnostic>, Vec<String>) {
        let mut host = RecordingHost::default();
        let result = run_source(source, &mut host);
        (result, host.lines)
    }

    fn run_deterministic(source: &str) -> (Result<(), Diagnostic>, Vec<String>) {
        let mut host = RecordingHost::default();
        let result = run_source_deterministic(source, &mut host);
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
    fn option_some_none_match_runs() {
        let (result, lines) = run(
            "function find(flag: Bool) -> Option<Int> {\n if flag { return some(42) } else { return none }\n}\ndefine nested: Option<Option<Int>> = some(none)\nshow(match find(true) { some(v) => v none => 0 })\nshow(match find(false) { some(v) => v none => 0 })\nshow(match nested { some(inner) => match inner { some(v) => v none => 99 } none => 0 })",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["42", "0", "99"]);
    }

    #[test]
    fn result_option_and_value_equality_runs() {
        let cases: &[(&str, &str)] = &[
            ("define a: Result<Int, Text> = success(1)\ndefine b: Result<Int, Text> = success(1)\nshow(a == b)", "true"),
            ("define a: Result<Int, Text> = success(1)\ndefine b: Result<Int, Text> = failure(\"no\")\nshow(a == b)", "false"),
            ("define a: Result<Int, Text> = failure(\"no\")\ndefine b: Result<Int, Text> = failure(\"no\")\nshow(a != b)", "false"),
            ("define a: Option<Int> = some(1)\ndefine b: Option<Int> = none\nshow(a == b)", "false"),
            ("define a: Option<Int> = none\ndefine b: Option<Int> = none\nshow(a == b)", "true"),
            ("define a: Option<Option<Int>> = some(none)\ndefine b: Option<Option<Int>> = some(some(1))\nshow(a == b)", "false"),
            ("define a: List<Option<Int>> = [some(1), none]\nshow(a == a)", "true"),
            ("record Person { name: Text }\ndefine a: Option<Person> = some(Person { name: \"Jason\" })\ndefine b: Option<Person> = some(Person { name: \"Jason\" })\nshow(a == b)", "true"),
            ("show(degrees(30) == degrees(30))", "true"),
            ("show(seconds(2) == milliseconds(2000))", "true"),
            ("show(seconds(2) != seconds(3))", "true"),
            // 0.110.0 equality verify: every value type, order-free
            // maps/records, nested containers.
            ("show(1 == 1.0)", "true"),
            ("show(1.0 == 1.00)", "true"),
            ("show(Float64(2) == Float64(2))", "true"),
            ("show(\"a\" == \"a\")", "true"),
            ("show(true != false)", "true"),
            ("show([1, 2] == [1, 2])", "true"),
            ("show([1, 2] == [2, 1])", "false"),
            ("show({\"a\": 1, \"b\": 2} == {\"b\": 2, \"a\": 1})", "true"),
            ("show({1: \"a\", 2: \"b\"} == {2: \"b\", 1: \"a\"})", "true"),
            ("show({\"a\": 1} == {\"a\": 2})", "false"),
            ("record P { a: Int, b: Int }\nshow(P { b: 2, a: 1 } == P { a: 1, b: 2 })", "true"),
            ("show([{\"a\": 1, \"b\": 2}] == [{\"b\": 2, \"a\": 1}])", "true"),
            ("define a: Option<Map<Text, Int>> = some({\"a\": 1, \"b\": 2})\ndefine b: Option<Map<Text, Int>> = some({\"b\": 2, \"a\": 1})\nshow(a == b)", "true"),
        ];
        for (source, expected) in cases {
            let (result, lines) = run(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert_eq!(lines, vec![expected.to_string()], "{source}");
        }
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
    fn decimal_arithmetic_is_exact() {
        let (result, lines) = run(
            "show(0.1 + 0.2)\nshow(7 / 2)\nshow(7 % 2)\nshow(1 + 0.5)\nshow(1 / 3)\nshow(2.50 * 4)",
        );
        assert!(result.is_ok());
        assert_eq!(
            lines,
            vec![
                "0.3",
                "3.5",
                "1",
                "1.5",
                "0.3333333333333333333333333333",
                "10"
            ]
        );
    }

    #[test]
    fn division_by_zero_is_a_diagnostic() {
        for source in [
            "show(1 / 0)",
            "show(1 % 0)",
            "show(Float64(1) / Float64(0))",
        ] {
            let (result, lines) = run(source);
            assert_eq!(
                result.expect_err("must fail").code,
                codes::DIVISION_BY_ZERO,
                "{source}"
            );
            assert!(lines.is_empty());
        }
    }

    #[test]
    fn float64_and_conversions_work() {
        let (result, lines) = run(
            "show(Float64(1) / Float64(4))\nshow(Int(2.0))\nshow(Decimal(Float64(1) / Float64(10)))\nshow(pi > Float64(3))",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["0.25", "2", "0.1", "true"]);
        let (result, _) = run("show(Int(1.5))");
        assert_eq!(
            result.expect_err("must fail").code,
            codes::CONVERSION_FAILED
        );
    }

    #[test]
    fn result_match_and_try_run() {
        let (result, lines) = run(
            "function divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {\n if bottom == 0 { return failure(\"Cannot divide by zero\") }\n success(top / bottom)\n}\nfunction double_divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {\n define answer = try divide(top, bottom)\n success(answer * 2)\n}\nmatch double_divide(7, 2) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}\nmatch double_divide(1, 0) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}",
        );
        assert!(result.is_ok());
        assert_eq!(lines, vec!["7", "Cannot divide by zero"]);
    }

    #[test]
    fn calculator_builtins_and_ask_run() {
        let mut host = RecordingHost::default();
        host.answers.push_back("7".to_string());
        let program = parse(
            "match ask(\"Number: \") { success(answer) => match parse_decimal(answer) { success(n) => show(n / 2) failure(p) => show(p) } failure(p) => show(p) }\nshow(sin(degrees(90)))\nmatch square_root(-1) { success(r) => show(r) failure(p) => show(p) }",
        )
        .expect("parses");
        tango_semantics::check(&program).expect("checks");
        execute(&program, &mut host).expect("runs");
        assert_eq!(
            host.lines,
            vec![
                "3.5",
                "1.0",
                "cannot take the square root of a negative number"
            ]
        );
    }

    #[test]
    fn collections_and_records_run_experimental() {
        let mut host = RecordingHost::default();
        run_source_experimental(
            "record Person { name: Text, age: Int }\ndefine people = [Person { name: \"Jason\", age: 36 }, Person { name: \"Jen\", age: 35 }]\nfor each person in people { show(person.name) }\nshow(length(people))\nshow(people[0].age)",
            &mut host,
            true,
        )
        .expect("runs");
        assert_eq!(host.lines, vec!["Jason", "Jen", "2", "36"]);
    }

    #[test]
    fn maps_patterns_and_structured_errors_run() {
        let mut host = RecordingHost::default();
        run_source_experimental(
            "record Problem { message: Text, code: Int }\nrecord Person { name: Text, age: Int }\nfunction lookup(ages: Map<Text, Int>, name: Text) -> Result<Int, Problem> { match ages[name] { success(age) => success(age) failure(problem) => failure(Problem { message: problem, code: 404 }) } }\ndefine ages = {\"Jason\": 36}\nmatch lookup(ages, \"Jason\") { success(age) => show(age) failure(problem) => show(problem.message) }\nmatch lookup(ages, \"Nobody\") { success(age) => show(age) failure(problem) => match problem { Problem { message: m, code: c } => show(m + \" (\" + text(c) + \")\") } }\ndefine person = Person { name: \"Jen\", age: 35 }\nmatch person { Person { name: n, age: a } => show(n + \" is \" + text(a)) }\nshow(keys(ages))\nshow(has(ages, \"Jason\"))",
            &mut host,
            true,
        )
        .expect("runs");
        assert_eq!(
            host.lines,
            vec![
                "36",
                "no entry for Nobody in this map (404)",
                "Jen is 35",
                "[Jason]",
                "true"
            ]
        );
    }

    #[test]
    fn collections_hardening_runs() {
        let mut host = RecordingHost::default();
        run_source_experimental(
            "define xs = [3, 1, 2]\nshow(sort(xs))\nshow(xs)\nshow(xs == [3, 1, 2])\nshow(xs != [1, 2, 3])\nmatch replace(xs, 0, 99) { success(next) => show(next) failure(problem) => show(problem) }\nmatch replace(xs, 9, 99) { success(next) => show(next) failure(problem) => show(problem) }\ndefine ages = {\"Jason\": 36, \"Jason\": 37}\nshow(length(ages))\nfor each name in keys(ages) { show(name) }\ndefine empty: List<Text> = []\nshow(append(empty, \"first\"))",
            &mut host,
            true,
        )
        .expect("runs");
        assert_eq!(
            host.lines,
            vec![
                "[1, 2, 3]",
                "[3, 1, 2]",
                "true",
                "true",
                "[99, 1, 2]",
                "index 9 is outside this list of 3 item(s)",
                "1",
                "Jason",
                "[first]"
            ]
        );
    }

    #[test]
    fn collections_graduation_runs_without_flag() {
        let mut host = RecordingHost::default();
        run_source(
            "define xs = [10, 20, 30]\nmatch first(xs) { success(v) => show(v) failure(p) => show(p) }\nmatch last(xs) { success(v) => show(v) failure(p) => show(p) }\nmatch remove(xs, 1) { success(next) => show(next) failure(p) => show(p) }\ndefine empty: List<Int> = []\nmatch first(empty) { success(v) => show(v) failure(p) => show(p) }\nfunction total(values: List<Int>) -> Int { change sum = 0\nfor each v in values { sum = sum + v }\nsum }\nshow(total(xs))",
            &mut host,
        )
        .expect("runs without flag");
        assert_eq!(
            host.lines,
            vec!["10", "30", "[10, 30]", "this list is empty", "60"]
        );
    }

    #[test]
    fn modules_public_and_private() {
        let loader = |path: &str| {
            match path {
            "helpers.tc" => Some(
                "function secret(score: Int) -> Int { score + 1 }\npublic function double(score: Int) -> Int { secret(score) * 2 }"
                    .to_string(),
            ),
            _ => None,
        }
        };
        let mut host = RecordingHost::default();
        run_source_with_loader(
            "use \"helpers.tc\"\nshow(double(20))",
            &mut host,
            true,
            &loader,
        )
        .expect("runs");
        assert_eq!(host.lines, vec!["42"]);
        let mut host = RecordingHost::default();
        let denied = run_source_with_loader(
            "use \"helpers.tc\"\nshow(secret(1))",
            &mut host,
            true,
            &loader,
        );
        assert!(denied.is_err(), "private must not be callable");
        let mut host = RecordingHost::default();
        let cycle_loader = |path: &str| match path {
            "a.tc" => Some("use \"b.tc\"".to_string()),
            "b.tc" => Some("use \"a.tc\"".to_string()),
            _ => None,
        };
        let cycle = run_source_with_loader("use \"a.tc\"", &mut host, true, &cycle_loader);
        assert_eq!(cycle.expect_err("cycle").code, codes::MODULE_CYCLE);
    }

    #[test]
    fn empty_program_runs_quietly() {
        let (result, lines) = run("# nothing yet\n");
        assert!(result.is_ok());
        assert!(lines.is_empty());
    }

    #[test]
    fn text_pack_runs() {
        let mut host = RecordingHost::default();
        let result = run_source_with_loader_packs(
            "define name = \"Jason\"\nshow(\"Hi {name}, {1 + 2}\")\nshow(join(split(\"a,b\", \",\"), \"-\"))",
            &mut host, false, true, false, &|_| None);
        assert!(result.is_ok());
        assert_eq!(host.lines, vec!["Hi Jason, 3", "a-b"]);
    }

    #[test]
    fn modules_super_hardening() {
        let loader = |path: &str| match path {
            "a.tc" => Some(
                "use \"sub/b.tc\"\npublic function via_a(x: Int) -> Int { from_b(x) + 1 }"
                    .to_string(),
            ),
            "sub/b.tc" => {
                Some("use \"c.tc\"\npublic function from_b(x: Int) -> Int { deep(x) }".to_string())
            }
            "sub/c.tc" => Some("public function deep(x: Int) -> Int { x * 2 }".to_string()),
            "clash.tc" => Some("public function via_a(x: Int) -> Int { x }".to_string()),
            "toplevel.tc" => Some("show(1)\npublic function f(x: Int) -> Int { x }".to_string()),
            _ => None,
        };
        // Nested relative paths resolve beside the importing file;
        // transitive publics are not re-exported.
        let mut host = RecordingHost::default();
        assert!(
            run_source_with_loader("use \"a.tc\"\nshow(via_a(20))", &mut host, true, &loader)
                .is_ok()
        );
        assert_eq!(host.lines, vec!["41"]);
        let mut host = RecordingHost::default();
        assert!(
            run_source_with_loader("use \"a.tc\"\nshow(from_b(1))", &mut host, true, &loader)
                .is_err()
        );
        let mut host = RecordingHost::default();
        assert!(
            run_source_with_loader("use \"a.tc\"\nshow(deep(1))", &mut host, true, &loader)
                .is_err()
        );
        // Diamond / duplicate use merges once.
        let mut host = RecordingHost::default();
        assert!(run_source_with_loader(
            "use \"a.tc\"\nuse \"a.tc\"\nshow(via_a(1))",
            &mut host,
            true,
            &loader
        )
        .is_ok());
        // Clash, top-level, use-not-at-top diagnostics.
        let mut host = RecordingHost::default();
        assert_eq!(
            run_source_with_loader("use \"a.tc\"\nuse \"clash.tc\"", &mut host, true, &loader)
                .unwrap_err()
                .code,
            codes::MODULE_NAME_CLASH
        );
        let mut host = RecordingHost::default();
        assert_eq!(
            run_source_with_loader("use \"toplevel.tc\"", &mut host, true, &loader)
                .unwrap_err()
                .code,
            codes::MODULE_TOP_LEVEL
        );
        let mut host = RecordingHost::default();
        assert_eq!(
            run_source_with_loader("show(1)\nuse \"a.tc\"", &mut host, true, &loader)
                .unwrap_err()
                .code,
            codes::USE_NOT_AT_TOP
        );
    }

    #[test]
    fn modules_minimum_public_define_and_namespace() {
        // 0.104: public define constants (flat + namespaced),
        // private define hidden, opt-in `as` namespace, qualified
        // record type/value/pattern, shadowing, transitive alias
        // not re-exported, parent-directory import.
        let loader = |path: &str| {
            match path {
            "helpers.tc" => Some(
                "define secret = 1\npublic define limit = 10\npublic record Person { age: Int }\npublic function double(x: Int) -> Int { x * 2 + secret }\npublic function shadow(limit: Int) -> Int { limit + 1 }"
                    .to_string(),
            ),
            "sub/a.tc" => Some(
                "use \"../helpers.tc\" as h\npublic function via(x: Int) -> Int { h.double(x) + h.limit }"
                    .to_string(),
            ),
            "change.tc" => Some("change x = 1".to_string()),
            _ => None,
        }
        };
        let ok_cases: &[(&str, &[&str])] = &[
            ("use \"helpers.tc\"\nshow(limit)\nshow(double(20))\nshow(shadow(5))", &["10", "41", "6"]),
            ("use \"helpers.tc\" as helpers\nuse \"helpers.tc\" as other\nshow(helpers.limit)\nshow(helpers.double(20))\nshow(other.limit)", &["10", "41", "10"]),
            ("use \"helpers.tc\" as helpers\ndefine p: helpers.Person = helpers.Person { age: 9 }\nshow(p.age)\nmatch p { helpers.Person { age: years } => show(years) }", &["9", "9"]),
            // Local binding shadows the namespace name afterwards.
            ("use \"helpers.tc\" as helpers\nshow(helpers.limit)\ndefine helpers = 5\nshow(helpers)", &["10", "5"]),
            ("use \"sub/a.tc\"\nshow(via(20))", &["51"]),
            ("use stdlib text as words\nshow(words.shout(\"hi\"))", &["HI!"]),
        ];
        for (source, expected) in ok_cases {
            let mut host = RecordingHost::default();
            run_source_with_loader(source, &mut host, false, &loader)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
            assert_eq!(host.lines, *expected, "{source}");
        }
        let err_cases: &[(&str, &str)] = &[
            ("use \"helpers.tc\"\nshow(secret)", codes::UNKNOWN_NAME),
            (
                "use \"helpers.tc\" as helpers\nshow(limit)",
                codes::UNKNOWN_NAME,
            ),
            ("use \"helpers.tc\"\nlimit = 3", codes::CANNOT_CHANGE_DEFINE),
            (
                "use \"helpers.tc\"\ndefine limit = 3",
                codes::MODULE_NAME_CLASH,
            ),
            ("use \"sub/a.tc\"\nshow(h.limit)", codes::UNKNOWN_NAME),
            ("use \"change.tc\"", codes::MODULE_TOP_LEVEL),
        ];
        for (source, code) in err_cases {
            let mut host = RecordingHost::default();
            assert_eq!(
                run_source_with_loader(source, &mut host, false, &loader)
                    .unwrap_err()
                    .code,
                *code,
                "{source}"
            );
        }
    }

    #[test]
    fn text_and_modules_graduated_without_flags() {
        let loader = |path: &str| match path {
            "helpers.tc" => Some("public function double(x: Int) -> Int { x * 2 }".to_string()),
            _ => None,
        };
        let mut host = RecordingHost::default();
        let result = run_source_with_loader(
            "use \"helpers.tc\"\ndefine name = \"Jason\"\nshow(\"Hi {name}: {double(21)}\")\nshow(join([], \",\"))",
            &mut host, false, &loader);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines, vec!["Hi Jason: 42", ""]);
    }

    #[test]
    fn malformed_input_never_panics() {
        // Table-driven (0.85.0 panic audit): every case must be a
        // plain diagnostic, never a panic/OOM. Count asserted so
        // cases cannot silently drop out of the table.
        let cases = [
            "show(",
            "show(1 +",
            "define = 5",
            "function f( { }",
            "if true show(1)",
            "[1,2",
            "record { }",
            "show(\"unterminated)",
            "change xs = [1,]\nshow(xs[)",
            "match 5 { }",
            "use stdlib nope",
            "allow internet\nshow(1)",
            "show(1 $ 2)",
            "define x = {",
            "show()",
            "show(1, 2)",
            "define x = ",
            "change = 3",
            "x = 3",
            "function f() -> Int { }",
            "function f(x: Int) -> Int { f() }",
            "show(unknown_name)",
            "define x = 1\ndefine x = 2",
            "define x = 1\nx = 2",
            "show(\"a\" - \"b\")",
            "show(true + 1)",
            "if 1 { show(1) }",
            "while 1 { break }",
            "break",
            "continue",
            "return 5",
            "show(1 / 0)",
            "show(1 % 0)",
            "show(9223372036854775807 + 1)",
            "show(99999999999999999999999)",
            "show(1.0e10000)",
            "show(1.0e-10000)",
            "change xs = [1]\nshow(xs[5])",
            "change xs = [1]\nshow(xs[-1])",
            "change xs = [1]\nxs[5] = 9",
            "define xs = [1]\nxs[0] = 9",
            "show(\"abc\"[0])",
            "show(length(5))",
            "show(append(5, 1))",
            "show(first([]))",
            "define x: Option<Int> = some(",
            "define x = some(1)",
            "define x = none",
            "define x: Option<Int> = none\nshow(x)",
            "define x: Option<Int> = some(1)\nmatch x { some(v) => show(v) }",
            "define x: Result<Int, Text> = success(1)\nshow(x)",
            "match success(1) { success(v) => show(v) }",
            "show(try success(1))",
            "record P { age: Int }\ndefine p = P { age: 1 }\nshow(p.name)",
            "record P { age: Int }\ndefine p = P { age: 1 }\np.age = 2",
            "record P { age: Int }\nchange p = P { age: 1 }\np.age = \"x\"",
            "define m = {\"a\": 1}\nshow(m[\"b\"])",
            "show({1: 2, true: 3})",
            "show(\"hi {nope}\")",
            "show(\"hi {1 +}\")",
            "show(\"bad \\q escape\")",
            "when 5 { show(1) }",
            "define t = prepare 5",
            "show(await 5)",
            "use \"missing.tc\"\nshow(1)",
            "show(1) use stdlib text",
            "function f() -> Int { \"x\" }\nshow(f())",
            "function f() -> Int { if true { 1 } }\nshow(f())",
            "show(sin(30))",
            "show(square_root(-1))",
            "define f = function(x: Int) -> Int { x }\nshow(f(\"a\"))",
            "change s = \"a\"\ns = s + 1",
            "show(1 < 2 < 3)",
            "show(not 1)",
            "show(1 and true)",
            "allow files files\nshow(1)",
            "public show(1)",
        ];
        let mut checked = 0;
        for source in cases {
            let (result, _) = run(source);
            assert!(result.is_err(), "expected diagnostic, got ok: {source:?}");
            checked += 1;
        }
        // Deep nesting: TC006, not a stack overflow.
        let deep = format!("show({}1{})", "(".repeat(500), ")".repeat(500));
        assert!(run(&deep).0.is_err());
        checked += 1;
        assert_eq!(checked, 78);
    }

    #[test]
    fn memory_growth_guard_is_a_plain_diagnostic() {
        // Text doubling hits TC108 in ~24 steps, not OOM.
        let (result, _) = run(
            "change s = \"0123456789\"\nchange i = 0\nwhile i < 40 { s = s + s\ni = i + 1 }\nshow(length(s))",
        );
        assert_eq!(result.expect_err("text cap").code, codes::MEMORY_LIMIT);
        // Split of a >1M-char text hits the list cap.
        let (result, _) = run(
            "change s = \"0123456789\"\nchange i = 0\nwhile i < 17 { s = s + s\ni = i + 1 }\nshow(length(split(s, \"\")))",
        );
        assert_eq!(result.expect_err("split cap").code, codes::MEMORY_LIMIT);
        // Decimal scale pushed far out displays scientifically,
        // never as millions of zeros.
        let (result, lines) =
            run("change a = 1.0e100\nchange i = 0\nwhile i < 20 { a = a * a\ni = i + 1 }\nshow(a)");
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains('e'), "scientific display: {}", lines[0]);
        assert!(lines[0].len() < 40, "short display: {}", lines[0]);
    }

    #[test]
    fn aggregate_heap_budget_is_tc108() {
        // Each text/list is individually legal; together they
        // pass the 256MiB live budget (ADR 0032).
        let (result, _) = run(
            "change s = \"0123456789\"\nchange i = 0\nwhile i < 18 { s = s + s\ni = i + 1 }\nchange xs: List<Text> = []\nchange j = 0\nwhile j < 120 { xs = append(xs, s)\nj = j + 1 }\nshow(length(xs))",
        );
        assert_eq!(result.expect_err("aggregate cap").code, codes::MEMORY_LIMIT);
    }

    #[test]
    fn aggregate_heap_many_small_values_is_tc108() {
        // Regression (review A4): the aggregate check only
        // triggered on a single store over 1 MB, so retaining
        // many values just under that size bypassed the
        // 256 MiB budget. `s` is 655,360 bytes; 450 retained
        // copies are ~295 MB. Runs through tools/runtime.tc
        // (embedded via include_str! in driver.rs), where the
        // copies share one heap id, so this stays cheap.
        const BUILD: &str =
            "change s = \"0123456789\"\nchange i = 0\nwhile i < 16 { s = s + s\ni = i + 1 }\n";
        // (case, source after BUILD, expected output or TC108)
        let cases: &[(&str, &str, Option<&str>)] = &[
            (
                "append many under 1 MB each",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 450 { xs = append(xs, s)\nj = j + 1 }\nshow(length(xs))",
                None,
            ),
            (
                "append under budget in total",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 100 { xs = append(xs, s)\nj = j + 1 }\nshow(length(xs))",
                Some("100"),
            ),
            (
                "append small lists holding large texts",
                "change xs: List<List<Text>> = []\nchange j = 0\nwhile j < 220 { xs = append(xs, [s, s])\nj = j + 1 }\nshow(length(xs))",
                None,
            ),
            (
                "index-assign many under 1 MB each",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 450 { xs = append(xs, \"\")\nj = j + 1 }\nchange k = 0\nwhile k < 450 { xs[k] = s\nk = k + 1 }\nshow(length(xs))",
                None,
            ),
            (
                "churn retaining one copy never fails",
                "change t = s\nchange j = 0\nwhile j < 600 { t = s\nj = j + 1 }\nshow(length(t))",
                Some("655360"),
            ),
        ];
        let mut assertions = 0;
        for (name, body, expected) in cases {
            let (result, lines) = run(&format!("{BUILD}{body}"));
            match expected {
                Some(output) => {
                    assert!(result.is_ok(), "{name}: {result:?}");
                    assert_eq!(lines, vec![output.to_string()], "{name}");
                    assertions += 2;
                }
                None => {
                    assert_eq!(result.expect_err(name).code, codes::MEMORY_LIMIT, "{name}");
                    assertions += 1;
                }
            }
        }
        assert_eq!(assertions, 7);
    }

    #[test]
    fn aggregate_heap_bootstrap_mirror_charges_small_stores() {
        // The Rust bootstrap mirror of the same trigger, at a
        // small explicit heap cap so the test allocates
        // megabytes, not the full 256 MiB budget. `s` is
        // 655,360 bytes; the cap is 10,000,000.
        const BUILD: &str =
            "change s = \"0123456789\"\nchange i = 0\nwhile i < 16 { s = s + s\ni = i + 1 }\n";
        let run_capped = |body: &str| {
            let program = load_program(&format!("{BUILD}{body}"), &|_| None).expect("load");
            tango_semantics::check(&program).expect("check");
            let mut host = RecordingHost::default();
            let caps = Limits {
                heap_bytes: 10_000_000,
                ..Limits::BOOTSTRAP
            };
            let result = execute_with_limits(&program, &mut host, caps, false);
            (result, host.lines)
        };
        let cases: &[(&str, &str, Option<&str>)] = &[
            (
                "append many under 1 MB each",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 20 { xs = append(xs, s)\nj = j + 1 }\nshow(length(xs))",
                None,
            ),
            (
                "append under cap in total",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 10 { xs = append(xs, s)\nj = j + 1 }\nshow(length(xs))",
                Some("10"),
            ),
            (
                "index-assign many under 1 MB each",
                "change xs: List<Text> = []\nchange j = 0\nwhile j < 20 { xs = append(xs, \"\")\nj = j + 1 }\nchange k = 0\nwhile k < 20 { xs[k] = s\nk = k + 1 }\nshow(length(xs))",
                None,
            ),
            (
                "churn retaining one copy never fails",
                "change t = s\nchange j = 0\nwhile j < 100 { t = s\nj = j + 1 }\nshow(length(t))",
                Some("655360"),
            ),
        ];
        let mut assertions = 0;
        for (name, body, expected) in cases {
            let (result, lines) = run_capped(body);
            match expected {
                Some(output) => {
                    assert!(result.is_ok(), "{name}: {result:?}");
                    assert_eq!(lines, vec![output.to_string()], "{name}");
                    assertions += 2;
                }
                None => {
                    assert_eq!(result.expect_err(name).code, codes::MEMORY_LIMIT, "{name}");
                    assertions += 1;
                }
            }
        }
        assert_eq!(assertions, 6);
    }

    #[test]
    fn file_sandbox_bounds_and_symlinks() {
        struct FileHost {
            root: std::path::PathBuf,
            lines: Vec<String>,
        }
        impl Host for FileHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn allow_files(&self) -> bool {
                true
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        let base = std::env::temp_dir().join(format!("tango-sandbox-{}", std::process::id()));
        let root = base.join("program");
        let outside = base.join("outside");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::fs::write(root.join("sub/note.txt"), "inside").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("link.txt")).unwrap();
            std::os::unix::fs::symlink(&outside, root.join("linkdir")).unwrap();
            std::os::unix::fs::symlink(root.join("sub/note.txt"), root.join("inner-link.txt"))
                .unwrap();
        }
        // Path forms: only plain relative names resolve.
        let mut cases = 0;
        for bad in [
            "",
            ".",
            "..",
            "../outside/secret.txt",
            "sub/../../outside/secret.txt",
            "/etc/passwd",
            "C:/secret.txt",
            "C:\\secret.txt",
            "\\\\server\\share",
            "sub\\note.txt",
        ] {
            assert!(
                sandbox_path(&root, bad).is_none(),
                "escape accepted: {bad:?}"
            );
            cases += 1;
        }
        for good in ["note.txt", "./note.txt", "sub/note.txt", "sub/new.txt"] {
            assert!(
                sandbox_path(&root, good).is_some(),
                "plain path refused: {good}"
            );
            cases += 1;
        }
        #[cfg(unix)]
        for linked in ["link.txt", "linkdir/secret.txt", "inner-link.txt"] {
            assert!(
                sandbox_path(&root, linked).is_none(),
                "symlink followed: {linked}"
            );
            cases += 1;
        }
        // End to end through the built-ins.
        let run_file = |source: &str| {
            let mut host = FileHost {
                root: root.clone(),
                lines: Vec::new(),
            };
            let result = run_source(source, &mut host);
            (result, host.lines)
        };
        let (result, lines) = run_file(
            "allow files\nmatch read_file(\"sub/note.txt\") { success(t) => show(t) failure(e) => show(e) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["inside"]);
        cases += 1;
        #[cfg(unix)]
        for source in [
            "allow files\nmatch read_file(\"link.txt\") { success(t) => show(t) failure(e) => show(\"refused\") }",
            "allow files\nmatch read_file(\"linkdir/secret.txt\") { success(t) => show(t) failure(e) => show(\"refused\") }",
            "allow files\nmatch write_file(\"link.txt\", \"pwned\") { success(t) => show(t) failure(e) => show(\"refused\") }",
            "allow files\nshow(file_exists(\"link.txt\"))",
        ] {
            let (result, lines) = run_file(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert!(
                lines == vec!["refused"] || lines == vec!["false"],
                "{source}: {lines:?}"
            );
            cases += 1;
        }
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "secret",
            "outside file untouched"
        );
        // Write + append inside, directory is not a file.
        let (result, lines) = run_file(
            "allow files\nmatch write_file(\"sub/new.txt\", \"a\") { success(t) => show(t) failure(e) => show(e) }\nmatch append_file(\"sub/new.txt\", \"b\") { success(t) => show(t) failure(e) => show(e) }\nshow(file_exists(\"sub\"))\nshow(file_exists(\"sub/new.txt\"))",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["saved", "saved", "false", "true"]);
        assert_eq!(
            std::fs::read_to_string(root.join("sub/new.txt")).unwrap(),
            "ab"
        );
        cases += 4;
        // Oversized file refused by size before loading; append
        // past the cap refused without partial write.
        let big = root.join("big.txt");
        std::fs::File::create(&big)
            .unwrap()
            .set_len((MAX_TEXT_BYTES + 1) as u64)
            .unwrap();
        for source in [
            "allow files\nmatch read_file(\"big.txt\") { success(t) => show(\"read\") failure(e) => show(e) }",
            "allow files\nmatch append_file(\"big.txt\", \"x\") { success(t) => show(t) failure(e) => show(e) }",
        ] {
            let (result, lines) = run_file(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert!(lines[0].contains("too large"), "{lines:?}");
            cases += 1;
        }
        assert_eq!(
            std::fs::metadata(&big).unwrap().len(),
            (MAX_TEXT_BYTES + 1) as u64
        );
        // Bounds constants are the spec values.
        assert_eq!(MAX_LOOP_ITERATIONS, 1_000_000);
        assert_eq!(MAX_STATEMENTS, 50_000_000);
        assert_eq!(MAX_LIST_ITEMS, 1_000_000);
        assert_eq!(MAX_TEXT_BYTES, 10_000_000);
        assert_eq!(MAX_CALL_DEPTH, 256);
        cases += 5;
        assert!(cases >= 25, "cases: {cases}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn error_table_cases() {
        for (source, code) in [
            ("show(1/0)", "TC104"),
            ("change xs=[1]\nshow(xs[9])", "TC107"),
            ("define x=1\nx=2", "TC202"),
            ("show(nope)", "TC201"),
            ("show(\"a\"+1)", "TC204"),
            ("show(sin(30))", "TC211"),
            ("show(9223372036854775807+1)", "TC101"),
            ("function f() -> Int { \"x\" }\nshow(f())", "TC210"),
            ("change xs=[]\nshow(first(xs))", "TC215"),
            ("show(1 +)", "TC"),
            ("define x: Int = \"hi\"", "TC"),
            ("show(length(5))", "TC"),
        ] {
            let (result, _) = run(source);
            assert!(
                format!("{:?}", result.expect_err(source)).contains(code),
                "{source}"
            );
        }
    }

    #[test]
    fn value_table_cases() {
        for (source, expected) in [
            ("show(1 + 2 * 3)", "7"),
            ("show((1 + 2) * 3)", "9"),
            ("show(10 % 3)", "1"),
            ("show(7 / 2)", "3.5"),
            ("show(0.1 + 0.2)", "0.3"),
            ("show(1_000 + 1)", "1001"),
            ("show(true and false)", "false"),
            ("show(not true)", "false"),
            ("show(3 > 2)", "true"),
            ("show(\"a\" + \"b\")", "ab"),
            ("show(length(\"hello\"))", "5"),
            ("show(upper(\"hi\"))", "HI"),
            ("show(lower(\"HI\"))", "hi"),
            ("show(trim(\"  x  \"))", "x"),
            ("show(contains(\"hello\", \"ell\"))", "true"),
            ("show(starts_with(\"hello\", \"he\"))", "true"),
            ("show(ends_with(\"hello\", \"lo\"))", "true"),
            ("show(replace(\"aaa\", \"a\", \"b\"))", "bbb"),
            ("show(join([\"a\", \"b\"], \"-\"))", "a-b"),
            ("show(split(\"a,b\", \",\"))", "[a, b]"),
            ("change xs = [3, 1, 2]\nshow(sort(xs))", "[1, 2, 3]"),
            ("show(length([1, 2, 3]))", "3"),
            ("show(contains([1, 2], 2))", "true"),
            ("show(append([1], 2))", "[1, 2]"),
            (
                "function double(x: Int) -> Int { x * 2 }\nshow(double(21))",
                "42",
            ),
            (
                "change total = 0\nfor each n in [1, 2, 3] { total = total + n }\nshow(total)",
                "6",
            ),
            ("change i = 0\nwhile i < 3 { i = i + 1 }\nshow(i)", "3"),
            ("use stdlib text\nshow(text.shout(\"hi\"))", "HI!"),
            ("use stdlib maths\nshow(maths.factorial(5))", "120"),
            (
                "use stdlib text\nshow(text.title_case(\"hello WORLD\"))",
                "Hello World",
            ),
            ("show(sin(degrees(30)))", "0.5"),
            ("show(pi)", "3.1415926536"),
            ("define name = \"Jason\"\nshow(\"Hi {name}\")", "Hi Jason"),
        ] {
            let (result, lines) = run(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert_eq!(lines, vec![expected.to_string()], "{source}");
        }
    }

    #[test]
    fn diagnostic_codes_covered() {
        for (source, code) in [
            ("show(\"a\" + 1)", "TC204"),
            ("function f() -> Int { \"x\" }\nshow(f())", "TC210"),
            ("change xs: List<Text> = []\nshow(first(xs))", "TC215"),
        ] {
            let (result, _) = run(source);
            assert!(format!("{:?}", result.expect_err(source)).contains(code));
        }
        let (_, lines) = run("show(length(\"\"))\nshow(1 == 1.0)");
        assert_eq!(lines, vec!["0".to_string(), "true".to_string()]);
    }

    #[test]
    fn hardening_probes_stay_fixed() {
        // Super-hardening probes, now permanent regression tests.
        for (source, code) in [
            ("show(1 / 0)", "TC104"),
            ("change xs = [1]\nshow(xs[5])", "TC107"),
            ("define x = 1\nx = 2", "TC202"),
            ("show(unknown)", "TC201"),
            ("show(9223372036854775807 + 1)", "TC101"),
            ("show(sin(30))", "TC211"),
        ] {
            let (result, _) = run(source);
            let err = result.expect_err(source);
            assert!(format!("{err:?}").contains(code), "{source}: {err:?}");
        }
        let (_, lines) = run("show(0.1 + 0.2)\nshow([1, 2] == [1, 2])");
        assert_eq!(lines, vec!["0.3".to_string(), "true".to_string()]);
    }

    #[test]
    fn session_state_survives_taps() {
        let source = "change count = 0\nfunction on_tap(label: Text) -> Unit { count = count + 1; show(count) }\n";
        let mut host = RecordingHost::default();
        let mut session = Session::start(source, &mut host).expect("start");
        session.tap("7", &mut host).expect("tap1");
        session.tap("8", &mut host).expect("tap2");
        assert_eq!(host.lines, vec!["1".to_string(), "2".to_string()]);
    }

    #[test]
    fn calculator_equals_evaluates_and_clear_resets() {
        // The real keypad program, tapped through a Session.
        // Each case: taps, then the last line shown. 14 cases.
        let source = include_str!("../../../apps/calculator/screen.tc");
        let cases: &[(&[&str], &str)] = &[
            (&["7", "+", "8", "="], "15"),
            (&["2", "*", "3", "+", "4", "="], "10"), // * before +
            (&["1", "0", "-", "2", "*", "3", "="], "4"),
            (&["8", "/", "2", "/", "2", "="], "2"), // left to right
            (&["-", "5", "+", "5", "="], "0"),      // leading minus
            (&["5", "*", "-", "3", "="], "-15"),    // sign after operator
            (&["0", ".", "1", "+", "0", ".", "2", "="], "0.3"), // exact Decimal
            (&["9", "/", "4", "="], "2.25"),
            (&["7", "+", "8", "=", "+", "5", "="], "20"), // chain from result
            (&["7", "+", "8", "C"], "0"),                 // clear
            (&["7", "+", "8", "C", "2", "+", "2", "="], "4"),
            (&["="], "Type a sum first"),
            (
                &["7", "+", "="],
                "That is not a sum I can work out — press C and try again",
            ),
            (
                &["1", "/", "0", "="],
                "Cannot divide by zero — press C and try again",
            ),
        ];
        assert_eq!(cases.len(), 14);
        for (taps, expected) in cases {
            let mut host = RecordingHost::default();
            let mut session = Session::start(source, &mut host).expect("start");
            for tap in *taps {
                session.tap(tap, &mut host).expect("tap");
            }
            assert_eq!(
                host.lines.last().map(String::as_str),
                Some(*expected),
                "{taps:?}"
            );
        }
        // After a bad sum the display clears, so the next sum is fresh.
        let mut host = RecordingHost::default();
        let mut session = Session::start(source, &mut host).expect("start");
        for tap in [".", ".", "=", "2", "+", "2", "="] {
            session.tap(tap, &mut host).expect("tap");
        }
        assert_eq!(host.lines.last().map(String::as_str), Some("4"));
    }

    #[test]
    fn breakout_taps_move_ball_and_paddle() {
        let source = include_str!("../../../apps/breakout/screen.tc");
        let mut host = RecordingHost::default();
        let mut session = Session::start(source, &mut host).expect("start");
        session.tap("left", &mut host).expect("left");
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 121 450 70 10 white"));
        session.tap("start", &mut host).expect("start tap");
        session.tap("frame", &mut host).expect("frame");
        let line = host.lines.last().unwrap().clone();
        assert!(line.starts_with("draw:clear black;"), "{line}");
        assert!(line.contains("circle 183 296 8 yellow"), "{line}");
        assert!(line.contains("Score 0 Lives 3"), "{line}");
        // Many frames: ball bounces, never panics, always draws.
        for _ in 0..200 {
            session.tap("frame", &mut host).expect("frame loop");
            assert!(host.lines.last().unwrap().starts_with("draw:"));
        }
        let (result, lines) = run("use stdlib game\nshow(game.canvas(360, 480))\nshow(game.frame(game.circle(1, 2, 3, \"red\")))");
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines[0], "<canvas id=game width=360 height=480></canvas>");
        assert_eq!(lines[1], "draw:circle 1 2 3 red");
        // Drag clamps at both edges; bad drag is ignored safely.
        let mut host = RecordingHost::default();
        let mut s = Session::start(source, &mut host).expect("start");
        s.tap("drag:180", &mut host).unwrap();
        assert!(host.lines.last().unwrap().contains("rect 145 450"));
        s.tap("drag:9999", &mut host).unwrap();
        assert!(host.lines.last().unwrap().contains("rect 290 450"));
        s.tap("drag:-50", &mut host).unwrap();
        assert!(host.lines.last().unwrap().contains("rect 0 450"));
        s.tap("drag:evil", &mut host).unwrap();
        assert!(host.lines.last().unwrap().starts_with("draw:"));
        // Long play: lives/win/reset never panic, beeps appear.
        let mut beeps = 0;
        s.tap("start", &mut host).unwrap();
        for _ in 0..3000 {
            s.tap("frame", &mut host).unwrap();
            let l = host.lines.last().unwrap();
            assert!(l.starts_with("draw:"), "{l}");
            if l.contains("beep ") {
                beeps += 1;
            }
            if l.contains("Tap Start") || l.contains("Game Over") || l.contains("You Win") {
                s.tap("start", &mut host).unwrap();
            }
        }
        assert!(beeps > 0, "bounce/brick beeps expected");
        // Lives drop 3 -> 2 -> 1 -> 0 with paddle left alone,
        // then Start resets to 3. Regression: lives looked stuck
        // at 3 on device (static page heading, fixed in shell).
        let mut host = RecordingHost::default();
        let mut game = Session::start(source, &mut host).expect("start");
        for expected_lives in [2, 1, 0] {
            game.tap("start", &mut host).unwrap();
            let mut dropped = false;
            for _ in 0..1000 {
                game.tap("frame", &mut host).unwrap();
                let line = host.lines.last().unwrap();
                if line.contains(&format!("Lives {expected_lives}")) {
                    if expected_lives == 0 {
                        assert!(line.contains("Game Over"), "{line}");
                    } else {
                        assert!(line.contains("Tap Start"), "{line}");
                    }
                    dropped = true;
                    break;
                }
            }
            assert!(dropped, "lives never reached {expected_lives}");
        }
        // Game over is shown, progress existed, Start full-resets.
        let over = host.lines.last().unwrap().clone();
        assert!(over.contains("Game Over"), "{over}");
        assert!(!over.contains("Score 0 "), "progress expected: {over}");
        assert!(over.matches("orange").count() < 24, "{over}");
        game.tap("frame", &mut host).unwrap();
        assert!(host.lines.last().unwrap().contains("Game Over"));
        game.tap("start", &mut host).unwrap();
        let reset = host.lines.last().unwrap();
        assert!(reset.contains("Score 0 Lives 3"), "{reset}");
        assert_eq!(reset.matches("orange").count(), 24, "{reset}");
        assert!(!reset.contains("Game Over"), "{reset}");
    }

    #[test]
    fn emberfall_fixed_step_input_camera_sprites() {
        // Stdlib camera/sprite words: clamped camera, transform,
        // named sprite groups, unknown sprite safe fallback.
        let (result, lines) = run(
            "use stdlib game\nshow(game.camera_x(40, 1600, 360))\nshow(game.camera_x(800, 1600, 360))\nshow(game.camera_x(1590, 1600, 360))\nshow(game.screen_x(800, 620))\nshow(game.sprite(10, 20, \"knight\", 1))\nshow(game.sprite(0, 0, \"mystery\", 0))",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines[0..4], ["0", "620", "1240", "180"]);
        assert!(lines[4].contains("rect 15 32 14 16 blue"), "{}", lines[4]);
        assert_eq!(lines[5], "rect 0 0 8 8 white");

        let source = include_str!("../../../apps/emberfall/screen.tc");
        let mut host = RecordingHost::default();
        let mut game = Session::start(source, &mut host).expect("start");
        game.tap("start", &mut host).unwrap();
        assert!(host.lines.last().unwrap().contains("Score 0 Lives 3"));
        let lines_before = host.lines.len();
        game.tap("down:right", &mut host).unwrap();
        // Input taps set state only: no redraw, so a button
        // press never queues a full scene draw (1.5.1).
        assert_eq!(host.lines.len(), lines_before);
        // Fixed timestep: 8ms accumulates without moving, the
        // next 8ms runs exactly one 16ms step (hero 40 -> 44).
        game.tap("frame:8", &mut host).unwrap();
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 45 376 14 16 blue"));
        game.tap("frame:8", &mut host).unwrap();
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 49 376 14 16 blue"));
        // A 100ms stall is capped at five steps, excess dropped.
        game.tap("frame:100", &mut host).unwrap();
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 69 376 14 16 blue"));
        game.tap("frame:evil", &mut host).unwrap();
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 73 376 14 16 blue"));
        // Released input stops movement; jump leaves the ground.
        game.tap("up:right", &mut host).unwrap();
        game.tap("frame:16", &mut host).unwrap();
        assert!(host
            .lines
            .last()
            .unwrap()
            .contains("rect 73 376 14 16 blue"));
        game.tap("down:jump", &mut host).unwrap();
        game.tap("frame:16", &mut host).unwrap();
        assert!(!host
            .lines
            .last()
            .unwrap()
            .contains("rect 73 376 14 16 blue"));
        game.tap("up:jump", &mut host).unwrap();
        // Long held-right run: camera scrolls (hero screen x
        // settles near centre), gems score, banner is reached.
        game.tap("down:right", &mut host).unwrap();
        let mut won = false;
        let mut scored = false;
        for _ in 0..700 {
            game.tap("frame:16", &mut host).unwrap();
            let line = host.lines.last().unwrap();
            assert!(line.starts_with("draw:clear purple;"), "{line}");
            if line.contains("Score 10") || line.contains("Score 20") {
                scored = true;
            }
            if line.contains("Banner Reached") {
                won = true;
                break;
            }
        }
        assert!(scored, "gem should be collected on the run");
        assert!(
            won,
            "banner should be reached: {}",
            host.lines.last().unwrap()
        );
        // Start after winning resets score/lives/camera.
        game.tap("start", &mut host).unwrap();
        let reset = host.lines.last().unwrap();
        assert!(reset.contains("Score 0 Lives 3"), "{reset}");
        assert!(reset.contains("rect 45 376 14 16 blue"), "{reset}");
    }

    #[test]
    fn emberfall_multitouch_buffered_jump() {
        // 1.6.2 device report: hold Right, tap Jump — nothing;
        // wait, tap Jump — works. A quick tap's down+up can
        // both process between frames, so the press is latched.
        let source = include_str!("../../../apps/emberfall/screen.tc");
        for (hold, expect_x) in [("down:right", 49), ("down:left", 41)] {
            let mut host = RecordingHost::default();
            let mut game = Session::start(source, &mut host).expect("start");
            game.tap("start", &mut host).unwrap();
            game.tap(hold, &mut host).unwrap();
            game.tap("down:jump", &mut host).unwrap();
            game.tap("up:jump", &mut host).unwrap();
            game.tap("frame:16", &mut host).unwrap();
            let line = host.lines.last().unwrap();
            // Moved one step in the held direction AND left the
            // ground (sprite y above the grounded 376).
            assert!(
                line.contains(&format!("rect {expect_x} 364 14 16 blue")),
                "{hold}: {line}"
            );
        }
        // Drag steering plus a jump tap between frames.
        let mut host = RecordingHost::default();
        let mut game = Session::start(source, &mut host).expect("start");
        game.tap("start", &mut host).unwrap();
        game.tap("drag:300", &mut host).unwrap();
        game.tap("down:jump", &mut host).unwrap();
        game.tap("up:jump", &mut host).unwrap();
        game.tap("frame:16", &mut host).unwrap();
        assert!(
            host.lines
                .last()
                .unwrap()
                .contains("rect 49 364 14 16 blue"),
            "{}",
            host.lines.last().unwrap()
        );
        // Pointer-cancel arrives as up:<name>: held movement
        // stops, and a stale buffered press expires airborne
        // instead of jumping on landing much later.
        game.tap("up:drag", &mut host).unwrap();
        for _ in 0..40 {
            game.tap("frame:16", &mut host).unwrap();
        }
        let landed = host.lines.last().unwrap().clone();
        assert!(landed.contains(" 376 14 16 blue"), "{landed}");
        game.tap("frame:16", &mut host).unwrap();
        // Hero stays grounded (goblin patrol still moves).
        assert!(
            host.lines
                .last()
                .unwrap()
                .contains("rect 49 376 14 16 blue"),
            "{}",
            host.lines.last().unwrap()
        );
        // Goblin head drawn every animation frame, outlined
        // so it cannot vanish against green hills (1.6.2).
        for frame in 0..4 {
            let (result, lines) = run(&format!(
                "use stdlib game\nshow(game.sprite(100, 368, \"goblin\", {frame}))"
            ));
            assert!(result.is_ok(), "{result:?}");
            assert!(
                lines[0].contains("circle 114 377 10 black")
                    && lines[0].contains("circle 114 377 9 green")
                    && lines[0].contains("rect 109 375 3 3 black"),
                "frame {frame}: {}",
                lines[0]
            );
        }
    }

    #[test]
    fn game_stdlib_reusable_scenes_entities_tilemap_save_sound() {
        // One program exercising the reusable words the way a
        // second genre would: scene flow, fixed-step plan,
        // patrol/hurt entities, collision, tilemap, sound,
        // save text round-trip and its refusals.
        let (result, lines) = run(
            "use stdlib game\n\
             change scene = game.scene(\"title\")\n\
             show(game.scene_is(scene, \"title\"))\n\
             scene = game.scene_go(scene, \"playing\")\n\
             scene = game.scene_tick(scene)\n\
             scene = game.scene_tick(scene)\n\
             show(scene.tick)\n\
             show(game.scene_after(scene, 2))\n\
             show(game.steps_for(8, 0).steps)\n\
             show(game.steps_for(8, 8).steps)\n\
             show(game.steps_for(1000, 0).steps)\n\
             show(game.steps_for(0 - 50, 0).accumulator)\n\
             show(game.held_direction(true, true, 0))\n\
             show(game.held_direction(false, true, 1))\n\
             show(game.clamp_value(9, 5, 1))\n\
             change goblin = game.entity(\"goblin\", 100, 368, 28, 32, 2, 0, 3)\n\
             goblin = game.patrol_entity(goblin, 80, 101)\n\
             show(goblin.x)\n\
             show(goblin.vx)\n\
             goblin = game.hurt_entity(goblin, 3)\n\
             show(goblin.active)\n\
             show(game.entity_draw(goblin, 0, 0))\n\
             goblin = game.heal_entity(goblin, 1)\n\
             show(goblin.active)\n\
             show(game.overlaps(game.box(0, 0, 10, 10), game.box(10, 0, 10, 10)))\n\
             show(game.overlaps(game.box(0, 0, 10, 10), game.box(9, 0, 10, 10)))\n\
             show(game.contains_point(game.box(0, 0, 10, 10), 10, 5))\n\
             show(game.clamp_box(game.box(0 - 5, 999, 10, 10), 100, 100).y)\n\
             show(game.landing_top(game.box(380, 300, 24, 36), 330, [game.box(360, 330, 120, 12)]))\n\
             show(game.landing_top(game.box(380, 200, 24, 36), 230, [game.box(360, 330, 120, 12)]))\n\
             define level: List<Text> = [\"....\", \".##=\", \"GGGG\"]\n\
             show(game.tilemap_solid_at(level, 40, 50, 50))\n\
             show(game.tilemap_solid_at(level, 40, 10, 10))\n\
             show(game.tilemap_solid_at(level, 0, 50, 50))\n\
             show(game.tilemap_solid_at(level, 40, 0 - 1, 50))\n\
             show(game.tilemap_draw(level, 40, 40, 0, 80, 120))\n\
             show(game.note(99999))\n\
             show(game.tune([440, 99999]))\n\
             show(game.sound_effect(\"coin\"))\n\
             show(game.sound_effect(\"mystery\"))\n\
             match game.save_text([\"score\", \"lives\"], [40, 2]) {\n\
               success(saved) => {\n\
                 match game.save_value(saved, \"lives\") {\n\
                   some(value) => show(value)\n\
                   none => show(\"missing\")\n\
                 }\n\
                 match game.save_value(saved, \"level\") {\n\
                   some(value) => show(value)\n\
                   none => show(\"missing\")\n\
                 }\n\
               }\n\
               failure(problem) => show(problem)\n\
             }\n\
             match game.save_text([\"bad key\"], [1]) {\n\
               success(saved) => show(\"accepted\")\n\
               failure(problem) => show(problem)\n\
             }\n\
             match game.save_text([\"score\"], [1, 2]) {\n\
               success(saved) => show(\"accepted\")\n\
               failure(problem) => show(problem)\n\
             }\n\
             match game.save_value(\"not a save\", \"score\") {\n\
               some(value) => show(value)\n\
               none => show(\"refused\")\n\
             }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            [
                "true", "2", "true", "0", "1", "5", "0", "0", "1", "5", "102", "-2",
                "false", "", "true", "false", "true", "false", "90", "330", "0", "true",
                "false", "false", "false",
                "rect 0 40 40 40 gray;rect 40 40 40 40 gray;rect 0 80 40 40 green;rect 40 80 40 40 green",
                "beep 2000", "beep 440;beep 2000", "beep 880;beep 1320", "", "2",
                "missing", "save keys use letters, digits and underscores",
                "save_text needs one value for every key", "refused",
            ]
            .iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
        );

        // Save/load through the file sandbox: granted host
        // round-trips, denied host is a failure value.
        struct SaveHost {
            root: std::path::PathBuf,
            lines: Vec<String>,
            granted: bool,
        }
        impl Host for SaveHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn allow_files(&self) -> bool {
                self.granted
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        let root = std::env::temp_dir().join(format!("tango-game-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let source = "allow files\nuse stdlib game\nmatch game.save_game(\"save.txt\", [\"best\"], [60]) { success(done) => show(\"saved\") failure(problem) => show(problem) }\nmatch game.load_game(\"save.txt\") { success(saved) => { match game.save_value(saved, \"best\") { some(value) => show(value) none => show(\"missing\") } } failure(problem) => show(problem) }";
        let mut granted = SaveHost {
            root: root.clone(),
            lines: Vec::new(),
            granted: true,
        };
        let result = run_source(source, &mut granted);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(granted.lines, ["saved", "60"]);
        let mut denied = SaveHost {
            root: root.clone(),
            lines: Vec::new(),
            granted: false,
        };
        let result = run_source(source, &mut denied);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(denied.lines.len(), 2, "{:?}", denied.lines);
        assert!(!denied.lines.contains(&"saved".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn game_particles_and_save_slots_v2() {
        // 1.7.0: deterministic capped particles; v2 saves with
        // checksum, v1 upgrade read, slots 1..8, backup fallback
        // on corruption, denied host = failure value.
        let (result, lines) = run(
            "use stdlib game\ndefine sparks = game.burst(100, 50, 100, \"yellow\")\nshow(length(sparks))\ndefine stepped = game.particles_step(sparks, 1)\nshow(stepped[0].x)\nshow(stepped[0].life)\nshow(length(game.particles_add(sparks, sparks)))\nshow(game.particles_draw([game.particle(10, 20, 0, 0, 20, \"pink\")], 3))\nshow(game.particles_draw([game.particle(10, 20, 0, 0, 0, \"red\")], 0))\nmatch game.save_text([\"score\"], [40]) { success(saved) => { show(game.save_ok(saved))\nshow(game.save_ok(replace(saved, \"score=40\", \"score=41\"))) } failure(problem) => show(problem) }\nshow(game.save_ok(\"tango-save-1\\nbest=7\"))\nmatch game.save_value(\"tango-save-1\\nbest=7\", \"best\") { some(value) => show(value) none => show(\"missing\") }\nmatch game.save_slot_file(9) { success(file) => show(file) failure(problem) => show(problem) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            [
                "64",
                "95",
                "13",
                "128",
                "circle 7 20 4 white",
                "",
                "true",
                "false",
                "true",
                "7",
                "save slots are 1 to 8"
            ]
        );
        struct SlotHost {
            root: std::path::PathBuf,
            lines: Vec<String>,
            granted: bool,
        }
        impl Host for SlotHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn allow_files(&self) -> bool {
                self.granted
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        let root = std::env::temp_dir().join(format!("tango-slot-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let source = "allow files\nuse stdlib game\nmatch game.save_to_slot(1, [\"best\"], [10]) { success(done) => show(\"saved1\") failure(problem) => show(problem) }\nmatch game.save_to_slot(1, [\"best\"], [20]) { success(done) => show(\"saved2\") failure(problem) => show(problem) }\nmatch game.load_from_slot(1) { success(saved) => { match game.save_value(saved, \"best\") { some(value) => show(value) none => show(\"missing\") } } failure(problem) => show(problem) }\nmatch game.load_from_slot(8) { success(saved) => show(\"found\") failure(problem) => show(problem) }";
        let mut granted = SlotHost {
            root: root.clone(),
            lines: Vec::new(),
            granted: true,
        };
        assert!(run_source(source, &mut granted).is_ok());
        assert_eq!(
            granted.lines,
            ["saved1", "saved2", "20", "no valid save in slot 8"]
        );
        // Corrupt the slot: backup (best=10) must answer.
        std::fs::write(root.join("slot1.save"), "torn").unwrap();
        let mut again = SlotHost {
            root: root.clone(),
            lines: Vec::new(),
            granted: true,
        };
        let load_only = "allow files\nuse stdlib game\nmatch game.load_from_slot(1) { success(saved) => { match game.save_value(saved, \"best\") { some(value) => show(value) none => show(\"missing\") } } failure(problem) => show(problem) }";
        assert!(run_source(load_only, &mut again).is_ok());
        assert_eq!(again.lines, ["10"]);
        let mut denied = SlotHost {
            root: root.clone(),
            lines: Vec::new(),
            granted: false,
        };
        assert!(run_source(source, &mut denied).is_ok());
        assert!(
            denied.lines.iter().all(|line| line.contains("not allowed")),
            "{:?}",
            denied.lines
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn game_speed_pass_tables_and_save_checksum_compatibility() {
        // 1.12.0 speed pass: steps_for arithmetic, literal
        // sound effects, split-index checksum and the
        // single-parse save loader must give exactly the
        // values the slower code gave — in particular a
        // v2 save written before the pass still verifies
        // (checksum 882630 / 394254 / 3659 / 3667 below are
        // the old scan's values, stray characters included).
        let (result, lines) = run(
            "use stdlib game\ndefine a = game.steps_for(33, 0)\nshow(a.steps)\nshow(a.accumulator)\ndefine b = game.steps_for(16, 15)\nshow(b.steps)\nshow(b.accumulator)\ndefine c = game.steps_for(100, 0)\nshow(c.steps)\nshow(c.accumulator)\ndefine d = game.steps_for(1000, 15)\nshow(d.steps)\nshow(d.accumulator)\ndefine e = game.steps_for(0 - 50, 0)\nshow(e.steps)\nshow(e.accumulator)\nshow(game.sound_effect(\"jump\"))\nshow(game.sound_effect(\"coin\"))\nshow(game.sound_effect(\"hurt\"))\nshow(game.sound_effect(\"win\"))\nshow(game.sound_effect(\"lose\"))\nshow(game.sound_effect(\"click\"))\nshow(game.sound_effect(\"nope\"))\nmatch game.save_text([\"best\", \"score\"], [55, 55]) { success(saved) => show(saved) failure(problem) => show(problem) }\nshow(game.save_ok(\"tango-save-2\\nversion=2\\nbest=55\\nscore=55\\nchecksum=882630\"))\nshow(game.save_ok(\"tango-save-2\\nversion=2\\nbest=56\\nscore=55\\nchecksum=882630\"))\nshow(game.save_ok(\"tango-save-2\\nversion=2\\nbest=5~\\nchecksum=3659\"))\nshow(game.save_ok(\"tango-save-2\\nversion=2\\nbest=5\u{20ac}\\nchecksum=3667\"))\ndefine legacy = game.save_data_from_saved(\"tango-save-1\\nbest=77\\nsound=0\")\nshow(legacy.best)\nshow(legacy.sound)\nshow(legacy.top[0])\ndefine full = game.save_data_from_saved(\"tango-save-2\\nversion=2\\nbest=55\\nscore=55\\nsound=1\\nname_code=0\\ntop1=55\\ntop2=0\\ntop3=0\\ntop4=0\\ntop5=0\\nchecksum=394254\")\nshow(full.best)\nshow(full.top[0])\ndefine dup = game.save_data_from_saved(\"tango-save-1\\nbest=10\\nbest=99\\nsound=7\\nname_code=-5\")\nshow(dup.best)\nshow(dup.sound)\nshow(dup.name_code)\ndefine bad_first = game.save_data_from_saved(\"tango-save-1\\nbest=oops\\nbest=99\")\nshow(bad_first.best)\ndefine no_top1 = game.save_data_from_saved(\"tango-save-1\\nbest=30\\ntop1=0\\ntop2=50\")\nshow(no_top1.best)\nshow(no_top1.top[0])\nshow(no_top1.top[1])\ndefine garbage = game.save_data_from_saved(\"garbage\")\nshow(garbage.best)\nshow(game.save_data_name(garbage))\ndefine sparks = game.particles_add([], game.burst(100, 50, 3, \"yellow\"))\nshow(length(sparks))\nshow(sparks[0].x)\nshow(sparks[0].life)\nmatch game.name_to_code(\"JASON\") { success(code) => { match game.code_to_name(code) { success(name) => show(name) failure(problem) => show(problem) } } failure(problem) => show(problem) }\nmatch game.name_to_code(\"A!\") { success(code) => show(code) failure(problem) => show(problem) }\nmatch game.save_data_from_code(\"TANGO1-9223372036854775807-1-0-0-0-0-0-0-7035\") { success(imported) => show(game.save_data_code(imported)) failure(problem) => show(problem) }\nmatch game.save_data_from_code(\"TANGO1-9223372036854775807-1-0-0-0-0-0-0-0-1\") { success(imported) => show(imported.best) failure(problem) => show(problem) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            [
                "2",
                "1",
                "1",
                "15",
                "5",
                "0",
                "5",
                "0",
                "0",
                "0",
                "beep 520;beep 780",
                "beep 880;beep 1320",
                "beep 220;beep 165",
                "beep 660;beep 880;beep 990;beep 1320",
                "beep 392;beep 330;beep 262",
                "beep 660",
                "",
                "tango-save-2\nversion=2\nbest=55\nscore=55\nchecksum=882630",
                "true",
                "false",
                "true",
                "true",
                "77",
                "0",
                "77",
                "55",
                "55",
                "10",
                "1",
                "0",
                "0",
                "30",
                "30",
                "0",
                "0",
                "Player",
                "3",
                "100",
                "14",
                "JASON",
                "a name uses letters, digits and spaces",
                "TANGO1-9223372036854775807-1-0-0-0-0-0-0-7035",
                "that code is not right",
            ]
        );
        // Whole-number fast path edges: exact results at
        // the digit-count boundary, overflow still a plain
        // diagnostic past it, never a host wrap.
        let (result, lines) = run(
            "show(999999999 * 999999999)\nshow(999999999999999999 + 999999999999999999)\nshow(0 - 7 % 3)\nshow(7 % (0 - 3))\nchange x = 0 - 9223372036854775807 - 1\nshow(x)\nshow(x + 1)\ndefine xs = [10, 20, 30]\nshow(xs[2])",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            [
                "999999998000000001",
                "1999999999999999998",
                "-1",
                "1",
                "-9223372036854775808",
                "-9223372036854775807",
                "30",
            ]
        );
        for source in [
            "show(9223372036854775807 + 1)",
            "show(9999999999 * 999999999)",
            "change x = 0 - 9223372036854775807 - 1\nshow(0 - x)",
            "change x = 0 - 9223372036854775807 - 1\nshow(x % (0 - 1))",
        ] {
            let (result, _) = run(source);
            let err = result.expect_err(source);
            assert_eq!(err.code, "TC101", "{source}: {err:?}");
        }
        let (result, _) = run("show(5 % 0)");
        assert_eq!(result.expect_err("mod zero").code, "TC104");
    }

    #[test]
    fn screen_words_escape_html() {
        let (result, lines) = run(
            "use stdlib screen\nshow(screen.heading(\"<script>alert(1)</script>\"))\nshow(screen.paragraph(\"Fish & \\\"chips\\\" <b>\"))\nshow(screen.button(\"<script>\"))\nshow(screen.button(\"it's\"))\nshow(screen.page(\"<script>\", screen.paragraph(\"hi\")))",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "<h2>&lt;script&gt;alert(1)&lt;/script&gt;</h2>");
        assert_eq!(lines[1], "<p>Fish &amp; &quot;chips&quot; &lt;b&gt;</p>");
        assert!(lines[2].contains("tap:&lt;script&gt;"), "{}", lines[2]);
        assert!(
            lines[2].contains(">&lt;script&gt;</button>"),
            "{}",
            lines[2]
        );
        assert!(!lines[2].contains("<script>"), "{}", lines[2]);
        assert!(lines[3].contains(r"tap:it\'s"), "{}", lines[3]);
        assert!(lines[3].contains(">it&#39;s</button>"), "{}", lines[3]);
        assert!(
            lines[4].contains("<title>&lt;script&gt;</title>"),
            "{}",
            lines[4]
        );
        assert!(lines[4].contains("<h1>&lt;script&gt;</h1>"), "{}", lines[4]);
        assert!(lines[4].contains("<p>hi</p>"), "{}", lines[4]);
        assert!(!lines[4].contains("<script>"), "{}", lines[4]);
    }

    #[test]
    fn closures_and_events_run() {
        let source = "define double = function(x: Int) -> Int { x * 2 }\nshow(double(21))\nshow(map([1, 2], double))\nshow(filter([1, 2, 3], function(x: Int) -> Bool { x > 1 }))\nchange ticks = 0\ndefine ticker = when every(milliseconds(20)) { ticks = ticks + 1 }\nwait(milliseconds(75))\nstop ticker\nshow(ticks >= 2)";
        let mut host = RecordingHost::default();
        let result = run_source_with_loader_packs(source, &mut host, false, false, true, &|_| None);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines, vec!["42", "[2, 4]", "[2, 3]", "true"]);
    }
    #[test]
    fn async_tasks_run_stop_and_await_once() {
        let mut host = RecordingHost::default();
        let source = "function slow() -> Text { wait(milliseconds(200)); \"done\" }\nfunction quick() -> Int { 42 }\ndefine a = prepare quick()\nstart a\nmatch await a { success(n) => show(n) failure(p) => show(p) }\nmatch await a { success(n) => show(n) failure(p) => show(p) }\ndefine b = prepare slow()\nstart b\nstop b\nmatch await b { success(t) => show(t) failure(p) => show(p) }";
        let result = run_source_with_loader_packs(source, &mut host, false, false, true, &|_| None);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines[0], "42");
        assert!(host.lines[1].contains("already taken"));
        assert_eq!(host.lines[2], "this task was stopped");
    }
    #[test]
    fn golden_diagnostics_keep_their_code_and_plain_words() {
        // Golden table: exact code + the key plain wording a
        // beginner relies on. Wording may grow, but these words
        // changing is a deliberate decision, not an accident.
        let cases: &[(&str, &str, &str)] = &[
            ("show(2 & 3)", "TC001", "unexpected character"),
            ("show(1 +)", "TC003", "expected an expression here"),
            ("show(\"unterminated)", "TC010", "this text is not closed"),
            (
                "show(9223372036854775807 + 1)",
                "TC101",
                "too large for Int",
            ),
            (
                "change i = 0\nwhile true { i = i + 1 }",
                "TC102",
                "this loop ran more than 1000000 times and was stopped",
            ),
            (
                "function f(n: Int) -> Int { f(n + 1) }\nshow(f(1))",
                "TC103",
                "called itself too many times",
            ),
            ("show(1 / 0)", "TC104", "cannot divide by zero"),
            (
                "change xs = [1]\nshow(xs[5])",
                "TC107",
                "indexes start at 0",
            ),
            ("show(nope)", "TC201", "define it before using it"),
            (
                "define x = 1\nx = 2",
                "TC202",
                "was defined with `define`, so it cannot change",
            ),
            ("show(\"a\" + 1)", "TC204", "cannot add Text and Int"),
            (
                "define x: Int = \"hi\"",
                "TC204",
                "is marked Int, but this value is Text",
            ),
            ("break", "TC207", "only works inside a `while` loop"),
            (
                "function f() -> Int { \"x\" }\nshow(f())",
                "TC210",
                "must return Int, but its final expression is Text",
            ),
            ("show(sin(30))", "TC211", "write the angle like `degrees(30)`"),
            (
                "define x = success(1)",
                "TC212",
                "needs to know the full Result type",
            ),
            (
                "match 5 { success(v) => show(v) failure(p) => show(p) }",
                "TC213",
                "`match` handles a Result, an Option or a record",
            ),
            (
                "define x: Option<Int> = some(1)\nmatch x { some(v) => show(v) }",
                "TC214",
                "this match forgets the `none` case",
            ),
            (
                "change xs: List<Text> = []\nshow(first(xs))",
                "TC215",
                "a Result cannot be shown directly",
            ),
            (
                "function g() -> Result<Int, Text> { success(1) }\nfunction f() -> Int { try g() }\nshow(f())",
                "TC216",
                "`try` only works inside a function that returns a Result",
            ),
            (
                "use \"missing.tc\"\nshow(1)",
                "TC219",
                "I cannot find the module",
            ),
            (
                "show(1)\nuse stdlib text",
                "TC224",
                "put `use` lines at the top of the file",
            ),
            (
                "define t = prepare 5",
                "TC227",
                "`prepare` takes a function call",
            ),
            (
                "define x = some(1)",
                "TC228",
                "needs to know the full Option type",
            ),
            (
                "define x: Option<Int> = none\nshow(x)",
                "TC229",
                "an Option cannot be shown directly",
            ),
        ];
        assert_eq!(cases.len(), 25);
        for (source, code, wording) in cases {
            let (result, _) = run(source);
            let err = result.expect_err(source);
            assert_eq!(err.code, *code, "{source}: {err:?}");
            assert!(
                err.message.contains(wording),
                "{source}: message {:?} should contain {wording:?}",
                err.message
            );
        }
    }

    #[test]
    fn async_never_started_stop_before_start_and_double_start() {
        // Deterministic scheduler: no real waits, exact
        // outcomes. Await never implicitly starts (ADR 0012).
        let (result, lines) = run_deterministic(
            "function quick() -> Int { 42 }\ndefine a = prepare quick()\nmatch await a { success(n) => show(n) failure(p) => show(p) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec!["this task was never started — use `start` before `await`".to_string()]
        );
        // Stop before start: starting afterwards does not revive it.
        let (result, lines) = run_deterministic(
            "function quick() -> Int { 42 }\ndefine a = prepare quick()\nstop a\nstart a\nmatch await a { success(n) => show(n) failure(p) => show(p) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["this task was stopped".to_string()]);
        // Stopped before it runs, then awaited twice:
        // stopped, then already taken (single-use result).
        let (result, lines) = run_deterministic(
            "function slow() -> Int { wait(milliseconds(200))\n7 }\ndefine a = prepare slow()\nstart a\nstop a\nmatch await a { success(n) => show(n) failure(p) => show(p) }\nmatch await a { success(n) => show(n) failure(p) => show(p) }",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "this task was stopped".to_string(),
                "this task's result was already taken — a task can be awaited once".to_string(),
            ]
        );
        // Double start is a plain diagnostic, not a second run.
        let (result, _) = run_deterministic(
            "function quick() -> Int { 42 }\ndefine a = prepare quick()\nstart a\nstart a\nshow(1)",
        );
        let err = result.expect_err("double start");
        assert_eq!(err.code, "TC227");
        assert!(err.message.contains("already started"), "{err:?}");
    }

    #[test]
    fn events_after_once_and_handler_fault_ends_subscription() {
        // Deterministic scheduler: exact tick counts, no
        // real waits. `when after` fires exactly once.
        let (result, lines) = run_deterministic(
            "change hits = 0\ndefine sub = when after(milliseconds(30)) { hits = hits + 1 }\nwait(milliseconds(150))\nshow(hits)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["1".to_string()]);
        // A faulting handler ends its subscription: hits stays 1
        // however long we wait, and the program carries on.
        let (result, lines) = run_deterministic(
            "change hits = 0\ndefine sub = when every(milliseconds(20)) { hits = hits + 1\nshow(1 / 0) }\nwait(milliseconds(150))\nstop sub\nshow(hits)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["1".to_string()]);
    }

    #[test]
    fn deterministic_scheduler_exact_ticks_order_and_tasks() {
        // Exact ticks: every 20ms over a 75ms wait fires at
        // 20/40/60, never a timing-dependent count.
        let (result, lines) = run_deterministic(
            "change ticks = 0\ndefine ticker = when every(milliseconds(20)) { ticks = ticks + 1 }\nwait(milliseconds(75))\nstop ticker\nshow(ticks)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["3".to_string()]);
        // Deadline order, registration order for ties, and
        // the exact boundary: after(50) has not fired at 49
        // and has at 50.
        let (result, lines) = run_deterministic(
            "change hits = 0\ndefine a = when after(milliseconds(50)) { hits = hits + 1\nshow(\"a\") }\ndefine b = when after(milliseconds(50)) { show(\"b\") }\ndefine c = when after(milliseconds(10)) { show(\"c\") }\nwait(milliseconds(49))\nshow(hits)\nwait(milliseconds(1))\nshow(hits)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "c".to_string(),
                "0".to_string(),
                "a".to_string(),
                "b".to_string(),
                "1".to_string()
            ]
        );
        // Tasks run in start order when awaited, a stopped
        // queued task never runs, and a task's own wait
        // advances the same virtual clock (firing timers).
        let (result, lines) = run_deterministic(
            "function first() -> Int { show(\"first\")\n1 }\nfunction second() -> Int { show(\"second\")\n2 }\nfunction slow() -> Int { wait(milliseconds(30))\n3 }\nchange ticks = 0\ndefine ticker = when every(milliseconds(10)) { ticks = ticks + 1 }\ndefine a = prepare first()\ndefine b = prepare second()\ndefine c = prepare slow()\nstart a\nstart b\nstart c\nstop b\nmatch await c { success(n) => show(n) failure(p) => show(p) }\nmatch await b { success(n) => show(n) failure(p) => show(p) }\nstop ticker\nshow(ticks)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "first".to_string(),
                "3".to_string(),
                "this task was stopped".to_string(),
                "3".to_string()
            ]
        );
        // A day-long wait is virtual: this completing at
        // all (and the handler firing) is the proof no real
        // sleeping happened.
        let (result, lines) = run_deterministic(
            "change hits = 0\ndefine sub = when after(seconds(86400)) { hits = hits + 1 }\nwait(seconds(86400))\nshow(hits)",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["1".to_string()]);
    }

    #[test]
    fn session_reset_and_error_recovery() {
        let source = "change count = 0\nfunction on_tap(label: Text) -> Unit {\n  if label == \"bad\" { show(1 / 0) } else { count = count + 1\nshow(count) }\n}\n";
        let mut host = RecordingHost::default();
        let mut session = Session::start(source, &mut host).expect("start");
        session.tap("good", &mut host).expect("tap 1");
        // A faulting tap is a diagnostic, and state survives it.
        let err = session.tap("bad", &mut host).expect_err("bad tap");
        assert_eq!(err.code, "TC104");
        session.tap("good", &mut host).expect("tap after error");
        // Reset starts again from fresh state.
        session.reset(&mut host).expect("reset");
        session.tap("good", &mut host).expect("tap after reset");
        assert_eq!(
            host.lines,
            vec!["1".to_string(), "2".to_string(), "1".to_string()]
        );
    }

    #[test]
    fn stdlib_minimum_option_and_generic_helpers() {
        for (source, expected) in [
            ("match maybe_first([10, 20]) { some(v) => show(v) none => show(0) }", "10"),
            ("match maybe_last([\"a\", \"b\"]) { some(v) => show(v) none => show(\"none\") }", "b"),
            ("define empty: List<Int> = []\nmatch maybe_first(empty) { some(v) => show(v) none => show(\"empty\") }", "empty"),
            ("define empty: List<Text> = []\nmatch maybe_last(empty) { some(v) => show(v) none => show(\"empty\") }", "empty"),
            ("show(reverse([1, 2, 3]))", "[3, 2, 1]"),
            ("show(reverse([\"a\", \"b\"]))", "[b, a]"),
            ("define empty: List<Bool> = []\nshow(reverse(empty))", "[]"),
            ("use stdlib collections\nmatch collections.maybe_largest([3, 9, 4]) { some(v) => show(v) none => show(0) }", "9"),
            ("use stdlib collections\ndefine empty: List<Int> = []\nmatch collections.maybe_smallest(empty) { some(v) => show(v) none => show(\"empty\") }", "empty"),
            ("use stdlib collections\nshow(collections.sum_decimals([1.5, 2.5]))", "4"),
            ("use stdlib collections\nshow(collections.reversed_text([\"a\", \"b\"]))", "[b, a]"),
            ("use stdlib text\nshow(text.shout(\"hi\"))", "HI!"),
            ("use stdlib maths\nshow(maths.square(4))", "16"),
            ("use stdlib screen\nshow(screen.heading(\"Hi\"))", "<h2>Hi</h2>"),
            ("use stdlib game\nshow(game.beep(440))", "beep 440"),
        ] {
            let (result, lines) = run(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert_eq!(lines, vec![expected.to_string()], "{source}");
        }
        for source in [
            "show(maybe_first(1))",
            "show(reverse(1))",
            "show(maybe_last([1], [2]))",
        ] {
            let (result, _) = run(source);
            assert!(result.is_err(), "{source}");
        }
    }

    #[test]
    fn physics_super_enhancement_table() {
        // 1.8.0: units, materials, slopes, raycasts, triggers,
        // moving platforms, rigid bodies, broad-phase refusals.
        // One program, every line checked (table by output).
        let (result, lines) = run(
            "use stdlib physics\n\
             show(physics.in_metres(physics.centimetres(Float64(250))))\n\
             show(physics.in_metres_per_second(physics.kilometres_per_hour(Float64(36))))\n\
             show(physics.in_centimetres(physics.add_length(physics.metres(Float64(1)), physics.centimetres(Float64(50)))))\n\
             show(physics.in_kilograms(physics.grams(Float64(2500))))\n\
             match physics.speed_from(physics.metres(Float64(100)), Float64(8)) { success(s) => show(physics.in_metres_per_second(s)) failure(p) => show(p) }\n\
             match physics.speed_from(physics.metres(Float64(100)), Float64(0)) { success(s) => show(physics.in_metres_per_second(s)) failure(p) => show(p) }\n\
             match physics.distance_from(physics.metres_per_second(Float64(3)), Float64(2)) { success(d) => show(physics.in_metres(d)) failure(p) => show(p) }\n\
             show(physics.in_newtons(physics.weight(physics.kilograms(Float64(2)))))\n\
             match physics.kinetic_energy(physics.kilograms(Float64(2)), physics.metres_per_second(Float64(3))) { success(e) => show(physics.in_joules(e)) failure(p) => show(p) }\n\
             match physics.potential_energy(physics.kilograms(Float64(1)), physics.metres(Float64(10))) { success(e) => show(physics.in_joules(e)) failure(p) => show(p) }\n\
             match physics.kinetic_energy(physics.kilograms(Float64(0) - Float64(1)), physics.metres_per_second(Float64(3))) { success(e) => show(physics.in_joules(e)) failure(p) => show(p) }\n\
             show(physics.material(Float64(2), Float64(0) - Float64(1)).friction)\n\
             show(physics.material(Float64(2), Float64(0) - Float64(1)).restitution)\n\
             show(physics.combine_materials(physics.material_ice(), physics.material_rubber()).friction)\n\
             show(physics.combine_materials(physics.material_ice(), physics.material_rubber()).restitution)\n\
             match physics.contact_velocity(physics.vec2(Float64(2), Float64(0) - Float64(4)), physics.vec2(Float64(0), Float64(1)), physics.material(Float64(1) / Float64(2), Float64(1) / Float64(2))) { success(v) => show(v.x * Float64(10) + v.y) failure(p) => show(p) }\n\
             match physics.contact_velocity(physics.vec2(Float64(0), Float64(4)), physics.vec2(Float64(0), Float64(1)), physics.material_rubber()) { success(v) => show(v.y) failure(p) => show(p) }\n\
             define hill = physics.slope(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(10), Float64(5)))\n\
             match physics.slope_height_at(hill, Float64(4)) { some(h) => show(h) none => show(\"none\") }\n\
             match physics.slope_height_at(hill, Float64(11)) { some(h) => show(h) none => show(\"none\") }\n\
             match physics.slope_height_at(physics.slope(physics.vec2(Float64(3), Float64(0)), physics.vec2(Float64(3), Float64(9))), Float64(3)) { some(h) => show(h) none => show(\"none\") }\n\
             match physics.slope_gradient(hill) { some(g) => show(g) none => show(\"none\") }\n\
             match physics.slope_normal(physics.slope(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(10), Float64(0)))) { success(n) => show(n.y) failure(p) => show(p) }\n\
             match physics.slope_slide_acceleration(hill, physics.earth_gravity()) { success(pull) => show(pull.x) failure(p) => show(p) }\n\
             define rested = physics.slope_rest(physics.Projectile { position: physics.vec2(Float64(5), Float64(1) / Float64(2)), velocity: physics.vec2(Float64(0), Float64(0) - Float64(2)) }, Float64(1), physics.slope(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(10), Float64(0))), physics.material(Float64(0), Float64(1) / Float64(2)))\n\
             show(rested.position.y)\n\
             show(rested.velocity.y)\n\
             match physics.ray_rect(physics.vec2(Float64(0), Float64(5)), physics.vec2(Float64(1), Float64(0)), physics.Rect { x: Float64(3), y: Float64(4), width: Float64(2), height: Float64(2) }) { some(hit) => show(hit.distance * Float64(10) + hit.normal.x) none => show(\"miss\") }\n\
             match physics.ray_rect(physics.vec2(Float64(0), Float64(9)), physics.vec2(Float64(1), Float64(0)), physics.Rect { x: Float64(3), y: Float64(4), width: Float64(2), height: Float64(2) }) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             match physics.ray_rect(physics.vec2(Float64(4), Float64(5)), physics.vec2(Float64(1), Float64(0)), physics.Rect { x: Float64(3), y: Float64(4), width: Float64(2), height: Float64(2) }) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             match physics.ray_rect(physics.vec2(Float64(0), Float64(5)), physics.zero(), physics.Rect { x: Float64(3), y: Float64(4), width: Float64(2), height: Float64(2) }) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             match physics.ray_segment(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(1), Float64(1)), physics.vec2(Float64(4), Float64(0)), physics.vec2(Float64(4), Float64(8))) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             match physics.ray_slope(physics.vec2(Float64(5), Float64(10)), physics.vec2(Float64(0), Float64(0) - Float64(1)), hill) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             define walls: List<physics.Rect> = [physics.Rect { x: Float64(8), y: Float64(4), width: Float64(2), height: Float64(2) }, physics.Rect { x: Float64(3), y: Float64(4), width: Float64(2), height: Float64(2) }]\n\
             match physics.raycast_rects(physics.vec2(Float64(0), Float64(5)), physics.vec2(Float64(1), Float64(0)), walls, Float64(100)) { some(hit) => show(hit.index * 10 + Int(hit.distance)) none => show(\"miss\") }\n\
             match physics.raycast_rects(physics.vec2(Float64(0), Float64(5)), physics.vec2(Float64(1), Float64(0)), walls, Float64(2)) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             match physics.raycast_circles(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(1), Float64(0)), [physics.Circle { centre: physics.vec2(Float64(5), Float64(0)), radius: Float64(1) }], Float64(100)) { some(hit) => show(hit.distance) none => show(\"miss\") }\n\
             define gate = physics.trigger(\"checkpoint\", physics.Rect { x: Float64(5), y: Float64(0), width: Float64(2), height: Float64(3) }, true)\n\
             show(physics.trigger_entered(gate, physics.vec2(Float64(4), Float64(1)), physics.vec2(Float64(6), Float64(1))))\n\
             show(physics.trigger_entered(gate, physics.vec2(Float64(6), Float64(1)), physics.vec2(Float64(6), Float64(2))))\n\
             define fired = physics.trigger_step(gate, physics.vec2(Float64(4), Float64(1)), physics.vec2(Float64(6), Float64(1)))\n\
             show(physics.trigger_entered(fired, physics.vec2(Float64(4), Float64(1)), physics.vec2(Float64(6), Float64(1))))\n\
             show(join(physics.triggers_entered([gate, physics.trigger(\"gem\", physics.Rect { x: Float64(5), y: Float64(0), width: Float64(2), height: Float64(3) }, false)], physics.vec2(Float64(4), Float64(1)), physics.vec2(Float64(6), Float64(1))), \",\"))\n\
             define lift = physics.moving_platform(Float64(4), Float64(1), physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(8), Float64(0)), Float64(1))\n\
             show(physics.platform_at(lift, 0).x)\n\
             show(physics.platform_at(lift, 8).x)\n\
             show(physics.platform_at(lift, 10).x)\n\
             show(physics.platform_at(lift, 16).x)\n\
             show(physics.platform_delta(lift, 10).x)\n\
             show(physics.platform_carry(physics.vec2(Float64(2), Float64(1)), lift, 1).x)\n\
             show(physics.platform_riding(physics.vec2(Float64(2), Float64(1)), lift, 0))\n\
             match physics.body(physics.zero(), physics.zero(), Float64(0), Float64(1), physics.material_wood()) { success(b) => show(\"accepted\") failure(p) => show(p) }\n\
             match physics.body(physics.zero(), physics.zero(), Float64(1), Float64(0) - Float64(1), physics.material_wood()) { success(b) => show(\"accepted\") failure(p) => show(p) }\n\
             match physics.body(physics.zero(), physics.zero(), Float64(2), Float64(1), physics.material_wood()) { success(b) => { match physics.step_body(b, physics.vec2(Float64(4), Float64(0)), Float64(0), Float64(1) / Float64(2)) { success(moved) => show(moved.position.x * Float64(10) + moved.velocity.x) failure(p) => show(p) } } failure(p) => show(p) }\n\
             match physics.body(physics.zero(), physics.zero(), Float64(2), Float64(1), physics.material_wood()) { success(b) => { match physics.apply_impulse(b, physics.vec2(Float64(0), Float64(2)), physics.vec2(Float64(1), Float64(0))) { success(pushed) => show(pushed.spin * Float64(10) + pushed.velocity.y) failure(p) => show(p) } } failure(p) => show(p) }\n\
             match physics.body(physics.zero(), physics.vec2(Float64(3), Float64(0)), Float64(2), Float64(0), physics.material_wood()) { success(b) => show(physics.body_energy(b)) failure(p) => show(p) }\n\
             match physics.step_body(physics.Body { position: physics.zero(), velocity: physics.zero(), angle: degrees(Float64(0)), spin: Float64(0), mass: Float64(1), radius: Float64(1), surface: physics.material_wood() }, physics.zero(), Float64(0), Float64(2)) { success(b) => show(\"accepted\") failure(p) => show(p) }\n\
             define elastic = physics.material(Float64(0), Float64(1))\n\
             match physics.body(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(2), Float64(0)), Float64(1), Float64(1), elastic) { success(a) => { match physics.body(physics.vec2(Float64(19) / Float64(10), Float64(0)), physics.vec2(Float64(0) - Float64(2), Float64(0)), Float64(1), Float64(1), elastic) { success(b) => { match physics.collide_bodies(a, b) { success(pair) => show(pair.first.velocity.x * Float64(10) + pair.second.velocity.x) failure(p) => show(p) } } failure(p) => show(p) } } failure(p) => show(p) }\n\
             match physics.body(physics.zero(), physics.zero(), Float64(1), Float64(1), elastic) { success(a) => { match physics.body(physics.vec2(Float64(10), Float64(0)), physics.zero(), Float64(1), Float64(1), elastic) { success(b) => { match physics.collide_bodies(a, b) { success(pair) => show(pair.hit) failure(p) => show(p) } } failure(p) => show(p) } } failure(p) => show(p) }\n\
             match physics.body(physics.vec2(Float64(0), Float64(1) / Float64(2)), physics.vec2(Float64(0), Float64(0) - Float64(4)), Float64(1), Float64(1), physics.material(Float64(0), Float64(1) / Float64(2))) { success(b) => { define landed = physics.body_on_floor(b, Float64(0))\n\
             show(landed.position.y * Float64(10) + landed.velocity.y) } failure(p) => show(p) }\n\
             match physics.broad_phase_pairs([physics.Rect { x: Float64(0), y: Float64(0), width: Float64(2), height: Float64(2) }], Float64(0)) { success(pairs) => show(length(pairs)) failure(p) => show(p) }\n\
             match physics.broad_phase_pairs([physics.Rect { x: Float64(0), y: Float64(0), width: Float64(0) - Float64(1), height: Float64(2) }], Float64(4)) { success(pairs) => show(length(pairs)) failure(p) => show(p) }\n\
             match physics.broad_phase_pairs([physics.Rect { x: Float64(0) - Float64(100), y: Float64(0), width: Float64(200), height: Float64(2) }, physics.Rect { x: Float64(50), y: Float64(0), width: Float64(2), height: Float64(2) }, physics.Rect { x: Float64(500), y: Float64(500), width: Float64(2), height: Float64(2) }], Float64(4)) { success(pairs) => show(length(pairs)) failure(p) => show(p) }\n\
             match physics.replay([], physics.earth_gravity(), Float64(1) / Float64(60), true, Float64(0), 10001) { success(done) => show(done.checksum) failure(p) => show(p) }",
        );
        assert!(result.is_ok(), "{result:?}");
        let expected = [
            "2.5",
            "10.0",
            "150.0",
            "2.5",
            "12.5",
            "speed needs a time above zero seconds",
            "6.0",
            "19.62",
            "9.0",
            "98.1",
            "kinetic energy needs a mass of zero or above",
            "1.0",
            "0.0",
            "0.425",
            "0.1",
            "12.0",
            "4.0",
            "2.0",
            "none",
            "none",
            "0.5",
            "1.0",
            "-3.924",
            "1.0",
            "1.0",
            "29.0",
            "miss",
            "0.0",
            "miss",
            "4.0",
            "7.5",
            "13",
            "miss",
            "4.0",
            "true",
            "false",
            "false",
            "checkpoint,gem",
            "0.0",
            "8.0",
            "6.0",
            "0.0",
            "-1.0",
            "3.0",
            "true",
            "a body needs a mass above zero",
            "a body radius cannot be below zero",
            "6.0",
            "21.0",
            "9.0",
            "a physics step is above zero and at most one second",
            "-18.0",
            "false",
            "12.0",
            "broad-phase cells need a size above zero",
            "broad-phase shapes cannot have a size below zero",
            "1",
            "a replay runs from 0 to 10000 steps",
        ];
        assert_eq!(
            lines,
            expected
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn physics_property_broad_phase_replay_and_conservation() {
        // Seeded property cases: broad-phase candidates are a
        // superset of true overlaps (never miss a collision),
        // pairs are unique with first < second, and the filter
        // actually filters spread-out shapes.
        let mut state: u64 = 0x1800_2026_1223;
        let mut next = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 33) % 200) as i64
        };
        let mut rects: Vec<(i64, i64, i64, i64)> = Vec::new();
        let mut source = String::from("use stdlib physics\ndefine areas: List<physics.Rect> = [");
        for i in 0..24 {
            let rect = (next(), next(), 4 + next() % 20, 4 + next() % 20);
            rects.push(rect);
            if i > 0 {
                source.push_str(", ");
            }
            source.push_str(&format!(
                "physics.Rect {{ x: Float64({}), y: Float64({}), width: Float64({}), height: Float64({}) }}",
                rect.0, rect.1, rect.2, rect.3
            ));
        }
        source.push_str(
            "]\nmatch physics.broad_phase_pairs(areas, Float64(16)) { success(pairs) => { for each pair in pairs { show(text(pair.first) + \" \" + text(pair.second)) } } failure(p) => show(p) }",
        );
        let (result, lines) = run(&source);
        assert!(result.is_ok(), "{result:?}");
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for line in &lines {
            let mut parts = line.split_whitespace();
            let first: usize = parts.next().unwrap().parse().unwrap();
            let second: usize = parts.next().unwrap().parse().unwrap();
            assert!(first < second, "{line}");
            assert!(!candidates.contains(&(first, second)), "duplicate {line}");
            candidates.push((first, second));
        }
        let mut true_overlaps = 0;
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                let (a, b) = (rects[i], rects[j]);
                if a.0 <= b.0 + b.2 && b.0 <= a.0 + a.2 && a.1 <= b.1 + b.3 && b.1 <= a.1 + a.3 {
                    true_overlaps += 1;
                    assert!(
                        candidates.contains(&(i, j)),
                        "broad-phase missed overlap {i} {j}"
                    );
                }
            }
        }
        assert!(true_overlaps > 0, "seeded case must contain overlaps");
        assert!(
            candidates.len() < rects.len() * (rects.len() - 1) / 2,
            "broad-phase must filter: {} candidates",
            candidates.len()
        );

        // Deterministic replay: same world twice, same checksum;
        // a changed starting velocity changes it.
        let replay = |velocity: i64| {
            format!(
                "use stdlib physics\nmatch physics.body(physics.vec2(Float64(0), Float64(3)), physics.vec2(Float64({velocity}), Float64(0)), Float64(1), Float64(1), physics.material_rubber()) {{ success(ball) => {{ match physics.replay([ball], physics.earth_gravity(), Float64(1) / Float64(60), true, Float64(0), 180) {{ success(done) => show(done.checksum) failure(p) => show(p) }} }} failure(p) => show(p) }}"
            )
        };
        let first = run(&replay(2)).1;
        let second = run(&replay(2)).1;
        let changed = run(&replay(3)).1;
        assert_eq!(first, second, "replay must be deterministic");
        assert_ne!(first, changed, "changed input must change checksum");

        // Elastic collision conserves momentum and energy.
        let (result, lines) = run(
            "use stdlib physics\ndefine elastic = physics.material(Float64(0), Float64(1))\nmatch physics.body(physics.vec2(Float64(0), Float64(0)), physics.vec2(Float64(3), Float64(0)), Float64(1), Float64(1), elastic) { success(a) => { match physics.body(physics.vec2(Float64(19) / Float64(10), Float64(0)), physics.vec2(Float64(0) - Float64(1), Float64(0)), Float64(2), Float64(1), elastic) { success(b) => { match physics.collide_bodies(a, b) { success(pair) => { show(physics.body_momentum(pair.first).x + physics.body_momentum(pair.second).x)\nshow(physics.body_energy(pair.first) + physics.body_energy(pair.second)) } failure(p) => show(p) } } failure(p) => show(p) } } failure(p) => show(p) }",
        );
        assert!(result.is_ok(), "{result:?}");
        let momentum: f64 = lines[0].parse().unwrap();
        let energy: f64 = lines[1].parse().unwrap();
        assert!((momentum - 1.0).abs() < 1e-9, "momentum {momentum}");
        assert!((energy - 5.5).abs() < 1e-9, "energy {energy}");
    }

    #[test]
    fn physics_joints_sweep_sleep_islands_table() {
        // 1.15.0: joints/springs, continuous collision,
        // sleeping bodies, islands. One program, table by
        // output line; failures are plain sentences.
        let (result, lines) = run(r#"use stdlib physics
define mat = physics.material(Float64(0), Float64(1) / Float64(2))
match physics.body(physics.vec2(Float64(0), Float64(0)), physics.zero(), Float64(1), Float64(1), mat) {
 success(a) => {
  match physics.body(physics.vec2(Float64(4), Float64(0)), physics.zero(), Float64(1), Float64(1), mat) {
   success(b) => {
    match physics.joint(0, 1, Float64(2), Float64(1)) {
     success(link) => {
      match physics.solve_joints([a, b], [link], 1) {
       success(solved) => {
        show(solved[0].position.x)
        show(solved[1].position.x)
        match physics.joint_error(solved, link) { success(e) => show(e) failure(p) => show(p) }
        match physics.island_count(solved, [link]) { success(n) => show(n) failure(p) => show(p) }
        match physics.solve_joints(solved, [link], 0) { success(done) => show("bad") failure(p) => show(p) }
       }
       failure(p) => show(p)
      }
     }
     failure(p) => show(p)
    }
    show(physics.spring_between(a, b, Float64(10), Float64(0), Float64(2)).x)
    match physics.joint(0, 9, Float64(1), Float64(1)) {
     success(link) => { match physics.solve_joints([a, b], [link], 1) { success(done) => show("bad") failure(p) => show(p) } }
     failure(p) => show(p)
    }
   }
   failure(p) => show(p)
  }
 }
 failure(p) => show(p)
}
match physics.joint(0, 0, Float64(1), Float64(1)) { success(j) => show("bad") failure(p) => show(p) }
match physics.joint(0, 1, Float64(0) - Float64(1), Float64(1)) { success(j) => show("bad") failure(p) => show(p) }
match physics.swept_circle_rect(physics.Circle { centre: physics.vec2(Float64(0), Float64(5)), radius: Float64(1) }, physics.vec2(Float64(10), Float64(0)), physics.Rect { x: Float64(5), y: Float64(4), width: Float64(1), height: Float64(2) }) {
 success(found) => { match found { some(hit) => show(hit.time) none => show("miss") } }
 failure(p) => show(p)
}
match physics.swept_circle_rect(physics.Circle { centre: physics.vec2(Float64(0), Float64(9)), radius: Float64(1) }, physics.vec2(Float64(10), Float64(0)), physics.Rect { x: Float64(5), y: Float64(4), width: Float64(1), height: Float64(2) }) {
 success(found) => { match found { some(hit) => show(hit.time) none => show("miss") } }
 failure(p) => show(p)
}
match physics.swept_circle_rect(physics.Circle { centre: physics.zero(), radius: Float64(0) - Float64(1) }, physics.zero(), physics.Rect { x: Float64(0), y: Float64(0), width: Float64(1), height: Float64(1) }) {
 success(found) => show("bad") failure(p) => show(p)
}
match physics.body(physics.vec2(Float64(0), Float64(10)), physics.vec2(Float64(10), Float64(0)), Float64(1), Float64(1), mat) {
 success(fast) => {
  match physics.sweep_body_rect(fast, physics.vec2(Float64(10), Float64(0)), physics.Rect { x: Float64(5), y: Float64(9), width: Float64(1), height: Float64(2) }) {
   success(stepped) => { show(stepped.hit); show(stepped.body.position.x); show(stepped.body.velocity.x) }
   failure(p) => show(p)
  }
  match physics.sleep_step(physics.sleep_new(), fast, Float64(1) / Float64(10), 3) {
   success(s) => show(s.asleep) failure(p) => show(p)
  }
  match physics.sleep_step(physics.sleep_new(), fast, Float64(1), 0) {
   success(s) => show("bad") failure(p) => show(p)
  }
 }
 failure(p) => show(p)
}
match physics.body(physics.vec2(Float64(0), Float64(1)), physics.zero(), Float64(1), Float64(1), mat) {
 success(still) => {
  change state = physics.sleep_new()
  change i = 0
  while i < 3 {
   match physics.sleep_step(state, still, Float64(1) / Float64(10), 3) {
    success(next) => { state = next } failure(p) => { show(p) }
   }
   i = i + 1
  }
  show(state.asleep)
  show(physics.sleep_wake(state).asleep)
  match physics.step_sleeping_world([still], [state], physics.earth_gravity(), Float64(1) / Float64(60), true, Float64(0)) {
   success(moved) => show(moved[0].position.y) failure(p) => show(p)
  }
  match physics.step_sleeping_world([still], [], physics.earth_gravity(), Float64(1) / Float64(60), true, Float64(0)) {
   success(moved) => show("bad") failure(p) => show(p)
  }
  match physics.island_of([still, still], []) {
   success(islands) => show(islands) failure(p) => show(p)
  }
  match physics.body(physics.vec2(Float64(100), Float64(1)), physics.zero(), Float64(1), Float64(1), mat) {
   success(far) => {
    match physics.island_count([still, far], []) { success(n) => show(n) failure(p) => show(p) }
   }
   failure(p) => show(p)
  }
 }
 failure(p) => show(p)
}
"#);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "1.0",
                "3.0",
                "0.0",
                "1",
                "joint solving runs from 1 to 32 passes",
                "20.0",
                "a joint names a body that is not in the world",
                "a joint needs two different bodies",
                "a joint rest length cannot be below zero",
                "0.4",
                "miss",
                "a circle radius cannot be below zero",
                "true",
                "4.0",
                "-5.0",
                "false",
                "sleeping needs from 1 to 10000 still steps",
                "true",
                "false",
                "1.0",
                "every body needs exactly one sleep state",
                "[0, 0]",
                "2",
            ]
        );
    }

    #[test]
    fn stdlib_testing_gui_assets_table() {
        // 1.15.0 Phase 6/7/8 words, one program, table by
        // output line.
        let (result, lines) = run(r#"use stdlib testing
use stdlib gui
use stdlib assets
change suite = testing.suite("checks")
suite = testing.expect_int(suite, "sum", 2 + 2, 4)
suite = testing.expect_text(suite, "word", "orbit" + "fall", "orbitfall")
suite = testing.expect_float_near(suite, "third", Float64(1) / Float64(3), Float64(333) / Float64(1000), Float64(1) / Float64(100))
suite = testing.expect_float_near(suite, "bad tolerance", Float64(1), Float64(1), Float64(0) - Float64(1))
show(testing.report(suite))
show(testing.all_passed(suite))
show(testing.passed_count(suite))
match gui.column(10, 10, 220, 8, [gui.label("title", "Orbitfall"), gui.button("start", "Start"), gui.field("name", "Jason")]) {
 success(screen) => {
  show(gui.draw(screen))
  show(gui.tap_at(screen, 20, 60))
  show(gui.tap_at(screen, 20, 400))
  change focused = gui.key(screen, "tab").screen
  show(focused.focused)
  focused = gui.key(focused, "tab").screen
  show(focused.focused)
  show(gui.key(focused, "enter").id)
  show(gui.key(focused, "shift-tab").screen.focused)
 }
 failure(problem) => show(problem)
}
match gui.grid(0, 0, 17, 50, 30, 4, [gui.box("a", "red")]) {
 success(screen) => show("bad") failure(problem) => show(problem)
}
show(gui.valid_colour("purple"))
show(gui.valid_colour("pink"))
show(gui.is_safe_path("saves/slot-1.txt"))
show(gui.is_safe_path("../secret.txt"))
show(gui.is_safe_path("C:/secret.txt"))
show(gui.is_safe_path("saves/.hidden"))
match gui.safe_asset_name("tools/run.exe") {
 success(name) => show(name) failure(problem) => show(problem)
}
show(assets.valid_version("1.15.0"))
show(assets.compare_versions("2.0.0", "1.15.0"))
show(assets.valid_licence("CC-BY-4.0"))
show(assets.hash_text("knight pixels"))
show(assets.hash_matches("knight pixels", 299637))
match assets.entry("art/knight.png", "1.0.0", "own-work", assets.hash_text("knight pixels")) {
 success(knight) => {
  match assets.manifest("orbitfall", "1.15.0", [knight, knight]) {
   success(manifest) => show("bad") failure(problem) => show(problem)
  }
  match assets.manifest("orbitfall", "1.15.0", [knight]) {
   success(manifest) => {
    show(assets.manifest_text(manifest))
    match assets.parse_manifest(assets.manifest_text(manifest)) {
     success(read_back) => show(read_back.assets[0].name) failure(problem) => show(problem)
    }
    match assets.verify_contents(manifest, ["changed"]) {
     success(mismatch) => show(mismatch) failure(problem) => show(problem)
    }
   }
   failure(problem) => show(problem)
  }
 }
 failure(problem) => show(problem)
}
match assets.parse_manifest("tango-assets-1\napp|1.0.0\nart/x.png|1.0.0|whatever|1") {
 success(manifest) => show("bad") failure(problem) => show(problem)
}
"#);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "FAIL bad tolerance: a tolerance cannot be below zero\nchecks: 3 of 4 checks passed",
                "false",
                "3",
                "clear purple;text 10 28 white Orbitfall;rect 10 42 220 44 blue;text 20 70 white Start;rect 10 94 220 40 gray;text 20 122 white Jason",
                "start",
                "",
                "start",
                "name",
                "name",
                "start",
                "a grid has from 1 to 16 columns",
                "true",
                "false",
                "true",
                "false",
                "false",
                "false",
                "an asset name ends in a known kind: png, jpg, gif, wav, mp3, ogg, txt, md, json, tc, ttf or otf",
                "true",
                "1",
                "true",
                "299637",
                "true",
                "two assets share the name art/knight.png",
                "tango-assets-1\norbitfall|1.15.0\nart/knight.png|1.0.0|own-work|299637",
                "art/knight.png",
                "art/knight.png",
                "that licence is not on the checked list: whatever",
            ]
        );
    }

    #[test]
    fn physics3d_table() {
        // 1.15.0 3D words, one program, table by output.
        let (result, lines) = run(r#"use stdlib physics3d
define a = physics3d.vec3(Float64(1), Float64(2), Float64(3))
define b = physics3d.vec3(Float64(4), Float64(5), Float64(6))
show(physics3d.dot3(a, b))
show(physics3d.cross3(physics3d.vec3(Float64(1), Float64(0), Float64(0)), physics3d.vec3(Float64(0), Float64(1), Float64(0))).z)
match physics3d.normalise3(physics3d.zero3()) {
 success(v) => show(v.x) failure(p) => show(p)
}
show(physics3d.apply_mat4(physics3d.identity4(), a).y)
show(physics3d.apply_mat4(physics3d.rotation_y4(degrees(Float64(90))), physics3d.vec3(Float64(1), Float64(0), Float64(0))).z)
show(physics3d.apply_mat4(physics3d.rotation_x4(degrees(Float64(90))), physics3d.vec3(Float64(0), Float64(1), Float64(0))).z)
match physics3d.sphere(physics3d.vec3(Float64(0), Float64(5), Float64(10)), physics3d.zero3(), Float64(1), Float64(1)) {
 success(ball) => {
  match physics3d.step_sphere(ball, physics3d.earth_gravity3(), Float64(1), Float64(0)) {
   success(landed) => { show(landed.position.y); show(landed.velocity.y) }
   failure(p) => show(p)
  }
  match physics3d.step_sphere(ball, physics3d.earth_gravity3(), Float64(2), Float64(0)) {
   success(landed) => show("bad") failure(p) => show(p)
  }
  change many: List<physics3d.Sphere> = []
  change i = 0
  while i < 65 { many = append(many, ball); i = i + 1 }
  match physics3d.step_world3(many, physics3d.earth_gravity3(), Float64(1) / Float64(60), Float64(0)) {
   success(next) => show(length(next)) failure(p) => show(p)
  }
  show(physics3d.draw_spheres([ball], "red"))
 }
 failure(p) => show(p)
}
match physics3d.sphere(physics3d.zero3(), physics3d.zero3(), Float64(0) - Float64(1), Float64(1)) {
 success(ball) => show("bad") failure(p) => show(p)
}
match physics3d.sphere_bouncy(physics3d.vec3(Float64(0), Float64(0), Float64(10)), physics3d.vec3(Float64(2), Float64(0), Float64(0)), Float64(1), Float64(1), Float64(1)) {
 success(first) => {
  match physics3d.sphere_bouncy(physics3d.vec3(Float64(19) / Float64(10), Float64(0), Float64(10)), physics3d.vec3(Float64(0) - Float64(2), Float64(0), Float64(0)), Float64(1), Float64(1), Float64(1)) {
   success(second) => {
    match physics3d.collide_spheres(first, second) {
     success(pair) => { show(pair.hit); show(pair.first.velocity.x * Float64(10) + pair.second.velocity.x) }
     failure(p) => show(p)
    }
   }
   failure(p) => show(p)
  }
 }
 failure(p) => show(p)
}
match physics3d.project(physics3d.vec3(Float64(2), Float64(1), Float64(10)), Float64(1), Float64(220)) {
 some(seen) => show("{seen.x} {seen.y} {seen.radius}") none => show("behind")
}
match physics3d.project(physics3d.vec3(Float64(0), Float64(0), Float64(0) - Float64(5)), Float64(1), Float64(220)) {
 some(seen) => show(seen.x) none => show("behind")
}
show(physics3d.draw_ground(Float64(0)))
"#);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            lines,
            vec![
                "32.0",
                "1.0",
                "a zero vector has no direction to normalise",
                "2.0",
                "-1.0",
                "1.0",
                "1.0",
                "7.3575",
                "a physics step is above zero and at most one second",
                "a 3D world holds at most 64 spheres",
                "circle 180 234 22 red;circle 175 229 5 white",
                "a sphere radius cannot be below zero",
                "true",
                "-18.0",
                "224 322 22",
                "behind",
                "rect 0 410 360 2 gray;rect 0 363 360 2 gray;rect 0 344 360 2 gray;rect 0 334 360 2 gray;rect 0 328 360 2 gray;rect 0 323 360 2 gray",
            ]
        );
    }

    #[test]
    fn game_slope_platform_trigger_table() {
        // 1.8.0 whole-pixel game words, one program.
        let (result, lines) = run(
            "use stdlib game\n\
             define hill = game.slope(180, 400, 300, 376)\n\
             match game.slope_top_at(hill, 180) { some(top) => show(top) none => show(\"none\") }\n\
             match game.slope_top_at(hill, 240) { some(top) => show(top) none => show(\"none\") }\n\
             match game.slope_top_at(hill, 300) { some(top) => show(top) none => show(\"none\") }\n\
             match game.slope_top_at(hill, 179) { some(top) => show(top) none => show(\"none\") }\n\
             match game.slope_top_at(game.slope(300, 376, 180, 400), 240) { some(top) => show(top) none => show(\"none\") }\n\
             match game.slope_top_at(game.slope(10, 0, 10, 50), 10) { some(top) => show(top) none => show(\"none\") }\n\
             show(game.slope_draw(hill, 0, 360, \"gray\"))\n\
             show(game.slope_draw(hill, 1000, 360, \"gray\"))\n\
             define lift = game.moving_platform(120, 12, 600, 300, 680, 300, 1)\n\
             show(game.platform_at(lift, 0).x)\n\
             show(game.platform_at(lift, 80).x)\n\
             show(game.platform_at(lift, 100).x)\n\
             show(game.platform_at(lift, 160).x)\n\
             show(game.platform_delta(lift, 100).x)\n\
             show(game.platform_delta(lift, 1).x)\n\
             show(game.platform_carry(game.box(610, 264, 24, 36), lift, 1).x)\n\
             show(game.platform_riding(game.box(610, 264, 24, 36), lift, 0))\n\
             show(game.platform_riding(game.box(610, 200, 24, 36), lift, 0))\n\
             define gate = game.trigger(\"checkpoint\", game.box(500, 300, 40, 100), true)\n\
             show(game.trigger_entered(gate, game.box(470, 364, 24, 36), game.box(490, 364, 24, 36)))\n\
             show(game.trigger_entered(gate, game.box(490, 364, 24, 36), game.box(494, 364, 24, 36)))\n\
             define fired = game.trigger_step(gate, game.box(470, 364, 24, 36), game.box(490, 364, 24, 36))\n\
             show(game.trigger_entered(fired, game.box(470, 364, 24, 36), game.box(490, 364, 24, 36)))\n\
             show(join(game.triggers_entered([gate], game.box(470, 364, 24, 36), game.box(490, 364, 24, 36)), \",\"))\n\
             match game.ray_box(0, 10, 1, 0, game.box(5, 5, 10, 10), 100) { some(n) => show(n) none => show(\"miss\") }\n\
             match game.ray_box(0, 10, 0 - 1, 0, game.box(5, 5, 10, 10), 100) { some(n) => show(n) none => show(\"miss\") }\n\
             match game.ray_box(0, 0, 1, 1, game.box(5, 5, 10, 10), 100) { some(n) => show(n) none => show(\"miss\") }\n\
             match game.ray_box(0, 10, 0, 0, game.box(5, 5, 10, 10), 100) { some(n) => show(n) none => show(\"miss\") }\n\
             show(game.slide_velocity(10, 3))\n\
             show(game.slide_velocity(2, 3))\n\
             show(game.slide_velocity(0 - 10, 3))\n\
             show(game.bounce_velocity(0 - 10, 50))\n\
             show(game.bounce_velocity(0 - 10, 200))\n\
             match game.broad_phase_pairs([game.box(0, 0, 10, 10), game.box(5, 5, 10, 10), game.box(500, 500, 10, 10)], 64) { success(pairs) => show(length(pairs)) failure(p) => show(p) }\n\
             match game.broad_phase_pairs([game.box(0, 0, 10, 10)], 0) { success(pairs) => show(length(pairs)) failure(p) => show(p) }\n\
             show(game.state_checksum([40, 364, 0, 3]))\n\
             show(game.state_checksum([40, 364, 0, 3]) == game.state_checksum([40, 364, 0, 3]))\n\
             show(game.state_checksum([41, 364, 0, 3]) == game.state_checksum([40, 364, 0, 3]))",
        );
        assert!(result.is_ok(), "{result:?}");
        let expected = [
            "400",
            "388",
            "376",
            "none",
            "388",
            "none",
            "rect 180 400 60 12 gray;rect 240 388 60 12 gray;rect 300 376 60 12 gray",
            "",
            "600",
            "680",
            "660",
            "600",
            "-1",
            "1",
            "611",
            "true",
            "false",
            "true",
            "false",
            "false",
            "checkpoint",
            "5",
            "miss",
            "5",
            "miss",
            "7",
            "0",
            "-7",
            "5",
            "10",
            "1",
            "broad-phase cells need a size above zero",
            "6070",
            "true",
            "false",
        ];
        assert_eq!(
            lines,
            expected
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn tail_if_and_save_layers_table() {
        // 1.11.0: a final if/else is the function result
        // (Wordfall miss crash root cause), plus save-store
        // layers: top-5, profile name, export/import code,
        // legacy upgrade, denied consent as a value.
        let (result, lines) = run(
            "use stdlib game\n\
             function pick(flag: Bool) -> Text { if flag { \"yes\" } else { \"no\" } }\n\
             show(pick(true))\n\
             show(pick(false))\n\
             function grade(score: Int) -> Text { if score >= 90 { \"A\" } else if score >= 60 { \"B\" } else { \"C\" } }\n\
             show(grade(95))\n\
             show(grade(60))\n\
             show(grade(12))\n\
             define choose = function(flag: Bool) -> Int { if flag { 1 } else { 2 } }\n\
             show(choose(true) + choose(false))\n\
             show(game.top_scores([90, 40, 0, 0, 0], 55))\n\
             show(game.top_scores([90, 40, 0, 0, 0], 0))\n\
             show(game.top_scores([50, 40, 30, 20, 10], 5))\n\
             show(game.top_scores([50, 40, 30, 20, 10], 60))\n\
             match game.name_to_code(\"Jason\") { success(code) => { match game.code_to_name(code) { success(name) => show(name) failure(problem) => show(problem) } } failure(problem) => show(problem) }\n\
             match game.name_to_code(\"A!\") { success(code) => show(code) failure(problem) => show(problem) }\n\
             match game.name_to_code(\"123456789\") { success(code) => show(code) failure(problem) => show(problem) }\n\
             match game.code_to_name(1) { success(name) => show(name) failure(problem) => show(problem) }\n\
             show(game.save_data_name(game.save_data_new()))\n\
             change data = game.SaveData { best: 90, sound: 0, name_code: 0, top: [90, 55, 40, 0, 0] }\n\
             define code = game.save_data_code(data)\n\
             show(code)\n\
             match game.save_data_from_code(code) { success(imported) => { show(imported.best); show(imported.sound); show(imported.top) } failure(problem) => show(problem) }\n\
             match game.save_data_from_code(\"TANGO1-90-0-0-90-55-40-0-0-9999\") { success(imported) => show(\"accepted\") failure(problem) => show(problem) }\n\
             match game.save_data_from_code(\"hello\") { success(imported) => show(\"accepted\") failure(problem) => show(problem) }\n\
             define legacy = game.save_data_from_saved(\"tango-save-1\\nbest=70\")\n\
             show(legacy.best)\n\
             show(legacy.sound)\n\
             show(legacy.top)\n\
             match game.load_save_data(1) { success(loaded) => show(\"loaded\") failure(problem) => show(contains(problem, \"not allowed\")) }\n\
             match game.save_save_data(1, data, 10) { success(done) => show(done) failure(problem) => show(contains(problem, \"not allowed\")) }\n",
        );
        assert!(result.is_ok(), "{result:?}");
        let expected = [
            "yes",
            "no",
            "A",
            "B",
            "C",
            "3",
            "[90, 55, 40, 0, 0]",
            "[90, 40, 0, 0, 0]",
            "[50, 40, 30, 20, 10]",
            "[60, 50, 40, 30, 20]",
            "JASON",
            "a name uses letters, digits and spaces",
            "a name is 1 to 8 letters",
            "that name code is not right",
            "Player",
            "TANGO1-90-0-0-90-55-40-0-0-1700",
            "90",
            "0",
            "[90, 55, 40, 0, 0]",
            "that code is not right",
            "that code is not right",
            "70",
            "1",
            "[70, 0, 0, 0, 0]",
            "true",
            "true",
        ];
        assert_eq!(
            lines,
            expected
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn game_engine_table() {
        // 1.9.0 engine words: failure values, caps, cleaning,
        // generated levels solvable with contiguous paths for
        // 12 seeds, denied save-store access as a value.
        let (result, lines) = run(
            "use stdlib game\n\
             use stdlib engine\n\
             match engine.sprite_sheet(\"knight\", 32, 36, 65, 4) { success(sheet) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.sprite_sheet(\"\", 32, 36, 8, 4) { success(sheet) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.sprite_draw(0, 0, \"gem\", 1, false, \"\"))\n\
             show(engine.sprite_draw(0, 0, \"gem\", 1, false, \"pink\"))\n\
             show(engine.sprite_draw(0, 0, \"banner\", 0, true, \"\"))\n\
             show(engine.animation_frame(engine.animation(4, 6, true), 25))\n\
             show(engine.ping_pong_frame(1, 1, 9))\n\
             define cam = engine.camera_follow(engine.camera_new(0, 0), 10, 10, 1600, 480, 360, 480, 100)\n\
             show(cam.x)\n\
             show(engine.camera_zoom(cam, 9999).zoom_percent)\n\
             define wipe = engine.transition_start(\"a\", \"b\", \"wipe\", 10)\n\
             show(engine.transition_draw(engine.transition_tick(wipe), 360, 480))\n\
             show(engine.transition_scene(engine.transition_tick(engine.transition_tick(engine.transition_tick(engine.transition_tick(engine.transition_tick(wipe)))))))\n\
             match engine.stack_pop(engine.scene_stack(\"only\")) { success(stack) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.stack_contains(engine.stack_replace(engine.scene_stack(\"a\"), \"b\"), \"b\"))\n\
             match engine.menu_new(\"Empty\", []) { success(menu) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.menu_new(\"M\", [\"a;beep 9999\"]) { success(menu) => show(engine.menu_draw(menu, 0, 0, 200)) failure(problem) => show(problem) }\n\
             show(engine.hud_draw(0, 3, 0, 0, 10))\n\
             show(join(engine.wrap_text(\"abcdefghij kl\", 8), \"|\"))\n\
             match engine.dialog_new(\"S\", \"hi\", [\"1\", \"2\", \"3\", \"4\", \"5\", \"6\", \"7\", \"8\", \"9\"]) { success(dialog) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.audio_volume(engine.audio_settings(200, 0 - 5, false), \"music\"))\n\
             show(engine.sound_effect_at(\"coin\", engine.audio_settings(70, 0, false)) == \"\")\n\
             show(engine.music_tune(\"unknown\", engine.audio_settings(70, 80, false)) == \"\")\n\
             match engine.audio_from_save(\"tango-save-2\\nversion=2\\nmusic_volume=5\\nchecksum=1\") { success(settings) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.remap(engine.default_bindings(), \"fly\", \"f\") { success(bindings) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.swipe_direction(5, 5, 24))\n\
             show(engine.swipe_direction(0, 0 - 80, 24))\n\
             show(engine.pinch_zoom(0, 100, 9999))\n\
             match engine.gamepad_read(true, true, false, true, false) { success(pad) => show(engine.gamepad_direction(pad)) failure(problem) => show(problem) }\n\
             match engine.level_from_text(\"###\\n#.#\\n###\", 40) { success(level) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.level_from_text(\"#P.P#\", 40) { success(level) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.level_from_text(\"#P#\", 3) { success(level) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.find_path([\"#####\", \"#.#.#\", \"#####\"], 1, 1, 3, 1) { success(path) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.find_path([\"...\"], 0, 0, 9, 0) { success(path) => show(\"bad\") failure(problem) => show(problem) }\n\
             change seeds_ok = true\n\
             change seed = 1\n\
             while seed <= 12 {\n\
               match engine.generate_level(seed * 17, 14, 9, 35) {\n\
                 success(rows) => {\n\
                   match engine.find_path(rows, 1, 1, 12, 7) {\n\
                     success(path) => {\n\
                       change i = 1\n\
                       while i < length(path) {\n\
                         change dx = path[i].x - path[i - 1].x\n\
                         if dx < 0 { dx = 0 - dx }\n\
                         change dy = path[i].y - path[i - 1].y\n\
                         if dy < 0 { dy = 0 - dy }\n\
                         if dx + dy != 1 { seeds_ok = false }\n\
                         i = i + 1\n\
                       }\n\
                     }\n\
                     failure(problem) => { seeds_ok = false }\n\
                   }\n\
                 }\n\
                 failure(problem) => { seeds_ok = false }\n\
               }\n\
               seed = seed + 1\n\
             }\n\
             show(seeds_ok)\n\
             match engine.generate_level(1, 4, 8, 10) { success(rows) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.scatter(7, \"gem\", 3, 100, 100)[0].x == engine.scatter(7, \"gem\", 3, 100, 100)[0].x)\n\
             change world = engine.world_new()\n\
             match engine.world_spawn(world, \"goblin\", 10, 10, 1, 0, 1) { success(next) => { world = next } failure(problem) => show(problem) }\n\
             world = engine.world_despawn(world, 1)\n\
             show(length(world.actors))\n\
             show(engine.world_draw(world, 0, 360, 0) == \"\")\n\
             match engine.dialogue_new([engine.dialogue_node(\"a\", \"S\", \"hi\", [\"x\"], []), engine.dialogue_node(\"a\", \"S\", \"hi\", [], [])]) { success(dialogue) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.quest_new(\"Q\", 0) { success(quest) => show(\"bad\") failure(problem) => show(problem) }\n\
             show(engine.quest_text(engine.quest_advance(match engine.quest_new(\"Gems\", 3) { success(quest) => quest failure(problem) => engine.Quest { name: \"x\", goal: 1, progress: 0, done: false } }, 1)))\n\
             show(engine.palette_ok([\"pink\"]))\n\
             show(engine.palette_ok([\"blue\", \"blue\"]))\n\
             show(engine.subtitle_draw(engine.access_settings(100, false, false, false), \"coin\", 0, 0) == \"\")\n\
             show(engine.perf_fps(engine.perf_new()))\n\
             show(engine.perf_budget_ok(engine.perf_frame(engine.perf_new(), 16), 16))\n\
             match engine.replay_record(engine.replay_new(1), \"\") { success(replay) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.replay_parse(\"hello\") { success(replay) => show(\"bad\") failure(problem) => show(problem) }\n\
             match engine.audio_save(engine.audio_settings(70, 80, false), 2) { success(done) => show(\"saved\") failure(problem) => show(contains(problem, \"not allowed\")) }\n\
             match engine.access_load(3) { success(settings) => show(\"loaded\") failure(problem) => show(contains(problem, \"not allowed\")) }",
        );
        assert!(result.is_ok(), "{result:?}");
        let expected = [
            "a sprite sheet holds 1 to 64 frames",
            "a sprite sheet needs a kind name",
            "circle 8 8 8 yellow",
            "circle 8 8 8 blue",
            "rect 48 0 6 100 gray;rect 0 4 48 28 red",
            "0",
            "0",
            "0",
            "400",
            "rect 0 0 36 480 black",
            "b",
            "the last scene cannot be popped",
            "true",
            "a menu needs at least one item",
            "rect 0 0 200 70 black;text 12 24 white M;text 12 52 yellow > a,beep 9999",
            "text 10 25 white Score 0 Lives 3;rect 10 58 100 8 gray",
            "abcdefgh|kl",
            "a dialog holds at most 8 choices",
            "100",
            "true",
            "true",
            "that save is damaged",
            "unknown action fly",
            "none",
            "up",
            "400",
            "-1",
            "a level needs a P player spawn",
            "a level holds exactly one P player spawn",
            "level tiles are 4 to 128 pixels",
            "no path reaches the goal",
            "pathfinding ends are outside the grid",
            "true",
            "generated levels are 5 to 64 tiles each way",
            "true",
            "0",
            "true",
            "dialogue node a needs one target per choice",
            "a quest goal is at least 1",
            "Gems 1/3",
            "false",
            "false",
            "true",
            "0",
            "true",
            "a replay input is one short line",
            "that is not a tango replay",
            "true",
            "true",
        ];
        assert_eq!(
            lines,
            expected
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn emberfall_slope_platform_trigger_level() {
        // 1.8.0 level proof: running right climbs the slope
        // hill, crosses the checkpoint trigger once, and the
        // moving platform is drawn on its patrol.
        let source = include_str!("../../../apps/emberfall/screen.tc");
        let mut host = RecordingHost::default();
        let mut game = Session::start(source, &mut host).expect("start");
        game.tap("start", &mut host).unwrap();
        let opening = host.lines.last().unwrap().clone();
        assert!(
            opening.contains("rect 180 400 60 12 gray"),
            "slope hill drawn: {opening}"
        );
        game.tap("down:right", &mut host).unwrap();
        let mut climbed = false;
        let mut checkpoint = false;
        let mut lift_seen = false;
        for _ in 0..220 {
            game.tap("frame:16", &mut host).unwrap();
            let line = host.lines.last().unwrap();
            // Knight body rect is the blue 14x16; its y drops
            // below the grounded 376 while on the hill.
            for part in line.split(';') {
                let fields: Vec<&str> = part.split_whitespace().collect();
                if fields.len() == 6
                    && fields[0] == "rect"
                    && fields[3] == "14"
                    && fields[4] == "16"
                    && fields[5] == "blue"
                {
                    let y: i64 = fields[2].parse().unwrap();
                    if y < 370 {
                        climbed = true;
                    }
                }
            }
            if line.contains("Checkpoint") {
                checkpoint = true;
            }
            if line.contains("120 12 orange") {
                lift_seen = true;
            }
        }
        assert!(climbed, "hero should climb the slope hill");
        assert!(checkpoint, "checkpoint trigger should fire");
        assert!(lift_seen, "moving platform should be drawn");
    }

    #[test]
    fn phase3_everyday_stdlib_and_module_attribution() {
        // 1.3: physics/json/dates/random in TangoCode, table-driven.
        for (source, expected) in [
            ("use stdlib physics\nshow(physics.dot(physics.vec2(Float64(1), Float64(2)), physics.vec2(Float64(3), Float64(4))))", "11.0"),
            ("use stdlib physics\nshow(physics.length(physics.vec2(Float64(3), Float64(4))))", "5.0"),
            ("use stdlib physics\nshow(physics.clamp_float(Float64(9), Float64(0), Float64(5)))", "5.0"),
            ("use stdlib physics\nmatch physics.normalise(physics.zero()) { success(v) => show(v.x) failure(p) => show(p) }", "a zero vector has no direction to normalise"),
            ("use stdlib json\nshow(json.validate(\"{{\\\"a\\\":1}}\"))", "true"),
            ("use stdlib json\nshow(json.validate(\"{{bad}}\"))", "false"),
            ("use stdlib json\nmatch json.get_int(\"{{\\\"n\\\": 7}}\", \"n\") { some(v) => show(v) none => show(0) }", "7"),
            ("use stdlib json\nmatch json.get_text(\"{{\\\"n\\\": 7}}\", \"missing\") { some(v) => show(v) none => show(\"none\") }", "none"),
            ("use stdlib dates\nshow(dates.is_leap_year(2024))", "true"),
            ("use stdlib dates\nmatch dates.make_date(2026, 2, 29) { success(d) => show(dates.format_date(d)) failure(p) => show(p) }", "that day does not exist in that month"),
            ("use stdlib dates\nmatch dates.parse_date(\"2026-12-20\") { success(d) => show(dates.weekday_name(d)) failure(p) => show(p) }", "Sunday"),
            ("use stdlib random\nmatch random.dice(random.seed(42), 6) { success(d) => show(d.value) failure(p) => show(p) }", "4"),
            ("use stdlib random\nmatch random.dice(random.seed(42), 0) { success(d) => show(d.value) failure(p) => show(p) }", "a die needs at least one side"),
        ] {
            let (result, lines) = run(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert_eq!(lines, vec![expected.to_string()], "{source}");
        }
        // Deterministic: same seed, same draw, twice.
        let draw = "use stdlib random\nmatch random.dice(random.seed(7), 20) { success(d) => show(d.value) failure(p) => show(p) }";
        assert_eq!(run(draw).1, run(draw).1);
        // Module parse error is attributed to the module file,
        // not an innocent line of main (scale-proof finding).
        let loader = |path: &str| match path {
            "bad.tc" => Some("public function f() -> Int {\n  + 1\n}\n".to_string()),
            _ => None,
        };
        let err =
            load_program("use \"bad.tc\" as bad\nshow(1)\n", &loader).expect_err("bad module");
        assert_eq!(err.file.as_deref(), Some("bad.tc"));
        assert!(err.file_source.as_deref().unwrap().contains("+ 1"));
        // Scale proof app runs end to end through the loader.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/scale");
        let main = std::fs::read_to_string(base.join("main.tc")).unwrap();
        let file_loader = |path: &str| std::fs::read_to_string(base.join(path)).ok();
        let mut host = RecordingHost::default();
        run_source_with_loader(&main, &mut host, false, &file_loader).expect("scale app");
        assert!(
            host.lines.last().unwrap().contains("takings"),
            "{:?}",
            host.lines
        );
        assert_eq!(host.lines.len(), 39);
    }

    #[test]
    fn every_example_runs_with_expected_output() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let cases: &[(&str, &[&str])] = &[
            ("add.tc", &["9"]),
            ("hello.tc", &["Jason", "14", "15"]),
            ("decisions.tc", &["You win", "3", "2", "1", "Done"]),
            ("functions.tc", &["42", "120"]),
            ("numerics.tc", &["0.3", "3.5", "1", "2.5", "0.25"]),
            ("results.tc", &["3.5", "Cannot divide by zero"]),
            (
                "calculator.tc",
                &[
                    "0.3",
                    "14",
                    "9.0",
                    "1",
                    "cannot take the square root of a negative number",
                    "0.5",
                    "1.0",
                    "0.5",
                    "Answer: 42",
                ],
            ),
            (
                "collections.tc",
                &[
                    "Jason is 36",
                    "Jen is 35",
                    "3",
                    "30",
                    "true",
                    "[10, 20, 30]",
                    "36",
                    "no entry for Nobody in this map (404)",
                    "Jason matched at 36",
                    "[Jason, Jen]",
                    "true",
                ],
            ),
            (
                "text.tc",
                &[
                    "Hello Jason, score 15",
                    "literal {braces}",
                    "a + b + c",
                    "padded",
                    "TANGO",
                    "true",
                    "Tango",
                    "43",
                ],
            ),
            (
                "async.tc",
                &[
                    "making toast meanwhile",
                    "kettle boiled",
                    "this task was never started — use `start` before `await`",
                ],
            ),
            (
                "closures-events.tc",
                &["42", "30", "[2, 4, 6]", "[3, 4]", "true", "after fired"],
            ),
            ("stdlib-namespaces.tc", &["HELLO!", "mine", "120", "2"]),
            (
                "game.tc",
                &[
                    "playing",
                    "true",
                    "3",
                    "2",
                    "102",
                    "-2",
                    "true",
                    "330",
                    "true",
                    "rect 40 40 40 40 gray;rect 80 40 40 40 gray;rect 120 40 40 40 orange;rect 0 80 40 40 green;rect 40 80 40 40 green;rect 80 80 40 40 green;rect 120 80 40 40 green",
                    "beep 880;beep 1320",
                    "64",
                    "64",
                    "95",
                    "43",
                    "-6",
                    "13",
                    "128",
                    "circle 7 20 4 white",
                    "tango-save-2\nversion=2\nscore=40\nlives=2\nchecksum=466572",
                    "true",
                    "false",
                    "40",
                    "true",
                    "40",
                    "slot2.save",
                    "save slots are 1 to 8",
                    "388",
                    "660",
                    "-1",
                    "true",
                    "6070",
                    "[90, 55, 40, 0, 0]",
                    "JASON",
                    "TANGO1-90-0-88162800-90-55-40-0-0-3180",
                    "JASON",
                    "that code is not right",
                    "yes",
                    "no",
                ],
            ),
            (
                "physics.tc",
                &[
                    "2.5",
                    "12.5",
                    "19.62",
                    "2.0",
                    "-3.924",
                    "wall 1 at 3.0",
                    "true",
                    "6.0",
                    "-1.0",
                    "828907",
                    "1.0",
                    "1",
                ],
            ),
            (
                "testing.tc",
                &[
                    "example checks: 10 of 10 checks passed",
                    "true",
                    "FAIL wrong sum: expected 5, got 4\nbroken checks: 1 of 2 checks passed",
                    "1",
                ],
            ),
            (
                "gui.tc",
                &[
                    "clear purple;text 10 28 white Orbitfall;rect 10 42 220 44 blue;text 20 70 white Start;rect 10 94 220 44 blue;text 20 122 white Scores;rect 10 146 220 40 gray;text 20 174 white Jason",
                    "start",
                    "scores",
                    "",
                    "start",
                    "scores",
                    "scores",
                    "clear purple;rect 0 0 50 30 red;rect 54 0 50 30 green;rect 0 34 50 30 blue",
                    "a widget id is 1 to 32 plain characters",
                    "two widgets share the id go",
                    "true",
                    "false",
                    "false",
                    "art/knight.png",
                    "an asset name ends in a known kind: png, jpg, gif, wav, mp3, ogg, txt, md, json, tc, ttf or otf",
                    "gui tree and keyboard checks: 12 of 12 checks passed",
                    "true",
                ],
            ),
            (
                "assets.tc",
                &[
                    "true",
                    "false",
                    "1",
                    "-1",
                    "true",
                    "false",
                    "tango-assets-1\norbitfall|1.15.0\nart/knight.png|1.0.0|own-work|299637\nsound/jump.wav|1.1.0|CC0-1.0|770112",
                    "own-work,CC0-1.0",
                    "mismatch: ",
                    "mismatch: sound/jump.wav",
                    "orbitfall 1.15.0 2",
                    "an asset name ends in a known kind: png, jpg, gif, wav, mp3, ogg, txt, md, json, tc, ttf or otf",
                    "that licence is not on the checked list: whatever",
                    "a manifest needs a header and an app line",
                    "1. load art/knight.png (340 KB)\n2. load sound/jump.wav (48 KB)\n3. load levels/first.json (12 KB) after art/knight.png, sound/jump.wav",
                    "assets pipeline checks: 13 of 13 checks passed",
                    "true",
                ],
            ),
            (
                "physics3d.tc",
                &[
                    "32.0",
                    "1.0",
                    "3.7416573868",
                    "11.0",
                    "-1.0",
                    "7.0",
                    "1.60495",
                    "true",
                    "circle 180 309 22 red;circle 175 304 5 white",
                    "224 322 22",
                    "behind",
                    "rect 0 410 360 2 gray;rect 0 363 360 2 gray;rect 0 344 360 2 gray;rect 0 334 360 2 gray;rect 0 328 360 2 gray;rect 0 323 360 2 gray",
                    "physics3d box and camera checks: 24 of 24 checks passed",
                    "true",
                ],
            ),
            (
                "bytecode.tc",
                &[
                    "0: load_local 0\n1: load_local 1\n2: mul\n3: push_const 0 (int 5)\n4: add\n5: halt",
                    "bytecode checks: 37 of 37 checks passed",
                    "true",
                ],
            ),
            (
                "corpus.tc",
                &[
                    "corpus checks: 48 of 48 checks passed",
                    "true",
                    "48",
                    "48",
                ],
            ),
            (
                "connected.tc",
                &[
                    "plan only, nothing sent\norbitfall: fetch the public leaderboard\nGET https://scores.example.com/board?top=10\nhost scores.example.com path /board query top=10\nat most 65536 bytes back",
                    "connected checks: 20 of 20 checks passed",
                    "true",
                ],
            ),
            (
                "engine.tc",
                &[
                    "32",
                    "36",
                    "rect 23 32 14 16 purple;circle 30 28 8 gray;rect 21 48 18 8 black;rect 11 34 12 3 white",
                    "3",
                    "true",
                    "1",
                    "160",
                    "320",
                    "340",
                    "-1",
                    "5",
                    "title",
                    "rect 0 0 360 24 black;rect 0 456 360 24 black",
                    "paused",
                    "1",
                    "1",
                    "Help",
                    "rect 60 120 240 122 black;text 72 144 white Emberfall;text 72 172 gray   Start;text 72 198 gray   Sound;text 72 224 yellow > Help",
                    "text 10 25 white Score 40 Lives 2;text 10 48 white Best 90;rect 10 58 100 8 gray;rect 10 58 30 8 orange",
                    "rect 20 300 320 156 black;text 32 324 yellow Elder;text 32 350 white The banner waits beyond the goblin;text 32 372 white hill, knight.;text 32 402 yellow > Go;text 32 426 gray   Rest",
                    "one two|three|four five",
                    "beep 440;beep 523;beep 659;beep 523;beep 440",
                    "true",
                    "70",
                    "jump",
                    "that key already does left",
                    "right",
                    "150",
                    "no gamepad is present",
                    "8",
                    "4",
                    "1",
                    "40",
                    "200",
                    "true",
                    "5",
                    "3",
                    "#P.........#",
                    "true",
                    "5",
                    "44",
                    "1",
                    "1",
                    "east",
                    "dialogue node start points at missing node missing",
                    "Gems done",
                    "27",
                    "0",
                    "text 10 440 white [coin sound]",
                    "false",
                    "true",
                    "blue",
                    "150",
                    "18",
                    "55",
                    "text 10 90 yellow FPS 55 Frame 18ms Worst 20ms",
                    "tango-replay-1\nseed=42\ndown:right\ndown:jump",
                    "true",
                ],
            ),
            (
                "everyday.tc",
                &[
                    "ball after half a second: x=1.5 y=9.5475",
                    "unit vector: 0.6, 0.8",
                    "ray hits the circle at 4.0",
                    "{\"name\":\"Jason\",\"score\":42,\"ready\":true}",
                    "valid flat json: true",
                    "name is Jason",
                    "score plus one is 43",
                    "[\"one\",\"two\",\"three\"]",
                    "2026-12-20 is a Sunday",
                    "a week later: 2026-12-27 (Sunday)",
                    "days between: 7",
                    "first roll: 4",
                    "second roll: 3",
                    "Emme, Maggie, Jack",
                ],
            ),
        ];
        for (name, expected) in cases {
            let src = std::fs::read_to_string(dir.join(name)).unwrap();
            let (result, lines) = run(&src);
            assert!(result.is_ok(), "{name}: {result:?}");
            assert_eq!(
                lines,
                expected.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                "{name}"
            );
        }
        // screen.tc needs file permission: denied host must fail safely, not write.
        let src = std::fs::read_to_string(dir.join("screen.tc")).unwrap();
        let (result, lines) = run(&src);
        assert!(result.is_ok(), "screen: {result:?}");
        assert!(
            lines.iter().any(|l| l.contains("not allowed")),
            "screen denied: {lines:?}"
        );
        // modules example via loader
        let main = std::fs::read_to_string(dir.join("modules/main.tc")).unwrap();
        let mut host = RecordingHost::default();
        let base = dir.join("modules");
        let result = run_source_with_loader(&main, &mut host, true, &|path| {
            std::fs::read_to_string(base.join(path)).ok()
        });
        assert!(result.is_ok(), "modules: {result:?}");
        assert_eq!(host.lines, vec!["42".to_string()]);
    }

    #[test]
    fn seeded_arithmetic_property_matches_rust() {
        let mut state: u64 = 0x0102_0304_0506_0708;
        let mut next = move || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 33) % 2001) as i64 - 1000
        };
        for _ in 0..200 {
            let (a, b, c) = (next(), next(), next());
            let src = format!("show({a} + {b} * {c})\nshow(({a} - {b}) * {c})");
            let (result, lines) = run(&src);
            assert!(result.is_ok(), "{src}: {result:?}");
            assert_eq!(
                lines,
                vec![(a + b * c).to_string(), ((a - b) * c).to_string()],
                "{src}"
            );
        }
    }
    #[test]
    fn function_type_annotation_runs() {
        let cases = [
            ("define f: Function<(Int) -> Int> = function(x: Int) -> Int { x * 2 }\nshow(f(21))", "42"),
            ("function apply(f: Function<(Int) -> Int>, v: Int) -> Int { f(v) }\nshow(apply(function(x: Int) -> Int { x + 1 }, 41))", "42"),
            ("function maker() -> Function<(Int) -> Int> { function(x: Int) -> Int { x * 3 } }\ndefine made = maker()\nshow(made(14))", "42"),
            ("define f: Function<() -> Int> = function() -> Int { 42 }\nshow(f())", "42"),
        ];
        for (src, expected) in cases {
            let (result, lines) = run(src);
            assert!(result.is_ok(), "{src}: {result:?}");
            assert_eq!(lines, vec![expected.to_string()], "{src}");
        }
    }
    // 0.112.0 front end in TangoCode (tools/frontend.tc, ADR
    // 0028): canonical tokens + AST + error code compared
    // against the Rust lexer/parser, which stays the bootstrap.
    fn frontend_escape(value: &str) -> String {
        let mut out = String::new();
        for ch in value.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '"' => out.push_str("\\\""),
                _ => out.push(ch),
            }
        }
        out
    }

    fn frontend_tokens(source: &str) -> String {
        use tango_syntax::TokenKind as K;
        tango_syntax::lex(source)
            .expect("valid source lexes")
            .iter()
            .map(|token| {
                let (kind, value): (&str, String) = match &token.kind {
                    K::Integer(v) => ("Integer", v.clone()),
                    K::Decimal(v) => ("Decimal", v.clone()),
                    K::Text(v) => (
                        "Text",
                        v.chars()
                            .map(|ch| match ch {
                                '{' => "{{".to_string(),
                                '}' => "}}".to_string(),
                                '\u{1}' => "{".to_string(),
                                '\u{2}' => "}".to_string(),
                                _ => ch.to_string(),
                            })
                            .collect(),
                    ),
                    K::Name(v) => ("Name", v.clone()),
                    K::Bool(v) => ("Bool", v.to_string()),
                    K::Reserved(v) => ("Reserved", v.clone()),
                    K::Define => ("Define", String::new()),
                    K::Change => ("Change", String::new()),
                    K::Show => ("Show", String::new()),
                    K::If => ("If", String::new()),
                    K::Else => ("Else", String::new()),
                    K::While => ("While", String::new()),
                    K::And => ("And", String::new()),
                    K::Or => ("Or", String::new()),
                    K::Not => ("Not", String::new()),
                    K::Break => ("Break", String::new()),
                    K::Continue => ("Continue", String::new()),
                    K::Function => ("Function", String::new()),
                    K::Match => ("Match", String::new()),
                    K::Try => ("Try", String::new()),
                    K::For => ("For", String::new()),
                    K::Record => ("Record", String::new()),
                    K::Use => ("Use", String::new()),
                    K::Public => ("Public", String::new()),
                    K::Return => ("Return", String::new()),
                    K::Colon => ("Colon", String::new()),
                    K::Arrow => ("Arrow", String::new()),
                    K::Slash => ("Slash", String::new()),
                    K::Percent => ("Percent", String::new()),
                    K::FatArrow => ("FatArrow", String::new()),
                    K::Plus => ("Plus", String::new()),
                    K::Minus => ("Minus", String::new()),
                    K::Star => ("Star", String::new()),
                    K::Equals => ("Equals", String::new()),
                    K::EqEq => ("EqEq", String::new()),
                    K::NotEq => ("NotEq", String::new()),
                    K::Less => ("Less", String::new()),
                    K::LessEq => ("LessEq", String::new()),
                    K::Greater => ("Greater", String::new()),
                    K::GreaterEq => ("GreaterEq", String::new()),
                    K::OpenParen => ("OpenParen", String::new()),
                    K::CloseParen => ("CloseParen", String::new()),
                    K::OpenBrace => ("OpenBrace", String::new()),
                    K::OpenBracket => ("OpenBracket", String::new()),
                    K::CloseBracket => ("CloseBracket", String::new()),
                    K::Dot => ("Dot", String::new()),
                    K::CloseBrace => ("CloseBrace", String::new()),
                    K::Comma => ("Comma", String::new()),
                    K::Semicolon => ("Semicolon", String::new()),
                    K::Newline => ("Newline", String::new()),
                };
                format!("{kind}({})", frontend_escape(&value))
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    fn frontend_expr(expr: &Expr) -> String {
        match expr {
            Expr::Integer { value, .. } => format!("int({value})"),
            Expr::Decimal {
                coefficient, scale, ..
            } => format!("dec({coefficient},{scale})"),
            Expr::Text { value, .. } => format!("text({})", frontend_escape(value)),
            Expr::Interpolated { parts, .. } => format!(
                "interp[{}]",
                parts
                    .iter()
                    .map(|part| match part {
                        tango_syntax::TextPart::Literal(text) =>
                            format!("lit({})", frontend_escape(text)),
                        tango_syntax::TextPart::Value(inner) =>
                            format!("val({})", frontend_expr(inner)),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Expr::Bool { value, .. } => format!("bool({value})"),
            Expr::Name { name, .. } => format!("name({name})"),
            Expr::Binary {
                op, left, right, ..
            } => format!(
                "binary({},{},{})",
                op.symbol(),
                frontend_expr(left),
                frontend_expr(right)
            ),
            Expr::Unary { op, inner, .. } => format!(
                "unary({},{})",
                match op {
                    UnaryOp::Negate => "-",
                    UnaryOp::Not => "not",
                },
                frontend_expr(inner)
            ),
            Expr::Success { value, .. } => format!("success({})", frontend_expr(value)),
            Expr::Failure { value, .. } => format!("failure({})", frontend_expr(value)),
            Expr::Some { value, .. } => format!("some({})", frontend_expr(value)),
            Expr::None { .. } => "none".to_string(),
            Expr::Try { value, .. } => format!("try({})", frontend_expr(value)),
            Expr::Prepare { value, .. } => format!("prepare({})", frontend_expr(value)),
            Expr::Start { value, .. } => format!("start({})", frontend_expr(value)),
            Expr::Stop { value, .. } => format!("stop({})", frontend_expr(value)),
            Expr::Await { value, .. } => format!("await({})", frontend_expr(value)),
            Expr::Match {
                value, branches, ..
            } => format!(
                "match({},{})",
                frontend_expr(value),
                frontend_branches(branches)
            ),
            Expr::List { items, .. } => format!(
                "list[{}]",
                items
                    .iter()
                    .map(frontend_expr)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Expr::Index { target, index, .. } => {
                format!("index({},{})", frontend_expr(target), frontend_expr(index))
            }
            Expr::Property { target, field, .. } => {
                format!("prop({},{field})", frontend_expr(target))
            }
            Expr::Map { entries, .. } => format!(
                "map[{}]",
                entries
                    .iter()
                    .map(|(key, value)| format!(
                        "({},{})",
                        frontend_expr(key),
                        frontend_expr(value)
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Expr::RecordValue { name, fields, .. } => format!(
                "recordval({name},[{}])",
                fields
                    .iter()
                    .map(|(field, value)| format!("{field}:{}", frontend_expr(value)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Expr::Call { name, args, .. } => format!(
                "call({name},[{}])",
                args.iter().map(frontend_expr).collect::<Vec<_>>().join(",")
            ),
            Expr::Closure {
                params,
                return_type,
                body,
                ..
            } => format!(
                "closure({},{},{})",
                frontend_params(params),
                return_type.name(),
                frontend_stmts(body)
            ),
            Expr::When { source, body, .. } => {
                format!("when({},{})", frontend_expr(source), frontend_stmts(body))
            }
        }
    }

    fn frontend_params(params: &[Param]) -> String {
        format!(
            "[{}]",
            params
                .iter()
                .map(|param| format!("{}:{}", param.name, param.ty.name()))
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    fn frontend_branches(branches: &[tango_syntax::MatchBranch]) -> String {
        format!(
            "[{}]",
            branches
                .iter()
                .map(|branch| {
                    let pattern = match &branch.pattern {
                        Pattern::Success(name, _) => format!("success({name})"),
                        Pattern::Failure(name, _) => format!("failure({name})"),
                        Pattern::Some(name, _) => format!("some({name})"),
                        Pattern::None(_) => "none".to_string(),
                        Pattern::Record { name, fields, .. } => format!(
                            "record({name},[{}])",
                            fields
                                .iter()
                                .map(|(field, binding)| format!("{field}:{binding}"))
                                .collect::<Vec<_>>()
                                .join(",")
                        ),
                        Pattern::Wildcard(_) => "wildcard".to_string(),
                    };
                    let body = match &branch.body {
                        MatchBody::Expression(expr) => frontend_expr(expr),
                        MatchBody::Block(stmts) => frontend_stmts(stmts),
                    };
                    format!("({pattern},{body})")
                })
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    fn frontend_stmts(stmts: &[Stmt]) -> String {
        format!(
            "[{}]",
            stmts
                .iter()
                .map(frontend_stmt)
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    fn frontend_stmt(stmt: &Stmt) -> String {
        let annotation = |ty: &Option<TypeName>| {
            ty.as_ref()
                .map(|ty| ty.name())
                .unwrap_or_else(|| "-".to_string())
        };
        match stmt {
            Stmt::Define {
                public,
                name,
                annotation: ty,
                value,
                ..
            } => format!(
                "define({public},{name},{},{})",
                annotation(ty),
                frontend_expr(value)
            ),
            Stmt::Change {
                name,
                annotation: ty,
                value,
                ..
            } => format!("change({name},{},{})", annotation(ty), frontend_expr(value)),
            Stmt::Assign { name, value, .. } => {
                format!("assign({name},{})", frontend_expr(value))
            }
            Stmt::IndexAssign {
                name, index, value, ..
            } => format!(
                "indexassign({name},{},{})",
                frontend_expr(index),
                frontend_expr(value)
            ),
            Stmt::FieldAssign {
                name, field, value, ..
            } => format!("fieldassign({name},{field},{})", frontend_expr(value)),
            Stmt::Expression(expr) => format!("expr({})", frontend_expr(expr)),
            Stmt::If {
                condition,
                then_block,
                else_block,
            } => format!(
                "if({},{},{})",
                frontend_expr(condition),
                frontend_stmts(then_block),
                else_block
                    .as_ref()
                    .map(|stmts| frontend_stmts(stmts))
                    .unwrap_or_else(|| "-".to_string())
            ),
            Stmt::While {
                condition, body, ..
            } => format!(
                "while({},{})",
                frontend_expr(condition),
                frontend_stmts(body)
            ),
            Stmt::Function {
                public,
                name,
                params,
                return_type,
                body,
                ..
            } => format!(
                "function({public},{name},{},{},{})",
                frontend_params(params),
                return_type.name(),
                frontend_stmts(body)
            ),
            Stmt::Use { path, alias, .. } => format!(
                "use({},{})",
                frontend_escape(path),
                alias.clone().unwrap_or_else(|| "-".to_string())
            ),
            Stmt::Allow { capability, .. } => format!("allow({capability})"),
            Stmt::ForEach {
                name,
                iterable,
                body,
                ..
            } => format!(
                "foreach({name},{},{})",
                frontend_expr(iterable),
                frontend_stmts(body)
            ),
            Stmt::RecordDecl {
                public,
                name,
                fields,
                ..
            } => format!("record({public},{name},{})", frontend_params(fields)),
            Stmt::Return { value, .. } => format!(
                "return({})",
                value
                    .as_ref()
                    .map(frontend_expr)
                    .unwrap_or_else(|| "-".to_string())
            ),
            Stmt::Break { .. } => "break".to_string(),
            Stmt::Continue { .. } => "continue".to_string(),
        }
    }

    fn frontend_expected(source: &str) -> String {
        match parse(source) {
            Ok(program) => format!(
                "ok tokens={} ast={}",
                frontend_tokens(source),
                frontend_stmts(&program.statements)
            ),
            Err(diagnostic) => {
                let (line, col) = diagnostic.span.line_col(source);
                format!(
                    "error {} at {line}:{col} {}",
                    diagnostic.code, diagnostic.message
                )
            }
        }
    }

    fn frontend_run(source: &str, dir: &std::path::Path) -> String {
        struct FrontendHost {
            lines: Vec<String>,
            answers: std::collections::VecDeque<String>,
            root: std::path::PathBuf,
        }
        impl Host for FrontendHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn ask(&mut self, _prompt: &str) -> Option<String> {
                self.answers.pop_front()
            }
            fn allow_files(&self) -> bool {
                true
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        std::fs::write(dir.join("input.tc"), source).expect("write parity input");
        let mut host = FrontendHost {
            lines: Vec::new(),
            answers: vec!["input.tc".to_string()].into(),
            root: dir.to_path_buf(),
        };
        let frontend = include_str!("../../../tools/frontend.tc");
        match run_spine_tool_bootstrap(frontend, &mut host) {
            Ok(()) => host.lines.join("\n"),
            Err(diagnostic) => format!("frontend itself failed: {diagnostic:?}"),
        }
    }

    fn normalize_line_endings(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    #[test]
    fn spine_drift_comparison_normalizes_crlf() {
        // Windows checkout may give .part CRLF while generated
        // .tc is LF-pinned (or vice versa); drift is content.
        let lf = "one\ntwo\n";
        let crlf = "one\r\ntwo\r\n";
        assert_eq!(normalize_line_endings(lf), normalize_line_endings(crlf));
        assert_ne!(
            normalize_line_endings("one\ntwo\n"),
            normalize_line_endings("one\r\nthree\r\n")
        );
        // Lone CR is data, not a line ending: preserved.
        assert_eq!(normalize_line_endings("a\rb\n"), "a\rb\n");
    }

    #[test]
    fn spine_generated_tools_match_parts() {
        // ADR 0047: frontend/checker/runtime are generated
        // from tools/spine/*.part by tools/generate.tc.
        // Hand-editing a generated file, or changing a part
        // without regenerating, fails here.
        let spine = include_str!("../../../tools/spine/spine.part");
        let frontend = format!(
            "{}{}{}{}",
            include_str!("../../../tools/spine/frontend-header.part"),
            spine,
            include_str!("../../../tools/spine/frontend-render.part"),
            include_str!("../../../tools/spine/frontend-main.part")
        );
        assert!(
            normalize_line_endings(&frontend)
                == normalize_line_endings(include_str!("../../../tools/frontend.tc")),
            "tools/frontend.tc drifted from tools/spine parts; run tango run tools/generate.tc"
        );
        let checker = format!(
            "{}{}{}",
            include_str!("../../../tools/spine/checker-header.part"),
            spine,
            include_str!("../../../tools/spine/checker-main.part")
        );
        assert!(
            normalize_line_endings(&checker)
                == normalize_line_endings(include_str!("../../../tools/checker.tc")),
            "tools/checker.tc drifted from tools/spine parts; run tango run tools/generate.tc"
        );
        let runtime = format!(
            "{}{}{}",
            include_str!("../../../tools/spine/runtime-header.part"),
            spine,
            include_str!("../../../tools/spine/runtime.part")
        );
        assert!(
            normalize_line_endings(&runtime)
                == normalize_line_endings(include_str!("../../../tools/runtime.tc")),
            "tools/runtime.tc drifted from tools/spine parts; run tango run tools/generate.tc"
        );
        // The spine itself is the only lexer/parser/checker
        // copy: its marker function appears once per tool.
        for (name, tool) in [
            ("frontend", frontend.as_str()),
            ("checker", checker.as_str()),
            ("runtime", runtime.as_str()),
        ] {
            assert_eq!(
                tool.matches("function lex_source(").count(),
                1,
                "{name} must contain exactly one spine lexer"
            );
            assert_eq!(
                tool.matches("function check_program(").count(),
                1,
                "{name} must contain exactly one spine checker"
            );
        }
    }

    #[test]
    fn tangocode_frontend_matches_rust_on_corpus_and_tables() {
        let dir =
            std::env::temp_dir().join(format!("tango-frontend-parity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("parity temp dir");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut corpus: Vec<std::path::PathBuf> = Vec::new();
        for area in ["examples", "stdlib", "apps", "tools"] {
            let mut stack = vec![root.join(area)];
            while let Some(path) = stack.pop() {
                for entry in std::fs::read_dir(&path).expect("corpus dir") {
                    let entry = entry.expect("corpus entry").path();
                    if entry.is_dir() {
                        stack.push(entry);
                    } else if entry.extension().is_some_and(|ext| ext == "tc") {
                        corpus.push(entry);
                    }
                }
            }
        }
        corpus.sort();
        assert!(
            corpus.len() >= 25,
            "corpus should cover the repo .tc files: {}",
            corpus.len()
        );
        let mut cases = 0usize;
        for path in &corpus {
            let source = std::fs::read_to_string(path).expect("corpus source");
            assert_eq!(
                frontend_run(&source, &dir),
                frontend_expected(&source),
                "parity: {}",
                path.display()
            );
            cases += 1;
        }
        // Valid table: every grammar corner the corpus may miss.
        let valid: &[&str] = &[
            "",
            "# only a comment\n// both spellings\n",
            "show(1 + 2 * 3 == 7 and not false or true)\n",
            "show(not 1 > 2 and 3 < 4)\n",
            "define x: List<Map<Text, Option<Int>>> = []\n",
            "define f: Function<(Int, Text) -> Result<Int, Text>> = function(a: Int, b: Text) -> Result<Int, Text> { success(a) }\n",
            "use \"helpers.tc\" as helpers\nuse stdlib text as words\npublic define limit = 10\n",
            "public record Person { name: Text, age: Int }\ndefine p = Person { name: \"Jason\", age: 36 }\ndefine q = helpers.Person { name: \"Jen\" }\n",
            "match value { helpers.Person { name: n } => show(n) _ => show(0) }\n",
            "define task = prepare work()\nstart task\nmatch await task { success(v) => show(v) failure(e) => show(e) }\nstop task\n",
            "define ticker = when every(milliseconds(30)) { show(1) }\n",
            "function f() -> Result<Int, Text> { define x = try g()\n success(x) }\ndefine a: Option<Int> = some(1)\ndefine b: Option<Int> = none\n",
            "show({\"a\": 1, 2: [1, 2.5e3, 1_000]})\nshow(xs[0].name)\nxs[0] = 9\nperson.age = 37\n",
            "show(\"Hello {name}, {{literal}} and {1 + 2}\")\nshow(\"tab\\t quote\\\" slash\\\\\")\n",
            "allow files\nfor each item in items { if item > 0 { continue } else if item < 0 { break } else { show(item) } }\nwhile true { return }\n",
            "show(1); show(2)\r\nshow(3)\rshow(4)\n",
            "show(\"carriage\\rreturn and \u{a0}nbsp in text\")\n",
            "define x = - -1\nshow(10 % 3 / 2)\nshow(text.shout(\"hi\"))\n",
        ];
        for source in valid {
            assert!(parse(source).is_ok(), "valid table: {source:?}");
            assert_eq!(
                frontend_run(source, &dir),
                frontend_expected(source),
                "parity valid: {source:?}"
            );
            cases += 1;
        }
        // Invalid table: error code parity, each code named.
        let invalid: &[(&str, &str)] = &[
            ("show(@)\n", "TC001"),
            ("show(!true)\n", "TC001"),
            ("show(99999999999999999999999)\n", "TC002"),
            ("show(12345678901234567890123456789.0)\n", "TC002"),
            ("define x =\n", "TC003"),
            ("show(1\n", "TC005"),
            // TC006 depth is covered below: spans differ by
            // design where the caps differ (ADR 0029).
            ("define = 1\n", "TC007"),
            ("public change x = 1\n", "TC007"),
            ("define x 1\n", "TC008"),
            ("show(1) show(2)\n", "TC009"),
            ("show(\"unclosed)\n", "TC010"),
            ("show(\"hi {}\")\n", "TC010"),
            ("show(\"hi {name\")\n", "TC010"),
            ("show(\"hi }\")\n", "TC010"),
            ("show(\"bad \\q\")\n", "TC011"),
            ("show 1\n", "TC012"),
            ("define x = success 1\n", "TC012"),
            ("show(1 2)\n", "TC012"),
            ("if true show(1)\n", "TC014"),
            ("if true { show(1)\n", "TC015"),
            ("show(1 < 2 < 3)\n", "TC016"),
            ("define x: banana = 1\n", "TC017"),
            ("show({\"a\" 1})\n", "TC017"),
            ("function f(x Int) -> Int { x }\n", "TC018"),
            ("match value { success(v) show(v) }\n", "TC018"),
            ("show(1.)\n", "TC019"),
            ("show(1e)\n", "TC019"),
        ];
        for (source, code) in invalid {
            assert_eq!(
                parse(source).expect_err("invalid table").code,
                *code,
                "rust code: {source:?}"
            );
            assert_eq!(
                frontend_run(source, &dir),
                frontend_expected(source),
                "parity invalid code+span+message: {source:?}"
            );
            cases += 1;
        }

        // Unicode whitespace outside text is TC001 in Rust and
        // must be TC001 (same span/message) in TangoCode too;
        // only space, tab, LF and CR are whitespace (0.113.0).
        for source in [
            "show(1)\u{a0}show(2)\n",
            "show(1)\u{2003}show(2)\n",
            "show(1)\u{b}show(2)\n",
            "show(1)\u{c}show(2)\n",
            "show(1)\u{2028}show(2)\n",
            "show(\"\u{2003} in text is fine\")\n",
        ] {
            assert_eq!(
                frontend_run(source, &dir),
                frontend_expected(source),
                "parity unicode: {source:?}"
            );
            cases += 1;
        }
        // Depth boundaries: the iterative deep paths in
        // frontend.tc (parentheses, prefix words, call/list/
        // wrapped chains, types, else-if) reach the Rust
        // boundary. 127 parentheses/prefix words/calls inside
        // show(...) parse with full parity, and the 128th is
        // TC006 at the same span Rust reports. Blocks reach
        // 100 and types 127 (Rust has no block/type limit);
        // past those the gap is a clean TC006, never a crash.
        let paren = |n: usize| format!("show({}1{})\n", "(".repeat(n), ")".repeat(n));
        for source in [paren(63), paren(100), paren(127), paren(128)] {
            assert_eq!(
                frontend_run(&source, &dir),
                frontend_expected(&source),
                "paren parity: {source:?}"
            );
            cases += 1;
        }
        assert!(
            parse(&paren(127)).is_ok(),
            "rust allows 127 parens in show()"
        );
        assert_eq!(parse(&paren(128)).expect_err("rust 128").code, "TC006");
        let minus = |n: usize| format!("show({}1)\n", "-".repeat(n));
        let not = |n: usize| format!("show({}true)\n", "not ".repeat(n));
        let calls = |n: usize| format!("show({}1{})\n", "f(".repeat(n), ")".repeat(n));
        for source in [
            minus(127),
            minus(128),
            not(127),
            not(128),
            calls(127),
            calls(128),
        ] {
            assert_eq!(
                frontend_run(&source, &dir),
                frontend_expected(&source),
                "prefix/call parity: {source:?}"
            );
            cases += 1;
        }
        // Iterative chains still pick up operators belonging
        // to an outer level, and else-if chains do not grow
        // frames.
        for source in [
            "show(((1) + 2) * 3)\n",
            "show(f(g(1) + 2, 3))\n",
            "show([[1] + [2], 3])\n",
            "show(not -1 > 2 and not false)\n",
            "if false { show(0) } else if false { show(0) } else if true { show(1) } else { show(2) }\n",
        ] {
            assert_eq!(
                frontend_run(source, &dir),
                frontend_expected(source),
                "chain parity: {source:?}"
            );
            cases += 1;
        }
        let else_ifs = format!(
            "if false {{ show(0) }} {}else {{ show(1) }}\n",
            "else if false { show(0) } ".repeat(200)
        );
        assert_eq!(
            frontend_run(&else_ifs, &dir),
            frontend_expected(&else_ifs),
            "else-if chain parity"
        );
        cases += 1;
        let blocks = |n: usize| format!("{}show(1)\n{}", "if true {\n".repeat(n), "}\n".repeat(n));
        assert_eq!(
            frontend_run(&blocks(100), &dir),
            frontend_expected(&blocks(100))
        );
        assert!(frontend_run(&blocks(101), &dir).starts_with("error TC006 at "));
        let types =
            |n: usize| format!("define x: {}Int{} = []\n", "List<".repeat(n), ">".repeat(n));
        assert_eq!(
            frontend_run(&types(127), &dir),
            frontend_expected(&types(127))
        );
        assert!(frontend_run(&types(128), &dir).starts_with("error TC006 at "));
        cases += 4;
        // Malformed UTF-8 never reaches either parser: the host
        // read fails as a plain problem, no panic, no TC code.
        {
            struct BytesHost {
                lines: Vec<String>,
                answers: std::collections::VecDeque<String>,
                root: std::path::PathBuf,
            }
            impl Host for BytesHost {
                fn print_line(&mut self, text: &str) {
                    self.lines.push(text.to_string());
                }
                fn ask(&mut self, _prompt: &str) -> Option<String> {
                    self.answers.pop_front()
                }
                fn allow_files(&self) -> bool {
                    true
                }
                fn file_root(&self) -> std::path::PathBuf {
                    self.root.clone()
                }
            }
            std::fs::write(dir.join("input.tc"), [0xff, 0xfe, b's', b'h']).expect("write bytes");
            let mut host = BytesHost {
                lines: Vec::new(),
                answers: vec!["input.tc".to_string()].into(),
                root: dir.to_path_buf(),
            };
            let frontend = include_str!("../../../tools/frontend.tc");
            let result = run_spine_tool_bootstrap(frontend, &mut host);
            assert!(result.is_ok(), "utf8 read is a value: {result:?}");
            assert!(
                host.lines.iter().any(|l| l.contains("input.tc")),
                "utf8 failure names the file: {:?}",
                host.lines
            );
            cases += 1;
        }
        // Super-hardening (0.113.0): 300 deterministic token-soup
        // cases, valid or
        // not, must agree on the canonical form or error code.
        let pieces = [
            "define",
            "change",
            "show",
            "if",
            "else",
            "while",
            "function",
            "return",
            "match",
            "success",
            "failure",
            "some",
            "none",
            "try",
            "when",
            "prepare",
            "x",
            "Person",
            "1",
            "2.5",
            "\"hi\"",
            "true",
            "+",
            "-",
            "*",
            "/",
            "%",
            "==",
            "<",
            "and",
            "or",
            "not",
            "(",
            ")",
            "{",
            "}",
            "[",
            "]",
            ",",
            ":",
            ".",
            "=",
            "=>",
            "->",
            ";",
            "\n",
            "# note\n",
            "// note\n",
        ];
        let mut state: u64 = 0x0bad_5eed_0bad_5eed;
        for _ in 0..300 {
            let mut source = String::new();
            for _ in 0..12 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                source.push_str(pieces[((state >> 33) as usize) % pieces.len()]);
                source.push(' ');
            }
            source.push('\n');
            assert_eq!(
                frontend_run(&source, &dir),
                frontend_expected(&source),
                "parity soup: {source:?}"
            );
            cases += 1;
        }
        assert!(cases >= 370, "parity cases: {cases}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    // 0.113.0 round-trip: re-emit source from the Rust AST,
    // re-parse with both front ends, canonical AST identical.
    fn emit_text(value: &str) -> String {
        let mut out = String::from("\"");
        for ch in value.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '{' => out.push_str("{{"),
                '}' => out.push_str("}}"),
                _ => out.push(ch),
            }
        }
        out.push('"');
        out
    }

    fn emit_params(params: &[Param]) -> String {
        params
            .iter()
            .map(|param| format!("{}: {}", param.name, param.ty.name()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn emit_block(stmts: &[Stmt]) -> String {
        format!("{{\n{}\n}}", emit_stmts(stmts))
    }

    fn emit_stmts(stmts: &[Stmt]) -> String {
        stmts.iter().map(emit_stmt).collect::<Vec<_>>().join("\n")
    }

    fn emit_expr(expr: &Expr) -> String {
        match expr {
            Expr::Integer { value, .. } => value.to_string(),
            Expr::Decimal {
                coefficient, scale, ..
            } => format!("{coefficient}e{}", -scale),
            Expr::Text { value, .. } => emit_text(value),
            Expr::Interpolated { parts, .. } => {
                let mut out = String::from("\"");
                for part in parts {
                    match part {
                        tango_syntax::TextPart::Literal(text) => {
                            for ch in text.chars() {
                                match ch {
                                    '\\' => out.push_str("\\\\"),
                                    '"' => out.push_str("\\\""),
                                    '\n' => out.push_str("\\n"),
                                    '\r' => out.push_str("\\r"),
                                    '\t' => out.push_str("\\t"),
                                    '{' => out.push_str("{{"),
                                    '}' => out.push_str("}}"),
                                    _ => out.push(ch),
                                }
                            }
                        }
                        tango_syntax::TextPart::Value(inner) => {
                            out.push('{');
                            out.push_str(&emit_expr(inner));
                            out.push('}');
                        }
                    }
                }
                out.push('"');
                out
            }
            Expr::Bool { value, .. } => value.to_string(),
            Expr::Name { name, .. } => name.clone(),
            Expr::Binary {
                op, left, right, ..
            } => format!("({} {} {})", emit_expr(left), op.symbol(), emit_expr(right)),
            Expr::Unary { op, inner, .. } => match op {
                UnaryOp::Negate => format!("(- {})", emit_expr(inner)),
                UnaryOp::Not => format!("(not {})", emit_expr(inner)),
            },
            Expr::Success { value, .. } => format!("success({})", emit_expr(value)),
            Expr::Failure { value, .. } => format!("failure({})", emit_expr(value)),
            Expr::Some { value, .. } => format!("some({})", emit_expr(value)),
            Expr::None { .. } => "none".to_string(),
            Expr::Try { value, .. } => format!("(try {})", emit_expr(value)),
            Expr::Prepare { value, .. } => format!("(prepare {})", emit_expr(value)),
            Expr::Start { value, .. } => format!("(start {})", emit_expr(value)),
            Expr::Stop { value, .. } => format!("(stop {})", emit_expr(value)),
            Expr::Await { value, .. } => format!("(await {})", emit_expr(value)),
            Expr::Match {
                value, branches, ..
            } => {
                let branches = branches
                    .iter()
                    .map(|branch| {
                        let pattern = match &branch.pattern {
                            Pattern::Success(name, _) => format!("success({name})"),
                            Pattern::Failure(name, _) => format!("failure({name})"),
                            Pattern::Some(name, _) => format!("some({name})"),
                            Pattern::None(_) => "none".to_string(),
                            Pattern::Record { name, fields, .. } => format!(
                                "{name} {{ {} }}",
                                fields
                                    .iter()
                                    .map(|(field, binding)| format!("{field}: {binding}"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            Pattern::Wildcard(_) => "_".to_string(),
                        };
                        let body = match &branch.body {
                            MatchBody::Expression(expr) => emit_expr(expr),
                            MatchBody::Block(stmts) => emit_block(stmts),
                        };
                        format!("{pattern} => {body}")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("match ({}) {{\n{branches}\n}}", emit_expr(value))
            }
            Expr::List { items, .. } => format!(
                "[{}]",
                items.iter().map(emit_expr).collect::<Vec<_>>().join(", ")
            ),
            Expr::Index { target, index, .. } => {
                format!("({})[{}]", emit_expr(target), emit_expr(index))
            }
            Expr::Property { target, field, .. } => {
                format!("({}).{field}", emit_expr(target))
            }
            Expr::Map { entries, .. } => format!(
                "{{{}}}",
                entries
                    .iter()
                    .map(|(key, value)| format!("{}: {}", emit_expr(key), emit_expr(value)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Expr::RecordValue { name, fields, .. } => format!(
                "{name} {{ {} }}",
                fields
                    .iter()
                    .map(|(field, value)| format!("{field}: {}", emit_expr(value)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Expr::Call { name, args, .. } => format!(
                "{name}({})",
                args.iter().map(emit_expr).collect::<Vec<_>>().join(", ")
            ),
            Expr::Closure {
                params,
                return_type,
                body,
                ..
            } => format!(
                "(function({}) -> {} {})",
                emit_params(params),
                return_type.name(),
                emit_block(body)
            ),
            Expr::When { source, body, .. } => {
                format!("when ({}) {}", emit_expr(source), emit_block(body))
            }
        }
    }

    fn emit_stmt(stmt: &Stmt) -> String {
        let annotation = |ty: &Option<TypeName>| {
            ty.as_ref()
                .map(|ty| format!(": {}", ty.name()))
                .unwrap_or_default()
        };
        match stmt {
            Stmt::Define {
                public,
                name,
                annotation: ty,
                value,
                ..
            } => format!(
                "{}define {name}{} = {}",
                if *public { "public " } else { "" },
                annotation(ty),
                emit_expr(value)
            ),
            Stmt::Change {
                name,
                annotation: ty,
                value,
                ..
            } => format!("change {name}{} = {}", annotation(ty), emit_expr(value)),
            Stmt::Assign { name, value, .. } => format!("{name} = {}", emit_expr(value)),
            Stmt::IndexAssign {
                name, index, value, ..
            } => format!("{name}[{}] = {}", emit_expr(index), emit_expr(value)),
            Stmt::FieldAssign {
                name, field, value, ..
            } => format!("{name}.{field} = {}", emit_expr(value)),
            Stmt::Expression(expr) => emit_expr(expr),
            Stmt::If {
                condition,
                then_block,
                else_block,
            } => {
                let else_part = else_block
                    .as_ref()
                    .map(|stmts| format!(" else {}", emit_block(stmts)))
                    .unwrap_or_default();
                format!(
                    "if ({}) {}{}",
                    emit_expr(condition),
                    emit_block(then_block),
                    else_part
                )
            }
            Stmt::While {
                condition, body, ..
            } => format!("while ({}) {}", emit_expr(condition), emit_block(body)),
            Stmt::Function {
                public,
                name,
                params,
                return_type,
                body,
                ..
            } => format!(
                "{}function {name}({}) -> {} {}",
                if *public { "public " } else { "" },
                emit_params(params),
                return_type.name(),
                emit_block(body)
            ),
            Stmt::Use { path, alias, .. } => {
                let shown = match path.strip_prefix("stdlib:") {
                    Some(module) => format!("use stdlib {module}"),
                    None => format!("use {}", emit_text(path)),
                };
                match alias {
                    Some(alias) => format!("{shown} as {alias}"),
                    None => shown,
                }
            }
            Stmt::Allow { capability, .. } => format!("allow {capability}"),
            Stmt::ForEach {
                name,
                iterable,
                body,
                ..
            } => format!(
                "for each {name} in ({}) {}",
                emit_expr(iterable),
                emit_block(body)
            ),
            Stmt::RecordDecl {
                public,
                name,
                fields,
                ..
            } => format!(
                "{}record {name} {{ {} }}",
                if *public { "public " } else { "" },
                emit_params(fields)
            ),
            Stmt::Return { value, .. } => match value {
                Some(value) => format!("return {}", emit_expr(value)),
                None => "return".to_string(),
            },
            Stmt::Break { .. } => "break".to_string(),
            Stmt::Continue { .. } => "continue".to_string(),
        }
    }

    #[test]
    fn frontend_round_trip_reemitted_source_same_ast() {
        let dir =
            std::env::temp_dir().join(format!("tango-frontend-roundtrip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("roundtrip temp dir");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut corpus: Vec<std::path::PathBuf> = Vec::new();
        for area in ["examples", "stdlib", "apps", "tools"] {
            let mut stack = vec![root.join(area)];
            while let Some(path) = stack.pop() {
                for entry in std::fs::read_dir(&path).expect("corpus dir") {
                    let entry = entry.expect("corpus entry").path();
                    if entry.is_dir() {
                        stack.push(entry);
                    } else if entry.extension().is_some_and(|ext| ext == "tc") {
                        corpus.push(entry);
                    }
                }
            }
        }
        corpus.sort();
        assert!(corpus.len() >= 25, "roundtrip corpus: {}", corpus.len());
        for path in &corpus {
            let source = std::fs::read_to_string(path).expect("corpus source");
            let program = parse(&source).expect("corpus parses");
            let emitted = format!("{}\n", emit_stmts(&program.statements));
            let reparsed = parse(&emitted).unwrap_or_else(|d| {
                panic!("re-emitted {} parses: {d:?}\n{emitted}", path.display())
            });
            assert_eq!(
                frontend_stmts(&reparsed.statements),
                frontend_stmts(&program.statements),
                "round-trip AST: {}",
                path.display()
            );
            assert_eq!(
                frontend_run(&emitted, &dir),
                frontend_expected(&emitted),
                "round-trip frontend parity: {}",
                path.display()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // Checker in TangoCode (tools/checker.tc): "ok" or
    // "error TCxxx at L:C <message>" compared against parse
    // plus tango-semantics check() on the same single file,
    // code, span and message exact. The Rust checker stays
    // the bootstrap; module loading is the runtime's, so a
    // corpus file using stdlib namespaces errors unknown in
    // both, which is the parity being locked here.
    fn checker_expected(source: &str) -> String {
        let diagnostic = match parse(source) {
            Ok(program) => match tango_semantics::check(&program) {
                Ok(()) => return "ok".to_string(),
                Err(diagnostic) => diagnostic,
            },
            Err(diagnostic) => diagnostic,
        };
        let (line, col) = diagnostic.span.line_col(source);
        format!(
            "error {} at {line}:{col} {}",
            diagnostic.code, diagnostic.message
        )
    }

    fn checker_run(source: &str, dir: &std::path::Path) -> String {
        struct CheckerHost {
            lines: Vec<String>,
            answers: std::collections::VecDeque<String>,
            root: std::path::PathBuf,
        }
        impl Host for CheckerHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn ask(&mut self, _prompt: &str) -> Option<String> {
                self.answers.pop_front()
            }
            fn allow_files(&self) -> bool {
                true
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        std::fs::write(dir.join("input.tc"), source).expect("write checker parity input");
        let mut host = CheckerHost {
            lines: Vec::new(),
            answers: vec!["input.tc".to_string()].into(),
            root: dir.to_path_buf(),
        };
        let checker = include_str!("../../../tools/checker.tc");
        match run_spine_tool_bootstrap(checker, &mut host) {
            Ok(()) => host.lines.join("\n"),
            Err(diagnostic) => format!("checker itself failed: {diagnostic:?}"),
        }
    }

    #[test]
    fn tangocode_checker_matches_rust_on_corpus() {
        let dir = std::env::temp_dir().join(format!("tango-checker-parity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("checker parity temp dir");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut corpus: Vec<std::path::PathBuf> = Vec::new();
        for area in ["examples", "stdlib", "apps", "tools"] {
            let mut stack = vec![root.join(area)];
            while let Some(path) = stack.pop() {
                for entry in std::fs::read_dir(&path).expect("corpus dir") {
                    let entry = entry.expect("corpus entry").path();
                    if entry.is_dir() {
                        stack.push(entry);
                    } else if entry.extension().is_some_and(|ext| ext == "tc") {
                        corpus.push(entry);
                    }
                }
            }
        }
        corpus.sort();
        assert!(
            corpus.len() >= 25,
            "corpus should cover the repo .tc files: {}",
            corpus.len()
        );
        for path in &corpus {
            let source = std::fs::read_to_string(path).expect("corpus source");
            assert_eq!(
                checker_run(&source, &dir),
                checker_expected(&source),
                "checker parity: {}",
                path.display()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tangocode_checker_matches_rust_on_tables() {
        let dir = std::env::temp_dir().join(format!("tango-checker-tables-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("checker tables temp dir");
        let valid: &[&str] = &[
            "",
            "# only a comment\n",
            "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nscore = score + 1\nshow(\"Hi {name}, {score}\")\n",
            "show(1 + 2.5)\nshow(7 / 2)\nshow(7 % 2)\nshow(1 < 2 and not false or true)\nshow(\"a\" + \"b\")\nshow(-1.5)\n",
            "define price: Decimal = 2\ndefine prices: List<Decimal> = [1, 2.5]\nshow(prices[0])\n",
            "show(pi * Float64(2))\nshow(Float64(1) + Float64(2))\nshow(Int(1.9))\nshow(Decimal(2))\nshow(text(42))\n",
            "function double(score: Int) -> Int { score * 2 }\nshow(double(21))\nshow(quadruple(1))\nfunction quadruple(score: Int) -> Int { double(double(score)) }\n",
            "function fact(n: Int) -> Int { if n <= 1 { return 1 }\n n * fact(n - 1) }\nshow(fact(5))\n",
            "function is_even(n: Int) -> Bool { if n == 0 { return true }\n is_odd(n - 1) }\nfunction is_odd(n: Int) -> Bool { if n == 0 { return false }\n is_even(n - 1) }\nshow(is_even(4))\n",
            "change total = 0\nfor each item in [1, 2, 3] { total = total + item }\nwhile total > 10 { total = total - 1\n if total == 5 { break } else { continue } }\nshow(total)\n",
            "define x = 1\nif true { define x = 2\n show(x) }\nshow(x)\nfor each x in [3] { define x = 4\n show(x) }\n",
            "record Person { name: Text, age: Int }\nchange p = Person { name: \"Jason\", age: 36 }\np.age = 37\nshow(p.name)\nshow(match p { Person { name: n } => n })\n",
            "record Person { name: Text }\ndefine p = Person { name: \"Jason\", extra: unknown }\nshow(p)\n",
            "record P { a: Int }\nrecord P { a: Text }\ndefine p = P { a: \"hi\" }\nshow(p.a)\n",
            "define xs: List<Int> = []\ndefine ages: Map<Text, Int> = {}\ndefine scores = {\"Jason\": 36}\nmatch scores[\"Jason\"] { success(v) => show(v) failure(e) => show(e) }\nshow(length(xs) + length(ages))\n",
            "change xs = [3, 1, 2]\nxs[0] = 9\nshow(sort(xs))\nshow(append(xs, 4))\nshow(contains(xs, 1))\nshow(reverse(xs))\nshow(keys({\"a\": 1}))\nshow(has({\"a\": 1}, \"a\"))\nshow(put({\"a\": 1}, \"b\", 2))\n",
            "show(split(\"a,b\", \",\"))\nshow(join([\"a\", \"b\"], \",\"))\nshow(trim(\" x \"))\nshow(upper(\"a\"))\nshow(lower(\"A\"))\nshow(starts_with(\"abc\", \"a\"))\nshow(ends_with(\"abc\", \"c\"))\nshow(contains(\"abc\", \"b\"))\nshow(replace(\"abc\", \"b\", \"x\"))\nshow(length(\"abc\"))\n",
            "function parse() -> Result<Int, Text> { success(1) }\nmatch parse() { success(v) => show(v) failure(e) => show(e) }\ndefine maybe: Option<Int> = some(1)\nmatch maybe { some(v) => show(v) none => show(0) }\nmatch maybe { _ => show(0) }\n",
            "function inner() -> Result<Int, Text> { failure(\"no\") }\nfunction outer() -> Result<Int, Text> { define v = try inner()\n success(v + 1) }\nmatch outer() { success(v) => show(v) failure(e) => show(e) }\n",
            "define f: Function<(Int) -> Int> = function(x: Int) -> Int { x * 2 }\nshow(f(2))\nshow(filter([1, 2, 3], function(x: Int) -> Bool { x > 1 }))\nshow(map([1, 2], function(x: Int) -> Text { text(x) }))\n",
            "define base = 10\ndefine add = function(x: Int) -> Int { x + base }\nshow(add(1))\ndefine dup = function(a: Int, a: Text) -> Text { a }\nshow(dup(1, \"hi\"))\n",
            "function work() -> Int { 42 }\ndefine task = prepare work()\nstart task\nmatch await task { success(v) => show(v) failure(e) => show(e) }\nstop task\ndefine ticker = when every(seconds(1)) { show(1) }\nwait(milliseconds(1))\n",
            "show(sin(degrees(30)))\nshow(in_degrees(radians(pi)))\nshow(percent(50.0))\nmatch square_root(4.0) { success(v) => show(v) failure(e) => show(e) }\nmatch power(2.0, 3.0) { success(v) => show(v) failure(e) => show(e) }\nshow(round(1.5) + floor(1.5) + absolute(-1.0))\n",
            "allow files\nmatch read_file(\"a.txt\") { success(v) => show(v) failure(e) => show(e) }\nmatch write_file(\"a.txt\", \"hi\") { success(v) => show(v) failure(e) => show(e) }\nshow(file_exists(\"a.txt\"))\nmatch ask(\"Name: \") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\"1.5\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_int(\"1\") { success(v) => show(v) failure(e) => show(e) }\n",
            "use \"helpers.tc\" as helpers\npublic define limit = 10\npublic function double(x: Int) -> Int { x * 2 }\nshow(limit)\n",
            "define xs = [1, 2]\nshow(keys(xs, 1))\nshow(first(xs, 1))\nmatch first(xs) { success(v) => show(v) failure(e) => show(e) }\nmatch remove(xs, 0) { success(v) => show(v) failure(e) => show(e) }\nmatch replace(xs, 0, 9) { success(v) => show(v) failure(e) => show(e) }\ndefine head: Option<Int> = maybe_first(xs)\nmatch head { some(v) => show(v) none => show(0) }\ndefine tail: Option<Int> = maybe_last(xs)\nmatch tail { some(v) => show(v) none => show(0) }\n",
            "show([1, 2] == [1, 2])\nshow({\"a\": 1} != {\"a\": 2})\ndefine a: Option<Int> = some(1)\ndefine b: Option<Int> = none\nshow(a == b)\nrecord P { x: Int }\nshow(P { x: 1 } == P { x: 1 })\n",
            "define x: List<Unknown> = []\nshow(x)\ndefine length = 3\nshow(length)\nfunction trim(x: Int) -> Int { x }\nshow(trim(1))\nfunction double(x: Int) -> Int { define trim = x\n trim }\nshow(double(2))\n",
            "function f() -> Int { if true { \"hi\" } else { \"yo\" } }\nfunction g() -> Unit { show(1) }\nfunction h() -> Unit { return }\nshow(f())\ng()\nh()\n",
            "function f() -> Result<Int, Text> { match parse_int(\"1\") { success(v) => { return success(v) } failure(e) => { return failure(e) } } }\nmatch f() { success(v) => show(v) failure(e) => show(e) }\n",
            "show(\"{{literal}} and {1 + 2}\")\ndefine task = when after(seconds(5)) { show(1) }\nshow(text(task))\n",
            "define xs: List<Result<Int, Text>> = [success(1), failure(\"no\")]\nshow(length(xs))\ndefine ys: List<Option<Int>> = [some(1), none]\nshow(length(ys))\nshow(join([], \",\"))\n",
            "change xs = [1.5]\nxs[0] = 2\nshow(append(xs, 3))\nshow(contains(xs, 2))\nrecord P { a: Decimal }\nchange p = P { a: 1 }\np.a = 2\nfunction f() -> Decimal { return 1 }\nshow(f())\nshow(percent(50))\n",
            "show(1 < 1.5)\nshow(Float64(1) == Float64(1))\ndefine pi = 3\nshow(pi + 1)\ndefine trim = function(x: Int) -> Int { x + 1 }\nshow(trim(1))\n",
            "define t = prepare show(1)\nstart t\ndefine every_seconds = seconds(2)\ndefine ticker = when every(every_seconds) { show(1) }\nshow(filter([1, 2], function(x: Decimal) -> Bool { x > 1.0 }))\n",
            "record P { a: Int, b: Text }\ndefine p = P { a: 1, b: \"hi\" }\nshow(match p { P { a: v, b: v } => v })\ndefine x: Option<Int> = some(1)\nmatch x { some(v) => { define v = 2\n show(v) } none => show(0) }\n",
            "function f() -> Result<Int, Text> { match parse_int(\"1\") { success(v) => success(v) failure(e) => failure(e) } }\nmatch f() { success(v) => show(v) failure(e) => show(e) }\n",
        ];
        for source in valid {
            assert_eq!(
                checker_expected(source),
                "ok",
                "valid table checks in Rust: {source:?}"
            );
            assert_eq!(
                checker_run(source, &dir),
                "ok",
                "checker valid parity: {source:?}"
            );
        }
        let invalid: &[(&str, &str)] = &[
            ("show(unknown)\n", "TC201"),
            ("define score = 1\nshow(scor)\n", "TC201"),
            ("score = 1\n", "TC201"),
            ("define score = 1\nscor = 2\n", "TC201"),
            ("define p = Person { name: \"Jason\" }\n", "TC201"),
            ("record Person { name: Text }\ndefine p = Person { name: \"Jason\" }\nshow(p.age)\n", "TC201"),
            ("record Person { name: Text }\ndefine p = Person { name: \"Jason\" }\nshow(match p { Person { age: a } => a })\n", "TC201"),
            ("show(text.shout(\"hi\"))\n", "TC201"),
            ("show(filter([1], 2, 3))\n", "TC201"),
            ("show(every(seconds(1)))\n", "TC201"),
            ("show(\"hi {unknown}\")\n", "TC201"),
            ("define x = 1\nx = 2\n", "TC202"),
            ("function f(x: Int) -> Int { x = 2\n x }\n", "TC202"),
            ("record P { a: Int }\ndefine p = P { a: 1 }\np.a = 2\n", "TC202"),
            ("define xs = [1]\nxs[0] = 2\n", "TC202"),
            ("function f() -> Int { 1 }\nf = 2\n", "TC202"),
            ("define x = 1\ndefine x = 2\n", "TC203"),
            ("if true { define x = 1\n define x = 2 }\n", "TC203"),
            ("function f() -> Int { 1 }\nfunction f() -> Int { 2 }\n", "TC203"),
            ("function f() -> Int { 1 }\ndefine f = 2\n", "TC203"),
            ("function f(x: Int, x: Text) -> Int { x }\n", "TC203"),
            ("define x: Int = \"hi\"\n", "TC204"),
            ("change x = 1\nx = \"hi\"\n", "TC204"),
            ("record P { a: Int }\nchange p = P { a: 1 }\np.a = \"hi\"\n", "TC204"),
            ("change x = 1\nx.a = 2\n", "TC204"),
            ("record P { a: Int }\nchange p = P { a: 1 }\np.b = 2\n", "TC204"),
            ("change xs = [1]\nxs[\"first\"] = 2\n", "TC204"),
            ("change xs = [1]\nxs[0] = \"hi\"\n", "TC204"),
            ("change x = 1\nx[0] = 2\n", "TC204"),
            ("show(1 + \"hi\")\n", "TC204"),
            ("show(\"a\" - \"b\")\n", "TC204"),
            ("show(1 == \"1\")\n", "TC204"),
            ("show([1] == [1.0])\n", "TC204"),
            ("show(true < false)\n", "TC204"),
            ("show(1 and true)\n", "TC204"),
            ("show(-\"a\")\n", "TC204"),
            ("show(not 1)\n", "TC204"),
            ("show(show(1) + 2)\n", "TC204"),
            ("define x = show(1)\n", "TC204"),
            ("show([1, \"hi\"])\n", "TC204"),
            ("define xs: List<Int> = [1, \"hi\"]\n", "TC204"),
            ("show({true: 1})\n", "TC204"),
            ("show({\"a\": 1, \"b\": \"hi\"})\n", "TC204"),
            ("define xs = [1]\nshow(xs[\"first\"])\n", "TC204"),
            ("define ages = {\"Jason\": 36}\nshow(ages[36])\n", "TC204"),
            ("show(1[0])\n", "TC204"),
            ("define x = 1\nshow(x.a)\n", "TC204"),
            ("record P { a: Int, b: Text }\ndefine p = P { a: 1 }\n", "TC204"),
            ("record P { a: Int }\ndefine p = P { a: \"hi\" }\n", "TC204"),
            ("define x: Result<Int, Text> = success(\"hi\")\n", "TC204"),
            ("define x: Option<Int> = some(\"hi\")\n", "TC204"),
            ("define x: Int = some(1)\n", "TC204"),
            ("define x: Int = none\n", "TC204"),
            ("define x: Option<Int> = some(1)\ndefine y = match x { some(v) => show(v) none => 1 }\n", "TC204"),
            ("define x: Result<Int, Text> = success(1)\ndefine y = match x { success(v) => v failure(e) => e }\n", "TC204"),
            ("record P { a: Int }\nrecord Q { a: Int }\ndefine p = P { a: 1 }\nshow(match p { Q { a: v } => v _ => 0 })\n", "TC204"),
            ("show(Int(\"hi\"))\n", "TC204"),
            ("define x: Option<Int> = some(1)\nshow(text(x))\n", "TC204"),
            ("define x: Option<Int> = some(1)\nshow(\"{x}\")\n", "TC204"),
            ("for each x in 42 { show(x) }\n", "TC204"),
            ("define t = when every(1) { show(1) }\n", "TC204"),
            ("show()\n", "TC205"),
            ("show(1, 2)\n", "TC205"),
            ("show(show(1))\n", "TC204"),
            ("define x = 1\nshow(x(2))\n", "TC206"),
            ("function f() -> Int { 1 }\nshow(f)\n", "TC206"),
            ("break\n", "TC207"),
            ("if true { continue }\n", "TC207"),
            ("while true { match parse_int(\"1\") { success(v) => { break } failure(e) => show(e) } }\n", "TC207"),
            ("if 1 { show(1) }\n", "TC208"),
            ("while \"hi\" { show(1) }\n", "TC208"),
            ("return 1\n", "TC209"),
            ("if true { function f() -> Int { 1 } }\n", "TC209"),
            ("define t = when every(seconds(1)) { return }\n", "TC209"),
            ("function f() -> Int { \"hi\" }\n", "TC210"),
            ("function f() -> Int { define x = 1 }\n", "TC210"),
            ("function f() -> Int { return \"hi\" }\n", "TC210"),
            ("function f() -> Unit { return 1 }\n", "TC210"),
            ("function f() -> Int { return }\n", "TC210"),
            ("function f() -> Unit { 1 }\n", "TC210"),
            ("define f = function(x: Int) -> Text { x }\n", "TC210"),
            ("function f(x: Int) -> Int { x }\nshow(f())\n", "TC211"),
            ("function f(x: Int) -> Int { x }\nshow(f(\"hi\"))\n", "TC211"),
            ("define f: Function<(Int) -> Int> = function(x: Int) -> Int { x }\nshow(f(1, 2))\n", "TC211"),
            ("define f: Function<(Int) -> Int> = function(x: Int) -> Int { x }\nshow(f(\"hi\"))\n", "TC211"),
            ("show(sin(30))\n", "TC211"),
            ("show(sin(degrees(30), degrees(30)))\n", "TC211"),
            ("show(power(2.0))\n", "TC211"),
            ("show(Int(1, 2))\n", "TC211"),
            ("show(trim(1))\n", "TC211"),
            ("show(trim(\"a\", \"b\"))\n", "TC211"),
            ("show(join([1], \",\"))\n", "TC204"),
            ("show(length(1))\n", "TC211"),
            ("show(append([1], \"hi\"))\n", "TC211"),
            ("show(append(1, 2))\n", "TC211"),
            ("show(contains(\"abc\", 1))\n", "TC211"),
            ("show(replace(\"abc\", 1, \"x\"))\n", "TC211"),
            ("show(replace([1], \"first\", 2))\n", "TC211"),
            ("show(keys([1]))\n", "TC211"),
            ("show(has({\"a\": 1}, 1))\n", "TC211"),
            ("show(put({\"a\": 1}, \"b\", \"hi\"))\n", "TC211"),
            ("show(has({\"a\": 1}, \"a\", 1))\n", "TC211"),
            ("show(sort([true]))\n", "TC211"),
            ("show(first(1))\n", "TC211"),
            ("show(maybe_first(1))\n", "TC211"),
            ("show(reverse(1))\n", "TC211"),
            ("show(remove([1], \"first\"))\n", "TC211"),
            ("show(filter([1], 2))\n", "TC211"),
            ("show(filter([1], function(x: Text) -> Bool { true }))\n", "TC211"),
            ("show(filter([1], function(x: Int) -> Int { x }))\n", "TC211"),
            ("show(map(1, function(x: Int) -> Int { x }))\n", "TC211"),
            ("show(text(1, 2))\n", "TC211"),
            ("define x = success(1)\n", "TC212"),
            ("define x = failure(\"no\")\n", "TC212"),
            ("show(match 1 { success(v) => v failure(e) => 0 })\n", "TC213"),
            ("define x: Option<Int> = some(1)\nshow(match x { success(v) => v failure(e) => 0 })\n", "TC213"),
            ("define x: Result<Int, Text> = success(1)\nshow(match x { success(v) => v failure(e) => 0 some(v) => v })\n", "TC213"),
            ("record P { a: Int }\ndefine x: Option<Int> = some(1)\nshow(match x { P { a: v } => v some(v) => v none => 0 })\n", "TC213"),
            ("define x: Result<Int, Text> = success(1)\nshow(match x { success(v) => v })\n", "TC214"),
            ("define x: Result<Int, Text> = success(1)\nshow(match x { failure(e) => 0 })\n", "TC214"),
            ("define x: Option<Int> = some(1)\nshow(match x { some(v) => v })\n", "TC214"),
            ("define x: Option<Int> = some(1)\nshow(match x { none => 0 })\n", "TC214"),
            ("record P { a: Int }\ndefine p = P { a: 1 }\nshow(match p { none => 0 })\n", "TC214"),
            ("parse_int(\"1\")\n", "TC215"),
            ("show(parse_int(\"1\"))\n", "TC215"),
            ("function f() -> Int { try parse_int(\"1\") }\n", "TC216"),
            ("function f() -> Result<Int, Int> { define v = try parse_int(\"1\")\n success(v) }\n", "TC216"),
            ("define x = try 1\n", "TC216"),
            ("allow network\n", "TC227"),
            ("define t = prepare 1\n", "TC227"),
            ("start 1\n", "TC227"),
            ("define x = await 1\n", "TC227"),
            ("define t = when later(seconds(1)) { show(1) }\n", "TC227"),
            ("function work() -> Int { 1 }\nshow(prepare work())\n", "TC227"),
            ("define x = some(1)\n", "TC228"),
            ("define x = none\n", "TC228"),
            ("define xs = [1]\nmaybe_first(xs)\n", "TC229"),
            ("define xs = [1]\nshow(maybe_first(xs))\n", "TC229"),
            ("function f(x: Unknown) -> Int { 1 }\n", "TC017"),
            ("function f() -> Unknown { 1 }\n", "TC017"),
            ("define f = function(x: Unknown) -> Int { 1 }\n", "TC017"),
            ("show(@)\n", "TC001"),
            ("show(99999999999999999999999)\n", "TC002"),
            ("define x =\n", "TC003"),
            ("show(1\n", "TC005"),
            ("define = 1\n", "TC007"),
            ("define x 1\n", "TC008"),
            ("show(1) show(2)\n", "TC009"),
            ("show(\"unclosed)\n", "TC010"),
            ("show(\"bad \\q\")\n", "TC011"),
            ("show 1\n", "TC012"),
            ("if true show(1)\n", "TC014"),
            ("if true { show(1)\n", "TC015"),
            ("show(1 < 2 < 3)\n", "TC016"),
            ("define x: banana = 1\n", "TC017"),
            ("function f(x Int) -> Int { x }\n", "TC018"),
            ("show(1.)\n", "TC019"),
            ("function f(x: List<Unknown>) -> Int { 1 }\n", "TC017"),
            ("function f(x: Function<(Unknown) -> Int>) -> Int { 1 }\n", "TC017"),
            ("define f = function(x: Int) -> Int { x }\nshow(f == f)\n", "TC204"),
            ("function work() -> Int { 1 }\ndefine t = prepare work()\nshow(t == t)\n", "TC204"),
            ("show([show(1)] == [show(1)])\n", "TC204"),
            ("for each x in [1] { x = 2 }\n", "TC202"),
            ("record P { a: Int }\nfunction f(p: P) -> Int { p.a = 2\n p.a }\n", "TC202"),
            ("function double(x: Int) -> Int { x }\nshow(doubl(1))\n", "TC201"),
            ("record P { a: Int }\ndefine p = P { a: 1 }\nshow(match p { P { a: v } => v _ => \"hi\" })\n", "TC204"),
            ("define x: Option<Int> = some(1)\ndefine y: Text = match x { some(v) => v none => 0 }\n", "TC204"),
            ("define ages: Map<Text, Int> = []\n", "TC204"),
            ("function pi() -> Int { 1 }\nshow(pi)\n", "TC206"),
        ];
        for (source, code) in invalid {
            let expected = checker_expected(source);
            assert!(
                expected.starts_with(&format!("error {code} at ")),
                "invalid table Rust code {code}: {source:?} -> {expected}"
            );
            assert_eq!(
                checker_run(source, &dir),
                expected,
                "checker invalid parity code+span+message: {source:?}"
            );
        }
        // Deterministic token soup: parse or semantic
        // errors must agree exactly, not just on tables.
        let pieces = [
            "define", "change", "show", "if", "else", "while", "function", "return", "match",
            "success", "failure", "some", "none", "try", "when", "prepare", "x", "Person", "1",
            "2.5", "\"hi\"", "true", "+", "-", "*", "/", "%", "==", "<", "and", "or", "not", "(",
            ")", "{", "}", "[", "]", ",", ":", ".", "=", "=>", "->", ";", "\n", "# note\n",
        ];
        let mut state: u64 = 0x0bad_5eed_0bad_5eed;
        for _ in 0..100 {
            let mut source = String::new();
            for _ in 0..12 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                source.push_str(pieces[((state >> 33) as usize) % pieces.len()]);
                source.push(' ');
            }
            source.push('\n');
            assert_eq!(
                checker_run(&source, &dir),
                checker_expected(&source),
                "checker soup parity: {source:?}"
            );
        }
        // Depth boundaries: ADR 0047 spine parser is
        // iterative to the Rust boundary — 127 parentheses
        // inside show(...) check ok in both, the 128th is
        // TC006 at the same span in both.
        let paren = |n: usize| format!("show({}1{})\n", "(".repeat(n), ")".repeat(n));
        assert_eq!(
            checker_run(&paren(127), &dir),
            checker_expected(&paren(127))
        );
        assert_eq!(
            checker_run(&paren(128), &dir),
            checker_expected(&paren(128))
        );
        let chain = format!("show({})\n", vec!["1"; 100].join(" + "));
        assert_eq!(checker_run(&chain, &dir), checker_expected(&chain));
        let types = format!(
            "define x: {}Int{} = []\n",
            "List<".repeat(31),
            ">".repeat(31)
        );
        assert_eq!(checker_run(&types, &dir), checker_expected(&types));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Runtime in TangoCode (tools/runtime.tc), now the only
    // user-program path: parity is the switched driver
    // (run_source, TangoCode front end/checker/runtime)
    // against the Rust bootstrap reference
    // (run_source_bootstrap), output lines exact, with a
    // diagnostic rendered as a final
    // "error TCxxx at L:C <message>" line on both sides so
    // output before a runtime error is compared too. The
    // table covers values, bindings, functions, collections,
    // Result/Option, text built-ins, parse/semantic/runtime
    // errors and the loop, depth and text caps, plus the
    // features that were exclusions before the switch-over
    // (Float64, pi, ask, modules, async, trig) as parity
    // cases below: there is no unsupported subset any more.
    fn runtime_expected(source: &str) -> String {
        let mut host = RecordingHost::default();
        let result = run_source_bootstrap(source, &mut host);
        let mut lines = host.lines;
        if let Err(diagnostic) = result {
            let (line, col) = diagnostic.span.line_col(source);
            lines.push(format!(
                "error {} at {line}:{col} {}",
                diagnostic.code, diagnostic.message
            ));
        }
        lines.join("\n")
    }

    fn runtime_run(source: &str, _dir: &std::path::Path) -> String {
        // Through the switched driver exactly as a user
        // program runs; the diagnostic is rendered in the
        // same final-line shape as the bootstrap reference.
        let mut host = RecordingHost::default();
        let result = run_source(source, &mut host);
        let mut lines = host.lines;
        if let Err(diagnostic) = result {
            let (line, col) = diagnostic.span.line_col(source);
            lines.push(format!(
                "error {} at {line}:{col} {}",
                diagnostic.code, diagnostic.message
            ));
        }
        lines.join("\n")
    }

    #[test]
    fn tangocode_runtime_matches_rust_on_table() {
        let dir = std::env::temp_dir().join(format!("tango-runtime-parity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("runtime parity temp dir");
        let cases: &[&str] = &[
            // Values, arithmetic and text.
            "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nshow(score)\nscore = score + 1\nshow(\"Hi {name}, {score}\")\n",
            "show(2 + 3 * 4 - 10 / 4)\nshow(17 % 5)\nshow(-17 % 5)\nshow(17 % -5)\nshow(-(3 + 4))\nshow(1000000 * 1000000)\n",
            "show(0.1 + 0.2)\nshow(1.50 + 2.25)\nshow(2.5 * 4)\nshow(7 / 2)\nshow(1 / 3)\nshow(2 / 3)\nshow(10 / 3)\nshow(1.5e3)\nshow(percent(50))\nshow(percent(12.5))\n",
            "show(\"a\" + \"b\" + \"c\")\nshow(\"{{literal}} and {1 + 2}\")\nshow(\"line\\nnext\\ttab \\\"quoted\\\" \\\\\")\ndefine who = \"world\"\nshow(\"hello {who} {length(who)}\")\n",
            "function noisy(flag: Bool) -> Bool { show(\"called\")\n flag }\nshow(false and noisy(true))\nshow(true or noisy(false))\nshow(true and noisy(true))\nshow(not false)\n",
            "show(1 < 1.5)\nshow(2 == 2.0)\nshow(2 != 2.5)\nshow(\"apple\" < \"banana\")\nshow(\"b\" >= \"b\")\nshow(true == false)\nshow(true != false)\n",
            "show(9223372036854775807)\nshow(9223372036854775807 - 9223372036854775807)\nshow(123456789.123456789 * 9)\nshow(1 / 7)\nshow(355 / 113)\n",
            "show(length(\"héllo\"))\nshow(upper(\"héllo\"))\nshow(split(\"héllo\", \"\"))\nshow(join(split(\"a,b,c\", \",\"), \"-\"))\n",
            // Bindings, branches and loops.
            "define x = 1\nif true { define x = 2\n show(x) }\nshow(x)\nchange y = 1\nif true { y = 2 }\nshow(y)\n",
            "change score = 85\nif score >= 90 { show(\"A\") } else if score >= 80 { show(\"B\") } else { show(\"C\") }\nif score < 50 { show(\"low\") } else { show(\"ok\") }\n",
            "change total = 0\nchange i = 0\nwhile i < 20 { i = i + 1\n if i % 3 == 0 { continue }\n if i > 15 { break }\n total = total + i }\nshow(total)\nshow(i)\n",
            "change total = 0\nfor each item in [1, 2, 3, 4] { total = total + item }\nshow(total)\nfor each x in [3] { define x = 4\n show(x) }\n",
            "change total = 0\nchange i = 0\nwhile i < 500 { total = total + i\n i = i + 1 }\nshow(total)\nchange xs: List<Int> = []\nchange j = 0\nwhile j < 20 { xs = append(xs, j * j)\n j = j + 1 }\nshow(xs)\nshow(length(xs))\n",
            "change out = \"\"\nfor each word in [\"a\", \"bb\", \"ccc\"] { out = out + word + \".\" }\nshow(out)\nchange grid = 0\nfor each row in [1, 2, 3] { for each col in [10, 20] { if col == 20 { break }\n grid = grid + row + col } }\nshow(grid)\n",
            // Functions, recursion and closures.
            "show(double(21))\nshow(quadruple(1))\nfunction double(score: Int) -> Int { score * 2 }\nfunction quadruple(score: Int) -> Int { double(double(score)) }\n",
            "function fib(n: Int) -> Int { if n < 2 { return n }\n fib(n - 1) + fib(n - 2) }\nshow(fib(12))\n",
            "function is_even(n: Int) -> Bool { if n == 0 { return true }\n is_odd(n - 1) }\nfunction is_odd(n: Int) -> Bool { if n == 0 { return false }\n is_even(n - 1) }\nshow(is_even(20))\nshow(is_odd(20))\n",
            "function sign(n: Int) -> Text { if n < 0 { return \"neg\" }\n if n == 0 { return \"zero\" }\n \"pos\" }\nfunction greet() -> Unit { show(\"hi\")\n return }\nshow(sign(-1))\nshow(sign(0))\nshow(sign(9))\ngreet()\n",
            "define base = 10\ndefine add = function(x: Int) -> Int { x + base }\nshow(add(1))\nshow(add(2))\n",
            "change count = 0\ndefine bump = function(x: Int) -> Int { count = count + x\n count }\nshow(bump(1))\nshow(bump(2))\nshow(count)\n",
            "function make_counter() -> Function<(Int) -> Int> { change count = 100\n function(x: Int) -> Int { count = count + x\n count } }\ndefine counter = make_counter()\nshow(counter(1))\nshow(counter(1))\n",
            "function adder(base: Int) -> Function<(Int) -> Int> { function(x: Int) -> Int { x + base } }\ndefine add5 = adder(5)\ndefine add9 = adder(9)\nshow(add5(1))\nshow(add9(1))\n",
            "show(filter([1, 2, 3, 4], function(x: Int) -> Bool { x % 2 == 0 }))\nshow(map([1, 2, 3], function(x: Int) -> Text { text(x * x) }))\n",
            "function apply(f: Function<(Int) -> Int>) -> Int { f(4) + 1 }\nshow(apply(function(n: Int) -> Int { n * 3 }))\n",
            "function apply2(f: Function<(Int) -> Int>, v: Int) -> Int { f(v) }\nshow(apply2(function(n: Int) -> Int { n + 1 }, 41))\n",
            "change fns: List<Function<(Int) -> Int>> = []\nfor each x in [1, 2, 3] { fns = append(fns, function(y: Int) -> Int { x + y }) }\ndefine first_fn = fns[0]\ndefine last_fn = fns[2]\nshow(first_fn(10))\nshow(last_fn(10))\n",
            "define fact = function(n: Int) -> Int { if n <= 1 { return 1 }\n n * fact(n - 1) }\nshow(fact(6))\n",
            "function make() -> List<Int> { [10, 20, 30] }\nrecord Person { name: Text, age: Int }\nfunction make_person() -> Person { Person { name: \"Jen\", age: 30 } }\nshow(make()[1])\nshow(make_person().name)\n",
            "function f() -> Int { if true { \"hi\" } else { \"yo\" } }\nshow(f())\n",
            // Lists, maps and records.
            "define xs = [3, 1, 2]\nshow(xs)\nshow(xs[0])\nshow(length(xs))\nshow(append(xs, 4))\nshow(contains(xs, 1))\nshow(contains(xs, 9))\nshow(reverse(xs))\nshow(sort(xs))\nshow(xs)\n",
            "change xs = [1, 2, 3]\ndefine ys = xs\nxs[0] = 9\nshow(xs)\nshow(ys)\nxs = append(xs, 4)\nshow(xs)\nshow(ys)\n",
            "show(sort([\"pear\", \"apple\", \"fig\"]))\nshow(sort([2.5, 1.25, 3.75]))\nshow(reverse(sort([3, 1, 2])))\n",
            "define ages = {\"Jason\": 36, \"Jen\": 30}\nshow(ages)\nshow(length(ages))\nshow(keys(ages))\nshow(has(ages, \"Jen\"))\nshow(has(ages, \"Maggie\"))\nshow(put(ages, \"Maggie\", 3))\nshow(ages)\nmatch ages[\"Jason\"] { success(v) => show(v) failure(e) => show(e) }\nmatch ages[\"Nobody\"] { success(v) => show(v) failure(e) => show(e) }\n",
            "define scores = {2: \"two\", 1: \"one\", 2: \"TWO\"}\nshow(scores)\nshow(scores == {1: \"one\", 2: \"TWO\"})\ndefine flags = {true: \"yes\", false: \"no\"}\nmatch flags[true] { success(v) => show(v) failure(e) => show(e) }\n",
            "record Person { name: Text, age: Int }\nchange p = Person { name: \"Jason\", age: 36 }\ndefine q = p\np.age = 37\nshow(p)\nshow(q)\nshow(p.name)\nshow(p == Person { age: 37, name: \"Jason\" })\nshow(match p { Person { name: n, age: a } => n + text(a) })\n",
            "record Point { x: Int, y: Int }\ndefine points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }]\nshow(points)\nshow(points[1].y)\ndefine nested = [[1, 2], [3, 4]]\nshow(nested[1][0])\ndefine table = [{\"a\": 1}, {\"a\": 2}]\nmatch table[1][\"a\"] { success(v) => show(v) failure(e) => show(e) }\n",
            "show([1, 2] == [1, 2])\nshow([1, 2] != [2, 1])\nshow({\"a\": 1, \"b\": 2} == {\"b\": 2, \"a\": 1})\ndefine a: Option<Int> = some(1)\ndefine b: Option<Int> = none\nshow(a == b)\nshow(a != b)\ndefine r: Result<Int, Text> = success(1)\ndefine s: Result<Int, Text> = failure(\"no\")\nshow(r == s)\n",
            "define xs: List<Decimal> = [1, 2.5]\nshow(xs)\nshow(contains(xs, 1))\nshow(contains(xs, 2))\ndefine price: Decimal = 2\nshow(price + 1)\nfunction half(x: Decimal) -> Decimal { x / 2 }\nshow(half(5))\nfunction whole() -> Decimal { return 3 }\nshow(whole())\nchange amount = 1.5\namount = 2\nshow(amount)\n",
            "show([])\ndefine empty_map: Map<Text, Int> = {}\nshow(empty_map)\nshow(\"\")\nshow(length(\"\"))\ndefine empty_list: List<Text> = []\nshow(length(empty_list))\n",
            // Result, Option, match and try.
            "function parse(flag: Bool) -> Result<Int, Text> { if flag { return success(42) }\n failure(\"no\") }\nmatch parse(true) { success(v) => show(v) failure(e) => show(e) }\nmatch parse(false) { success(v) => show(v) failure(e) => show(e) }\n",
            "function inner() -> Result<Int, Text> { success(20) }\nfunction outer() -> Result<Int, Text> { define v = try inner()\n success(v + 1) }\nmatch outer() { success(v) => show(v) failure(e) => show(e) }\n",
            "function inner() -> Result<Int, Text> { failure(\"broken\") }\nfunction outer() -> Result<Int, Text> { show(\"before\")\n define v = try inner()\n show(\"after\")\n success(v + 1) }\nmatch outer() { success(v) => show(v) failure(e) => show(e) }\n",
            "function find(flag: Bool) -> Option<Int> { if flag { return some(42) } else { return none } }\nshow(match find(true) { some(v) => v none => 0 })\nshow(match find(false) { some(v) => v none => 0 })\ndefine nested: Option<Option<Int>> = some(none)\nshow(match nested { some(inner) => match inner { some(v) => v none => 99 } none => 0 })\n",
            "define xs = [10, 20, 30]\nmatch first(xs) { success(v) => show(v) failure(e) => show(e) }\nmatch last(xs) { success(v) => show(v) failure(e) => show(e) }\ndefine empty: List<Int> = []\nmatch first(empty) { success(v) => show(v) failure(e) => show(e) }\ndefine head: Option<Int> = maybe_first(xs)\nmatch head { some(v) => show(v) none => show(0) }\ndefine tail: Option<Int> = maybe_last(empty)\nmatch tail { some(v) => show(v) none => show(0) }\n",
            "define xs = [1, 2, 3]\nmatch remove(xs, 1) { success(v) => show(v) failure(e) => show(e) }\nmatch remove(xs, 9) { success(v) => show(v) failure(e) => show(e) }\nmatch replace(xs, 0, 9) { success(v) => show(v) failure(e) => show(e) }\nmatch replace(xs, -1, 9) { success(v) => show(v) failure(e) => show(e) }\nshow(xs)\n",
            "define maybe: Option<Int> = some(7)\nmatch maybe { some(v) => { show(v + 1) } none => { show(0) } }\nmatch maybe { _ => show(\"any\") }\ndefine result: Result<Int, Text> = failure(\"bad\")\nshow(match result { success(v) => text(v) failure(e) => e })\n",
            // Text and conversion builtins.
            "show(split(\"a,b,,c\", \",\"))\nshow(join([\"a\", \"b\"], \", \"))\nshow(trim(\"  hi  \"))\nshow(upper(\"hi\"))\nshow(lower(\"HI\"))\nshow(starts_with(\"hello\", \"he\"))\nshow(ends_with(\"hello\", \"lo\"))\nshow(contains(\"hello\", \"ell\"))\nshow(replace(\"hello\", \"l\", \"L\"))\nshow(replace(\"hello\", \"\", \"x\"))\nshow(length(\"hello\"))\n",
            "match parse_int(\" 42 \") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_int(\"4.5\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\"1.50\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\"nope\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\".5\") { success(v) => show(v) failure(e) => show(e) }\n",
            "show(text(42))\nshow(text(1.50))\nshow(text(true))\nshow(text([1, 2]))\nshow(Int(2.0))\nshow(Decimal(2))\nshow(Decimal(2) + 0.5)\n",
            "function trim(x: Int) -> Int { x + 1 }\nshow(trim(1))\ndefine length = 3\nshow(length)\n",
            "show(\"list {[1, 2]} bool {true} dec {1.50}\")\nrecord P { x: Int }\ndefine p = P { x: 1 }\nshow(\"record {p}\")\n",
            // Errors: parse and semantic (no output), then
            // runtime (output before the error is kept).
            "show(1 < 2 < 3)\n",
            "show(\"unclosed)\n",
            "show(1)\nshow(unknown)\n",
            "define x: Int = \"hi\"\nshow(x)\n",
            "define x = 1\nx = 2\n",
            "define x: Result<Int, Text> = success(1)\nmatch x { success(v) => show(v) }\n",
            "show(1)\ndefine x = 1 / 0\nshow(x)\n",
            "show(1 % 0)\n",
            "show(9223372036854775807 + 1)\n",
            "show(3037000500 * 3037000500)\n",
            "change x = 0 - 9223372036854775807 - 1\nshow(-x)\n",
            "define xs = [1, 2]\nshow(xs[0])\nshow(xs[2])\n",
            "define xs = [1, 2]\nshow(xs[-1])\n",
            "change xs = [1, 2]\nxs[5] = 9\nshow(xs)\n",
            "show(Int(1.5))\n",
            "record P { name: Text }\ndefine p = P { name: \"Jason\", extra: unknown }\nshow(p)\n",
            // Caps and depth.
            "while true { }\n",
            "function f(n: Int) -> Int { f(n + 1) }\nshow(f(0))\n",
            "define f = function(n: Int) -> Int { f(n + 1) }\nshow(f(0))\n",
            "change s = \"x\"\nwhile length(s) < 20000000 { s = s + s }\nshow(length(s))\n",
            "function down(n: Int) -> Int { if n == 0 { return 0 }\n down(n - 1) }\nshow(down(30))\n",
        ];
        assert!(
            cases.len() >= 60,
            "runtime parity table should stay broad: {}",
            cases.len()
        );
        for source in cases {
            assert_eq!(
                runtime_run(source, &dir),
                runtime_expected(source),
                "runtime parity: {source:?}"
            );
        }
        // Former exclusions, now parity: the switch-over is
        // complete, so these run in TangoCode or the test
        // fails — there is no clean-TC109 subset left.
        for source in [
            "show(Float64(1))\n",
            "show(pi)\n",
            "match ask(\"Name: \") { success(v) => show(v) failure(e) => show(e) }\n",
            "use stdlib text\nshow(1)\n",
            "function work() -> Int { 42 }\ndefine task = prepare work()\nshow(1)\n",
            "show(sin(degrees(30)))\n",
        ] {
            assert_eq!(
                runtime_run(source, &dir),
                runtime_expected(source),
                "former exclusion parity: {source:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bootstrap_caps_are_user_contract_spine_caps_scaled() {
        // CI #805 regression (1.18.1): ADR 0047 scaled every
        // bootstrap execution to driver caps, so the parity
        // reference ran a user loop to 100M while
        // tools/runtime.tc correctly stopped it at 1M.
        // Bootstrap = user contract; spine tools = scaled.
        let loop_source = "change i = 0\nwhile i < 1000001 { i = i + 1 }\nshow(i)\n";
        let mut host = RecordingHost::default();
        let err = run_source_bootstrap(loop_source, &mut host)
            .expect_err("bootstrap loop must stop at the user 1M cap");
        assert_eq!(err.code, codes::LOOP_LIMIT);
        assert!(
            err.message.contains("more than 1000000 times"),
            "{}",
            err.message
        );
        assert!(host.lines.is_empty(), "{:?}", host.lines);
        // Same loop completes under scaled spine caps.
        let mut host = RecordingHost::default();
        run_spine_tool_bootstrap(loop_source, &mut host)
            .expect("spine caps allow past 1M iterations");
        assert_eq!(host.lines, vec!["1000001".to_string()]);
        // Depth separates the same way: 300 > user 256.
        let depth_source =
            "function down(n: Int) -> Int { if n == 0 { return 0 }\n down(n - 1) }\nshow(down(300))\n";
        let mut host = RecordingHost::default();
        let err = run_source_bootstrap(depth_source, &mut host)
            .expect_err("bootstrap depth must stop at the user 256 cap");
        assert_eq!(err.code, "TC103");
        let mut host = RecordingHost::default();
        run_spine_tool_bootstrap(depth_source, &mut host).expect("spine caps allow past 256 depth");
        assert_eq!(host.lines, vec!["0".to_string()]);
        // User-path agreement is the parity table case
        // "while true { }" above, now comparing equal caps.
    }

    // 1.4 coverage gate: user programs now run in TangoCode,
    // so the Rust bootstrap interpreter in this file is only
    // exercised by embedded tools and parity tables. These
    // tests cover its remaining branches directly (Decimal /
    // Value / Host units) and through run_source_bootstrap
    // programs, so the lib.rs floor is met by tests, not by
    // lowering it.
    #[test]
    fn coverage_decimal_value_and_host_units() {
        use std::cmp::Ordering;
        // Decimal edges: rounding, huge/tiny scales, overflow.
        assert_eq!(Decimal::new(0, 5).to_string(), "0");
        assert_eq!(Decimal::new(150, 2).to_string(), "1.5");
        assert_eq!(Decimal::new(-25, -2).to_string(), "-2500");
        assert_eq!(Decimal::new(1, 4).to_string(), "0.0001");
        assert_eq!(Decimal::new(123, 2000).to_string(), "1.23e-1998");
        assert_eq!(Decimal::new(1, -2000).to_string(), "1e2000");
        assert_eq!(Decimal::from_int(-7).to_string(), "-7");
        assert_eq!(
            Decimal::new(1, 0)
                .plus(Decimal::new(1, 40))
                .unwrap()
                .to_string(),
            "1"
        );
        assert_eq!(
            Decimal::new(1, 40)
                .plus(Decimal::new(1, 0))
                .unwrap()
                .to_string(),
            "1"
        );
        assert_eq!(
            Decimal::new(5, 1)
                .subtract(Decimal::new(15, 1))
                .unwrap()
                .to_string(),
            "-1"
        );
        assert!(Decimal::new(i128::MAX, 0)
            .plus(Decimal::new(1, 0))
            .is_some());
        assert!(Decimal::new(i128::MIN, 0)
            .subtract(Decimal::new(1, 0))
            .is_some());
        assert_eq!(
            Decimal::new(15, 1)
                .multiply(Decimal::new(2, 0))
                .unwrap()
                .to_string(),
            "3"
        );
        let big = Decimal::new(123456789012345678901234567890, 10);
        assert!(big.multiply(big).is_some());
        assert!(Decimal::new(1, 0).divide(Decimal::new(0, 0)).is_none());
        assert_eq!(
            Decimal::new(0, 0)
                .divide(Decimal::new(3, 0))
                .unwrap()
                .to_string(),
            "0"
        );
        assert_eq!(
            Decimal::new(-1, 0)
                .divide(Decimal::new(4, 0))
                .unwrap()
                .to_string(),
            "-0.25"
        );
        assert_eq!(
            Decimal::new(2, 0).compare(Decimal::new(10, 0)),
            Ordering::Less
        );
        assert_eq!(
            Decimal::new(-2, 0).compare(Decimal::new(-10, 0)),
            Ordering::Greater
        );
        assert_eq!(
            Decimal::new(15, 1).compare(Decimal::new(150, 2)),
            Ordering::Equal
        );
        assert_eq!(
            Decimal::new(0, 0).compare(Decimal::new(0, 3)),
            Ordering::Equal
        );
        assert_eq!(
            Decimal::new(-1, 0).compare(Decimal::new(1, 0)),
            Ordering::Less
        );
        assert_eq!(Decimal::from_text("+12.340").unwrap().to_string(), "12.34");
        assert_eq!(Decimal::from_text("-.5").unwrap().to_string(), "-0.5");
        assert_eq!(Decimal::from_text("7.").unwrap().to_string(), "7");
        for bad in [
            "",
            "-",
            ".",
            "1a",
            "1.2.3",
            "9999999999999999999999999999999999999999",
        ] {
            assert!(Decimal::from_text(bad).is_none(), "{bad}");
        }
        assert_eq!(Decimal::new(25, 1).to_f64(), 2.5);
        assert_eq!(Decimal::new(200, 2).to_int_exact(), Some(2));
        assert_eq!(Decimal::new(2, -3).to_int_exact(), Some(2000));
        assert_eq!(Decimal::new(15, 1).to_int_exact(), None);
        assert_eq!(Decimal::new(1, -30).to_int_exact(), None);
        // Value display/equality for every variant.
        let values = [
            (Value::Integer(3), "3"),
            (Value::Decimal(Decimal::new(15, 1)), "1.5"),
            (Value::Float(0.0), "0.0"),
            (Value::Float(1e20), "1e20"),
            (Value::Float(0.0000001), "1e-7"),
            (Value::Text("hi".into()), "hi"),
            (Value::Bool(true), "true"),
            (Value::Unit, "()"),
            (Value::Success(Box::new(Value::Integer(1))), "success(1)"),
            (
                Value::Failure(Box::new(Value::Text("no".into()))),
                "failure(no)",
            ),
            (Value::Some(Box::new(Value::Integer(2))), "some(2)"),
            (Value::None, "none"),
            (Value::Angle(std::f64::consts::PI), "180.0 degrees"),
            (
                Value::List(Arc::new(vec![Value::Integer(1), Value::Integer(2)])),
                "[1, 2]",
            ),
            (Value::List(Arc::new(vec![])), "[]"),
            (
                Value::Map(vec![(Value::Text("a".into()), Value::Integer(1))]),
                "{ a: 1 }",
            ),
            (Value::Map(vec![]), "{ }"),
            (
                Value::Record("P".into(), vec![("x".into(), Value::Integer(1))]),
                "P { x: 1 }",
            ),
            (Value::Duration(2000), "2 seconds"),
            (Value::Duration(1500), "1500 milliseconds"),
        ];
        for (value, expected) in &values {
            assert_eq!(value.to_string(), *expected);
            assert_eq!(value, value);
        }
        assert_ne!(Value::Integer(1), Value::Text("1".into()));
        // 1.16.0 FPS pass: cloning a text value shares the
        // allocation instead of copying the string.
        let shared = Value::Text("draw:clear blue".into());
        let cloned = shared.clone();
        match (&shared, &cloned) {
            (Value::Text(a), Value::Text(b)) => {
                assert!(std::sync::Arc::ptr_eq(a, b), "text clone must share")
            }
            _ => panic!("text values"),
        }
        assert_ne!(
            Value::Record("P".into(), vec![("x".into(), Value::Integer(1))]),
            Value::Record("Q".into(), vec![("x".into(), Value::Integer(1))])
        );
        assert_ne!(
            Value::Map(vec![(Value::Text("a".into()), Value::Integer(1))]),
            Value::Map(vec![])
        );
        // Host defaults and StdoutHost branches (no stdin read:
        // ask is covered via RecordingHost answers elsewhere).
        let mut recording = RecordingHost::default();
        assert!(!recording.allow_files());
        assert!(recording.file_root().is_absolute() || recording.file_root().exists());
        recording.print_line("x");
        assert_eq!(recording.lines, vec!["x".to_string()]);
        assert_eq!(recording.ask("?"), None);
        let stdout = StdoutHost::default();
        assert!(!stdout.allow_files());
        let _ = stdout.file_root();
        let rooted = StdoutHost {
            allow_files: true,
            file_root: Some(std::path::PathBuf::from("/tmp")),
        };
        assert!(rooted.allow_files());
        assert_eq!(rooted.file_root(), std::path::PathBuf::from("/tmp"));
        let mut stdout = StdoutHost::default();
        stdout.print_line("coverage host line");
    }

    #[test]
    fn coverage_bootstrap_interpreter_branches() {
        fn boot(source: &str) -> (Result<(), Diagnostic>, Vec<String>) {
            let mut host = RecordingHost::default();
            host.answers.push_back("Jason".to_string());
            let result = run_source_bootstrap(source, &mut host);
            (result, host.lines)
        }
        let ok_cases: &[(&str, &[&str])] = &[
            ("show(2 * 3 + 10 % 3 - 1)\nshow(7 / 2)\nshow(-(1 + 2))\nshow(not false)\n", &["6", "3.5", "-3", "true"]),
            ("show(1 < 2)\nshow(2 <= 2)\nshow(3 > 4)\nshow(4 >= 4)\nshow(\"b\" > \"a\")\nshow(1.5 > 1)\n", &["true", "true", "false", "true", "true", "true"]),
            ("change xs = [3, 1, 2]\nshow(sort(xs))\nshow(reverse(xs))\nshow(append(xs, 4))\nshow(length(xs))\nshow(contains(xs, 2))\nshow(xs[1])\nxs[0] = 9\nshow(xs)\n", &["[1, 2, 3]", "[2, 1, 3]", "[3, 1, 2, 4]", "3", "true", "1", "[9, 1, 2]"]),
            ("define m = {\"a\": 1}\nshow(keys(m))\nshow(has(m, \"a\"))\nshow(put(m, \"b\", 2))\nmatch m[\"a\"] { success(v) => show(v) failure(e) => show(e) }\n", &["[a]", "true", "{ a: 1, b: 2 }", "1"]),
            ("show(split(\"a,b\", \",\"))\nshow(join([\"a\", \"b\"], \"-\"))\nshow(trim(\"  x  \"))\nshow(upper(\"aB\"))\nshow(lower(\"aB\"))\nshow(starts_with(\"abc\", \"a\"))\nshow(ends_with(\"abc\", \"c\"))\nshow(contains(\"abc\", \"b\"))\nshow(length(\"héllo\"))\n", &["[a, b]", "a-b", "x", "AB", "ab", "true", "true", "true", "5"]),
            ("match replace([1, 2], 1, 9) { success(v) => show(v) failure(e) => show(e) }\nshow(replace(\"aaa\", \"a\", \"b\"))\nmatch first([7, 8]) { success(v) => show(v) failure(e) => show(e) }\nmatch last([7, 8]) { success(v) => show(v) failure(e) => show(e) }\nmatch remove([7, 8], 0) { success(v) => show(v) failure(e) => show(e) }\nmatch maybe_first([5]) { some(v) => show(v) none => show(0) }\nmatch maybe_last([]) { some(v) => show(v) none => show(0) }\n", &["[1, 9]", "bbb", "7", "8", "[8]", "5", "0"]),
            ("match power(2, 10) { success(v) => show(v) failure(e) => show(e) }\nmatch square_root(16) { success(v) => show(v) failure(e) => show(e) }\nmatch square_root(-1) { success(v) => show(v) failure(e) => show(e) }\nmatch log10(100) { success(v) => show(v) failure(e) => show(e) }\nmatch ln(e) { success(v) => show(v) failure(e) => show(e) }\nmatch exp(0) { success(v) => show(v) failure(e) => show(e) }\nshow(sin(degrees(90)))\nshow(cos(degrees(0)))\nshow(tan(degrees(0)))\nmatch asin(Float64(0)) { success(v) => show(v) failure(e) => show(e) }\nmatch acos(Float64(1)) { success(v) => show(v) failure(e) => show(e) }\nmatch atan(Float64(0)) { success(v) => show(v) failure(e) => show(e) }\nshow(round(Float64(2.6)))\nshow(floor(Float64(2.6)))\nshow(absolute(0 - 3))\nshow(percent(50))\nshow(in_degrees(degrees(45)))\nshow(in_radians(radians(Float64(1))))\n", &["1024.0", "4.0", "cannot take the square root of a negative number", "2.0", "1.0", "1.0", "1.0", "1.0", "0.0", "0.0 degrees", "0.0 degrees", "0.0 degrees", "3.0", "2.0", "3.0", "0.5", "45.0", "1.0"]),
            ("match parse_int(\"42\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_int(\"x\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\"1.25\") { success(v) => show(v) failure(e) => show(e) }\nmatch parse_decimal(\"x\") { success(v) => show(v) failure(e) => show(e) }\nshow(text(42))\nshow(text(true))\nshow(Int(Decimal(3)))\nshow(Float64(3))\nshow(Decimal(Float64(1.5)))\n", &["42", "that is not a whole number I can read", "1.25", "that is not a number I can read", "42", "true", "3", "3.0", "1.5"]),
            ("record P { x: Int, y: Int }\nchange p = P { x: 1, y: 2 }\np.x = 9\nshow(p)\nshow(p.y)\nmatch p { P { x: a, y: b } => show(a + b) }\n", &["P { x: 9, y: 2 }", "2", "11"]),
            ("define double = function(n: Int) -> Int { n * 2 }\ndefine xs = [1, 2, 3]\nchange total = 0\nfor each x in xs { total = total + double(x) }\nshow(total)\nchange i = 0\nwhile i < 5 { i = i + 1\n if i == 3 { continue }\n if i == 5 { break }\n show(i) }\n", &["12", "1", "2", "4"]),
            ("function classify(n: Int) -> Text { if n > 0 { return \"pos\" } else if n < 0 { return \"neg\" } else { return \"zero\" }\n \"zero\" }\nshow(classify(1))\nshow(classify(0 - 1))\nshow(classify(0))\n", &["pos", "neg", "zero"]),
            ("match ask(\"Name: \") { success(v) => show(v) failure(e) => show(e) }\nmatch ask(\"Again: \") { success(v) => show(v) failure(e) => show(e) }\n", &["Jason", "input ended"]),
            ("show(seconds(2))\nshow(milliseconds(250))\nwait(milliseconds(1))\nshow(\"waited\")\n", &["2 seconds", "250 milliseconds", "waited"]),
            ("use stdlib text\nuse stdlib collections\nshow(text.shout(\"hi\"))\nshow(collections.sum_list([1, 2, 3]))\n", &["HI!", "6"]),
        ];
        for (source, expected) in ok_cases {
            let (result, lines) = boot(source);
            assert!(result.is_ok(), "{source}: {result:?}");
            assert_eq!(lines, *expected, "{source}");
        }
        // Runtime (not checker) error branches.
        for source in [
            "show(1 / 0)\n",
            "show(9223372036854775807 + 1)\n",
            "define xs = [1]\nshow(xs[5])\n",
            "change xs = [1]\nxs[5] = 2\n",
            "show(Int(1.5))\n",
            "while true { }\n",
            "function f(n: Int) -> Int { f(n + 1) }\nshow(f(0))\n",
        ] {
            let (result, _) = boot(source);
            assert!(result.is_err(), "{source}");
        }
        // Module loader branches: namespace, public define,
        // missing module, cycle.
        let loader = |name: &str| {
            match name {
            "helpers.tc" => Some(
                "public define limit = 10\npublic function double(n: Int) -> Int { n * 2 }\nfunction secret() -> Int { 1 }\n"
                    .to_string(),
            ),
            "cycle.tc" => Some("use \"cycle.tc\"\n".to_string()),
            _ => None,
        }
        };
        let mut host = RecordingHost::default();
        let result = run_source_bootstrap_with_loader(
            "use \"helpers.tc\" as helpers\nshow(helpers.double(helpers.limit))\n",
            &mut host,
            &loader,
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines, vec!["20".to_string()]);
        for source in [
            "use \"missing.tc\"\nshow(1)\n",
            "use \"cycle.tc\"\nshow(1)\n",
        ] {
            let mut host = RecordingHost::default();
            assert!(
                run_source_bootstrap_with_loader(source, &mut host, &loader).is_err(),
                "{source}"
            );
        }
        // Deterministic execute path directly.
        let program = load_program(
            "function work() -> Int { 42 }\ndefine task = prepare work()\nstart task\nmatch await task { success(v) => show(v) failure(e) => show(e) }\n",
            &|_| None,
        )
        .expect("load");
        let mut host = RecordingHost::default();
        assert!(execute_deterministic(&program, &mut host).is_ok());
        assert_eq!(host.lines, vec!["42".to_string()]);
        let mut host = RecordingHost::default();
        assert!(execute(&program, &mut host).is_ok());
    }

    #[test]
    fn coverage_sandbox_files_async_and_closures() {
        // sandbox_path branches directly.
        let dir = std::env::temp_dir().join(format!("tango-cov-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).expect("mkdir");
        std::fs::write(dir.join("sub/note.txt"), "hello").expect("write");
        assert!(sandbox_path(&dir, "sub/note.txt").is_some());
        assert!(sandbox_path(&dir, "./sub/note.txt").is_some());
        assert!(sandbox_path(&dir, "new.txt").is_some());
        for bad in [
            "",
            "../escape.txt",
            "/abs.txt",
            "a\\b.txt",
            "C:drive.txt",
            ".",
            "..",
        ] {
            assert!(sandbox_path(&dir, bad).is_none(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", dir.join("link")).expect("symlink");
            assert!(sandbox_path(&dir, "link/passwd").is_none());
        }
        assert!(memory_limit_message("list", Limits::BOOTSTRAP).contains("1000000"));

        // File built-ins through a granting host, and denied
        // through RecordingHost.
        struct FileHost {
            lines: Vec<String>,
            root: std::path::PathBuf,
        }
        impl Host for FileHost {
            fn print_line(&mut self, text: &str) {
                self.lines.push(text.to_string());
            }
            fn allow_files(&self) -> bool {
                true
            }
            fn file_root(&self) -> std::path::PathBuf {
                self.root.clone()
            }
        }
        let mut host = FileHost {
            lines: Vec::new(),
            root: dir.clone(),
        };
        let result = run_source_bootstrap(
            "allow files\nmatch write_file(\"out.txt\", \"one\") { success(v) => show(v) failure(e) => show(e) }\nmatch append_file(\"out.txt\", \"two\") { success(v) => show(v) failure(e) => show(e) }\nmatch read_file(\"out.txt\") { success(v) => show(v) failure(e) => show(e) }\nshow(file_exists(\"out.txt\"))\nshow(file_exists(\"missing.txt\"))\nmatch read_file(\"missing.txt\") { success(v) => show(v) failure(e) => show(\"missing\") }\nmatch read_file(\"../escape.txt\") { success(v) => show(v) failure(e) => show(\"denied\") }\n",
            &mut host,
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            host.lines,
            vec!["saved", "saved", "onetwo", "true", "false", "missing", "denied"]
        );
        let mut host = RecordingHost::default();
        let result = run_source_bootstrap(
            "match read_file(\"out.txt\") { success(v) => show(v) failure(e) => show(\"no consent\") }\n",
            &mut host,
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines, vec!["no consent".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);

        // Closures, try, interpolation, deterministic timers/tasks.
        fn boot(source: &str) -> (Result<(), Diagnostic>, Vec<String>) {
            let mut host = RecordingHost::default();
            let result = run_source_bootstrap(source, &mut host);
            (result, host.lines)
        }
        let (result, lines) = boot(
            "define base = 10\ndefine add = function(n: Int) -> Int { n + base }\nshow(add(5))\ndefine name = \"Jason\"\nshow(\"hi {name} {{ok}} {1 + 2}\")\nfunction parse(flag: Bool) -> Result<Int, Text> { if flag { return success(3) }\n failure(\"bad\") }\nfunction use_it(flag: Bool) -> Result<Int, Text> { define v = try parse(flag)\n success(v * 2) }\nmatch use_it(true) { success(v) => show(v) failure(e) => show(e) }\nmatch use_it(false) { success(v) => show(v) failure(e) => show(e) }\n",
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lines, vec!["15", "hi Jason {ok} 3", "6", "bad"]);

        let program = load_program(
            "change ticks = 0\ndefine ticker = when every(milliseconds(10)) { ticks = ticks + 1\n show(ticks) }\nwait(milliseconds(35))\nstop ticker\ndefine later = when after(milliseconds(5)) { show(\"later\") }\nwait(milliseconds(10))\nfunction work() -> Int { 7 }\ndefine task = prepare work()\nstart task\nmatch await task { success(v) => show(v) failure(e) => show(e) }\ndefine stopped = prepare work()\nstop stopped\nmatch await stopped { success(v) => show(v) failure(e) => show(\"stopped\") }\n",
            &|_| None,
        )
        .expect("load");
        let mut host = RecordingHost::default();
        let result = execute_deterministic(&program, &mut host);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(host.lines, vec!["1", "2", "3", "later", "7", "stopped"]);
    }
}
