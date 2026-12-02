//! The Events tab calculates every rainfall event in the background, showing progress, and
//! then the same table as a direct calculation. (Its own test binary: the background switch is
//! global.)

use egui::vec2;
use egui_kittest::kittest::Queryable;
use wavestorm_ui::{WaveStormApp, script};

#[test]
fn events_tab_shows_progress_then_the_results() {
    wavestorm_ui::doc::set_background(true);
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    script(h.state_mut(), "report:1P");
    script(h.state_mut(), "tab:4");
    h.step();
    h.step();
    // The first frame starts the calculation and says so.
    h.get_by_label_contains("Calculating every rainfall event");

    let expected = wavestorm_core::calc::calculate_all(&h.state_mut().doc().project);
    let start = std::time::Instant::now();
    while h.state_mut().doc().all_results.is_none() {
        assert!(start.elapsed().as_secs() < 60, "the events never finished");
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.step();
    }
    h.step();
    assert!(h.query_by_label_contains("Calculating every rainfall event").is_none());
    let got = h.state_mut().doc().all_results.clone().unwrap_or_default();
    assert_eq!(got.len(), expected.len());
    for (a, b) in got.iter().zip(&expected) {
        assert_eq!(a.event, b.event);
        for (id, r) in &b.nodes {
            assert_eq!(a.nodes.get(id).map(|x| x.outflow.q.clone()), Some(r.outflow.q.clone()));
        }
    }

    // A change starts over.
    h.state_mut().doc().changed();
    assert!(h.state_mut().doc().all_results.is_none());
    h.step();
    h.step();
    h.get_by_label_contains("Calculating every rainfall event");
}
