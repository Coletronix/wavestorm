//! Importing a TR-20 deck through the file inbox opens it as a new project with its notes.

use egui::vec2;
use wavestorm_core::project::NodeType;
use wavestorm_ui::WaveStormApp;
use wavestorm_ui::platform::{Incoming, Purpose};
use wavestorm_ui::windows::Window;

/// The rainfall library is process-wide (one app per process); every app created here resets
/// it, so the tests in this file run one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

const DECK: &str = "\
JOB TR-20
TITLE    SMALL TEST JOB
 3 STRUCT       01
 8          100.0       0.0      0.0
 8          102.0      10.0    200.0
 8          104.0      60.0    400.0
 9 ENDTBL
 6 RUNOFF 1 001        1 0.5                 80.0           0.5
 6 RUNOFF 1 002       2 0.3                 70.0           0.4
 6 ADDHYD 4 003    1 2 3
 6 RESVOR 2     01 3   4
 7 INCREM 6                              0.1
 7 COMPUT 7 001    003                    0.0            4.0             1.07 2     1   1
   ENDJOB 2
";

/// NOAA Atlas 14 point estimates (public domain), trimmed to three durations.
const NOAA: &str = "Point precipitation frequency estimates (inches)
NOAA Atlas 14 Volume 10 Version 3
Data type: Precipitation depth
Project area: Northeastern States

PRECIPITATION FREQUENCY ESTIMATES
by duration for ARI (years):, 1,2,5,10,25,50,100,200,500,1000
60-min:, 0.858,1.02,1.30,1.53,1.84,2.07,2.32,2.60,3.00,3.32
24-hr:, 2.22,2.76,3.65,4.39,5.41,6.17,6.98,7.90,9.24,10.4
2-day:, 2.57,3.18,4.17,4.99,6.13,6.97,7.88,8.97,10.6,12.1
";

#[test]
fn noaa_lookup_creates_events() {
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    wavestorm_ui::script(h.state_mut(), "settings");
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::NoaaCsv,
        name: "site.csv".into(),
        path: None,
        bytes: NOAA.as_bytes().to_vec(),
    });
    h.run_steps(3);
    let app = h.state_mut();
    let lookup = app.doc().windows.iter().find_map(|w| {
        if let Window::EventLookup(s) = w { Some((s.noaa_row, s.checked.clone(), s.storm.clone())) } else { None }
    });
    let (row, checked, storm) = lookup.expect("lookup window opened with the table");
    assert_eq!(row, Some(1), "24-hr row preselected");
    assert_eq!(checked.iter().filter(|c| **c).count(), 6, "2, 5, 10, 25, 50 and 100-year");
    let picked: Vec<usize> = checked.iter().enumerate().filter(|c| *c.1).map(|c| c.0).collect();
    let table = wavestorm_core::noaa::parse_pfds_csv(NOAA).unwrap();
    app.set_events(wavestorm_core::noaa::events(&table, 1, &picked, &storm), true);
    let names: Vec<(String, f64)> =
        app.doc().project.settings.events.iter().map(|e| (e.name.clone(), e.depth)).collect();
    assert_eq!(names.first(), Some(&("2-Year".to_string(), 2.76)));
    assert_eq!(names.len(), 6);
    // The open Calculation Settings draft follows, so its OK does not undo the lookup.
    let draft = app
        .doc()
        .windows
        .iter()
        .find_map(|w| if let Window::Settings(s) = w { Some(s.draft.events.len()) } else { None });
    assert_eq!(draft, Some(6));
    h.run_steps(2);
}

#[test]
fn tr20_import_opens_a_new_project() {
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    let before = h.state().docs.len();
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::ImportTr20,
        name: "small.inp".into(),
        path: None,
        bytes: DECK.as_bytes().to_vec(),
    });
    h.run_steps(3);
    let app = h.state_mut();
    assert_eq!(app.docs.len(), before + 1);
    let doc = app.doc();
    assert_eq!(doc.project.title, "SMALL TEST JOB");
    let count = |t: NodeType| doc.project.nodes.iter().filter(|n| n.node_type() == t).count();
    assert_eq!((count(NodeType::Subcat), count(NodeType::Link), count(NodeType::Pond)), (2, 1, 1));
    // Rain table 7 is not a standard table, so the import has a note and shows the notes window.
    assert!(doc.windows.iter().any(|w| matches!(w, Window::Notes(_))));
    assert!(!doc.results.has_errors());
}

const COUNTY_TABLE: &str = "ID,State,County,Storm,1-Year,2-Year,10-Year\r\n\"1\",\"AK\",\"Aleutians East, Cold Bay AP AK_IA\",\"IA\",\"1.78\",\"2.16\",\"3.14\"\r\n2,AL,Autauga,III,3.7,4.5,6.6\r\n";

