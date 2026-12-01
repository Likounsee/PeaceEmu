//! Lightweight opt-in CPU profiler for locating GhostEngine hot paths.
//!
//! Scopes are inclusive: a parent scope includes time spent in child scopes.
//! Do not add nested scope totals together. Profiling is disabled until
//! `Profiler::start` is called, so normal applications pay no timing cost.

use std::{
    cell::RefCell,
    collections::HashMap,
    fmt::Write as FmtWrite,
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct ScopeKey {
    label: &'static str,
    file: &'static str,
    module: &'static str,
    line: u32,
}

#[derive(Clone, Copy, Default)]
struct ScopeStats {
    calls: u64,
    total: Duration,
    max: Duration,
}

struct ProfileState {
    started: Instant,
    last_live_report: Instant,
    scopes: HashMap<ScopeKey, ScopeStats>,
}

static PROFILE_ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PROFILE_STATE: RefCell<Option<ProfileState>> = const { RefCell::new(None) };
}

/// Controls a profiling session and prints its final report when stopped.
pub struct Profiler;

/// A timed scope. Create it at the start of a function or operation block.
pub struct ProfileScope {
    key: Option<ScopeKey>,
    started: Option<Instant>,
}

impl ProfileScope {
    /// Starts timing a named operation when a profiling session is active.
    #[must_use]
    pub fn new(label: &'static str, file: &'static str, line: u32, module: &'static str) -> Self {
        let key = PROFILE_ENABLED.load(Ordering::Relaxed).then_some(ScopeKey {
            label,
            file,
            module,
            line,
        });
        Self {
            key,
            started: key.map(|_| Instant::now()),
        }
    }
}

impl Drop for ProfileScope {
    fn drop(&mut self) {
        let (Some(key), Some(started)) = (self.key, self.started) else {
            return;
        };
        let elapsed = started.elapsed();
        PROFILE_STATE.with(|state| {
            if let Some(state) = state.borrow_mut().as_mut() {
                let stats = state.scopes.entry(key).or_default();
                stats.calls += 1;
                stats.total += elapsed;
                stats.max = stats.max.max(elapsed);
            }
        });
    }
}

impl Profiler {
    /// Starts or resets the current thread's profiling session.
    pub fn start() {
        let now = Instant::now();
        PROFILE_STATE.with(|state| {
            *state.borrow_mut() = Some(ProfileState {
                started: now,
                last_live_report: now,
                scopes: HashMap::new(),
            });
        });
        PROFILE_ENABLED.store(true, Ordering::Relaxed);
        println!("\n[GHOSTENGINE PROFILER] Active — collecting operation timings.");
        println!("[GHOSTENGINE PROFILER] Close the showcase window for the full report.\n");
    }

    /// Prints a compact hotspot view approximately once per second.
    pub fn report_live_if_due() {
        let snapshot = PROFILE_STATE.with(|state| {
            let mut state = state.borrow_mut();
            let state = state.as_mut()?;
            if state.last_live_report.elapsed() < Duration::from_secs(1) {
                return None;
            }
            state.last_live_report = Instant::now();
            let mut scopes: Vec<_> = state
                .scopes
                .iter()
                .map(|(key, stats)| (*key, *stats))
                .collect();
            scopes.sort_by_key(|scope| std::cmp::Reverse(scope.1.total));
            Some((
                state.started.elapsed(),
                scopes.into_iter().take(7).collect::<Vec<_>>(),
            ))
        });
        let Some((elapsed, scopes)) = snapshot else {
            return;
        };

        println!(
            "\n[GhostEngine profiler | {:.1}s] Top cumulative CPU scopes (inclusive)",
            elapsed.as_secs_f64()
        );
        if scopes.is_empty() {
            println!("  Waiting for instrumented operations...");
        }
        for (key, stats) in scopes {
            println!(
                "  {:>8.2} ms | {:>8} calls | {:>7.3} ms avg | {} ({}:{})",
                stats.total.as_secs_f64() * 1000.0,
                stats.calls,
                if stats.calls == 0 {
                    0.0
                } else {
                    stats.total.as_secs_f64() * 1000.0 / stats.calls as f64
                },
                key.label,
                key.file,
                key.line
            );
        }
    }

    /// Stops profiling, prints a detailed summary, and writes it to a text file.
    pub fn finish() {
        let state = PROFILE_STATE.with(|state| state.borrow_mut().take());
        let Some(state) = state else {
            PROFILE_ENABLED.store(false, Ordering::Relaxed);
            return;
        };
        PROFILE_ENABLED.store(false, Ordering::Relaxed);
        let elapsed = state.started.elapsed();
        let mut scopes: Vec<_> = state.scopes.into_iter().collect();
        scopes.sort_by_key(|scope| std::cmp::Reverse(scope.1.total));

        let mut report = String::new();
        let _ = writeln!(report, "GhostEngine CPU profiling report");
        let _ = writeln!(report, "================================");
        let _ = writeln!(report, "Duration: {:.3} s", elapsed.as_secs_f64());
        let _ = writeln!(
            report,
            "Command: {}",
            std::env::args().collect::<Vec<_>>().join(" ")
        );
        let _ = writeln!(report, "Scopes: {}", scopes.len());
        let _ = writeln!(report);
        let _ = writeln!(
            report,
            "Times are inclusive: nested scopes overlap and must not be summed."
        );
        let _ = writeln!(report, "Sorted by cumulative time, largest first.");
        let _ = writeln!(report);
        let _ = writeln!(
            report,
            "{:>12} {:>12} {:>12} {:>12}  {:<34}  LOCATION",
            "TOTAL(ms)", "CALLS", "AVG(ms)", "MAX(ms)", "OPERATION"
        );
        let _ = writeln!(report, "{}", "-".repeat(132));

        for (key, stats) in &scopes {
            let total_ms = stats.total.as_secs_f64() * 1000.0;
            let avg_ms = if stats.calls == 0 {
                0.0
            } else {
                total_ms / stats.calls as f64
            };
            let max_ms = stats.max.as_secs_f64() * 1000.0;
            let _ = writeln!(
                report,
                "{:>12.3} {:>12} {:>12.5} {:>12.3}  {:<34}  {}:{} [{}]",
                total_ms, stats.calls, avg_ms, max_ms, key.label, key.file, key.line, key.module
            );
        }

        println!("\n{report}");
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let path = format!("ghostengine-profile-{stamp}.txt");
        match fs::write(&path, &report) {
            Ok(()) => println!("[GHOSTENGINE PROFILER] Full report saved to: {path}"),
            Err(error) => {
                eprintln!("[GHOSTENGINE PROFILER] Could not write report {path}: {error}")
            }
        }
    }
}

/// Instruments a function or block with its source file and line.
#[macro_export]
macro_rules! profile_scope {
    ($label:expr) => {
        $crate::profiler::ProfileScope::new($label, file!(), line!(), module_path!())
    };
}
