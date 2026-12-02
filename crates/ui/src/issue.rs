//! Help > Report an Issue (issue #9): opens a new GitHub issue with the version, platform and
//! the app's recent log filled in, after showing the user exactly what it will contain. Nothing
//! is sent by the app itself; the user reviews and submits the form on GitHub.

use crate::{applog, widgets};
use egui::{RichText, vec2};

/// Where new issues are opened.
pub const NEW_ISSUE_URL: &str = "https://github.com/Coletronix/wavestorm/issues/new";

/// Longest prefilled address: GitHub (and some browsers) refuse much longer ones.
const MAX_URL: usize = 7000;

/// What this copy of WAVEStorm is running on, for the report.
pub fn environment(theme: &str) -> String {
    let platform = if cfg!(target_arch = "wasm32") {
        "browser (web version)".to_string()
    } else {
        format!("{} {} (desktop)", std::env::consts::OS, std::env::consts::ARCH)
    };
    format!("WAVEStorm {}, {platform}, theme {theme}", env!("CARGO_PKG_VERSION"))
}

/// The text the report window shows and "Copy Log" copies: the environment and the whole log.
pub fn full_text(env: &str, log: &[String]) -> String {
    let mut s = format!("{env}\n\n");
    if log.is_empty() {
        s.push_str("(the log is empty)\n");
    }
    for l in log {
        s.push_str(l);
        s.push('\n');
    }
    s
}

/// The issue body: questions for the user, the environment and as much of the end of the log
/// as fits in a link.
fn body(env: &str, log: &[String], left_out: usize) -> String {
    let mut s = String::from(
        "**What happened?**\n\n\n**What did you expect to happen?**\n\n\n\
         **Steps to reproduce** (attach the project file, zipped, if you can)\n\n\n---\n",
    );
    s.push_str(env);
    s.push_str("\n\n<details><summary>App log</summary>\n\n```\n");
    if left_out > 0 {
        s.push_str(&format!(
            "({left_out} earlier lines left out to fit; Help > Report an Issue > Copy Log copies them all)\n"
        ));
    }
    for l in log {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("```\n</details>\n");
    s
}

/// The address of a new-issue form filled in with `env` and the latest lines of `log` that fit.
pub fn new_issue_url(env: &str, log: &[String]) -> String {
    let link = |n: usize| {
        let start = log.len() - n;
        format!("{NEW_ISSUE_URL}?body={}", encode(&body(env, &log[start..], start)))
    };
    // Drop the oldest lines until the address is short enough.
    let mut n = log.len();
    loop {
        let url = link(n);
        if url.len() <= MAX_URL || n == 0 {
            return url;
        }
        n -= 1;
    }
}

/// Percent-encodes `s` for a URL query value.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3 / 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The report window's state.
pub struct ReportIssue {
    env: String,
}

impl ReportIssue {
    pub fn new(theme: &str) -> Self {
        ReportIssue { env: environment(theme) }
    }
}

/// What the window asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    None,
    Close,
    /// The issue form was opened in the browser.
    Opened,
    /// The log was copied to the clipboard.
    Copied,
}

pub fn show(ctx: &egui::Context, st: &ReportIssue) -> Choice {
    let mut choice = Choice::None;
    let log = applog::lines();
    let text = full_text(&st.env, &log);
    let mut open = true;
    crate::frame::Win::new("Report an Issue")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size(vec2(620.0, 420.0))
        .show(ctx, |ui| {
            ui.label(
                "Open Issue on GitHub starts a new issue with your WAVEStorm version and the app log below \
                 filled in. Nothing is sent until you submit it there (a free GitHub account is needed), and you \
                 can edit or remove anything first. Attaching the project file helps most.",
            );
            ui.add_space(6.0);
            ui.label(RichText::new("App log").strong());
            let h = (ui.available_height() - 40.0).max(120.0);
            egui::ScrollArea::both().max_height(h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                ui.label(RichText::new(&text).monospace().size(11.0));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if widgets::button(ui, "Open Issue on GitHub", 160.0)
                    .on_hover_text("Opens GitHub's new-issue form in your web browser, filled in")
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(new_issue_url(&st.env, &log)));
                    choice = Choice::Opened;
                }
                if widgets::button(ui, "Copy Log", 90.0)
                    .on_hover_text("Copies the version and the whole log, to paste into an email or an issue")
                    .clicked()
                {
                    ui.ctx().copy_text(text.clone());
                    choice = Choice::Copied;
                }
                if widgets::button(ui, "Close", 80.0).clicked() {
                    choice = Choice::Close;
                }
            });
        });
    if !open { Choice::Close } else { choice }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_query_values() {
        assert_eq!(encode("a b&c=d\n#é"), "a%20b%26c%3Dd%0A%23%C3%A9");
        assert_eq!(encode("A-z_0.9~"), "A-z_0.9~");
    }

    #[test]
    fn link_keeps_the_latest_lines_that_fit() {
        let env = environment("Classic");
        assert!(env.starts_with(&format!("WAVEStorm {}", env!("CARGO_PKG_VERSION"))));
        let short = vec!["[0:00:01] Ready".to_string()];
        let url = new_issue_url(&env, &short);
        assert!(url.starts_with(NEW_ISSUE_URL));
        assert!(url.contains(&encode("[0:00:01] Ready")));
        assert!(!url.contains("left%20out"));

        let long: Vec<String> = (0..500).map(|i| format!("[0:00:{i:02}] status line number {i}")).collect();
        let url = new_issue_url(&env, &long);
        assert!(url.len() <= MAX_URL, "{}", url.len());
        assert!(url.contains(&encode("status line number 499\n")));
        assert!(!url.contains(&encode("status line number 0\n")));
        assert!(url.contains("left%20out"));
        // Everything is in the copied text.
        assert!(full_text(&env, &long).contains("status line number 0\n"));
    }
}
