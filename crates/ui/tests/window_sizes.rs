//! Narrow and short windows: the top bars keep every control inside the window without overlaps
//! (user report: some window sizes overlapped the header or hid controls), and the tool dock
//! fits across the diagram.

use egui::{Rect, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use wavestorm_ui::{WaveStormApp, script};

const SIZES: [(f32, f32); 7] =
    [(640.0, 420.0), (700.0, 420.0), (760.0, 480.0), (820.0, 520.0), (900.0, 560.0), (1100.0, 420.0), (640.0, 800.0)];

#[test]
fn top_bar_controls_never_overlap_or_leave_the_window() {
    for theme in ["classic", "glass"] {
        for (w, h) in SIZES {
            let mut harness = egui_kittest::Harness::builder()
                .with_size(vec2(w, h))
                .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
            script(harness.state_mut(), &format!("theme:{theme}"));
            harness.run();
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h));
            // Every widget in the top bar (buttons, the event box, tabs, labels, the logo).
            let top: Vec<(String, Rect)> = harness
                .query_all_by(|n| n.bounding_box().is_some())
                .map(|n| {
                    let a = n.accesskit_node();
                    (format!("{:?} {}", a.role(), a.label().unwrap_or_default()), n.rect())
                })
                .filter(|(_, r)| r.max.y <= 70.0)
                .collect();
            let at = format!("{theme} {w}x{h}");
            for name in ["Button Project", "Button Help", "ComboBox "] {
                assert!(top.iter().any(|(l, _)| l == name), "{at}: {name} missing from {top:?}");
            }
            for (l, r) in &top {
                assert!(window.contains_rect(*r), "{at}: {l} at {r:?} is outside the window");
            }
            // No button anywhere (the tool dock included) runs off the side of the window; the
            // side columns scroll up and down instead.
            for n in harness.query_all_by_role(egui::accesskit::Role::Button) {
                let r = n.rect();
                assert!(
                    r.min.x >= -0.5 && r.max.x <= w + 0.5,
                    "{at}: {:?} at {r:?} runs off the side",
                    n.accesskit_node().label()
                );
            }
            for (i, (a, ra)) in top.iter().enumerate() {
                for (b, rb) in &top[i + 1..] {
                    // A widget inside another (a tab inside the tab strip) is not an overlap.
                    if ra.expand(0.5).contains_rect(*rb) || rb.expand(0.5).contains_rect(*ra) {
                        continue;
                    }
                    let overlap = ra.intersect(*rb);
                    assert!(!(overlap.width() > 1.0 && overlap.height() > 1.0), "{at}: {a} {ra:?} overlaps {b} {rb:?}");
                }
            }
        }
    }
}
