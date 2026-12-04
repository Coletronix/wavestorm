//! Themes are files: one picked in the app is added, switched to and drawn with; removing it
//! falls back to Classic. (One test: the theme library is shared by the whole process.)

use wavestorm_ui::platform::{Incoming, Purpose};
use wavestorm_ui::theme::{Tokens, decor, library};
use wavestorm_ui::{WaveStormApp, script};

const NIGHT: &str = r##"{
  "format": "wavestorm-theme/1",
  "name": "Night Shift",
  "extends": "modern-dark",
  "colors": { "canvas": "#101418", "arrow": "#ffcc66", "select": "@arrow" }
}"##;

#[test]
fn an_imported_theme_is_used_and_removing_it_falls_back() {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1000.0, 700.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::Theme,
        name: "night.json".into(),
        path: None,
        bytes: NIGHT.as_bytes().to_vec(),
    });
    h.run_steps(3);
    assert_eq!(h.state().theme, "night-shift");
    assert_eq!(h.state().prefs.theme, "night-shift");
    assert!(h.state().status().contains("Night Shift"), "{}", h.state().status());
    let t = Tokens::get(&h.ctx);
    assert_eq!(t.canvas, egui::Color32::from_rgb(0x10, 0x14, 0x18));
    assert_eq!(t.select, egui::Color32::from_rgb(0xff, 0xcc, 0x66));
    assert!(t.is_dark(), "inherited from Modern Dark");
    assert_eq!(t.face, library::builtin("modern-dark").unwrap().face);

    // Scripts can switch to it by id too, and back.
    script(h.state_mut(), "theme:glass");
    h.run_steps(2);
    assert!(Tokens::get(&h.ctx).glass);
    script(h.state_mut(), "theme:night-shift");
    h.run_steps(2);
    assert_eq!(Tokens::get(&h.ctx).canvas, egui::Color32::from_rgb(0x10, 0x14, 0x18));

    // A broken file is refused with a message, and changes nothing.
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::Theme,
        name: "bad.json".into(),
        path: None,
        bytes: br#"{"format":"wavestorm-theme/1","name":"Bad","colors":{"face":"blue"}}"#.to_vec(),
    });
    h.run_steps(3);
    assert_eq!(h.state().theme, "night-shift");

    // A zip with pictures: its decor is drawn, and goes away with the theme.
    let bead = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><circle cx="6" cy="6" r="5" fill="pink"/></svg>"#;
    let theme = br#"{"format":"wavestorm-theme/1","name":"Beads","extends":"glass","decor":{
        "window":{"image":"bead.svg","slice":4},"panel":{"image":"bead.svg","slice":4},
        "button":{"image":"bead.svg","slice":4},"key":{"image":"bead.svg","slice":4},
        "backdrop":{"image":"bead.svg"},"canvas":{"image":"bead.svg","opacity":0.4},
        "ornaments":[{"image":"bead.svg","on":"window","size":20},{"image":"bead.svg","on":"canvas","at":"center","size":40}],
        "nodes":{"subcat":{"image":"bead.svg"},"pond":{"image":"bead.svg"},"link":{"image":"bead.svg"}},
        "icons":{"zoom-in":"bead.svg","help":"bead.svg"}}}"#;
    let pack = wavestorm_core::shapefile::zip_store(&[("beads.json", &theme[..]), ("bead.svg", &bead[..])]);
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::Theme,
        name: "beads.zip".into(),
        path: None,
        bytes: pack,
    });
    h.run_steps(3);
    assert_eq!(h.state().theme, "beads");
    assert!(decor::get(&h.ctx).is_some());
    for cmd in ["select:1P", "report:1P", "edit:1S"] {
        script(h.state_mut(), cmd);
        h.run_steps(3);
    }
    script(h.state_mut(), "theme:glass");
    h.run_steps(2);
    assert!(decor::get(&h.ctx).is_none(), "built-in themes draw no pictures");
    script(h.state_mut(), "theme:night-shift");
    h.run_steps(2);

    library::remove("night-shift");
    h.run_steps(3);
    assert!(h.state().status().contains("Classic"), "{}", h.state().status());
    assert_eq!(Tokens::get(&h.ctx), library::classic());
}
