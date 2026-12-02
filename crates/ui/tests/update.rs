//! The update popup: shown when GitHub names a newer release, never for this one or an older
//! one, and "Don't Check Again" turns the startup check off.

use egui::vec2;
use egui_kittest::kittest::Queryable;
use wavestorm_ui::{WaveStormApp, script};

type H = egui_kittest::Harness<'static, WaveStormApp>;

/// Opens the Help menu (the toolbar's Help button has the same name; the menu is leftmost).
fn open_help_menu(h: &mut H) {
    let menu = h.get_all_by_label("Help").min_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x));
    if let Some(m) = menu {
        m.click();
    }
    h.run();
}

fn harness() -> H {
    egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless())
}

#[test]
fn newer_release_shows_the_popup() {
    let mut h = harness();
    script(h.state_mut(), "update:99.0.0");
    h.run();
    assert_eq!(h.state().update.as_ref().map(|r| r.version.as_str()), Some("99.0.0"));
    h.get_by_label_contains("WAVEStorm 99.0.0 is available");
    h.get_by_label("Download it from GitHub");
    h.get_by_label("Close").click();
    h.run();
    assert!(h.state().update.is_none());
    assert!(h.state().prefs.check_updates);
}

#[test]
fn this_release_shows_nothing() {
    let mut h = harness();
    script(h.state_mut(), &format!("update:{}", env!("CARGO_PKG_VERSION")));
    h.run();
    assert!(h.state().update.is_none());
    assert!(h.query_by_label("Download it from GitHub").is_none());
}

#[test]
fn dont_check_again_turns_the_check_off() {
    let mut h = harness();
    script(h.state_mut(), "update:99.0.0");
    h.run();
    h.get_by_label("Don't Check Again").click();
    h.run();
    assert!(h.state().update.is_none());
    assert!(!h.state().prefs.check_updates);
}

#[test]
fn check_for_updates_from_the_help_menu_always_answers() {
    let mut h = harness();
    open_help_menu(&mut h);
    h.get_by_label("Check for Updates...").click();
    h.run();
    // Automated runs are offline, so the check fails, and says so.
    assert!(matches!(h.state().update_check, Some(wavestorm_ui::update::Check::Failed(_))));
    h.get_by_label("WAVEStorm could not check for a newer version.");
    h.get_by_label("See the releases page on GitHub");
    h.get_by_label("Close").click();
    h.run();
    assert!(h.state().update_check.is_none());

    // The latest version says so; a newer one gets the usual popup.
    for (tag, newer) in [(env!("CARGO_PKG_VERSION"), false), ("99.0.0", true)] {
        h.state_mut().update_check = Some(wavestorm_ui::update::Check::Checking);
        let body = format!(r#"{{"tag_name":"v{tag}"}}"#);
        h.state_mut().net.push(wavestorm_ui::net::Reply {
            fetch: wavestorm_ui::net::Fetch::LatestRelease,
            result: Ok(body.into_bytes()),
        });
        h.run();
        if newer {
            assert!(h.state().update_check.is_none());
            h.get_by_label_contains("WAVEStorm 99.0.0 is available");
        } else {
            assert_eq!(h.state().update_check, Some(wavestorm_ui::update::Check::Current));
            h.get_by_label_contains("is the latest version");
            h.get_by_label("Close").click();
            h.run();
        }
    }
}

#[test]
fn report_an_issue_shows_the_log_and_copies_it() {
    let mut h = harness();
    open_help_menu(&mut h);
    h.get_by_label("Report an Issue...").click();
    h.run();
    assert!(h.state().report_issue.is_some());
    h.get_by_label("Open Issue on GitHub");
    h.get_by_label_contains(&format!("WAVEStorm {}", env!("CARGO_PKG_VERSION")));
    h.get_by_label("Copy Log").click();
    h.run();
    h.get_by_label("Close").click();
    h.run();
    assert!(h.state().report_issue.is_none());
}
