//! The app's own log (issue #9): the last few hundred things it said or did — status-line
//! messages, error dialogs, warnings from the `log` crate — kept in memory so a problem report
//! can include them (Help > Report an Issue). Nothing is written to disk or sent anywhere; the
//! user sees the text before it leaves the app.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Lines kept; older ones are dropped.
const KEEP: usize = 300;

static LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Seconds since the app started (egui's clock, as `f64` bits), set every frame: `std::time`
/// is not available in the browser.
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// Sets the time stamped on later lines (seconds since the app started).
pub fn set_time(seconds: f64) {
    CLOCK.store(seconds.to_bits(), Ordering::Relaxed);
}

/// Adds a line, stamped with the time since the app started.
pub fn record(line: &str) {
    let t = f64::from_bits(CLOCK.load(Ordering::Relaxed));
    let t = if t.is_finite() && t >= 0.0 { t } else { 0.0 };
    // Multi-line messages stay one entry, indented.
    let text = line.trim().replace('\n', "\n           ");
    if text.is_empty() {
        return;
    }
    let mut lines = LINES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if lines.len() >= KEEP {
        lines.pop_front();
    }
    lines.push_back(format!("[{:>8}] {text}", format_time(t)));
}

/// Everything kept, oldest first.
pub fn lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().cloned().collect()
}

fn format_time(t: f64) -> String {
    let s = t as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// Collects `log` crate records (warnings and errors from anywhere, information from WAVEStorm
/// itself) into the app log, and repeats them on stderr.
struct Logger;

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn || (m.level() <= log::Level::Info && m.target().starts_with("wavestorm"))
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let line = format!("{} {}: {}", r.level(), r.target(), r.args());
            eprintln!("{line}");
            record(&line);
        }
    }

    fn flush(&self) {}
}

static LOGGER: Logger = Logger;

/// Installs the collector as the `log` logger, unless one is already installed (the browser
/// build installs its console logger first; app messages are still recorded there).
pub fn install() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_lines_with_times() {
        set_time(3725.4);
        record("  Opened a project\n  second line ");
        record("");
        let all = lines();
        let last = all.last().map(String::as_str).unwrap_or_default();
        assert!(last.starts_with("[ 1:02:05] Opened a project\n"), "{last:?}");
        assert!(!all.iter().any(|l| l.ends_with("] ")));
        for i in 0..KEEP + 5 {
            record(&format!("line {i}"));
        }
        let all = lines();
        assert_eq!(all.len(), KEEP);
        assert!(all.last().is_some_and(|l| l.ends_with(&format!("line {}", KEEP + 4))));
    }
}
