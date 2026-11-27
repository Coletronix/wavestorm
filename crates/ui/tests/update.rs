//! The update popup: shown when GitHub names a newer release, never for this one or an older
//! one, and "Don't Check Again" turns the startup check off.

use egui::vec2;
use egui_kittest::kittest::Queryable;
use wavestorm_ui::{WaveStormApp, script};

type H = egui_kittest::Harness<'static, WaveStormApp>;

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
