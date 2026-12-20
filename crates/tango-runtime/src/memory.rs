//! Aggregate live-heap budget (ADR 0032).
//!
//! Standalone on purpose: this module is not yet declared in
//! `lib.rs`, so it does not change program behaviour until the
//! parent wiring lands (exact hook in ADR 0032). It has no
//! crate dependencies, so it can be unit-tested on its own
//! with `rustc --test` before that wiring.
//!
//! Model: one budget per run (per session for the shell),
//! shared by cloning it into every task/subscription thread.
//! Retained memory is charged with [`Reservation`]; dropping
//! the reservation releases the charge, so a game frame that
//! allocates and drops each frame never accumulates, while
//! closures, task arguments and subscriptions keep their
//! charge for exactly as long as they keep the memory.
//!
//! This is a live-heap budget, not a cumulative-allocation
//! budget: the self-hosted checker allocates ~10.5 GiB in
//! total while peaking at ~64 MiB live (measured 20 Dec 2026,
//! ADR 0032), so charging every allocation would kill the
//! tools long before it protected a phone.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Total live-heap budget for one run/session: 256 MiB.
///
/// Sizing (ADR 0032): one maximum list (1,000,000 items at
/// the measured 112-byte `Value` slot) is ~107 MiB live, so
/// the aggregate must sit well above that or it would
/// silently shrink the per-value cap ADR 0026 promised.
/// The checker checking itself peaks at ~64 MiB live and the
/// front end at ~16 MiB, so 256 MiB leaves both tools room
/// while still stopping many individually-legal values
/// (e.g. three maximum lists, or 30 maximum texts) with
/// TC108 instead of an OOM kill.
pub const MAX_TOTAL_HEAP_BYTES: usize = 256 * 1024 * 1024;

/// Diagnostic code reused for aggregate exhaustion, so a
/// beginner sees one memory code, not two (ADR 0026/0032).
pub const MEMORY_LIMIT_CODE: &str = "TC108";

struct Inner {
    limit: usize,
    used: AtomicUsize,
}

/// A shareable live-heap budget. Cloning shares the same
/// counter: clone it into task and subscription threads so
/// many tasks cannot each spend a whole budget (the fuel
/// counter's known per-thread amplification, threat model).
#[derive(Clone)]
pub struct MemoryBudget {
    inner: Arc<Inner>,
}

impl MemoryBudget {
    /// The standard budget: [`MAX_TOTAL_HEAP_BYTES`].
    pub fn new() -> Self {
        Self::with_limit(MAX_TOTAL_HEAP_BYTES)
    }

    /// A budget with an explicit limit (tests, and a future
    /// host that knows the device is smaller).
    pub fn with_limit(limit: usize) -> Self {
        MemoryBudget {
            inner: Arc::new(Inner {
                limit,
                used: AtomicUsize::new(0),
            }),
        }
    }

    pub fn limit(&self) -> usize {
        self.inner.limit
    }

    /// Bytes currently reserved (retained) against the budget.
    pub fn used(&self) -> usize {
        self.inner.used.load(Ordering::SeqCst)
    }

    pub fn remaining(&self) -> usize {
        self.inner.limit.saturating_sub(self.used())
    }

    /// Reserve `bytes` of retained memory. `what` names the
    /// thing being retained ("list", "closure", "task", ...)
    /// for the plain TC108 message. The returned reservation
    /// must be kept with the retained value; dropping it
    /// releases the charge. Reserving zero bytes always
    /// succeeds and charges nothing.
    pub fn try_reserve(&self, bytes: usize, what: &str) -> Result<Reservation, BudgetExceeded> {
        self.charge(bytes, what)?;
        Ok(Reservation {
            budget: self.clone(),
            bytes,
        })
    }

