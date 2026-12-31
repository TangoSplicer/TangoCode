//! Thin-host driver: Rust runs `tools/runtime.tc`, TangoCode
//! runs the user program.
//!
//! The driver is the only path from the public source APIs
//! ([`crate::run_source`], [`crate::check_source`],
//! [`Session`], [`crate::run_tap`]) to execution. It runs the
//! embedded `tools/runtime.tc` — front end, checker and
//! runtime, all in TangoCode — on the Rust bootstrap
//! interpreter under scaled caps ([`crate::Limits::DRIVER`]),
//! with a [`MetaHost`] that:
//!
//! - answers the first `ask` with the bundle (mode,
//!   deterministic flag, file consent, main path and source,
//!   length-prefixed in characters);
//! - forwards framed `show` output to the real host as it
//!   happens, and nothing else: an unframed or malformed
//!   frame is an internal error, never user output, so a
//!   user program cannot spoof host output and a
//!   `runtime.tc` bug cannot leak protocol text as output;
//! - answers protocol `ask`s for module sources (embedded
//!   stdlib table first for `stdlib:` paths, then the
//!   caller's loader), user input (the real host), sandboxed
//!   file operations (consent + sandbox + size caps + the
//!   exact failure wording the Rust built-ins produced) and
//!   session events (tap/stop from the shell);
//! - reconstructs the user diagnostic from the error frame
//!   (code, line, column, file, message), resolving the span
//!   against the main source or a module source it supplied.
//!
//! Any non-protocol `ask`, malformed frame, missing done
//! frame, or bootstrap diagnostic is TC109 — a TangoCode
//! bug, not the user's code. There is deliberately no Rust
//! fallback: if `runtime.tc` cannot run the program, the
//! answer is that internal error, never a silent switch back
//! to Rust execution.
//!
//! Protocol (lengths are in characters, payloads may contain
//! newlines; consecutive length-prefixed payloads have no
//! separator between them):
//!
//! - bundle ask: `TANGO-HOST-1\nbundle`, answered
//!   `TANGO1\nmode\n<check|run|session>\ndeterministic\n<0|1>\nallow-files\n<0|1>\nmain-path\n<len>\n<path>source\n<len>\n<source>`
//! - module ask: `TANGO-HOST-1\nmodule\n<len>\n<resolved-path>`,
//!   answered `ok\n<len>\n<source>` or `missing`
//! - user-ask: `TANGO-HOST-1\nuser-ask\n<len>\n<prompt>`,
//!   answered `ok\n<len>\n<answer>` or `ended`
//! - file-read/file-exists: `TANGO-HOST-1\nfile-read\n<len>\n<path>`
//!   (likewise `file-exists`); file-write/file-append:
//!   `TANGO-HOST-1\nfile-write\n<len>\n<path><len>\n<text>`.
//!   Read/write/append answer `ok\n<len>\n<value>` (write and
//!   append value is `saved`, as the Rust built-ins returned)
//!   or `failure\n<len>\n<message>`; exists answers
//!   `bool\ntrue`/`bool\nfalse` (denied or escaping paths
//!   are `bool\nfalse`, exactly as the Rust built-in
//!   behaved).
//! - await-event (session only): `TANGO-HOST-1\nawait-event`,
//!   answered `tap\n<len>\n<label>` or `stop`
//! - show frames: `TANGO-OUT-1\n<len>\n<text>`,
//!   `TANGO-ERROR-1\n<code>\n<line>\n<col>\n<filelen>\n<file><msglen>\n<message>`,
//!   `TANGO-DONE-1\nok|error`, and `TANGO-READY-1` (session:
//!   top level finished, or a tap finished, and the session
//!   is waiting for the next event; an error frame before
//!   READY means that tap failed but the session lives).

