//! The check for a newer release at startup (Settings > General, desktop): one request to
//! GitHub's latest-release API, and a small popup with a download link when it names a newer
//! version than this one. Failures are silent: being offline is not worth a message.

use crate::widgets;
use egui::{Align2, RichText, vec2};

/// GitHub's description of the newest published release (not drafts or pre-releases).
pub const LATEST_URL: &str = "https://api.github.com/repos/Coletronix/wavestorm/releases/latest";

/// The releases page, for when a reply names no page of its own.
pub const RELEASES_URL: &str = "https://github.com/Coletronix/wavestorm/releases/latest";

/// A newer release than this one.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// The version without a leading `v`, e.g. `0.11.0`.
    pub version: String,
    /// Its download page.
    pub url: String,
}

/// The release a latest-release reply describes, when it is newer than `ours`.
pub fn newer_release(body: &str, ours: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let tag = v.get("tag_name")?.as_str()?.trim();
    let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
    if !is_newer(&version, ours) {
        return None;
    }
    let url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or(RELEASES_URL)
        .to_string();
    Some(Release { version, url })
}

/// Whether version `theirs` (`major.minor.patch`) is later than `ours`. Anything unreadable is
/// not newer.
pub fn is_newer(theirs: &str, ours: &str) -> bool {
    fn parts(v: &str) -> Option<(u64, u64, u64)> {
        // A pre-release or build suffix ("0.11.0-rc1") is not offered.
        if v.contains(['-', '+']) {
            return None;
        }
        let mut it = v.split('.').map(|p| p.trim().parse::<u64>().ok());
        let major = it.next()??;
        let minor = it.next().flatten().unwrap_or(0);
        let patch = it.next().flatten().unwrap_or(0);
        Some((major, minor, patch))
    }
    matches!((parts(theirs), parts(ours)), (Some(t), Some(o)) if t > o)
}

/// What the popup asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    None,
    Close,
    /// Close and stop checking at startup.
    StopChecking,
}

/// The popup in the lower right corner of the window.
pub fn popup(ctx: &egui::Context, release: &Release) -> Choice {
    let mut choice = Choice::None;
    // Above the glass theme's floating dock.
    let lift = if crate::theme::Tokens::get(ctx).glass { 72.0 } else { 24.0 };
    crate::frame::Win::new("Update Available")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -lift))
        .show(ctx, |ui| {
            ui.set_max_width(320.0);
            ui.label(RichText::new(format!("WAVEStorm {} is available.", release.version)).strong());
            ui.label(format!("You have version {}.", env!("CARGO_PKG_VERSION")));
            ui.add_space(4.0);
            ui.hyperlink_to("Download it from GitHub", &release.url).on_hover_text(&release.url);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if widgets::button(ui, "Don't Check Again", 130.0)
                    .on_hover_text("Turn off the check at startup (Settings > General turns it back on)")
                    .clicked()
                {
                    choice = Choice::StopChecking;
                }
                if widgets::button(ui, "Close", 80.0).clicked() {
                    choice = Choice::Close;
                }
            });
        });
    choice
}

/// Help > Check for Updates, until the answer is a newer release (which gets [`popup`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    Checking,
    /// This is the latest release.
    Current,
    /// GitHub could not be asked; why.
    Failed(String),
}

/// What a check's reply means: a newer release, or a [`Check`] result to show.
pub fn check_reply(reply: &Result<Vec<u8>, String>, ours: &str) -> Result<Release, Check> {
    match reply {
        Ok(body) => {
            let body = String::from_utf8_lossy(body);
            match newer_release(&body, ours) {
                Some(r) => Ok(r),
                // A reply without a version is no answer.
                None if serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v.get("tag_name").and_then(|t| t.as_str().map(str::to_string)))
                    .is_some() =>
                {
                    Err(Check::Current)
                }
                None => Err(Check::Failed("GitHub's reply did not name a release.".into())),
            }
        }
        Err(e) => Err(Check::Failed(e.clone())),
    }
}

/// The result of Help > Check for Updates; false once closed.
pub fn check_popup(ctx: &egui::Context, check: &Check) -> bool {
    let mut open = true;
    crate::frame::Win::new("Check for Updates").collapsible(false).resizable(false).show(ctx, |ui| {
        ui.set_max_width(360.0);
        match check {
            Check::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Asking GitHub for the latest release...");
                });
            }
            Check::Current => {
                ui.label(
                    RichText::new(format!("WAVEStorm {} is the latest version.", env!("CARGO_PKG_VERSION"))).strong(),
                );
                if cfg!(target_arch = "wasm32") {
                    ui.label("The browser version is always the latest release.");
                }
            }
            Check::Failed(why) => {
                ui.label(RichText::new("WAVEStorm could not check for a newer version.").strong());
                ui.label(why);
                ui.add_space(4.0);
                ui.hyperlink_to("See the releases page on GitHub", RELEASES_URL).on_hover_text(RELEASES_URL);
            }
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            if widgets::button(ui, "Close", 80.0).clicked() {
                open = false;
            }
        });
    });
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_requested_check_always_has_an_answer() {
        let reply = |s: &str| Ok(s.as_bytes().to_vec());
        let newer = check_reply(&reply(r#"{"tag_name":"v99.0.0"}"#), "0.10.1");
        assert_eq!(newer.map(|r| r.version), Ok("99.0.0".to_string()));
        assert_eq!(check_reply(&reply(r#"{"tag_name":"v0.10.1"}"#), "0.10.1"), Err(Check::Current));
        assert!(matches!(check_reply(&reply(r#"{"message":"Not Found"}"#), "0.10.1"), Err(Check::Failed(_))));
        assert_eq!(check_reply(&Err("offline".into()), "0.10.1"), Err(Check::Failed("offline".into())));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.11.0", "0.10.1"));
        assert!(is_newer("0.10.2", "0.10.1"));
        assert!(is_newer("1.0", "0.10.1"));
        assert!(!is_newer("0.10.1", "0.10.1"));
        assert!(!is_newer("0.9.9", "0.10.1"));
        assert!(!is_newer("0.11.0-rc1", "0.10.1"));
        assert!(!is_newer("junk", "0.10.1"));
    }

    #[test]
    fn reads_the_latest_release() {
        let body =
            r#"{"tag_name":"v0.11.0","html_url":"https://github.com/Coletronix/wavestorm/releases/tag/v0.11.0"}"#;
        let r = newer_release(body, "0.10.1").unwrap();
        assert_eq!(r.version, "0.11.0");
        assert!(r.url.ends_with("/tag/v0.11.0"));
        assert_eq!(newer_release(body, "0.11.0"), None);
        // A page elsewhere is not linked.
        let odd = r#"{"tag_name":"v9.0.0","html_url":"https://example.com/"}"#;
        assert_eq!(newer_release(odd, "0.10.1").unwrap().url, RELEASES_URL);
        assert_eq!(newer_release("not json", "0.10.1"), None);
        assert_eq!(newer_release(r#"{"message":"Not Found"}"#, "0.10.1"), None);
    }
}