    fn charge(&self, bytes: usize, what: &str) -> Result<(), BudgetExceeded> {
        // CAS loop: concurrent tasks/subscriptions can never
        // overshoot the limit between check and charge.
        let mut used = self.inner.used.load(Ordering::SeqCst);
        loop {
            let Some(next) = used.checked_add(bytes) else {
                return Err(self.exceeded(bytes, used, what));
            };
            if next > self.inner.limit {
                return Err(self.exceeded(bytes, used, what));
            }
            match self.inner.used.compare_exchange_weak(
                used,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Ok(()),
                Err(actual) => used = actual,
            }
        }
    }

    fn release(&self, bytes: usize) {
        // Saturating: a release must never wrap the counter
        // even if a future caller double-counts.
        let mut used = self.inner.used.load(Ordering::SeqCst);
        loop {
            match self.inner.used.compare_exchange_weak(
                used,
                used.saturating_sub(bytes),
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return,
                Err(actual) => used = actual,
            }
        }
    }

    fn exceeded(&self, requested: usize, used: usize, what: &str) -> BudgetExceeded {
        BudgetExceeded {
            what: what.to_string(),
            requested,
            used,
            limit: self.inner.limit,
        }
    }
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MemoryBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MemoryBudget {{ used: {}, limit: {} }}",
            self.used(),
            self.inner.limit
        )
    }
}

/// A live charge against a [`MemoryBudget`]. Keep it with the
/// retained value (closure capture, task arguments,
/// subscription, session globals); drop it when that value
/// goes away and the charge is released. Not `Clone`: a
/// copied value is new retained memory and must reserve
/// again, except where the host value itself is shared
/// (an `Arc` list alias), in which case the reservation
/// lives inside that same shared allocation.
pub struct Reservation {
    budget: MemoryBudget,
    bytes: usize,
}

impl Reservation {
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Change the charge to `new_bytes` (a retained value
    /// grew or shrank in place, e.g. session globals after a
    /// top-level assignment). Growing past the limit fails
    /// and leaves the old charge untouched, so the caller can
    /// report TC108 with the old value still accounted.
    /// Shrinking always succeeds.
    pub fn resize(&mut self, new_bytes: usize, what: &str) -> Result<(), BudgetExceeded> {
        if new_bytes > self.bytes {
            self.budget.charge(new_bytes - self.bytes, what)?;
        } else {
            self.budget.release(self.bytes - new_bytes);
        }
        self.bytes = new_bytes;
        Ok(())
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.release(self.bytes);
    }
}

impl fmt::Debug for Reservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Reservation {{ bytes: {} }}", self.bytes)
    }
}

/// The budget refused a reservation. The parent wiring maps
/// this to a `Diagnostic` with code [`MEMORY_LIMIT_CODE`]
/// and the span of the growth site; the message wording
/// lives here so every site says the same plain thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetExceeded {
    pub what: String,
    pub requested: usize,
    pub used: usize,
    pub limit: usize,
}

impl BudgetExceeded {
    pub fn code(&self) -> &'static str {
        MEMORY_LIMIT_CODE
    }
}

impl fmt::Display for BudgetExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "this program kept too much in memory at once and was stopped to protect memory — \
             the {} it just tried to keep would take it past the {} byte total limit",
            self.what, self.limit
        )
    }
}

impl std::error::Error for BudgetExceeded {}

/// Logical retained-size estimates. The caller passes the
/// host slot size (`std::mem::size_of::<Value>()`, measured
/// 112 bytes on 20 Dec 2026) so this module cannot drift
/// from the real value layout. All estimates saturate: a
/// huge estimate is refused by the budget, never wrapped
/// into a small one.
pub mod estimate {
    /// A text: its bytes plus one value slot holding it.
    pub fn text(bytes: usize, slot_bytes: usize) -> usize {
        slot_bytes.saturating_add(bytes)
    }

    /// A list: one slot per item (items' own retained
    /// payloads are charged where they were created, or by
    /// a deep estimate at the binding site).
    pub fn list(items: usize, slot_bytes: usize) -> usize {
        items.saturating_mul(slot_bytes)
    }