use crate::{
    embedded_stdlib_source, execute_with_limits, load_program, memory_limit_message, sandbox_path,
    Host, Limits, MAX_TEXT_BYTES,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tango_syntax::{codes, Diagnostic, Program, Span};

/// The TangoCode front end/checker/runtime, embedded so the
/// driver always runs the exact `tools/runtime.tc` source.
const RUNTIME_TOOL: &str = include_str!("../../../tools/runtime.tc");

/// Driver thread stack. The scaled call depth is 8192 meta
/// frames; 128MiB allows ~16KiB of Rust frames per meta level
/// (real frames are far smaller), so the depth cap produces
/// a diagnostic long before the host stack is at risk. This
/// is virtual reservation; pages are touched only as used.
const DRIVER_STACK_BYTES: usize = 128 * 1024 * 1024;

/// Session watchdog: maximum *inactivity* (no output, ready,
/// done or ask progress) during start or one tap before the
/// session is poisoned with TC109 instead of hanging the
/// shell forever. Progress resets the timer, and time spent
/// in the real host's `ask` is not counted, so a slow but
/// working program is not killed. Sizing: a Breakout frame
/// was ~0.83s in a debug meta build (audit), and start adds
/// parse+check of the bundled app on top of top-level
/// execution; 10s per tap and 30s per start leave more than
/// 10x headroom over those, while still bounding a hang.
/// Run/check mode has no watchdog: waiting for user input
/// and `wait` are legitimate there, the inner fuel cap in
/// `runtime.tc` bounds computation, and the CLI user can
/// interrupt.
const SESSION_START_INACTIVITY: Duration = Duration::from_secs(30);
const SESSION_TAP_INACTIVITY: Duration = Duration::from_secs(10);
/// How long drop/reset waits for a healthy session thread to
/// acknowledge stop before detaching it. Detaching is safe:
/// the thread then sees its channels close and exits at the
/// next protocol interaction.
const SESSION_STOP_ACK: Duration = Duration::from_secs(1);
const SESSION_POISONED_STOP_ACK: Duration = Duration::from_millis(100);

/// TC109 with a detail suffix for whoever debugs TangoCode.
/// The plain first sentence is the user-facing part; the
/// detail names the protocol/bootstrap failure.
pub(crate) fn internal_error(detail: &str) -> Diagnostic {
    Diagnostic::new(
        codes::INTERNAL_ERROR,
        format!(
            "something went wrong inside TangoCode while running this program — this is a TangoCode bug, not your code ({detail})"
        ),
        Span::new(0, 0),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Check,
    Run,
    Session,
    /// Load+check only, output the checked AST snapshot
    /// (1.14.0 startup): bundled games ship the snapshot so
    /// launch skips lex/parse/check of game + stdlib.
    Snapshot,
    /// Session from a checked AST snapshot, no re-check.
    SessionAst,
}

impl Mode {
    fn is_session(self) -> bool {
        matches!(self, Mode::Session | Mode::SessionAst)
    }
    fn as_str(self) -> &'static str {
        match self {
            Mode::Check => "check",
            Mode::Run => "run",
            Mode::Session => "session",
            Mode::Snapshot => "snapshot",
            Mode::SessionAst => "session-ast",
        }
    }
}

/// The bundle answered to the first protocol ask. Lengths are
/// character counts, so a source containing multi-byte text
/// frames exactly.
fn bundle(
    mode: Mode,
    deterministic: bool,
    allow_files: bool,
    main_path: &str,
    source: &str,
) -> String {
    format!(
        "TANGO1\nmode\n{}\ndeterministic\n{}\nallow-files\n{}\nmain-path\n{}\n{}source\n{}\n{}",
        mode.as_str(),
        u8::from(deterministic),
        u8::from(allow_files),
        main_path.chars().count(),
        main_path,
        source.chars().count(),
        source,
    )
}

fn ok_answer(value: &str) -> String {
    format!("ok\n{}\n{}", value.chars().count(), value)
}

fn failure_answer(message: &str) -> String {
    format!("failure\n{}\n{}", message.chars().count(), message)
}

// ---- Framing helpers (character lengths throughout) ----

fn take_line(text: &str) -> Option<(&str, &str)> {
    text.split_once('\n')
}

fn parse_count(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Take exactly `count` characters, returning them and the rest.
fn take_chars(text: &str, count: usize) -> Option<(&str, &str)> {
    if count == 0 {
        return Some(("", text));
    }
    let end = text.char_indices().nth(count).map(|(index, _)| index);
    match end {
        Some(end) => Some((&text[..end], &text[end..])),
        None if text.chars().count() == count => Some((text, "")),
        None => None,
    }
}

/// Take a `<len>\n<payload>` field, returning payload and rest.
fn take_length_prefixed(text: &str) -> Option<(&str, &str)> {
    let (len, rest) = take_line(text)?;
    take_chars(rest, parse_count(len)?)
}

enum Frame {
    Output(String),
    Error {
        code: &'static str,
        line: usize,
        col: usize,
        file: String,
        message: String,
    },
    Done(bool),
    Ready,
}

fn parse_frame(text: &str) -> Result<Frame, String> {
    if text == "TANGO-READY-1" {
        return Ok(Frame::Ready);
    }
    if let Some(rest) = text.strip_prefix("TANGO-DONE-1\n") {
        return match rest {
            "ok" => Ok(Frame::Done(true)),
            "error" => Ok(Frame::Done(false)),
            _ => Err("malformed done frame".to_string()),
        };
    }
    if let Some(rest) = text.strip_prefix("TANGO-OUT-1\n") {
        let (payload, tail) = take_length_prefixed(rest).ok_or("malformed output frame")?;
        if !tail.is_empty() {
            return Err("trailing text after output frame".to_string());
        }
        return Ok(Frame::Output(payload.to_string()));
    }
    if let Some(rest) = text.strip_prefix("TANGO-ERROR-1\n") {
        let malformed = || "malformed error frame".to_string();
        let (code, rest) = take_line(rest).ok_or_else(malformed)?;
        // Only catalogue codes may reach the user; anything
        // else is a protocol bug, not a diagnostic to invent.
        let code = codes::CATALOGUE
            .iter()
            .map(|(known, _, _, _)| *known)
            .find(|known| *known == code)
            .ok_or_else(|| format!("unknown diagnostic code `{code}` in error frame"))?;
        let (line, rest) = take_line(rest).ok_or_else(malformed)?;
        let (col, rest) = take_line(rest).ok_or_else(malformed)?;
        let line = parse_count(line)
            .filter(|line| *line >= 1)
            .ok_or_else(malformed)?;
        let col = parse_count(col)
            .filter(|col| *col >= 1)
            .ok_or_else(malformed)?;
        let (file, rest) = take_length_prefixed(rest).ok_or_else(malformed)?;
        let (message, tail) = take_length_prefixed(rest).ok_or_else(malformed)?;
        if !tail.is_empty() {
            return Err("trailing text after error frame".to_string());
        }
        return Ok(Frame::Error {
            code,
            line,
            col,
            file: file.to_string(),
            message: message.to_string(),
        });
    }
    Err("unframed output from the TangoCode runtime".to_string())
}

enum HostRequest {
    Bundle,
    Module(String),
    UserAsk(String),
    FileRead(String),
    FileExists(String),
    FileWrite(String, String),
    FileAppend(String, String),
    AwaitEvent,
}

fn parse_host_request(prompt: &str) -> Option<HostRequest> {
    if prompt == "TANGO-HOST-1\nbundle" {
        return Some(HostRequest::Bundle);
    }
    if prompt == "TANGO-HOST-1\nawait-event" {
        return Some(HostRequest::AwaitEvent);
    }
    for (prefix, make) in [
        (
            "TANGO-HOST-1\nmodule\n",
            HostRequest::Module as fn(String) -> HostRequest,
        ),
        ("TANGO-HOST-1\nuser-ask\n", HostRequest::UserAsk),
        ("TANGO-HOST-1\nfile-read\n", HostRequest::FileRead),
        ("TANGO-HOST-1\nfile-exists\n", HostRequest::FileExists),
    ] {
        if let Some(rest) = prompt.strip_prefix(prefix) {
            let (payload, tail) = take_length_prefixed(rest)?;
            if !tail.is_empty() {
                return None;
            }
            return Some(make(payload.to_string()));
        }
    }
    for (prefix, make) in [
        (
            "TANGO-HOST-1\nfile-write\n",
            HostRequest::FileWrite as fn(String, String) -> HostRequest,
        ),
        ("TANGO-HOST-1\nfile-append\n", HostRequest::FileAppend),
    ] {
        if let Some(rest) = prompt.strip_prefix(prefix) {
            let (path, rest) = take_length_prefixed(rest)?;
            let (text, tail) = take_length_prefixed(rest)?;
            if !tail.is_empty() {
                return None;
            }
            return Some(make(path.to_string(), text.to_string()));
        }
    }
    None
}

/// Byte offset of a 1-based line/column (column in characters)
/// in `source`, clamped to the line end / end of source so a
/// span from the TangoCode runtime can never point outside
/// the file it names.
fn offset_of_line_col(source: &str, target_line: usize, target_col: usize) -> usize {
    let mut line = 1usize;
    let mut col = 1usize;
    for (index, ch) in source.char_indices() {
        if line == target_line && col == target_col {
            return index;
        }
        if ch == '\n' {
            if line == target_line {
                return index;
            }
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    source.len()
}

fn span_of_line_col(source: &str, line: usize, col: usize) -> Span {
    let start = offset_of_line_col(source, line, col);
    // Single caret: one character if there is one at the offset.
    let end = source[start..]
        .chars()
        .next()
        .map(|ch| start + ch.len_utf8())
        .unwrap_or(start);
    Span::new(start, end)
}

/// Does a reported error file name the same module as a
/// supplied path, allowing `stdlib:`/`stdlib/` spelling and a
/// `.tc` suffix to differ? Exact matches are tried first by
/// the caller; this only rescues spelling variants.
fn same_module(reported: &str, supplied: &str) -> bool {
    fn normalise(path: &str) -> &str {
        let path = path
            .strip_prefix("stdlib:")
            .or_else(|| path.strip_prefix("stdlib/"))
            .unwrap_or(path);
        path.strip_suffix(".tc").unwrap_or(path)
    }
    normalise(reported) == normalise(supplied)
}

/// State shared between the MetaHost (driver thread) and the
/// caller: frame sequencing, the reconstructed error, and the
/// module sources supplied for diagnostic rendering.
struct DriverState {
    mode: Mode,
    main_path: String,
    main_source: String,
    supplied: HashMap<String, String>,
    bundle_sent: bool,
    done: Option<bool>,
    error: Option<Diagnostic>,
    internal: Option<String>,
}

enum FrameAction {
    None,
    Output(String),
    Ready,
    Done(bool),
}

impl DriverState {
    fn new(mode: Mode, main_path: &str, main_source: &str) -> Self {
        DriverState {
            mode,
            main_path: main_path.to_string(),
            main_source: main_source.to_string(),
            supplied: HashMap::new(),
            bundle_sent: false,
            done: None,
            error: None,
            internal: None,
        }
    }

    fn note_internal(&mut self, detail: impl Into<String>) {
        if self.internal.is_none() {
            self.internal = Some(detail.into());
        }
    }

    fn reconstruct(
        &self,
        code: &'static str,
        line: usize,
        col: usize,
        file: &str,
        message: String,
    ) -> Diagnostic {
        // Main file: no file fields, span in the main source,
        // so existing rendering (CLI path + source) applies.
        if file.is_empty() || file == self.main_path {
            return Diagnostic::new(
                code,
                message,
                span_of_line_col(&self.main_source, line, col),
            );
        }
        if let Some(source) = self.supplied.get(file) {
            return Diagnostic::new(code, message, span_of_line_col(source, line, col))
                .in_file(file, source);
        }
        let variants: Vec<(&String, &String)> = self
            .supplied
            .iter()
            .filter(|(path, _)| same_module(file, path))
            .collect();
        if variants.len() == 1 {
            let source = variants[0].1;
            return Diagnostic::new(code, message, span_of_line_col(source, line, col))
                .in_file(file, source);
        }
        if file == "main.tc" && self.main_path.is_empty() {
            return Diagnostic::new(
                code,
                message,
                span_of_line_col(&self.main_source, line, col),
            );
        }
        // Unknown file: keep the name, span at the start. The
        // line/column cannot be rendered without that file's
        // source (Diagnostic has no line/col fields); this is
        // a fallback for a runtime reporting a file the host
        // never supplied, not an expected path.
        let mut diagnostic = Diagnostic::new(code, message, Span::new(0, 0));
        diagnostic.file = Some(file.to_string());
        diagnostic
    }

    fn handle_frame(&mut self, text: &str) -> FrameAction {
        if self.internal.is_some() {
            // Suppress everything after a protocol failure:
            // no further output may reach the user.
            return FrameAction::None;
        }
        if !self.bundle_sent {
            self.note_internal("output frame before the bundle was requested");
            return FrameAction::None;
        }
        if self.done.is_some() {
            self.note_internal("output frame after the done frame");
            return FrameAction::None;
        }
        match parse_frame(text) {
            Err(detail) => {
                self.note_internal(detail);
                FrameAction::None
            }
            Ok(Frame::Output(text)) => {
                if self.mode == Mode::Check {
                    self.note_internal("user output during check mode");
                    FrameAction::None
                } else {
                    FrameAction::Output(text)
                }
            }
            Ok(Frame::Error {
                code,
                line,
                col,
                file,
                message,
            }) => {
                if self.error.is_some() {
                    self.note_internal("second error frame");
                } else {
                    self.error = Some(self.reconstruct(code, line, col, &file, message));
                }
                FrameAction::None
            }
            Ok(Frame::Ready) => {
                if !self.mode.is_session() {
                    self.note_internal("ready frame outside session mode");
                    FrameAction::None
                } else {
                    FrameAction::Ready
                }
            }
            Ok(Frame::Done(ok)) => {
                if ok && self.error.is_some() {
                    self.note_internal("done ok after an error frame");
                }
                if !ok && self.error.is_none() {
                    self.note_internal("done error without an error frame");
                }
                self.done = Some(ok);
                FrameAction::Done(ok)
            }
        }
    }

    /// Final result once the bootstrap execution has ended.
    /// A bootstrap diagnostic or any protocol failure is
    /// TC109 and wins over a user error frame: the runtime
    /// itself failed, so its frames cannot be trusted.
    fn finish(&mut self, bootstrap: Result<(), Diagnostic>) -> Result<(), Diagnostic> {
        if let Some(detail) = self.internal.take() {
            return Err(internal_error(&detail));
        }
        if let Err(diagnostic) = bootstrap {
            return Err(internal_error(&format!(
                "bootstrap {}: {}",
                diagnostic.code, diagnostic.message
            )));
        }
        match self.done {
            Some(true) => Ok(()),
            Some(false) => Err(self
                .error
                .take()
                .unwrap_or_else(|| internal_error("done error without an error frame"))),
            None => Err(internal_error("missing done frame")),
        }
    }
}

/// Where framed output and protocol interactions go: directly
/// to the real host for run/check, or over channels to the
/// session caller (whose host changes per start/tap call).
trait DriverHost: Send {
    fn output(&mut self, text: &str);
    fn user_ask(&mut self, prompt: &str) -> Option<String>;
    fn await_event(&mut self) -> Option<SessionCommand>;
    fn ready(&mut self) {}
    fn done(&mut self, _ok: bool) {}
}

struct DirectHost<'a> {
    real: &'a mut (dyn Host + Send),
}

impl DriverHost for DirectHost<'_> {
    fn output(&mut self, text: &str) {
        self.real.print_line(text);
    }
    fn user_ask(&mut self, prompt: &str) -> Option<String> {
        self.real.ask(prompt)
    }
    fn await_event(&mut self) -> Option<SessionCommand> {
        None
    }
}

type OwnedLoader = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

enum Loader<'a> {
    Borrowed(&'a (dyn Fn(&str) -> Option<String> + Sync)),
    Owned(OwnedLoader),
}

impl Loader<'_> {
    fn load(&self, path: &str) -> Option<String> {
        match self {
            Loader::Borrowed(loader) => loader(path),
            Loader::Owned(loader) => loader(path),
        }
    }
}

/// The host the bootstrap interpreter sees while running
/// `tools/runtime.tc`. It grants nothing directly:
/// `allow_files` is false and the file root is empty, so a
/// file built-in call inside `runtime.tc` itself is denied.
/// User file access happens only through the protocol, under
/// the consent captured in the bundle.
/// Live file gate (1.13.0): consent toggles this in place,
/// so a session never restarts to apply Allow/No saves.
/// The bundle allow-files bit now means only "the program
/// declares `allow files`"; this gate is authoritative for
/// every file operation, checked at operation time.
#[derive(Clone)]
pub struct FileGate {
    pub allow_files: bool,
    pub file_root: std::path::PathBuf,
}

struct MetaHost<'a> {
    state: Arc<Mutex<DriverState>>,
    bundle: String,
    gate: Arc<Mutex<FileGate>>,
    loader: Loader<'a>,
    driver_host: Box<dyn DriverHost + 'a>,
}

