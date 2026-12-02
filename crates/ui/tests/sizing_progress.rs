//! Automatic sizing runs in the background with a progress window and Cancel, and ends with the
//! same sizes and results as sizing on the spot. (Its own test binary: the background switch is
//! global.)

use egui::vec2;
use egui_kittest::kittest::Queryable;
use wavestorm_core::geometry::Section;
use wavestorm_core::project::{NodeData, Project};
use wavestorm_ui::WaveStormApp;

type H = egui_kittest::Harness<'static, WaveStormApp>;

/// The sample project with its swale made a 12" pipe marked for sizing.
fn mark_pipe(p: &mut Project) {
    for n in &mut p.nodes {
        if let NodeData::Reach(r) = &mut n.data {
            r.section = Section::circular(1.0);
            r.auto_size = true;
        }
    }
}

fn wait_for_sizing(h: &mut H) {
    let start = std::time::Instant::now();
    while h.state_mut().doc().sizing.is_some() {
        assert!(start.elapsed().as_secs() < 60, "sizing never finished");
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.step();
    }
    h.step();
}

#[test]
fn sizing_shows_progress_then_the_same_results() {
    wavestorm_ui::doc::set_background(true);
    let mut h: H = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.step();

    let mut expected = h.state_mut().doc().project.clone();
    mark_pipe(&mut expected);
    let as_entered = expected.clone();
    let expected_results = wavestorm_core::resize::calculate(&mut expected);

    h.state_mut().doc().edit("Mark pipe", mark_pipe);
    assert!(h.state_mut().doc().sizing.is_some());
    h.step();
    h.get_by_label("Sizing Pipes and Culverts");
    h.get_by_label("Cancel");
    wait_for_sizing(&mut h);
    assert!(h.query_by_label("Sizing Pipes and Culverts").is_none());
    let doc = h.state_mut().doc();
    assert_eq!(doc.project, expected);
    assert_ne!(doc.project, as_entered, "the sample's swale should need a different size");
    assert_eq!(doc.results.messages, expected_results.messages);
    assert!(doc.dirty);

    // Cancel: the sizes stay as entered and the results say they were not checked.
    h.state_mut().doc().edit("Unsize", |p| *p = as_entered.clone());
    assert!(h.state_mut().doc().sizing.is_some());
    h.step();
    h.get_by_label("Cancel").click();
    h.step();
    h.step();
    let doc = h.state_mut().doc();
    assert!(doc.sizing.is_none());
    assert_eq!(doc.project, as_entered);
    assert!(doc.results.messages.iter().any(|m| m.code == 59 && m.text.contains("cancelled")));
}