    /// A map: a key slot and a value slot per entry.
    pub fn map(entries: usize, slot_bytes: usize) -> usize {
        entries.saturating_mul(slot_bytes.saturating_mul(2))
    }

    /// A record: one slot per field, plus its name.
    pub fn record(fields: usize, name_bytes: usize, slot_bytes: usize) -> usize {
        fields.saturating_mul(slot_bytes).saturating_add(name_bytes)
    }

    /// A closure capture or subscription capture: one slot
    /// per captured binding, plus the captured names.
    pub fn captured(bindings: usize, name_bytes: usize, slot_bytes: usize) -> usize {
        bindings
            .saturating_mul(slot_bytes)
            .saturating_add(name_bytes)
    }

    /// Sum estimates without wrapping.
    pub fn total(parts: &[usize]) -> usize {
        parts
            .iter()
            .fold(0usize, |sum, part| sum.saturating_add(*part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Measured `size_of::<Value>()` on 20 Dec 2026; the
    // parent wiring passes the real size and asserts this.
    const SLOT: usize = 112;

    #[test]
    fn exact_limit_fits_and_one_more_byte_is_tc108() {
        let budget = MemoryBudget::with_limit(100);
        let kept = budget.try_reserve(100, "list").expect("exact fit");
        assert_eq!(budget.used(), 100);
        assert_eq!(budget.remaining(), 0);
        let err = budget.try_reserve(1, "text").unwrap_err();
        assert_eq!(err.code(), "TC108");
        assert_eq!(err.requested, 1);
        assert_eq!(err.used, 100);
        assert_eq!(err.limit, 100);
        assert!(err.to_string().contains("kept too much in memory"));
        drop(kept);
        assert_eq!(budget.used(), 0);
        // Released memory can be reserved again.
        let _again = budget.try_reserve(100, "list").expect("reuse");
    }

    #[test]
    fn many_individually_legal_values_hit_the_aggregate() {
        // The ADR 0026 gap: each text is under the 10 MB
        // per-value cap, but together they pass the total.
        let budget = MemoryBudget::new();
        let text = estimate::text(10_000_000, SLOT);
        let mut kept = Vec::new();
        loop {
            match budget.try_reserve(text, "text") {
                Ok(reservation) => kept.push(reservation),
                Err(err) => {
                    assert_eq!(err.code(), "TC108");
                    break;
                }
            }
        }
        // 26 maximum texts fit in 256 MiB; the 27th is TC108.
        assert_eq!(kept.len(), 26);
        assert!(budget.used() <= MAX_TOTAL_HEAP_BYTES);
        // One maximum list also fits the standard budget:
        // the aggregate does not shrink the per-value cap.
        drop(kept);
        let _list = budget
            .try_reserve(estimate::list(1_000_000, SLOT), "list")
            .expect("one maximum list fits");
    }

    #[test]
    fn zero_and_huge_reservations_never_wrap_or_panic() {
        let budget = MemoryBudget::with_limit(10);
        let _zero = budget.try_reserve(0, "unit").expect("zero fits");
        assert_eq!(budget.used(), 0);
        assert!(budget.try_reserve(usize::MAX, "list").is_err());
        assert_eq!(budget.used(), 0);
        assert_eq!(estimate::list(usize::MAX, SLOT), usize::MAX);
        assert_eq!(estimate::total(&[usize::MAX, 1]), usize::MAX);
    }

    #[test]
    fn resize_grow_failure_keeps_old_charge_shrink_releases() {
        let budget = MemoryBudget::with_limit(100);
        let mut globals = budget.try_reserve(60, "globals").unwrap();
        let other = budget.try_reserve(30, "list").unwrap();
        // Growing globals to 80 would total 110: refused,
        // and the old 60 charge is still exactly accounted.
        assert!(globals.resize(80, "globals").is_err());
        assert_eq!(globals.bytes(), 60);
        assert_eq!(budget.used(), 90);
        globals.resize(10, "globals").expect("shrink always works");
        assert_eq!(budget.used(), 40);
        globals.resize(70, "globals").expect("now it fits");
        assert_eq!(budget.used(), 100);
        drop(other);
        drop(globals);
        assert_eq!(budget.used(), 0);
    }

    #[test]
    fn closures_keep_their_capture_charge_until_dropped() {
        // Shape of `keep = append(keep, function ... { big })`
        // in a loop: every closure retains its capture, so
        // the aggregate grows until the list goes away.
        let budget = MemoryBudget::with_limit(10_000);
        let capture = estimate::captured(1, 3, SLOT) + 1_000;
        let mut closures = Vec::new();
        for _ in 0..8 {
            closures.push(budget.try_reserve(capture, "closure").unwrap());
        }
        assert!(budget.try_reserve(capture, "closure").is_err());
        closures.clear();
        assert_eq!(budget.used(), 0);
    }

    #[test]
    fn task_and_subscription_charges_release_on_stop_and_await() {
        // Async shape: prepared task arguments and a `when`
        // subscription capture are retained while pending;
        // awaiting/stopping drops them and frees the budget
        // for the next task, however many run in sequence.
        let budget = MemoryBudget::with_limit(1_000);
        for _ in 0..1_000 {
            let task_args = budget.try_reserve(600, "task").unwrap();
            let subscription = budget.try_reserve(300, "subscription").unwrap();
            assert!(budget.try_reserve(200, "task").is_err());
            drop(task_args); // awaited
            drop(subscription); // stopped
            assert_eq!(budget.used(), 0);
        }
    }

    #[test]
    fn game_frame_loop_allocating_and_dropping_never_accumulates() {
        // Breakout shape: retained state plus a per-frame
        // draw text that is dropped each frame. 100,000
        // frames must end with only the retained state
        // charged — a cumulative budget would fail this.
        let budget = MemoryBudget::with_limit(100_000);
        let _state = budget.try_reserve(2_000, "game state").unwrap();
        for _ in 0..100_000 {
            let _frame = budget.try_reserve(900, "draw text").unwrap();
        }
        assert_eq!(budget.used(), 2_000);
    }

    #[test]
    fn cloned_budgets_share_one_counter_across_threads() {
        // Tasks/subscriptions run on other threads with a
        // cloned budget: together they can never overshoot,
        // however they race (no per-thread amplification).
        // Threads hold their reservations at a barrier so the
        // charges are all live at once when counted.
        let budget = MemoryBudget::with_limit(1_000);
        let filled = Arc::new(std::sync::Barrier::new(17));
        let release = Arc::new(std::sync::Barrier::new(17));
        let mut handles = Vec::new();
        for _ in 0..16 {
            let shared = budget.clone();
            let filled = filled.clone();
            let release = release.clone();
            handles.push(std::thread::spawn(move || {
                let mut kept = Vec::new();
                while let Ok(reservation) = shared.try_reserve(100, "task") {
                    kept.push(reservation);
                }
                filled.wait();
                release.wait();
                kept.len()
            }));
        }
        filled.wait();
        assert_eq!(budget.used(), 1_000);
        release.wait();
        let total_kept: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
        assert_eq!(total_kept, 10);
        assert_eq!(budget.used(), 0);
    }

    #[test]
    fn estimates_match_the_measured_value_layout() {
        assert_eq!(estimate::list(1_000_000, SLOT), 112_000_000);
        assert_eq!(estimate::map(1_000_000, SLOT), 224_000_000);
        assert_eq!(estimate::text(10_000_000, SLOT), 10_000_112);
        assert_eq!(estimate::record(2, 6, SLOT), 230);
        assert_eq!(estimate::captured(3, 9, SLOT), 345);
        // A maximum map alone fits, but leaves little room:
        // the aggregate, not the per-value cap, binds first.
        let budget = MemoryBudget::new();
        let _map = budget
            .try_reserve(estimate::map(1_000_000, SLOT), "map")
            .expect("one maximum map fits");
        assert!(budget.remaining() < estimate::list(1_000_000, SLOT));
    }
}