impl MetaHost<'_> {
    fn supply_module(&self, path: &str) -> Option<String> {
        // `use stdlib text` resolves to `stdlib:text` (the
        // Rust loader's spelling): embedded table only, a
        // user file can never shadow the standard library.
        if let Some(name) = path.strip_prefix("stdlib:") {
            let name = name.strip_suffix(".tc").unwrap_or(name);
            return embedded_stdlib_source(name).map(|source| source.to_string());
        }
        if let Some(source) = self.loader.load(path) {
            return Some(source);
        }
        // Spelling variant `stdlib/text[.tc]`: the caller's
        // loader had first refusal above, so a real user file
        // at that path still wins; only then the embedded
        // table answers.
        if let Some(name) = path.strip_prefix("stdlib/") {
            let name = name.strip_suffix(".tc").unwrap_or(name);
            return embedded_stdlib_source(name).map(|source| source.to_string());
        }
        None
    }

    /// One sandboxed file operation for the user program,
    /// with the consent from the bundle, the real host's file
    /// root, the user size caps, and the exact failure
    /// wording the Rust built-ins produced.
    fn file_answer(&self, request: &HostRequest) -> String {
        let (path, text) = match request {
            HostRequest::FileRead(path) | HostRequest::FileExists(path) => (path, None),
            HostRequest::FileWrite(path, text) | HostRequest::FileAppend(path, text) => {
                (path, Some(text.as_str()))
            }
            _ => unreachable!("file_answer for non-file request"),
        };
        let exists = matches!(request, HostRequest::FileExists(_));
        let gate = self
            .gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if !gate.allow_files {
            if exists {
                return "bool\nfalse".to_string();
            }
            return failure_answer(
                "files are not allowed — add `allow files` at the top of the program and agree when asked",
            );
        }
        let Some(resolved) = sandbox_path(&gate.file_root, path) else {
            if exists {
                return "bool\nfalse".to_string();
            }
            return failure_answer(
                "files must stay in this program's folder — use a plain file name, with no links out",
            );
        };
        match request {
            HostRequest::FileExists(_) => {
                let found = std::fs::metadata(&resolved)
                    .map(|meta| meta.is_file())
                    .unwrap_or(false);
                format!("bool\n{found}")
            }
            HostRequest::FileRead(_) => {
                use std::io::Read;
                let opened = std::fs::File::open(&resolved).and_then(|file| {
                    if file.metadata().map(|meta| meta.len()).unwrap_or(0) > MAX_TEXT_BYTES as u64 {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "too large",
                        ));
                    }
                    let mut bytes = Vec::new();
                    file.take((MAX_TEXT_BYTES + 1) as u64)
                        .read_to_end(&mut bytes)?;
                    String::from_utf8(bytes).map_err(|_| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "not text")
                    })
                });
                match opened {
                    Ok(text) if text.len() > MAX_TEXT_BYTES => {
                        failure_answer("that file is too large to read into memory")
                    }
                    Ok(text) => ok_answer(&text),
                    Err(error) if error.to_string() == "too large" => {
                        failure_answer("that file is too large to read into memory")
                    }
                    Err(error) => failure_answer(&format!("could not read `{path}`: {error}")),
                }
            }
            HostRequest::FileWrite(_, _) | HostRequest::FileAppend(_, _) => {
                let text = text.expect("write/append carries text");
                if text.len() > MAX_TEXT_BYTES {
                    // The Rust built-in raised TC108 here, so
                    // `runtime.tc` must pre-empt this with that
                    // diagnostic; the failure answer is only a
                    // backstop and carries the exact TC108
                    // wording at user caps.
                    return failure_answer(&memory_limit_message("text", Limits::BOOTSTRAP));
                }
                if matches!(request, HostRequest::FileAppend(_, _)) {
                    let existing = std::fs::metadata(&resolved)
                        .map(|meta| meta.len())
                        .unwrap_or(0);
                    if existing.saturating_add(text.len() as u64) > MAX_TEXT_BYTES as u64 {
                        return failure_answer("that file would grow too large");
                    }
                }
                // Windows sharing violation (raw OS error
                // 32) / PermissionDenied on a just-written
                // save file is transient (indexer/antivirus):
                // retry briefly, other errors immediate.
                let mut attempt = 0;
                let result = loop {
                    let result = if matches!(request, HostRequest::FileWrite(_, _)) {
                        std::fs::write(&resolved, text)
                    } else {
                        use std::io::Write;
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&resolved)
                            .and_then(|mut file| file.write_all(text.as_bytes()))
                    };
                    match result {
                        Err(error)
                            if attempt < 5
                                && (error.kind() == std::io::ErrorKind::PermissionDenied
                                    || error.raw_os_error() == Some(32)) =>
                        {
                            attempt += 1;
                            std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
                        }
                        result => break result,
                    }
                };
                match result {
                    Ok(()) => ok_answer("saved"),
                    Err(error) => failure_answer(&format!("could not save `{path}`: {error}")),
                }
            }
            _ => unreachable!("file_answer for non-file request"),
        }
    }
}

impl Host for MetaHost<'_> {
    fn print_line(&mut self, text: &str) {
        let action = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .handle_frame(text);
        match action {
            FrameAction::None => {}
            FrameAction::Output(text) => self.driver_host.output(&text),
            FrameAction::Ready => self.driver_host.ready(),
            FrameAction::Done(ok) => self.driver_host.done(ok),
        }
    }

    fn ask(&mut self, prompt: &str) -> Option<String> {
        let request = parse_host_request(prompt);
        // Sequencing checks under the lock; the work itself
        // (loader, real host, files, channels) outside it.
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.internal.is_some() {
                return None;
            }
            match &request {
                None => {
                    state.note_internal("non-protocol ask from the TangoCode runtime");
                    return None;
                }
                Some(HostRequest::Bundle) => {
                    if state.bundle_sent {
                        state.note_internal("second bundle request");
                        return None;
                    }
                    state.bundle_sent = true;
                    return Some(self.bundle.clone());
                }
                Some(_) if !state.bundle_sent => {
                    state.note_internal("protocol ask before the bundle was requested");
                    return None;
                }
                Some(_) if state.done.is_some() => {
                    state.note_internal("protocol ask after the done frame");
                    return None;
                }
                Some(HostRequest::AwaitEvent) if !state.mode.is_session() => {
                    state.note_internal("await-event outside session mode");
                    return None;
                }
                Some(HostRequest::UserAsk(_))
                | Some(HostRequest::FileRead(_))
                | Some(HostRequest::FileExists(_))
                | Some(HostRequest::FileWrite(_, _))
                | Some(HostRequest::FileAppend(_, _))
                    if state.mode == Mode::Check =>
                {
                    state.note_internal("program interaction during check mode");
                    return None;
                }
                Some(_) => {}
            }
        }
        match request.expect("checked above") {
            HostRequest::Bundle => unreachable!("bundle answered above"),
            HostRequest::Module(path) => match self.supply_module(&path) {
                Some(source) if source.len() > Limits::DRIVER.text_bytes => {
                    self.state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .note_internal("module source too large for the driver protocol");
                    None
                }
                Some(source) => {
                    self.state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .supplied
                        .insert(path, source.clone());
                    Some(ok_answer(&source))
                }
                None => Some("missing".to_string()),
            },
            HostRequest::UserAsk(prompt) => match self.driver_host.user_ask(&prompt) {
                // `runtime.tc` enforces the user answer cap
                // (failure "that answer is too large") on the
                // text it receives; the host forwards answers
                // up to the scaled meta text cap, which the
                // bounded stdin host can never reach.
                Some(answer) if answer.len() > Limits::DRIVER.text_bytes => {
                    self.state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .note_internal("user answer too large for the driver protocol");
                    None
                }
                Some(answer) => Some(ok_answer(&answer)),
                None => Some("ended".to_string()),
            },
            request @ (HostRequest::FileRead(_)
            | HostRequest::FileExists(_)
            | HostRequest::FileWrite(_, _)
            | HostRequest::FileAppend(_, _)) => Some(self.file_answer(&request)),
            HostRequest::AwaitEvent => match self.driver_host.await_event() {
                Some(SessionCommand::Tap(label)) => {
                    Some(format!("tap\n{}\n{}", label.chars().count(), label))
                }
                Some(SessionCommand::Stop) => Some("stop".to_string()),
                None => {
                    self.state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .note_internal("await-event with no session channel");
                    None
                }
            },
        }
    }

    fn allow_files(&self) -> bool {
        false
    }

    fn file_root(&self) -> std::path::PathBuf {
        // Nonexistent/empty: the meta execution itself has no
        // file access at all (see the struct comment).
        std::path::PathBuf::new()
    }
}

/// Parsed `tools/runtime.tc`, cached: parsing and checking
/// ~7k lines on every `tango run`, scratchpad line and
/// benchmark iteration would tax exactly the paths the
/// switch-over makes meta already. The cached program is
/// only ever executed, never mutated (`execute_with_limits`
/// clones function definitions out of it as before).
fn runtime_program() -> Result<&'static Program, Diagnostic> {
    static PROGRAM: OnceLock<Result<Program, Diagnostic>> = OnceLock::new();
    PROGRAM
        .get_or_init(|| {
            let program = load_program(RUNTIME_TOOL, &|_| None)?;
            tango_semantics::check(&program)?;
            Ok(program)
        })
        .as_ref()
        .map_err(|diagnostic| diagnostic.clone())
}

/// True when the program declares `allow files` on its own
/// line (mirrors declares_allow_files in tools/runtime.tc).
fn declares_allow_files(source: &str) -> bool {
    source.lines().any(|line| line.trim() == "allow files")
}

