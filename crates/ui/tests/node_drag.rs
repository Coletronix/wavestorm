//! A dragged node stays where it was let go (user report: moving the mouse away right after
//! releasing sometimes nudged it a little further).

use egui::{Event, Modifiers, PointerButton, pos2, vec2};
use wavestorm_ui::{WaveStormApp, diagram};

#[test]
fn node_stays_where_it_was_released() {
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.state_mut().doc().project.diagram.snap_to_grid = false;
    h.run();
    let canvas = h.state().canvas_rect();
    let id = h.state_mut().doc().project.by_label("1P").map(|n| n.id).unwrap_or_default();
    let start_world = h.state_mut().doc().project.node(id).map(|n| pos2(n.pos[0] as f32, n.pos[1] as f32)).unwrap();
    let view = h.state_mut().doc().view;
    let a = diagram::to_screen(&view, canvas, start_world);
    let b = a + vec2(60.0, 40.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };

    h.input_mut().events.push(Event::PointerMoved(a));
    h.input_mut().events.push(button(a, true));
    h.step();
    for k in 1..=6 {
        h.input_mut().events.push(Event::PointerMoved(a + (b - a) * (k as f32 / 6.0)));
        h.step();
    }
    // Released at b, and the mouse already moving on within the same frame.
    h.input_mut().events.push(button(b, false));
    h.input_mut().events.push(Event::PointerMoved(b + vec2(9.0, -7.0)));
    h.step();
    h.input_mut().events.push(Event::PointerMoved(b + vec2(40.0, -30.0)));
    h.step();
    h.step();

    let doc = h.state_mut().doc();
    let end = doc.project.node(id).map(|n| pos2(n.pos[0] as f32, n.pos[1] as f32)).unwrap();
    let expected = diagram::to_world(&doc.view, canvas, b);
    assert!((end - expected).length() < 0.01, "node at {end:?}, released at {expected:?}");
    assert_eq!(doc.undo.last().map(|u| u.label.as_str()), Some("Node Move"));
}