#[test]
fn county_lookup_and_library_storms_join_the_project() {
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    // A library storm imported as a file, then a county table loaded into the lookup.
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::RainLib,
        name: "Zed 3-hr.hcr".into(),
        path: None,
        bytes: b"name=Zed 3-hr\nduration=3\ndepth= 0 .1 .5 1\n".to_vec(),
    });
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::NoaaCsv,
        name: "Test-Rain.txt".into(),
        path: None,
        bytes: COUNTY_TABLE.as_bytes().to_vec(),
    });
    h.run_steps(4);
    let app = h.state_mut();
    let (source, storm, checked) = app
        .doc()
        .windows
        .iter()
        .find_map(|w| {
            if let Window::EventLookup(s) = w {
                Some((s.source.clone(), s.storm.clone(), s.checked.clone()))
            } else {
                None
            }
        })
        .expect("lookup window");
    assert_eq!(source, Some(wavestorm_ui::dialogs::lookup::Source::Table("Test-Rain".into())));
    assert_eq!(storm, "Type IA 24-hr", "the table's storm code maps to a storm");
    assert_eq!(checked, vec![true, true, true]);
    // Creating events with a library storm copies that storm into the project.
    let mut table = wavestorm_core::rainlib::parse_rain_table("Test-Rain", COUNTY_TABLE).unwrap();
    let row = table.rows.remove(0);
    let events = table.events(&row, "Zed 3-hr");
    assert_eq!(events.len(), 3);
    app.set_events(events, true);
    let doc = app.doc();
    assert!(doc.project.storms.iter().any(|s| s.name == "Zed 3-hr"));
    assert_eq!(doc.project.settings.events.first().map(|e| e.storm.as_str()), Some("Zed 3-hr"));
    h.run_steps(2);
}

/// Issue #6: tables imported while the lookup is open (it said "No lookup tables available")
/// are shown at once, not left unselected.
#[test]
fn tables_imported_into_an_open_lookup_are_shown() {
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    wavestorm_ui::script(h.state_mut(), "lookup-open");
    h.run_steps(2);
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::RainLib,
        name: "Open-Rain.txt".into(),
        path: None,
        bytes: COUNTY_TABLE.as_bytes().to_vec(),
    });
    h.run_steps(3);
    let source = h
        .state_mut()
        .doc()
        .windows
        .iter()
        .find_map(|w| if let Window::EventLookup(s) = w { Some(s.source.clone()) } else { None })
        .expect("lookup window");
    assert_eq!(source, Some(wavestorm_ui::dialogs::lookup::Source::Table("Open-Rain".into())));
}

/// Issue #6: a project opened before its storm is in the library reports "rainfall not found";
/// importing the storm file afterwards must fix the open project without reopening it.
#[test]
fn importing_a_missing_storm_fixes_the_open_project() {
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    let mut project = wavestorm_core::project::Project::default();
    project.settings.events = vec![wavestorm_core::rainfall::RainEvent::new("10-Year", "Later 3-hr", 3.0)];
    project.settings.current_event = 0;
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::OpenProject,
        name: "site.waves".into(),
        path: None,
        bytes: project.to_json().unwrap().into_bytes(),
    });
    h.run_steps(3);
    let has_595 = |app: &mut WaveStormApp| app.doc().results.messages.iter().any(|m| m.code == 595);
    assert!(has_595(h.state_mut()), "storm not in the library yet");
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::RainLib,
        name: "Later 3-hr.hcr".into(),
        path: None,
        bytes: b"name=Later 3-hr\nduration=3\ndepth= 0 .1 .5 1\n".to_vec(),
    });
    h.run_steps(3);
    let app = h.state_mut();
    assert!(app.doc().project.storms.iter().any(|s| s.name == "Later 3-hr"), "storm adopted");
    assert!(!has_595(app), "{:?}", app.doc().results.messages);
}

#[test]
fn what_an_interchange_file_does_not_bring_across_is_listed() {
    // Issue #8: a catch basin's negligible-storage setting was dropped without a word.
    let _serial = serial();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, app: &mut WaveStormApp| app.draw(ui), WaveStormApp::headless());
    h.run_steps(2);
    let header = format!("[{}{}]", "Hydr", "oCAD");
    let text = [
        header.as_str(),
        "FileUnits=English",
        "[NODE]",
        "Number=1P",
        "Type=Pond",
        "XYPos=0 0",
        "Storage=Negligible",
        "[STORAGE]",
        "[STAGE]",
        "Elev=10",
        "Area=100",
        "[STAGE]",
        "Elev=12",
        "Area=400",
    ]
    .join("\r\n");
    h.state_mut().platform.push(Incoming {
        purpose: Purpose::OpenProject,
        name: "basin.hcp".into(),
        path: None,
        bytes: text.into_bytes(),
    });
    h.run_steps(3);
    let app = h.state_mut();
    let report = app.doc().windows.iter().find_map(|w| match w {
        Window::ImportReport(r) => Some(r.lines.clone()),
        _ => None,
    });
    let lines = report.expect("the import report opens");
    assert!(lines.iter().any(|l| l.starts_with("Node 1P") && l.contains("Storage=Negligible")), "{lines:?}");
}