/// Parse+check the embedded runtime now, on a background
/// thread, so app startup overlaps it with the loading page
/// instead of paying it inside the first session start.
/// Idempotent: the OnceLock cache does the work once.
pub fn prewarm() {
    let _ = std::thread::Builder::new()
        .name("tango-prewarm".to_string())
        .spawn(|| {
            let _ = runtime_program();
        });
}

/// Which runtime source a driver execution runs: the embedded
/// tool in production, a fake protocol program in driver
/// unit tests (so session/channel/watchdog logic is tested
/// without depending on `tools/runtime.tc`).
#[derive(Clone)]
enum RuntimeSource {
    Embedded,
    #[cfg(test)]
    Fake(Arc<str>),
}

impl RuntimeSource {
    fn program(&self) -> Result<std::borrow::Cow<'_, Program>, Diagnostic> {
        match self {
            RuntimeSource::Embedded => runtime_program().map(std::borrow::Cow::Borrowed),
            #[cfg(test)]
            RuntimeSource::Fake(source) => {
                let program = load_program(source, &|_| None)?;
                tango_semantics::check(&program)?;
                Ok(std::borrow::Cow::Owned(program))
            }
        }
    }
}

/// Run one driver execution to completion (check/run modes)
/// on a big-stack thread. The main path is empty: module
/// paths resolve relative to the main file exactly as the
/// Rust loader resolved them (main directory ""), and the
/// caller's loader owns joining them to a real folder.
fn drive(
    mode: Mode,
    source: &str,
    host: &mut (dyn Host + Send),
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
    deterministic: bool,
    runtime: &RuntimeSource,
) -> Result<(), Diagnostic> {
    let gate = Arc::new(Mutex::new(FileGate {
        allow_files: host.allow_files(),
        file_root: host.file_root(),
    }));
    let state = Arc::new(Mutex::new(DriverState::new(mode, "", source)));
    let bundle = bundle(
        mode,
        deterministic,
        declares_allow_files(source),
        "",
        source,
    );
    if bundle.len() > Limits::DRIVER.text_bytes {
        return Err(internal_error(
            "program source too large for the driver bundle",
        ));
    }
    let bootstrap = std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(DRIVER_STACK_BYTES)
            .spawn_scoped(scope, || {
                let program = runtime.program()?;
                let mut meta_host = MetaHost {
                    state: state.clone(),
                    bundle,
                    gate,
                    loader: Loader::Borrowed(loader),
                    driver_host: Box::new(DirectHost { real: host }),
                };
                execute_with_limits(&program, &mut meta_host, Limits::DRIVER, deterministic)
            })
            .map_err(|_| internal_error("could not start the driver thread"))?;
        handle
            .join()
            .map_err(|_| internal_error("the driver thread panicked"))?
    });
    let result = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .finish(bootstrap);
    result
}

pub(crate) fn check(
    source: &str,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<(), Diagnostic> {
    // Check mode produces no user output and asks no user
    // questions (the driver treats either as internal), so
    // the real host is never actually called.
    struct NullHost;
    impl Host for NullHost {
        fn print_line(&mut self, _text: &str) {}
    }
    let mut host = NullHost;
    drive(
        Mode::Check,
        source,
        &mut host,
        loader,
        false,
        &RuntimeSource::Embedded,
    )
}

/// Normalise snapshot line endings to LF (1.15.1 Windows
/// CI): a Windows checkout can turn the shipped LF snapshot
/// into CRLF, which breaks the header lines and every
/// length prefix, so the drift comparison failed and the
/// shell session never started. Only CRLF pairs fold; a
/// lone CR inside the AST payload is data and stays.
pub(crate) fn normalize_snapshot_line_endings(snapshot: &str) -> String {
    snapshot.replace("\r\n", "\n")
}

/// Load+check `source` and return its checked AST snapshot
/// (1.14.0): the exact text `Session::start_snapshot` runs
/// without lexing/parsing/checking again. Snapshot equality
/// with a fresh call is the drift guard for shipped snapshots.
pub fn snapshot_source(
    source: &str,
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<String, Diagnostic> {
    struct CaptureHost {
        lines: Vec<String>,
    }
    impl Host for CaptureHost {
        fn print_line(&mut self, text: &str) {
            self.lines.push(text.to_string());
        }
    }
    let mut host = CaptureHost { lines: Vec::new() };
    drive(
        Mode::Snapshot,
        source,
        &mut host,
        loader,
        false,
        &RuntimeSource::Embedded,
    )?;
    match host.lines.as_slice() {
        [snapshot] if snapshot.starts_with("TANGO-SNAPSHOT-1\n") => {
            Ok(normalize_snapshot_line_endings(snapshot))
        }
        _ => Err(internal_error("snapshot mode produced no snapshot")),
    }
}

pub(crate) fn run(
    source: &str,
    host: &mut (dyn Host + Send),
    loader: &(dyn Fn(&str) -> Option<String> + Sync),
    deterministic: bool,
) -> Result<(), Diagnostic> {
    drive(
        Mode::Run,
        source,
        host,
        loader,
        deterministic,
        &RuntimeSource::Embedded,
    )
}

// ---- Session: driver thread + channels ----

enum SessionCommand {
    Tap(String),
    Stop,
}

enum SessionEvent {
    Output(String),
    Ask {
        prompt: String,
        reply: Sender<Option<String>>,
    },
    Ready,
    Done(bool),
}

struct ChannelHost {
    events: SyncSender<SessionEvent>,
    commands: Receiver<SessionCommand>,
}

impl DriverHost for ChannelHost {
    fn output(&mut self, text: &str) {
        // Bounded channel: a program printing between taps
        // back-pressures here instead of buffering without
        // limit; the caller drains on the next start/tap.
        let _ = self.events.send(SessionEvent::Output(text.to_string()));
    }
    fn user_ask(&mut self, prompt: &str) -> Option<String> {
        let (reply, answer) = mpsc::channel();
        if self
            .events
            .send(SessionEvent::Ask {
                prompt: prompt.to_string(),
                reply,
            })
            .is_err()
        {
            return None;
        }
        answer.recv().ok().flatten()
    }
    fn await_event(&mut self) -> Option<SessionCommand> {
        // Caller gone (session dropped detached): stop.
        Some(self.commands.recv().unwrap_or(SessionCommand::Stop))
    }
    fn ready(&mut self) {
        let _ = self.events.send(SessionEvent::Ready);
    }
    fn done(&mut self, ok: bool) {
        let _ = self.events.send(SessionEvent::Done(ok));
    }
}

#[derive(Clone, Copy)]
struct SessionTimeouts {
    start: Duration,
    tap: Duration,
}

enum SessionState {
    Alive,
    /// Done ok: the program ended (no tap handler to call).
    /// Taps are a no-op, as they were for a program without
    /// `on_tap` before the switch-over.
    Finished,
    /// Done error: taps keep returning that diagnostic.
    Failed(Diagnostic),
    /// Watchdog or protocol failure: taps return TC109
    /// immediately; `reset` starts a fresh driver thread.
    Poisoned(String),
}

struct SessionInner {
    gate: Arc<Mutex<FileGate>>,
    progress: Arc<AtomicU64>,
    commands: Sender<SessionCommand>,
    events: Receiver<SessionEvent>,
    exit: Receiver<()>,
    join: Option<std::thread::JoinHandle<()>>,
    shared: Arc<Mutex<DriverState>>,
}

impl SessionInner {
    fn shutdown(&mut self, ack_wait: Duration) {
        let _ = self.commands.send(SessionCommand::Stop);
        if self.exit.recv_timeout(ack_wait).is_ok() {
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
        // No ack: detach. The thread exits when it next
        // touches a channel (commands/events now closing) or
        // finishes its current computation; drop must not
        // hang the shell on a stuck program.
    }
}

/// Persistent session: top-level state survives across taps,
/// inside `tools/runtime.tc` on its own driver thread. The
/// shell holds one session per app instead of re-running the
/// program per tap. `start` blocks until the program is
/// ready (or has errored/finished), `tap` sends the label
/// and blocks until ready again, `reset` is stop + fresh
/// start, and drop stops the driver thread.
///
/// File consent and root start from the host passed to
/// `start` and toggle live via `set_file_access` (1.13.0,
/// no restart); output and user
/// `ask` go to the host passed to each `start`/`tap` call.
/// Module loading is embedded stdlib only, as before: a
/// session program has no loader for sibling files.
pub struct Session {
    source: String,
    /// True when `source` is a checked AST snapshot
    /// (start_snapshot): reset re-runs the snapshot, never
    /// a re-check of source that is not held.
    snapshot: bool,
    inner: Option<SessionInner>,
    state: SessionState,
    timeouts: SessionTimeouts,
    runtime: RuntimeSource,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    pub fn start(source: &str, host: &mut (dyn Host + Send)) -> Result<Session, Diagnostic> {
        Self::start_with(
            source,
            false,
            host,
            RuntimeSource::Embedded,
            SessionTimeouts {
                start: SESSION_START_INACTIVITY,
                tap: SESSION_TAP_INACTIVITY,
            },
        )
    }

    /// Start from a checked AST snapshot (1.14.0 startup):
    /// skips lex/parse/check of the program and its stdlib,
    /// which was ~6s of the ~7.7s VM game check (stdlib
    /// game.tc alone) and most of the 11-13s phone load.
    /// Only for snapshots produced by `snapshot_source`
    /// from trusted bundled source and equality-tested
    /// against it; user programs always start from source
    /// and are checked. Malformed snapshots fail TC109.
    pub fn start_snapshot(
        snapshot: &str,
        host: &mut (dyn Host + Send),
    ) -> Result<Session, Diagnostic> {
        // Windows checkouts may hand us CRLF (1.15.1).
        let snapshot = normalize_snapshot_line_endings(snapshot);
        Self::start_with(
            &snapshot,
            true,
            host,
            RuntimeSource::Embedded,
            SessionTimeouts {
                start: SESSION_START_INACTIVITY,
                tap: SESSION_TAP_INACTIVITY,
            },
        )
    }

    fn start_with(
        source: &str,
        snapshot: bool,
        host: &mut (dyn Host + Send),
        runtime: RuntimeSource,
        timeouts: SessionTimeouts,
    ) -> Result<Session, Diagnostic> {
        if source.len() > Limits::DRIVER.text_bytes {
            return Err(internal_error(
                "program source too large for the driver bundle",
            ));
        }
        let mut session = Session {
            source: source.to_string(),
            snapshot,
            inner: Some(Self::spawn(source, snapshot, host, &runtime)),
            state: SessionState::Alive,
            timeouts,
            runtime,
        };
        let timeout = session.timeouts.start;
        match session.wait_until_ready(host, timeout) {
            Ok(()) => Ok(session),
            Err(diagnostic) => {
                // Do not leak a live driver thread for a
                // session that never started.
                if let Some(mut inner) = session.inner.take() {
                    inner.shutdown(SESSION_STOP_ACK);
                }
                Err(diagnostic)
            }
        }
    }

    fn spawn(
        source: &str,
        snapshot: bool,
        host: &mut (dyn Host + Send),
        runtime: &RuntimeSource,
    ) -> SessionInner {
        let gate = Arc::new(Mutex::new(FileGate {
            allow_files: host.allow_files(),
            file_root: host.file_root(),
        }));
        let thread_gate = gate.clone();
        let mode = if snapshot {
            Mode::SessionAst
        } else {
            Mode::Session
        };
        let state = Arc::new(Mutex::new(DriverState::new(mode, "", source)));
        let bundle = bundle(mode, false, declares_allow_files(source), "", source);
        let (command_tx, command_rx) = mpsc::channel::<SessionCommand>();
        // Bounded: see ChannelHost::output.
        let (event_tx, event_rx) = mpsc::sync_channel::<SessionEvent>(256);
        let (exit_tx, exit_rx) = mpsc::channel::<()>();
        let shared = state.clone();
        let progress = Arc::new(AtomicU64::new(0));
        let thread_progress = progress.clone();
        let runtime = runtime.clone();
        let join = std::thread::Builder::new()
            .stack_size(DRIVER_STACK_BYTES)
            .spawn(move || {
                let _progress_guard = crate::install_progress(thread_progress);
                let bootstrap = (|| {
                    let program = runtime.program()?;
                    let mut meta_host = MetaHost {
                        state: state.clone(),
                        bundle,
                        gate: thread_gate,
                        loader: Loader::Owned(Arc::new(|_| None)),
                        driver_host: Box::new(ChannelHost {
                            events: event_tx,
                            commands: command_rx,
                        }),
                    };
                    execute_with_limits(&program, &mut meta_host, Limits::DRIVER, false)
                })();
                // Record the final verdict in shared state for
                // a caller that finds the event channel closed
                // (missing done frame, bootstrap failure), then
                // signal exit. A normal done frame was already
                // delivered as an event before this.
                let mut state = state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if state.done.is_none() || state.internal.is_some() {
                    if let Err(diagnostic) = state.finish(bootstrap) {
                        state.error = Some(diagnostic);
                        state.done = Some(false);
                    }
                }
                drop(state);
                let _ = exit_tx.send(());
            })
            .ok();
        SessionInner {
            gate,
            progress,
            commands: command_tx,
            events: event_rx,
            exit: exit_rx,
            join,
            shared,
        }
    }

    /// Forward events to `host` until READY or DONE, the
    /// inactivity watchdog fires, or the driver thread ends.
    /// An error frame followed by READY fails this call but
    /// keeps the session alive; DONE ends it.
    fn wait_until_ready(
        &mut self,
        host: &mut (dyn Host + Send),
        inactivity: Duration,
    ) -> Result<(), Diagnostic> {
        let Some(inner) = self.inner.as_ref() else {
            return Err(internal_error("session has no driver thread"));
        };
        let mut last_progress_at = Instant::now();
        let mut last_progress = inner.progress.load(Ordering::Relaxed);
        loop {
            let remaining = inactivity.saturating_sub(last_progress_at.elapsed());
            match inner
                .events
                .recv_timeout(remaining.min(Duration::from_millis(250)))
            {
                Ok(SessionEvent::Output(text)) => {
                    last_progress_at = Instant::now();
                    host.print_line(&text)
                }
                Ok(SessionEvent::Ask { prompt, reply }) => {
                    // Time in the real host's ask is the user's
                    // thinking time, not inactivity: the next
                    // recv_timeout starts after this returns.
                    let answer = host.ask(&prompt);
                    let _ = reply.send(answer);
                    last_progress_at = Instant::now();
                }
                Ok(SessionEvent::Ready) => {
                    let error = inner
                        .shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .error
                        .take();
                    return match error {
                        Some(diagnostic) => Err(diagnostic),
                        None => Ok(()),
                    };
                }
                Ok(SessionEvent::Done(ok)) => {
                    let error = inner
                        .shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .error
                        .take();
                    return match (ok, error) {
                        (true, None) => {
                            self.state = SessionState::Finished;
                            Ok(())
                        }
                        (false, Some(diagnostic)) => {
                            self.state = SessionState::Failed(diagnostic.clone());
                            Err(diagnostic)
                        }
                        _ => {
                            let detail = "done frame does not match the error frame".to_string();
                            self.state = SessionState::Poisoned(detail.clone());
                            Err(internal_error(&detail))
                        }
                    };
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let progress = inner.progress.load(Ordering::Relaxed);
                    if progress != last_progress {
                        // Statements are executing: slow, not
                        // stuck (coverage/parallel contention,
                        // CI #635). Only silence with no
                        // statement progress poisons.
                        last_progress = progress;
                        last_progress_at = Instant::now();
                        continue;
                    }
                    if last_progress_at.elapsed() < inactivity {
                        continue;
                    }
                    let detail = format!(
                        "session made no progress for {}s and was stopped",
                        inactivity.as_secs()
                    );
                    self.state = SessionState::Poisoned(detail.clone());
                    return Err(internal_error(&detail));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    // Driver thread ended without READY/DONE
                    // reaching us: its final verdict is in
                    // shared state (see Session::spawn).
                    let error = inner
                        .shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .error
                        .take();
                    let diagnostic = error.unwrap_or_else(|| {
                        internal_error("session driver ended without a done frame")
                    });
                    self.state = SessionState::Poisoned(diagnostic.message.clone());
                    return Err(diagnostic);
                }
            }
        }
    }

    /// Toggle file consent/root live (1.13.0): the next file
    /// operation sees the new gate; no session restart, no
    /// second meta-circular heap. False when no driver thread.
    pub fn set_file_access(&self, allow_files: bool, file_root: std::path::PathBuf) -> bool {
        let Some(inner) = self.inner.as_ref() else {
            return false;
        };
        let mut gate = inner
            .gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        gate.allow_files = allow_files;
        gate.file_root = file_root;
        true
    }

    pub fn tap(&mut self, label: &str, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
        match &self.state {
            SessionState::Finished => return Ok(()),
            SessionState::Failed(diagnostic) => return Err(diagnostic.clone()),
            SessionState::Poisoned(detail) => return Err(internal_error(detail)),
            SessionState::Alive => {}
        }
        let sent = self
            .inner
            .as_ref()
            .map(|inner| inner.commands.send(SessionCommand::Tap(label.to_string())));
        match sent {
            Some(Ok(())) => {}
            _ => {
                let detail = "session driver is no longer running".to_string();
                self.state = SessionState::Poisoned(detail.clone());
                return Err(internal_error(&detail));
            }
        }
        let timeout = self.timeouts.tap;
        self.wait_until_ready(host, timeout)
    }

    /// Start again from scratch: fresh driver thread, program
    /// re-run. The new session must reach ready before the
    /// old one is stopped, so a failed reset keeps the old
    /// session (as before the switch-over); resetting a
    /// poisoned or finished session is the recovery path.
    pub fn reset(&mut self, host: &mut (dyn Host + Send)) -> Result<(), Diagnostic> {
        let mut fresh = Session {
            source: self.source.clone(),
            snapshot: self.snapshot,
            inner: Some(Self::spawn(
                &self.source.clone(),
                self.snapshot,
                host,
                &self.runtime,
            )),
            state: SessionState::Alive,
            timeouts: self.timeouts,
            runtime: self.runtime.clone(),
        };
        let timeout = fresh.timeouts.start;
        match fresh.wait_until_ready(host, timeout) {
            Ok(()) => {
                // Replace, then stop the old driver thread via
                // the swapped-out session's drop.
                std::mem::swap(self, &mut fresh);
                Ok(())
            }
            Err(diagnostic) => {
                if let Some(mut inner) = fresh.inner.take() {
                    inner.shutdown(SESSION_STOP_ACK);
                }
                Err(diagnostic)
            }
        }
    }

    /// True when taps can no longer run (watchdog, protocol
    /// failure, or the program ended in error) and `reset`
    /// is the way back. The shell uses this to recover on
    /// its clear key instead of telling the user to press a
    /// key that cannot work.
    pub fn is_poisoned(&self) -> bool {
        matches!(
            self.state,
            SessionState::Poisoned(_) | SessionState::Failed(_)
        )
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(mut inner) = self.inner.take() {
            let ack = match self.state {
                SessionState::Poisoned(_) => SESSION_POISONED_STOP_ACK,
                _ => SESSION_STOP_ACK,
            };
            inner.shutdown(ack);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RecordingHost;

    fn state(mode: Mode) -> Arc<Mutex<DriverState>> {
        Arc::new(Mutex::new(DriverState::new(mode, "", "show(1)\n")))
    }

    fn meta_host(
        mode: Mode,
        allow_files: bool,
        file_root: std::path::PathBuf,
        loader: Loader<'static>,
        real: RecordingHost,
    ) -> (MetaHost<'static>, Arc<Mutex<DriverState>>) {
        // Leak the real host so the MetaHost can borrow it for
        // the test's lifetime; test processes are short-lived.
        let real: &'static mut RecordingHost = Box::leak(Box::new(real));
        let shared = state(mode);
        let host = MetaHost {
            state: shared.clone(),
            bundle: bundle(mode, false, true, "", "allow files\nshow(1)\n"),
            gate: Arc::new(Mutex::new(FileGate {
                allow_files,
                file_root,
            })),
            loader,
            driver_host: Box::new(DirectHost { real }),
        };
        (host, shared)
    }

    fn begin(host: &mut MetaHost<'_>) {
        let answer = host.ask("TANGO-HOST-1\nbundle").expect("bundle answer");
        assert!(answer.starts_with("TANGO1\nmode\n"));
    }

    #[test]
    fn bundle_frames_lengths_in_characters() {
        // é is two bytes, one character: lengths must say 1.
        let text = bundle(Mode::Run, true, false, "é.tc", "show(\"é\")\n");
        assert_eq!(
            text,
            "TANGO1\nmode\nrun\ndeterministic\n1\nallow-files\n0\nmain-path\n4\né.tcsource\n10\nshow(\"é\")\n"
        );
        let check = bundle(Mode::Check, false, true, "", "");
        assert!(check.contains("mode\ncheck\n"));
        assert!(check.ends_with("source\n0\n"));
    }

    #[test]
    fn frame_parsing_is_exact() {
        match parse_frame("TANGO-OUT-1\n5\nhéllo").expect("out frame") {
            Frame::Output(text) => assert_eq!(text, "héllo"),
            _ => panic!("expected output frame"),
        }
        // Payload may contain newlines; length decides.
        match parse_frame("TANGO-OUT-1\n3\na\nb").expect("multiline out") {
            Frame::Output(text) => assert_eq!(text, "a\nb"),
            _ => panic!("expected output frame"),
        }
        assert!(parse_frame("TANGO-OUT-1\n3\nab").is_err(), "short payload");
        assert!(parse_frame("TANGO-OUT-1\n2\nabc").is_err(), "trailing text");
        assert!(parse_frame("hello").is_err(), "unframed spoof");
        assert!(parse_frame("TANGO-DONE-1\nmaybe").is_err());
        assert!(matches!(
            parse_frame("TANGO-DONE-1\nok"),
            Ok(Frame::Done(true))
        ));
        assert!(matches!(parse_frame("TANGO-READY-1"), Ok(Frame::Ready)));
        assert!(
            parse_frame("TANGO-ERROR-1\nTC999\n1\n1\n0\n0\nx").is_err(),
            "unknown code"
        );
        assert!(
            parse_frame("TANGO-ERROR-1\nTC101\n0\n1\n0\n1\nx").is_err(),
            "line zero"
        );
    }

    #[test]
    fn error_reconstruction_main_module_and_unknown() {
        let mut state = DriverState::new(Mode::Run, "", "show(1)\nshow(é + 1)\n");
        state.supplied.insert(
            "helpers.tc".to_string(),
            "public define x = 1\nshow(nope)\n".to_string(),
        );
        // Main: line 2 col 6 is the é (character column).
        let main = state.reconstruct("TC204", 2, 6, "", "bad".to_string());
        assert_eq!(main.file, None);
        assert_eq!(main.span.line_col("show(1)\nshow(é + 1)\n"), (2, 6));
        assert_eq!(main.span.end - main.span.start, "é".len(), "single caret");
        // Module: file + source carried, span in module source.
        let module = state.reconstruct("TC201", 2, 6, "helpers.tc", "unknown".to_string());
        assert_eq!(module.file.as_deref(), Some("helpers.tc"));
        assert!(module.file_source.as_deref().unwrap().contains("nope"));
        assert_eq!(
            module.span.line_col(module.file_source.as_deref().unwrap()),
            (2, 6)
        );
        // Clamped past the end, never out of bounds.
        let clamped = state.reconstruct("TC101", 99, 99, "", "x".to_string());
        assert!(clamped.span.start <= "show(1)\nshow(é + 1)\n".len());
        // Unknown file keeps its name with a safe span.
        let unknown = state.reconstruct("TC101", 3, 4, "ghost.tc", "x".to_string());
        assert_eq!(unknown.file.as_deref(), Some("ghost.tc"));
        assert_eq!(unknown.span, Span::new(0, 0));
    }

    #[test]
    fn malformed_frames_are_internal_and_suppress_output() {
        let (mut host, shared) = meta_host(
            Mode::Run,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        // Frame before bundle.
        host.print_line("TANGO-OUT-1\n2\nhi");
        assert!(shared.lock().unwrap().internal.is_some());
        // A fresh host: spoofed unframed output, then a valid
        // frame must also be suppressed.
        let (mut host, shared) = meta_host(
            Mode::Run,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        host.print_line("TANGO-OUT-1\n2\nhi");
        host.print_line("spoofed user output");
        host.print_line("TANGO-OUT-1\n3\nbye");
        host.print_line("TANGO-DONE-1\nok");
        let mut state = shared.lock().unwrap();
        assert!(state.internal.is_some());
        let result = state.finish(Ok(()));
        assert_eq!(result.expect_err("internal").code, "TC109");
    }

    #[test]
    fn done_without_error_frame_and_missing_done_are_internal() {
        let (mut host, shared) = meta_host(
            Mode::Run,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        host.print_line("TANGO-DONE-1\nerror");
        let mut state = shared.lock().unwrap();
        assert_eq!(state.finish(Ok(())).expect_err("internal").code, "TC109");
        drop(state);
        let (mut host, shared) = meta_host(
            Mode::Check,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        let mut state = shared.lock().unwrap();
        assert_eq!(
            state.finish(Ok(())).expect_err("missing done").code,
            "TC109"
        );
        // Bootstrap diagnostic wins even after done ok.
        let (mut host, shared) = meta_host(
            Mode::Run,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        host.print_line("TANGO-DONE-1\nok");
        let mut state = shared.lock().unwrap();
        let bootstrap = Err(Diagnostic::new("TC102", "meta loop", Span::new(0, 0)));
        assert_eq!(state.finish(bootstrap).expect_err("internal").code, "TC109");
    }

    #[test]
    fn protocol_asks_module_user_and_reject_non_protocol() {
        let loader: OwnedLoader =
            Arc::new(|path| (path == "helpers.tc").then(|| "public define x = 1\n".to_string()));
        let mut real = RecordingHost::default();
        real.answers.push_back("Jason".to_string());
        let (mut host, shared) = meta_host(
            Mode::Run,
            false,
            std::path::PathBuf::new(),
            Loader::Owned(loader),
            real,
        );
        begin(&mut host);
        assert_eq!(
            host.ask("TANGO-HOST-1\nmodule\n10\nhelpers.tc").as_deref(),
            Some("ok\n20\npublic define x = 1\n")
        );
        assert!(shared.lock().unwrap().supplied.contains_key("helpers.tc"));
        // Embedded stdlib answers without the loader.
        let stdlib = host
            .ask("TANGO-HOST-1\nmodule\n13\nstdlib:screen")
            .expect("stdlib");
        assert!(stdlib.starts_with("ok\n"), "{stdlib:.40}");
        assert_eq!(
            host.ask("TANGO-HOST-1\nmodule\n7\nnope.tc").as_deref(),
            Some("missing")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nuser-ask\n6\nName: ").as_deref(),
            Some("ok\n5\nJason")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nuser-ask\n6\nName: ").as_deref(),
            Some("ended")
        );
        // Non-protocol ask: internal, and everything after is refused.
        assert_eq!(host.ask("Name: "), None);
        assert!(shared.lock().unwrap().internal.is_some());
        assert_eq!(host.ask("TANGO-HOST-1\nmodule\n10\nhelpers.tc"), None);
    }

    #[test]
    fn check_mode_rejects_interaction() {
        let (mut host, shared) = meta_host(
            Mode::Check,
            true,
            std::path::PathBuf::from("."),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        assert_eq!(host.ask("TANGO-HOST-1\nuser-ask\n1\n?"), None);
        assert!(shared.lock().unwrap().internal.is_some());
    }

    #[test]
    fn file_protocol_consent_sandbox_and_exact_messages() {
        let dir = std::env::temp_dir().join(format!("tango-driver-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        // Denied consent.
        let (mut host, _shared) = meta_host(
            Mode::Run,
            false,
            dir.clone(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-read\n8\nnote.txt"),
            Some(failure_answer(
                "files are not allowed — add `allow files` at the top of the program and agree when asked"
            ))
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-exists\n8\nnote.txt")
                .as_deref(),
            Some("bool\nfalse")
        );
        // Granted: write, append, read, exists, escape, missing.
        let (mut host, _shared) = meta_host(
            Mode::Run,
            true,
            dir.clone(),
            Loader::Owned(Arc::new(|_| None)),
            RecordingHost::default(),
        );
        begin(&mut host);
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-write\n8\nnote.txt2\nhi")
                .as_deref(),
            Some("ok\n5\nsaved")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-append\n8\nnote.txt1\n!")
                .as_deref(),
            Some("ok\n5\nsaved")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-read\n8\nnote.txt").as_deref(),
            Some("ok\n3\nhi!")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-exists\n8\nnote.txt")
                .as_deref(),
            Some("bool\ntrue")
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-read\n13\n../secret.txt"),
            Some(failure_answer(
                "files must stay in this program's folder — use a plain file name, with no links out"
            ))
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-exists\n13\n../secret.txt")
                .as_deref(),
            Some("bool\nfalse")
        );
        let missing = host
            .ask("TANGO-HOST-1\nfile-read\n7\nnope.tc")
            .expect("answer");
        assert!(missing.starts_with("failure\n"), "{missing}");
        assert!(missing.contains("could not read `nope.tc`:"), "{missing}");
        // Oversized read and append-past-cap keep exact wording.
        let big = dir.join("big.txt");
        std::fs::File::create(&big)
            .unwrap()
            .set_len((MAX_TEXT_BYTES + 1) as u64)
            .unwrap();
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-read\n7\nbig.txt"),
            Some(failure_answer("that file is too large to read into memory"))
        );
        assert_eq!(
            host.ask("TANGO-HOST-1\nfile-append\n7\nbig.txt1\nx"),
            Some(failure_answer("that file would grow too large"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn driver_limits_are_scaled_and_bootstrap_limits_unchanged() {
        assert_eq!(Limits::BOOTSTRAP.fuel, 50_000_000);
        assert_eq!(Limits::BOOTSTRAP.loop_iterations, 1_000_000);
        assert_eq!(Limits::BOOTSTRAP.call_depth, 256);
        assert_eq!(Limits::BOOTSTRAP.list_items, 1_000_000);
        assert_eq!(Limits::BOOTSTRAP.text_bytes, 10_000_000);
        assert_eq!(Limits::BOOTSTRAP.heap_bytes, 256 * 1024 * 1024);
        assert_eq!(Limits::DRIVER.fuel, 50_000_000_000);
        assert_eq!(Limits::DRIVER.loop_iterations, 100_000_000);
        assert_eq!(Limits::DRIVER.call_depth, 8192);
        assert_eq!(Limits::DRIVER.list_items, 16_000_000);
        assert_eq!(Limits::DRIVER.text_bytes, 80_000_000);
        assert_eq!(Limits::DRIVER.heap_bytes, 2 * 1024 * 1024 * 1024);
        // Installing scaled caps restores the caller's caps.
        {
            let _guard = crate::install_limits(Limits::DRIVER);
            assert_eq!(crate::limits().fuel, Limits::DRIVER.fuel);
        }
        assert_eq!(crate::limits().fuel, Limits::BOOTSTRAP.fuel);
    }

    /// A fake `tools/runtime.tc` speaking the protocol, so the
    /// full driver path (bundle, module, user-ask, output,
    /// error, done) is tested without the real runtime.
    const FAKE_RUNTIME: &str = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => {
    if starts_with(bundle, "TANGO1") { show("TANGO-OUT-1\n6\nbundle") }
  }
  failure(e) => show("TANGO-ERROR-1\nTC109\n1\n1\n0\n7\nno bund")
}
match ask("TANGO-HOST-1\nmodule\n10\nhelpers.tc") {
  success(source) => show("TANGO-OUT-1\n6\nmodule")
  failure(e) => show("TANGO-OUT-1\n4\nnone")
}
match ask("TANGO-HOST-1\nuser-ask\n6\nName: ") {
  success(answer) => show("TANGO-OUT-1\n" + text(length(answer)) + "\n" + answer)
  failure(e) => show("TANGO-OUT-1\n5\nended")
}
show("TANGO-DONE-1\nok")
"#;

    #[test]
    fn drive_with_fake_runtime_forwards_output() {
        let mut host = RecordingHost::default();
        host.answers.push_back("Jason".to_string());
        let loader =
            |path: &str| (path == "helpers.tc").then(|| "public define x = 1\n".to_string());
        let runtime = RuntimeSource::Fake(Arc::from(FAKE_RUNTIME));
        let result = drive(Mode::Run, "show(1)\n", &mut host, &loader, false, &runtime);
        assert!(result.is_ok(), "{result:?}");
        // The fake shows the raw protocol answer for user-ask,
        // locking its `ok\n<len>\n<answer>` shape.
        assert_eq!(host.lines, vec!["bundle", "module", "ok\n5\nJason"]);
    }

    #[test]
    fn drive_with_fake_runtime_error_frame_becomes_diagnostic() {
        let fake = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n2\nhi")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
show("TANGO-ERROR-1\nTC104\n1\n6\n0\n19\ndivision by zero!!!")
show("TANGO-DONE-1\nerror")
"#;
        let mut host = RecordingHost::default();
        let runtime = RuntimeSource::Fake(Arc::from(fake));
        let result = drive(
            Mode::Run,
            "show(1 / 0)\n",
            &mut host,
            &|_| None,
            false,
            &runtime,
        );
        let diagnostic = result.expect_err("user error");
        assert_eq!(diagnostic.code, "TC104");
        assert_eq!(diagnostic.message, "division by zero!!!");
        assert_eq!(diagnostic.span.line_col("show(1 / 0)\n"), (1, 6));
        assert_eq!(host.lines, vec!["hi"], "output before error is kept");
    }

    const FAKE_SESSION: &str = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n5\nready")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
change taps = 0
change running = true
while running {
  show("TANGO-READY-1")
  match ask("TANGO-HOST-1\nawait-event") {
    success(event) => {
      if starts_with(event, "tap") {
        taps = taps + 1
        define label = "tap " + text(taps)
        show("TANGO-OUT-1\n" + text(length(label)) + "\n" + label)
      } else {
        show("TANGO-DONE-1\nok")
        running = false
      }
    }
    failure(e) => {
      show("TANGO-DONE-1\nok")
      running = false
    }
  }
}
"#;

    fn fake_session(host: &mut RecordingHost) -> Session {
        Session::start_with(
            "show(1)\n",
            false,
            host,
            RuntimeSource::Fake(Arc::from(FAKE_SESSION)),
            SessionTimeouts {
                start: Duration::from_secs(5),
                tap: Duration::from_secs(5),
            },
        )
        .expect("fake session starts")
    }

    #[test]
    fn session_file_gate_toggles_live_without_restart() {
        // 1.13.0: consent allow/deny in place. Same session:
        // denied write fails, toggle allow writes, toggle deny
        // fails again; undeclared program never reaches host.
        let dir = std::env::temp_dir().join(format!("tango-live-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let source = "allow files\nfunction on_tap(label: Text) -> Unit {\n  match write_file(\"note.txt\", label) {\n    success(message) => show(\"saved\")\n    failure(problem) => show(problem)\n  }\n}\nshow(\"ready\")\n";
        let mut host = RecordingHost::default();
        let mut session = Session::start(source, &mut host).expect("session starts");
        session.tap("one", &mut host).expect("denied tap");
        assert!(
            host.lines
                .last()
                .is_some_and(|l| l.contains("files are not allowed")),
            "{:?}",
            host.lines
        );
        assert!(session.set_file_access(true, dir.clone()));
        session.tap("two", &mut host).expect("allowed tap");
        assert_eq!(host.lines.last().map(String::as_str), Some("saved"));
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).expect("written"),
            "two"
        );
        assert!(session.set_file_access(false, dir.clone()));
        session.tap("three", &mut host).expect("re-denied tap");
        assert!(
            host.lines
                .last()
                .is_some_and(|l| l.contains("files are not allowed")),
            "{:?}",
            host.lines
        );
        drop(session);
        // No `allow files` declaration: gate open still denied
        // by the runtime before any host file operation.
        let undeclared = source.replacen("allow files\n", "", 1);
        let mut host = RecordingHost::default();
        let mut session = Session::start(&undeclared, &mut host).expect("session starts");
        assert!(session.set_file_access(true, dir.clone()));
        session.tap("four", &mut host).expect("undeclared tap");
        assert!(
            host.lines
                .last()
                .is_some_and(|l| l.contains("files are not allowed")),
            "{:?}",
            host.lines
        );
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Startup-cost probe (1.13.0 load cache): run with
    /// --ignored --nocapture. First session pays runtime.tc
    /// parse+check; second hits the OnceLock cache. Budget in
    /// docs/benchmarks.md; phone load unverified until Jason.
    #[test]
    #[ignore]
    fn startup_cost_probe() {
        for round in 0..3 {
            let began = std::time::Instant::now();
            let mut host = RecordingHost::default();
            let session = Session::start("show(1)\n", &mut host).expect("start");
            eprintln!(
                "startup round {round}: {:.3}s",
                began.elapsed().as_secs_f64()
            );
            drop(session);
        }
    }

    /// 1.14.0 startup snapshot: round-trip a session program
    /// (top level + on_tap + reset), and every malformed
    /// snapshot shape fails TC109 instead of running.
    #[test]
    fn snapshot_session_roundtrip_and_malformed_table() {
        // 1.16.1: CRLF/backslash literals in the program
        // (save code replace(saved, "\\r\\n", ...)) must
        // survive snapshot + CRLF checkout: atom() escapes
        // CR/backslash so payload folding cannot corrupt
        // length prefixes. Lengths: "a\\r\\nb"=4 chars,
        // "c\\\\rd"=4 chars (backslash + r, not CR).
        let source = "change count = 0\nshow(\"ready-count\")\nshow(text(length(\"a\\r\\nb\")))\nshow(text(length(\"c\\\\rd\")))\nfunction on_tap(label: Text) -> Unit {\n  count = count + 1\n  show(label + \" \" + text(count))\n}\n";
        let snapshot = snapshot_source(source, &|_| None).expect("snapshot");
        assert!(snapshot.starts_with("TANGO-SNAPSHOT-1\n"), "{snapshot:.80}");
        // Deterministic: a fresh snapshot is byte-identical.
        assert_eq!(snapshot, snapshot_source(source, &|_| None).expect("again"));
        let mut host = RecordingHost::default();
        let mut session = Session::start_snapshot(&snapshot, &mut host).expect("start");
        session.tap("go", &mut host).expect("tap");
        session.reset(&mut host).expect("reset from snapshot");
        session.tap("go", &mut host).expect("tap after reset");
        assert_eq!(
            host.lines,
            vec![
                "ready-count",
                "4",
                "4",
                "go 1",
                "ready-count",
                "4",
                "4",
                "go 1"
            ]
        );
        drop(session);
        for bad in [
            "",
            "TANGO-SNAPSHOT-1\n",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n2\nfiles\n1\n0\nast\n1\nx",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n0\nfiles\n0\nast\n1\nx",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n0\nfiles\n129\nast\n1\nx",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n0\nfiles\n1\n0\nast\n0\n",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n0\nfiles\n1\n0\nast\n1\nxy",
            "TANGO-SNAPSHOT-1\ndeclares-allow-files\n0\nfiles\n1\n3\nab",
        ] {
            let mut host = RecordingHost::default();
            let error =
                Session::start_snapshot(bad, &mut host).expect_err("malformed snapshot must fail");
            assert_eq!(error.code, "TC109", "{bad:?}");
        }
        // A source error is still a source error, not a snapshot.
        let error = snapshot_source("show(nope)\n", &|_| None).expect_err("check error");
        assert_ne!(error.code, "TC109");
    }

    /// 1.15.1 Windows CI: a CRLF checkout of a shipped
    /// snapshot must compare equal and start (the shell
    /// one_game program did not start), while a lone CR
    /// inside the payload stays data. Malformed CRLF
    /// shapes still fail TC109.
    #[test]
    fn snapshot_crlf_checkout_starts_and_compares() {
        assert_eq!(normalize_snapshot_line_endings("a\r\nb\rc\n"), "a\nb\rc\n");
        let source = "change count = 0\nshow(\"ready-count\")\nfunction on_tap(label: Text) -> Unit {\n  count = count + 1\n  show(label + \" \" + text(count))\n}\n";
        let snapshot = snapshot_source(source, &|_| None).expect("snapshot");
        let crlf = snapshot.replace('\n', "\r\n");
        assert_eq!(
            normalize_snapshot_line_endings(&crlf),
            normalize_snapshot_line_endings(&snapshot)
        );
        let mut host = RecordingHost::default();
        let mut session = Session::start_snapshot(&crlf, &mut host).expect("CRLF start");
        session.tap("go", &mut host).expect("tap");
        session.reset(&mut host).expect("reset from CRLF snapshot");
        session.tap("go", &mut host).expect("tap after reset");
        assert_eq!(
            host.lines,
            vec!["ready-count", "go 1", "ready-count", "go 1"]
        );
        drop(session);
        for bad in [
            "TANGO-SNAPSHOT-1\r\n",
            "TANGO-SNAPSHOT-1\r\ndeclares-allow-files\r\n0\r\nfiles\r\n1\r\n0\r\nast\r\n1\r\nxy",
        ] {
            let mut host = RecordingHost::default();
            let error =
                Session::start_snapshot(bad, &mut host).expect_err("malformed CRLF must fail");
            assert_eq!(error.code, "TC109", "{bad:?}");
        }
    }

    /// Shipped game snapshots must equal a fresh snapshot of
    /// the game source (drift guard) and start + tap. This
    /// pays the full check the phone no longer pays.
    #[test]
    fn bundled_game_snapshots_match_source_and_start() {
        for (name, source, shipped) in [
            (
                "wordfall",
                include_str!("../../../apps/wordfall/screen.tc"),
                include_str!("../../../apps/wordfall/screen.snapshot"),
            ),
            (
                "emberfall",
                include_str!("../../../apps/emberfall/screen.tc"),
                include_str!("../../../apps/emberfall/screen.snapshot"),
            ),
            (
                "orbitfall",
                include_str!("../../../apps/orbitfall/screen.tc"),
                include_str!("../../../apps/orbitfall/screen.snapshot"),
            ),
        ] {
            let fresh = snapshot_source(source, &|_| None).expect("fresh snapshot");
            assert_eq!(
                normalize_snapshot_line_endings(&fresh),
                normalize_snapshot_line_endings(shipped),
                "{name} snapshot drifted; regenerate"
            );
            let mut host = RecordingHost::default();
            let mut session = Session::start_snapshot(shipped, &mut host).expect("snapshot start");
            session.tap("start", &mut host).expect("start tap");
            assert!(
                host.lines.iter().any(|line| line.starts_with("draw:")),
                "{name} drew nothing: {:?}",
                host.lines
            );
            drop(session);
        }
    }

    /// Regenerate shipped snapshots after a game/stdlib
    /// change: cargo test --release -p tango-runtime
    /// regenerate_game_snapshots -- --ignored
    #[test]
    #[ignore]
    fn regenerate_game_snapshots() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for game in ["wordfall", "emberfall", "orbitfall"] {
            let source =
                std::fs::read_to_string(root.join(format!("apps/{game}/screen.tc"))).unwrap();
            let snapshot = snapshot_source(&source, &|_| None).expect("snapshot");
            std::fs::write(
                root.join(format!("apps/{game}/screen.snapshot")),
                normalize_snapshot_line_endings(&snapshot),
            )
            .unwrap();
        }
    }

    /// Startup timing probe (1.14.0): game session start from
    /// source vs snapshot, VM release. --ignored --nocapture.
    #[test]
    #[ignore]
    fn game_startup_snapshot_probe() {
        for (name, source, shipped) in [
            (
                "wordfall",
                include_str!("../../../apps/wordfall/screen.tc"),
                include_str!("../../../apps/wordfall/screen.snapshot"),
            ),
            (
                "emberfall",
                include_str!("../../../apps/emberfall/screen.tc"),
                include_str!("../../../apps/emberfall/screen.snapshot"),
            ),
            (
                "orbitfall",
                include_str!("../../../apps/orbitfall/screen.tc"),
                include_str!("../../../apps/orbitfall/screen.snapshot"),
            ),
        ] {
            for (kind, text, snapshot) in [("source", source, false), ("snapshot", shipped, true)] {
                let began = std::time::Instant::now();
                let mut host = RecordingHost::default();
                let session = if snapshot {
                    Session::start_snapshot(text, &mut host)
                } else {
                    Session::start(text, &mut host)
                }
                .expect("start");
                eprintln!("{name} {kind} start: {:.3}s", began.elapsed().as_secs_f64());
                drop(session);
            }
        }
    }

    #[test]
    fn session_taps_reset_and_drop_via_channels() {
        let mut host = RecordingHost::default();
        let mut session = fake_session(&mut host);
        session.tap("7", &mut host).expect("tap 1");
        session.tap("8", &mut host).expect("tap 2");
        assert_eq!(host.lines, vec!["ready", "tap 1", "tap 2"]);
        session.reset(&mut host).expect("reset");
        session.tap("9", &mut host).expect("tap after reset");
        assert_eq!(
            host.lines,
            vec!["ready", "tap 1", "tap 2", "ready", "tap 1"]
        );
        drop(session);
    }

    #[test]
    fn session_start_watchdog_fires_instead_of_hanging() {
        // Fake runtime that never becomes ready: it asks for
        // an event before READY, so start must time out
        // instead of hanging the shell.
        let stuck = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n2\nhi")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
match ask("TANGO-HOST-1\nawait-event") {
  success(event) => show("TANGO-DONE-1\nok")
  failure(e) => show("TANGO-DONE-1\nok")
}
"#;
        let mut host = RecordingHost::default();
        let started = Session::start_with(
            "show(1)\n",
            false,
            &mut host,
            RuntimeSource::Fake(Arc::from(stuck)),
            SessionTimeouts {
                start: Duration::from_millis(200),
                tap: Duration::from_millis(200),
            },
        );
        let diagnostic = started.expect_err("watchdog fires");
        assert_eq!(diagnostic.code, "TC109");
        assert!(diagnostic.message.contains("no progress"), "{diagnostic:?}");
    }

    #[test]
    fn session_tap_watchdog_poisons_and_reset_recovers() {
        // Ready at start, then a tap that makes no progress:
        // tap times out, session is poisoned (further taps
        // fail immediately), and reset starts a fresh driver
        // thread that is ready again.
        let fake = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n5\nready")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
change running = true
while running {
  show("TANGO-READY-1")
  match ask("TANGO-HOST-1\nawait-event") {
    success(event) => {
      if starts_with(event, "tap") {
        wait(seconds(3))
      } else {
        show("TANGO-DONE-1\nok")
        running = false
      }
    }
    failure(e) => {
      show("TANGO-DONE-1\nok")
      running = false
    }
  }
}
"#;
        let mut host = RecordingHost::default();
        let mut session = Session::start_with(
            "show(1)\n",
            false,
            &mut host,
            RuntimeSource::Fake(Arc::from(fake)),
            SessionTimeouts {
                start: Duration::from_secs(5),
                tap: Duration::from_millis(200),
            },
        )
        .expect("starts");
        let diagnostic = session.tap("7", &mut host).expect_err("watchdog fires");
        assert_eq!(diagnostic.code, "TC109");
        assert!(session.is_poisoned());
        assert_eq!(
            session.tap("7", &mut host).expect_err("poisoned tap").code,
            "TC109"
        );
        session.reset(&mut host).expect("reset recovers");
        assert!(!session.is_poisoned());
    }

    #[test]
    fn session_slow_but_progressing_tap_is_not_poisoned() {
        // CI #635: coverage instrumentation + parallel tests
        // starved an Emberfall frame tap past the 10s watchdog
        // while it was still executing statements. Progress,
        // not output, is the liveness signal: a busy tap that
        // outlasts the inactivity window must complete, while
        // the wait() tap above still poisons.
        let fake = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n5\nready")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
change running = true
while running {
  show("TANGO-READY-1")
  match ask("TANGO-HOST-1\nawait-event") {
    success(event) => {
      if starts_with(event, "tap") {
        change n = 0
        while n < 3000000 {
          n = n + 1
        }
        show("TANGO-OUT-1\n4\ndone")
      } else {
        show("TANGO-DONE-1\nok")
        running = false
      }
    }
    failure(e) => {
      show("TANGO-DONE-1\nok")
      running = false
    }
  }
}
"#;
        let mut host = RecordingHost::default();
        let mut session = Session::start_with(
            "show(1)\n",
            false,
            &mut host,
            RuntimeSource::Fake(Arc::from(fake)),
            SessionTimeouts {
                start: Duration::from_secs(5),
                tap: Duration::from_millis(200),
            },
        )
        .expect("starts");
        session
            .tap("7", &mut host)
            .expect("progressing tap completes");
        assert_eq!(host.lines, vec!["ready", "done"]);
        assert!(!session.is_poisoned());
    }

    #[test]
    fn session_tap_error_keeps_session_alive() {
        // Error frame then READY: tap fails, next tap works.
        let fake = r#"
match ask("TANGO-HOST-1\nbundle") {
  success(bundle) => show("TANGO-OUT-1\n5\nready")
  failure(e) => show("TANGO-OUT-1\n2\nno")
}
change taps = 0
change running = true
while running {
  show("TANGO-READY-1")
  match ask("TANGO-HOST-1\nawait-event") {
    success(event) => {
      if starts_with(event, "tap") {
        taps = taps + 1
        if taps == 1 {
          show("TANGO-ERROR-1\nTC104\n1\n1\n0\n4\nboom")
        } else {
          show("TANGO-OUT-1\n2\nok")
        }
      } else {
        show("TANGO-DONE-1\nok")
        running = false
      }
    }
    failure(e) => {
      show("TANGO-DONE-1\nok")
      running = false
    }
  }
}
"#;
        let mut host = RecordingHost::default();
        let mut session = Session::start_with(
            "show(1)\n",
            false,
            &mut host,
            RuntimeSource::Fake(Arc::from(fake)),
            SessionTimeouts {
                start: Duration::from_secs(5),
                tap: Duration::from_secs(5),
            },
        )
        .expect("starts");
        let diagnostic = session.tap("7", &mut host).expect_err("tap error");
        assert_eq!(diagnostic.code, "TC104");
        assert!(!session.is_poisoned());
        session.tap("8", &mut host).expect("session still alive");
        assert_eq!(host.lines, vec!["ready", "ok"]);
    }
}
