//! Node edit dialogs. Each edits a draft copy of the node; OK/Apply commit one undo step.

use super::lookup::{self, CnLookup};
use super::outlet::{self, DeviceEditor};
use super::{Buttons, conv_field, ok_cancel_apply, opt_field};
use crate::doc::Doc;
use crate::theme::Tokens;
use crate::widgets;
use crate::windows::WindowAction;
use egui::{RichText, Ui, vec2};
use wavestorm_core::cn::SubArea;
use wavestorm_core::geometry::{PipeShape, RatingPoint, Section, XsPoint};
use wavestorm_core::link::{LinkElevation, LinkSource, ManualHydrograph, interpolate_blanks};
use wavestorm_core::outlets::{OutletDevice, Routing};
use wavestorm_core::project::{Node, NodeData, NodeId, NodeType, Tailwater};
use wavestorm_core::storage::{CustomKind, StorageVolume, VolumeShape};
use wavestorm_core::tc::{self, PathFlow, PathLeg, TcKind, TcSegment};
use wavestorm_core::terrain;
use wavestorm_core::units::Units;

pub struct EditState {
    pub node: NodeId,
    pub draft: Node,
    pub tab: usize,
    pub sel_row: Option<usize>,
    pub cn_lookup: CnLookup,
    pub tc_edit: Option<(Option<usize>, TcSegment)>,
    pub volume_edit: Option<(Option<usize>, StorageVolume)>,
    pub device_edit: Option<DeviceEditor>,
    /// Text of the manual-hydrograph grid of a link (built when the Manual tab is first drawn).
    pub manual_grid: Option<ManualGrid>,
    /// Device-type chooser open: the outlet number the new device will take.
    pub device_pick: Option<usize>,
    pub chamber: Option<super::chamber::ChamberWizard>,
    /// Text of the Area grid while editing (area, CN, description).
    pub area_rows: Vec<Vec<String>>,
    pub add_kind: usize,
    /// The Tc flow-path dialog: a drawn path being divided into Tc segments.
    pub tc_path: Option<TcPathState>,
}

/// A Tc flow path drawn on the diagram, split into legs at the clicked points. Each leg gets a
/// flow type and optionally a slope; consecutive legs of one type and slope become one Tc
/// segment (`tc::segments_from_path`), and only segment ends are lettered.
pub struct TcPathState {
    /// The path as drawn (diagram units, upstream end first, repeated points removed).
    pub drawn: Vec<[f64; 2]>,
    /// Feet per diagram unit used for the lengths.
    pub fpu: f64,
    /// The path's points after the sheet-flow limit (which may add one).
    pub points: Vec<[f64; 2]>,
    /// Legs; leg `i` runs from point `i` to `i + 1`.
    pub legs: Vec<PathLeg>,
    pub limit_sheet: bool,
    /// Sheet flow longer than this (ft) continues as shallow concentrated flow.
    pub sheet_limit: f64,
    /// Replace the subcatchment's Tc segments (otherwise the new ones are added after them).
    pub replace: bool,
    /// The background has a calibrated scale (otherwise 1 diagram unit = 1 ft).
    pub calibrated: bool,
    /// The project's ground elevations, when it has them and the background is placed.
    pub surface: Option<terrain::Surface>,
    /// Ground elevation (ft) at each of `points`.
    pub elev: Vec<Option<f64>>,
    /// What taking the slopes from the ground did (or why it could not).
    pub ground_note: String,
}

impl TcPathState {
    /// Legs of `points` measured with the background scale `feet_per_unit` (repeated points are
    /// dropped so leg `i` runs from point `i` to `i + 1`). Legs covered by one of `existing`'s
    /// path segments keep its flow type; otherwise the first leg starts as sheet flow and the
    /// rest as shallow concentrated flow. With ground elevations (`surface`) the slopes are
    /// taken from the ground unless `existing` gives them.
    pub fn new(
        points: Vec<[f64; 2]>,
        feet_per_unit: Option<f64>,
        existing: &[TcSegment],
        surface: Option<terrain::Surface>,
    ) -> Self {
        let fpu = feet_per_unit.filter(|f| f.is_finite() && *f > 0.0);
        let mut drawn: Vec<[f64; 2]> = Vec::with_capacity(points.len());
        for p in points {
            if drawn.last().is_none_or(|l: &[f64; 2]| (p[0] - l[0]).hypot(p[1] - l[1]) > 1e-9) {
                drawn.push(p);
            }
        }
        let mut st = TcPathState {
            drawn,
            fpu: fpu.unwrap_or(1.0),
            points: Vec::new(),
            legs: Vec::new(),
            limit_sheet: true,
            sheet_limit: tc::SHEET_LIMIT_FT,
            replace: true,
            calibrated: fpu.is_some(),
            surface,
            elev: Vec::new(),
            ground_note: String::new(),
        };
        st.reset(existing);
        st
    }

    /// Sets the slopes from the ground elevations: each segment's fall over its length
    /// (`terrain::path_slopes`). Says what it did in `ground_note`.
    pub fn slopes_from_ground(&mut self) {
        let mut legs = self.legs.clone();
        let breaks = |legs: &[PathLeg]| tc::path_breaks(&tc::path_runs(legs));
        self.ground_note = match terrain::path_slopes(&mut legs, &self.elev) {
            None => "Part of the path is outside the downloaded elevations: enter the slopes.".into(),
            Some(flat) => {
                let b = breaks(&legs);
                let letter = |p: usize| tc::point_label(b.iter().position(|x| *x == p).unwrap_or(0));
                self.legs = legs;
                let mut note = "Slopes from the ground (fall over length of each segment).".to_string();
                if !flat.is_empty() {
                    let names: Vec<String> =
                        flat.iter().map(|[a, b]| format!("{} to {}", letter(*a), letter(*b))).collect();
                    note.push_str(&format!(
                        " The ground is flat or rises along {}: slope set to {}; check it.",
                        names.join(", "),
                        terrain::MIN_SLOPE
                    ));
                }
                note
            }
        };
    }

    /// Recomputes the points and legs from the drawn path: flow types (and, on a segment's first
    /// leg, its slope) from `existing`'s path segments where they cover a leg, else sheet flow
    /// first and shallow flow after with no slope; then the sheet-flow limit. Called when the
    /// path is opened and when the limit settings change.
    pub fn reset(&mut self, existing: &[TcSegment]) {
        self.points = self.drawn.clone();
        self.legs = self
            .drawn
            .windows(2)
            .enumerate()
            .map(|(i, w)| {
                let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) * self.fpu;
                let seg = existing.iter().find(|s| s.path.is_some_and(|[a, b]| a <= i && i < b));
                let flow = seg.and_then(|s| tc::path_flow_of(&s.kind)).unwrap_or(if i == 0 {
                    PathFlow::Sheet
                } else {
                    PathFlow::Shallow
                });
                let slope = seg.filter(|s| s.path.is_some_and(|[a, _]| a == i)).and_then(|s| s.kind.slope());
                PathLeg { length: len, flow, slope }
            })
            .collect();
        if self.limit_sheet {
            tc::limit_sheet_flow(&mut self.points, &mut self.legs, self.sheet_limit);
        }
        self.elev = match &self.surface {
            Some(s) => self.points.iter().map(|p| s.at(*p)).collect(),
            None => Vec::new(),
        };
        self.ground_note.clear();
        if self.surface.is_some() && self.legs.iter().all(|l| l.slope.is_none()) {
            self.slopes_from_ground();
        }
    }

    /// The path's segments as currently divided.
    pub fn runs(&self) -> Vec<tc::PathRun> {
        tc::path_runs(&self.resolved().1)
    }

    /// The path points and legs to store, with the sheet-flow limit applied to the chosen types
    /// (normally already satisfied; a leg changed to sheet flow may be divided).
    pub fn resolved(&self) -> (Vec<[f64; 2]>, Vec<PathLeg>) {
        let (mut points, mut legs) = (self.points.clone(), self.legs.clone());
        if self.limit_sheet {
            tc::limit_sheet_flow(&mut points, &mut legs, self.sheet_limit);
        }
        (points, legs)
    }

    /// The Tc segments this division gives, taking slope and cover from `template`.
    pub fn segments(&self, template: &[TcSegment]) -> Vec<TcSegment> {
        tc::segments_from_path(&self.resolved().1, template)
    }

    /// Writes the segments and the lettered path into subcatchment `node` (the dialog's OK).
    pub fn apply(&self, node: &mut Node) {
        let NodeData::Subcat(sc) = &mut node.data else { return };
        let segs = self.segments(&sc.tc);
        if self.replace {
            sc.tc = segs;
        } else {
            // Kept segments no longer refer to a path (only one path is stored).
            for s in &mut sc.tc {
                s.path = None;
            }
            sc.tc.extend(segs);
        }
        let (points, legs) = self.resolved();
        node.tc_path = Some(points);
        node.tc_path_breaks = tc::path_breaks(&tc::path_runs(&legs));
    }
}

/// Removes a subcatchment's drawn flow path once none of its Tc segments was measured from it
/// (after segments are deleted), so the path disappears from the diagram too.
pub fn drop_orphan_path(node: &mut Node) {
    if let NodeData::Subcat(sc) = &node.data
        && !sc.tc.iter().any(|s| s.path.is_some())
    {
        node.tc_path = None;
        node.tc_path_breaks.clear();
    }
}

/// Editable text of a link's time x event flow grid (flows in display units, blanks allowed).
#[derive(Debug, Clone, Default)]
pub struct ManualGrid {
    pub multi: bool,
    pub names: Vec<String>,
    pub cols: Vec<Vec<String>>,
}

impl ManualGrid {
    fn fmt(q: f64, u: &Units) -> String {
        format!("{:.2}", u.flow(q))
    }

    pub fn from_manual(m: &ManualHydrograph, events: &[String], u: &Units) -> Self {
        let multi = !m.per_event.is_empty();
        if multi {
            let names: Vec<String> = events.to_vec();
            let cols = names.iter().map(|n| m.series_for(n).iter().map(|q| Self::fmt(*q, u)).collect()).collect();
            ManualGrid { multi, names, cols }
        } else {
            ManualGrid {
                multi,
                names: vec![String::new()],
                cols: vec![m.flows.iter().map(|q| Self::fmt(*q, u)).collect()],
            }
        }
    }

    pub fn rows(&self) -> usize {
        self.cols.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Switches between one column and one column per event.
    pub fn set_multi(&mut self, on: bool, events: &[String]) {
        if on == self.multi {
            return;
        }
        let first = self.cols.first().cloned().unwrap_or_default();
        if on {
            self.names = events.to_vec();
            self.cols = vec![first; events.len().max(1)];
            if self.names.is_empty() {
                self.names = vec![String::new()];
            }
        } else {
            self.names = vec![String::new()];
            self.cols = vec![first];
        }
        self.multi = on;
    }

    /// Fills blanks between entered values, column by column.
    pub fn interpolate(&mut self) {
        let n = self.rows();
        for col in &mut self.cols {
            col.resize(n, String::new());
            let vals: Vec<Option<f64>> = col.iter().map(|s| s.trim().parse::<f64>().ok()).collect();
            for (s, v) in col.iter_mut().zip(interpolate_blanks(&vals)) {
                if s.trim().parse::<f64>().is_err()
                    && let Some(v) = v
                {
                    *s = format!("{v:.2}");
                }
            }
        }
    }

    fn series(col: &[String], u: &Units) -> Vec<f64> {
        let vals: Vec<Option<f64>> =
            col.iter().map(|s| s.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect();
        let filled = interpolate_blanks(&vals);
        let end = filled.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        filled[..end].iter().map(|v| u.flow_in(v.unwrap_or(0.0))).collect()
    }

    /// Writes the grid back into the manual hydrograph.
    pub fn apply(&self, m: &mut ManualHydrograph, u: &Units) {
        if self.multi {
            m.per_event = self.names.iter().zip(&self.cols).map(|(n, c)| (n.clone(), Self::series(c, u))).collect();
            m.flows = m.per_event.first().map(|(_, v)| v.clone()).unwrap_or_default();
        } else {
            m.per_event.clear();
            m.flows = self.cols.first().map(|c| Self::series(c, u)).unwrap_or_default();
        }
    }
}

impl EditState {
    pub fn new(node: &Node) -> Self {
        EditState {
            node: node.id,
            draft: node.clone(),
            tab: if node.node_type() == NodeType::Subcat { 1 } else { 1.min(tabs(node.node_type()).len() - 1) },
            sel_row: None,
            cn_lookup: CnLookup::default(),
            tc_edit: None,
            volume_edit: None,
            device_edit: None,
            manual_grid: None,
            device_pick: None,
            chamber: None,
            area_rows: Vec::new(),
            add_kind: 0,
            tc_path: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutletAction {
    Edit,
    Insert,
    Delete,
    Up,
    Down,
}

/// Re-points "route to device n" links after outlets were removed, inserted or moved;
/// `f` gives the new number, or None to fall back to the primary outflow.
fn remap_routes(devices: &mut [OutletDevice], f: impl Fn(usize) -> Option<usize>) {
    for d in devices {
        if let Routing::Device(j) = d.routing {
            d.routing = f(j).map_or(Routing::Primary, Routing::Device);
        }
    }
}

/// The small "which device?" chooser shown for an empty outlet row. Returns the chosen
/// device label and template, or Some(None) on Cancel.
fn device_chooser(ctx: &egui::Context) -> Option<Option<(&'static str, wavestorm_core::outlets::DeviceKind)>> {
    let mut out = None;
    crate::frame::Win::new("Select Outlet Device Type")
        .id(egui::Id::new("device-chooser"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label("Choose the type of outlet device:");
            ui.add_space(2.0);
            for (label, kind) in outlet::templates() {
                if widgets::button(ui, label, 220.0).clicked() {
                    out = Some(Some((label, kind)));
                }
            }
            ui.add_space(4.0);
            if widgets::button(ui, "Cancel", 80.0).clicked() {
                out = Some(None);
            }
        });
    out
}

fn tabs(t: NodeType) -> &'static [&'static str] {
    match t {
        NodeType::Subcat => &["General", "Area", "Tc", "Notes"],
        NodeType::Reach => &["General", "Reach", "Notes"],
        NodeType::Pond => &["General", "Storage", "Outlets", "Tailwater", "Advanced", "Notes"],
        NodeType::Link => &["General", "Manual", "Advanced", "Elevation", "Notes"],
        NodeType::Text => &["Text"],
    }
}

/// Shows the dialog; returns false when it closes.
pub fn show(ctx: &egui::Context, doc: &mut Doc, st: &mut EditState, actions: &mut Vec<WindowAction>) -> bool {
    if doc.project.node(st.node).is_none() {
        return false;
    }
    let units = doc.project.units;
    let mut keep = true;
    let mut apply = false;
    let title = format!("Edit {} {} - {}", st.draft.node_type().label(), st.draft.label(), doc.project.title);
    crate::frame::Win::new(title)
        .id(egui::Id::new(("edit", st.node)))
        .collapsible(false)
        .resizable(true)
        .default_size(vec2(560.0, 420.0))
        .show(ctx, |ui| {
            let names = tabs(st.draft.node_type());
            st.tab = st.tab.min(names.len() - 1);
            widgets::tabs(ui, names, &mut st.tab);
            widgets::tab_body(ui, |ui| {
                ui.set_min_size(vec2(520.0, 300.0));
                let tab = names.get(st.tab).copied().unwrap_or("General");
                match tab {
                    "General" => general(ui, st, &doc.project),
                    "Notes" => {
                        ui.label("Notes (included in reports):");
                        crate::clip::text_menu(&ui.add_sized(
                            vec2(ui.available_width(), 260.0),
                            egui::TextEdit::multiline(&mut st.draft.notes),
                        ));
                    }
                    _ => match st.draft.node_type() {
                        NodeType::Subcat => subcat_tab(ui, st, &units, tab, doc, actions),
                        NodeType::Reach => reach_tab(ui, st, &units),
                        NodeType::Pond => pond_tab(ui, st, &units, tab, doc),
                        NodeType::Link => {
                            let events: Vec<String> =
                                doc.project.settings.events.iter().map(|e| e.name.clone()).collect();
                            link_tab(ui, st, &units, tab, actions, &events)
                        }
                        NodeType::Text => text_tab(ui, st),
                    },
                }
            });
            let help = match st.draft.node_type() {
                NodeType::Subcat => {
                    if st.tab == 2 {
                        "tc"
                    } else {
                        "cn"
                    }
                }
                NodeType::Reach => "reach",
                NodeType::Pond => "pond",
                NodeType::Link => "link",
                NodeType::Text => "start",
            };
            match ok_cancel_apply(ui, true, help) {
                Buttons::Ok => {
                    apply = true;
                    keep = false;
                }
                Buttons::Apply => apply = true,
                Buttons::Cancel => keep = false,
                Buttons::None => {}
            }
        });
    // Sub-dialogs. The lookup offers the selected line's soil group (set for a sub-area drawn
    // on one soil).
    st.cn_lookup.soil = match (&st.draft.data, st.sel_row) {
        (NodeData::Subcat(sc), Some(i)) => sc.areas.get(i).and_then(|a| a.hsg),
        _ => None,
    };
    if let Some((cn, desc)) = lookup::cn_lookup(ctx, &mut st.cn_lookup)
        && let NodeData::Subcat(sc) = &mut st.draft.data
    {
        match st.sel_row {
            Some(i) if i < sc.areas.len() => {
                sc.areas[i].cn = cn;
                sc.areas[i].hsg = wavestorm_core::cn::soil_from_description(&desc);
                sc.areas[i].description = desc;
            }
            _ => sc.areas.push(SubArea::new(0.0, cn, &desc)),
        }
    }
    tc_editor(ctx, st, &units, doc);
    tc_path_editor(ctx, st, &units);
    volume_editor(ctx, st, &units);
    if let Some(w) = &mut st.chamber {
        match super::chamber::show(ctx, &st.draft.title(), w, &units) {
            Buttons::Ok => {
                let field = w.field.clone();
                if let NodeData::Pond(p) = &mut st.draft.data {
                    p.storage.volumes = field.volumes();
                    p.chamber = Some(field);
                }
                st.chamber = None;
            }
            Buttons::Cancel => st.chamber = None,
            _ => {}
        }
    }
    if let (Some(at), None) = (st.device_pick, &st.device_edit) {
        match device_chooser(ctx) {
            Some(Some((label, kind))) => {
                if let NodeData::Pond(pond) = &st.draft.data {
                    let base = pond.storage.bottom().unwrap_or(100.0);
                    let mut ed = DeviceEditor::new(None, OutletDevice::new(label, base, Routing::Primary, kind));
                    ed.insert_at = Some(at);
                    st.device_edit = Some(ed);
                }
                st.device_pick = None;
            }
            Some(None) => st.device_pick = None,
            None => {}
        }
    }
    if let Some(ed) = &mut st.device_edit
        && let NodeData::Pond(pond) = &mut st.draft.data
    {
        match outlet::show(ctx, ed, &units, pond, &st.draft.number, actions) {
            Some(true) => {
                let dev = ed.device.clone();
                match ed.index {
                    Some(i) if i < pond.devices.len() => pond.devices[i] = dev,
                    _ => {
                        let at = ed.insert_at.unwrap_or(usize::MAX).min(pond.devices.len());
                        let shift = |j: usize| Some(if j >= at { j + 1 } else { j });
                        remap_routes(&mut pond.devices, shift);
                        let mut dev = dev;
                        remap_routes(std::slice::from_mut(&mut dev), shift);
                        pond.devices.insert(at, dev);
                    }
                }
                st.device_edit = None;
            }
            Some(false) => st.device_edit = None,
            None => {}
        }
    }
    if apply {
        if let NodeData::Link(l) = &mut st.draft.data
            && let (LinkSource::Manual(m), Some(g)) = (&mut l.source, &st.manual_grid)
        {
            g.apply(m, &units);
        }
        let draft = st.draft.clone();
        doc.edit("Node Edit", |p| {
            // Keep routing edited on the diagram since the dialog opened.
            if let Some(n) = p.node_mut(draft.id) {
                let outflows = n.outflows;
                let pos = n.pos;
                *n = draft.clone();
                n.outflows = outflows;
                n.pos = pos;
            }
            // A library unit hydrograph chosen here is copied into the project.
            crate::library::adopt(p);
        });
    }
    keep
}

fn general(ui: &mut Ui, st: &mut EditState, project: &wavestorm_core::project::Project) {
    ui.horizontal(|ui| {
        widgets::with_tip(ui, "Identifies the node on the diagram and in reports, with its type letter (S, R, P, L). Numbers must be unique for each type.", |ui| {
            widgets::text_field(ui, "Node Number:", &mut st.draft.number, 90.0);
        });
        ui.add_space(8.0);
        widgets::with_tip(ui, "A short description shown under the node and in report headings.", |ui| {
            widgets::text_field(ui, "Name:", &mut st.draft.name, 320.0);
        });
    });
    ui.add_space(6.0);
    let t = Tokens::get(ui.ctx());
    ui.label(RichText::new(format!("Node label: {}", st.draft.label())).color(t.text_dim));
    match &mut st.draft.data {
        NodeData::Subcat(sc) => {
            ui.add_space(8.0);
            widgets::check(ui, &mut sc.large_units, "Large units (acres) for this subcatchment");
            ui.add_space(6.0);
            let mut uh = sc.uh.clone().unwrap_or_default();
            let mut opts = vec![(String::new(), "(project default)".to_string())];
            for name in crate::library::uh_names(project) {
                opts.push((name.clone(), name));
            }
            let changed = widgets::with_tip(
                ui,
                "Unit hydrograph shape for this subcatchment only. The project default (Settings > Calculation > Unit Hydro) is the standard NRCS unit hydrograph unless changed there.",
                |ui| widgets::combo_field(ui, "uh", "Unit Hydrograph:", &mut uh, &opts, 220.0),
            );
            if changed {
                sc.uh = if uh.is_empty() { None } else { Some(uh) };
            }
            if st.draft.outline.is_some() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "This subcatchment has a traced outline on the diagram (right-click it to update the area).",
                    )
                    .color(t.hint),
                );
            }
        }
        NodeData::Pond(p) => {
            ui.add_space(8.0);
            widgets::group(ui, "Pond Type", |ui| {
                if widgets::radio(ui, p.zero_storage, "Catch Basin (or pond with insignificant storage)")
                    .on_hover_text(
                        "Storage is negligible: outflow equals inflow, and the water level is where the outlets \
                         pass it. Use it for catch basins, manholes and flow splitters. Any storage on the \
                         Storage tab is kept but not used.",
                    )
                    .clicked()
                {
                    p.zero_storage = true;
                }
                if widgets::radio(ui, !p.zero_storage, "Detention Pond (or other storage area)")
                    .on_hover_text(
                        "The storage on the Storage tab is filled and drained by the outlets (level-pool routing).",
                    )
                    .clicked()
                {
                    p.zero_storage = false;
                }
            });
            ui.add_space(6.0);
            widgets::check(ui, &mut p.large_units, "Large units (acres, acre-feet) for this pond");
        }
        _ => {}
    }
    ui.add_space(8.0);
    widgets::check(ui, &mut st.draft.locked, "Locked (protect from merge/import)");
}

// ------------------------------------------------------------------ subcatchment

fn subcat_tab(ui: &mut Ui, st: &mut EditState, u: &Units, tab: &str, doc: &Doc, actions: &mut Vec<WindowAction>) {
    let path = st.draft.tc_path.clone();
    let outline = st.draft.outline.clone();
    let NodeData::Subcat(sc) = &mut st.draft.data else { return };
    let large = sc.large_units;
    let area_unit = if large {
        u.area_label()
    } else if u.metric() {
        "m²"
    } else {
        "sq-ft"
    };
    let to_area = |v: f64| {
        if large {
            u.area(v)
        } else if u.metric() {
            v / wavestorm_core::units::FT_PER_M.powi(2)
        } else {
            v
        }
    };
    let from_area = |v: f64| {
        if large {
            u.area_in(v)
        } else if u.metric() {
            v * wavestorm_core::units::FT_PER_M.powi(2)
        } else {
            v
        }
    };
    let t = Tokens::get(ui.ctx());
    if tab == "Area" {
        // Refresh the text buffer when it no longer matches the data (first show, lookups).
        let parsed: Vec<(f64, f64, String)> = st
            .area_rows
            .iter()
            .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
            .map(|r| {
                (
                    widgets::cell_num(&r[0]).map(from_area).unwrap_or(0.0),
                    widgets::cell_num(&r[1]).unwrap_or(0.0),
                    r[2].clone(),
                )
            })
            .collect();
        let same = parsed.len() == sc.areas.len()
            && parsed.iter().zip(&sc.areas).all(|(p, a)| {
                (p.0 - a.area).abs() < 1e-6 * a.area.abs().max(1.0) && (p.1 - a.cn).abs() < 1e-9 && p.2 == a.description
            });
        let drawn = sc.areas.iter().any(|a| a.outline.is_some());
        let source = |a: &SubArea| {
            if a.outline.is_some() {
                "drawn"
            } else if a.remainder && drawn {
                "remainder"
            } else {
                ""
            }
        };
        if !same {
            st.area_rows = sc
                .areas
                .iter()
                .map(|a| {
                    vec![
                        widgets::cell_fmt(to_area(a.area), if large { 3 } else { 0 }),
                        format!("{}", a.cn),
                        a.description.clone(),
                        a.land_use.clone().unwrap_or_default(),
                        source(a).to_string(),
                    ]
                })
                .collect();
        }
        let cols = [
            widgets::Column {
                title: &format!("Area ({area_unit})"),
                width: 100.0,
                numeric: true,
                tip: Some(
                    "Area of this ground cover and soil group combination, in the displayed area units. Drawn sub-areas and the remainder are measured from the diagram.",
                ),
            },
            widgets::Column {
                title: "CN",
                width: 56.0,
                numeric: true,
                tip: Some(
                    "NRCS runoff curve number (TR-55 Table 2-2) for this cover and hydrologic soil group, 30 to 100. Use Lookup CN... to pick from the tables.",
                ),
            },
            widgets::Column {
                title: "Description",
                width: 240.0,
                numeric: false,
                tip: Some("Ground cover and soil group text, printed in reports."),
            },
            widgets::Column {
                title: "Land Use",
                width: 90.0,
                numeric: false,
                tip: Some("Optional land use name for this row; areas are grouped by it in the land use listing."),
            },
            widgets::Column {
                title: "Source",
                width: 70.0,
                numeric: false,
                tip: Some(
                    "\"drawn\": a sub-area drawn inside the outline, measured from it (coloured as on the diagram). \"remainder\": the rest of the outline, its area less the drawn sub-areas.",
                ),
            },
        ];
        // Each row's colour on the diagram.
        let marks: Vec<Option<egui::Color32>> = sc
            .areas
            .iter()
            .enumerate()
            .map(|(i, a)| {
                if a.outline.is_some() {
                    // Rows split by soil group share their drawing's colour.
                    Some(crate::diagram::subarea_color(wavestorm_core::drawing::shape_row(sc, i), &t))
                } else if a.remainder && drawn {
                    Some(t.subcat.1)
                } else {
                    None
                }
            })
            .collect();
        let ev = widgets::grid_marked(ui, "areas", &cols, &mut st.area_rows, &mut st.sel_row, 210.0, true, &marks);
        if ev.changed {
            // Rows keep their drawings: mirror the grid's insert/delete on the old rows, then
            // match the edited text to them by position.
            let mut old = std::mem::take(&mut sc.areas);
            if let Some(i) = ev.delete_row.filter(|i| *i < old.len()) {
                old.remove(i);
            }
            if let Some(i) = ev.insert_row.filter(|i| *i <= old.len()) {
                old.insert(i, SubArea::new(0.0, 0.0, ""));
            }
            sc.areas = st
                .area_rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.iter().take(4).any(|c| !c.trim().is_empty()))
                .map(|(i, r)| {
                    let mut a = SubArea::new(
                        widgets::cell_num(&r[0]).map(from_area).unwrap_or(0.0).max(0.0),
                        widgets::cell_num(&r[1]).unwrap_or(0.0).clamp(0.0, 100.0),
                        r[2].trim(),
                    );
                    a.land_use = r.get(3).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                    if let Some(o) = old.get(i) {
                        a.outline = o.outline.clone();
                        a.remainder = o.remainder;
                        a.c = o.c;
                    }
                    a
                })
                .collect();
            // Drawn rows and the remainder are measured, not typed.
            wavestorm_core::drawing::sync_subareas(
                sc,
                outline.as_deref(),
                wavestorm_core::drawing::feet_per_unit(&doc.project),
            );
        }
        if ev.double_clicked.is_some() {
            st.cn_lookup.open = true;
        }
        ui.horizontal(|ui| {
            if widgets::button(ui, "Lookup CN...", 100.0).on_hover_text("Pick a ground cover for the selected line (double-click a line number also opens it)").clicked() {
                st.cn_lookup.open = true;
            }
            if widgets::button(ui, if outline.is_some() { "Redraw Outline" } else { "Draw Outline on Diagram" }, 0.0).on_hover_text("Trace this subcatchment's outline on the diagram; its areas follow it").clicked() {
                actions.push(WindowAction::DrawOutline(st.node));
            }
            if outline.is_some() && widgets::button(ui, "Draw Sub-Area on Diagram", 0.0).on_hover_text("Draw an area of different cover inside the outline; its area is measured, and the remainder row is the outline less the drawn sub-areas").clicked() {
                actions.push(WindowAction::DrawSubArea(st.node));
            }
        });
        ui.label(RichText::new(if drawn {
            "Coloured rows are drawn on the diagram: their areas (and the remainder's) are measured and cannot be typed. Right-click a line number to insert or delete a line; deleting a drawn row removes its drawing."
        } else {
            "Right-click a line number to insert or delete a line."
        }).color(t.text_dim));
        let comp = wavestorm_core::cn::composite(&sc.areas, doc.project.settings.round_cn, 0);
        ui.add_space(6.0);
        ui.label(format!(
            "{} {area_unit}   Weighted Average CN = {:.1} ({})   Impervious = {:.1}%",
            wavestorm_core::units::group(to_area(comp.total_area), if large { 3 } else { 0 }),
            comp.cn_raw,
            if doc.project.settings.round_cn { format!("{:.0} used", comp.cn) } else { "full precision".into() },
            if comp.total_area > 0.0 { comp.impervious_area / comp.total_area * 100.0 } else { 0.0 }
        ));
    } else {
        // Tc tab.
        let cn = wavestorm_core::cn::composite(&sc.areas, true, 0).cn;
        let rows: Vec<Vec<String>> = sc
            .tc
            .iter()
            .map(|s| {
                let r = s.kind.evaluate(cn);
                vec![
                    format!("{:.1}", tc::rounded_minutes(r.minutes, 1)),
                    wavestorm_core::units::group(u.len(r.length), 0),
                    if r.slope > 0.0 { format!("{:.4}", r.slope) } else { String::new() },
                    format!("{:.2}", u.vel(r.velocity)),
                    r.capacity.map(|c| format!("{:.2}", u.flow(c))).unwrap_or_default(),
                    if s.description.is_empty() {
                        s.kind.label().to_string()
                    } else {
                        format!("{}, {}", s.kind.label(), s.description)
                    },
                ]
            })
            .collect();
        let cols = [
            ("Tc (min)", 64.0, true),
            ("Length", 64.0, true),
            ("Slope", 60.0, true),
            ("Velocity", 62.0, true),
            ("Capacity", 62.0, true),
            ("Description", 230.0, false),
        ];
        let ev = widgets::list_table(ui, "tc", &cols, &rows, &mut st.sel_row, 180.0);
        let mut edit = ev.double_clicked;
        let sel = st.sel_row.filter(|i| *i < sc.tc.len());
        let mut deleted = false;
        ui.horizontal(|ui| {
            if widgets::button_enabled(ui, "Edit...", 70.0, sel.is_some()).clicked() {
                edit = sel;
            }
            if widgets::button_enabled(ui, "Delete", 70.0, sel.is_some()).clicked()
                && let Some(i) = sel
            {
                sc.tc.remove(i);
                st.sel_row = None;
                deleted = true;
            }
            if widgets::button_enabled(ui, "Move Up", 70.0, sel.is_some_and(|i| i > 0)).clicked()
                && let Some(i) = sel
            {
                sc.tc.swap(i, i - 1);
                st.sel_row = Some(i - 1);
            }
        });
        if let Some(i) = edit
            && let Some(s) = sc.tc.get(i)
        {
            st.tc_edit = Some((Some(i), s.clone()));
        }
        let total = tc::total_minutes(&sc.tc, cn, 1);
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Total Tc = {total:.1} min{}",
                doc.project.settings.min_tc.map(|m| format!(" (minimum {m:.1} min applies)")).unwrap_or_default()
            ))
            .strong(),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Add segment:");
            let p2 = 3.0;
            let kinds = [
                (
                    "Sheet Flow",
                    TcKind::Sheet { length: 100.0, slope: 0.02, n: 0.15, p2, surface: "Grass: Short".into() },
                ),
                (
                    "Shallow Concentrated",
                    TcKind::Shallow { length: 300.0, slope: 0.02, kv: 16.1345, surface: "Unpaved".into() },
                ),
                (
                    "Channel",
                    TcKind::Channel {
                        length: 500.0,
                        slope: 0.01,
                        n: 0.030,
                        section: Section::Trapezoidal { bottom: 2.0, z_left: 2.0, z_right: 2.0, depth: 1.0 },
                    },
                ),
                ("Pipe", TcKind::Channel { length: 200.0, slope: 0.01, n: 0.013, section: Section::circular(1.5) }),
                ("Lag/CN", TcKind::Lag { length: 1000.0, slope: 0.02 }),
                ("Kirpich", TcKind::Kirpich { length: 1000.0, slope: 0.02, factor: 1.0 }),
                ("Kerby", TcKind::Kerby { length: 300.0, slope: 0.02, retardance: 0.4 }),
                ("Lake", TcKind::Lake { length: 500.0, mean_depth: 5.0 }),
                ("Direct Entry", TcKind::Direct { minutes: 6.0, length: 0.0, velocity: 0.0 }),
            ];
            for (label, kind) in kinds {
                if widgets::button(ui, label, 0.0).clicked() {
                    st.tc_edit = Some((None, TcSegment::new(kind, "")));
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let draw = widgets::button(ui, "Draw Flow Path on Diagram", 0.0).on_hover_text(
                "Click along the longest flow path on the diagram, from the hydraulically most distant point to the outlet. Each clicked point can start a new segment; double-click or press Enter to finish, Backspace removes a point, Esc cancels. The segment lengths are measured from the path; enter slope and surface for each segment.",
            );
            if draw.clicked() {
                actions.push(WindowAction::DrawTcPath(st.node));
            }
            if let Some(p) = &path {
                if widgets::button(ui, "Divide Drawn Path...", 0.0).on_hover_text("Reassign the flow types of the path drawn earlier").clicked() {
                    st.tc_path = Some(TcPathState::new(p.clone(), doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit), &sc.tc, terrain::Surface::new(&doc.project)));
                }
                if widgets::button(ui, "Remove Drawn Path", 0.0).on_hover_text("Remove the path from the diagram; the Tc segments stay as they are").clicked() {
                    st.draft.tc_path = None;
                    st.draft.tc_path_breaks.clear();
                    for s in &mut sc.tc {
                        s.path = None;
                    }
                }
            }
        });
        if let Some(p) = &path {
            let fpu = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).unwrap_or(1.0);
            let len: f64 = p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) * fpu).sum();
            ui.label(
                RichText::new(format!(
                    "Drawn flow path: {} long, {} legs (shown on the diagram while this subcatchment is selected).",
                    u.fmt_len(len),
                    p.len().saturating_sub(1)
                ))
                .color(t.text_dim),
            );
        }
        // A drawn path goes with its segments: once none measured from it is left, it is
        // removed from the subcatchment (and the diagram).
        if deleted {
            drop_orphan_path(&mut st.draft);
        }
    }
}

/// The Tc flow-path dialog: one row per leg of the drawn path with its measured length and a
/// flow type, the sheet-flow limit, and a preview of the resulting segments.
fn tc_path_editor(ctx: &egui::Context, st: &mut EditState, u: &Units) {
    let Some(ps) = &mut st.tc_path else { return };
    let NodeData::Subcat(sc) = &st.draft.data else {
        st.tc_path = None;
        return;
    };
    let mut result = Buttons::None;
    let preview = ps.segments(&sc.tc);
    crate::frame::Win::new("Tc Flow Path").id(egui::Id::new(("tc-path", st.node))).collapsible(false).resizable(false).show(ctx, |ui| {
        let t = Tokens::get(ui.ctx());
        if !ps.calibrated {
            ui.colored_label(t.warning, "The background is not calibrated: lengths use 1 diagram unit = 1 ft. Calibrate the background first for real lengths.");
        }
        ui.label("Set the type of flow along each leg of the path (upstream first), and its slope where it changes. A new segment, lettered on the diagram, starts wherever the flow type or the slope changes; legs in between stay in one segment.");
        ui.add_space(4.0);
        let options: Vec<(PathFlow, String)> = PathFlow::ALL.iter().map(|f| (*f, f.label().to_string())).collect();
        let runs = tc::path_runs(&ps.legs);
        let breaks = tc::path_breaks(&runs);
        let letter = |p: usize| tc::point_label(breaks.iter().position(|b| *b == p).unwrap_or(0));
        let ground = ps.surface.is_some();
        let elev = ps.elev.clone();
        let z = |i: usize| elev.get(i).copied().flatten().map_or("-".to_string(), |z| format!("{:.1}", u.len(z)));
        egui::Grid::new("tc-legs").num_columns(if ground { 6 } else { 5 }).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            ui.label(RichText::new("Leg").strong());
            ui.label(RichText::new(format!("Length ({})", u.len_label())).strong());
            if ground {
                ui.label(RichText::new(format!("Ground ({})", u.len_label())).strong())
                    .on_hover_text("Ground elevation at the start and end of the leg, from the downloaded lidar elevations (USGS 3DEP)");
            }
            ui.label(RichText::new("Flow").strong());
            ui.label(RichText::new("Slope (ft/ft)").strong()).on_hover_text("Average slope from this leg on. Leave it blank where the slope stays the same as the leg above; entering a different slope starts a new segment.");
            ui.label(RichText::new("Segment").strong());
            ui.end_row();
            for (i, leg) in ps.legs.iter_mut().enumerate() {
                ui.label(format!("{}", i + 1));
                ui.label(wavestorm_core::units::group(u.len(leg.length), 1));
                if ground {
                    ui.label(format!("{} to {}", z(i), z(i + 1)));
                }
                ui.horizontal(|ui| {
                    // The leg's colour on the diagram.
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 3.0, crate::diagram::flow_color(leg.flow, &t));
                    widgets::combo(ui, &format!("leg{i}"), &mut leg.flow, &options, 190.0);
                });
                let mut slope = leg.slope.unwrap_or(f64::NAN);
                if widgets::num_box(ui, ui.id().with(("leg-slope", i)), &mut slope, 4, 80.0, None) {
                    leg.slope = slope.is_finite().then_some(slope.max(0.0));
                }
                match runs.iter().find(|r| r.from <= i && i < r.to) {
                    Some(r) if r.from == i => ui.label(format!("{} to {}", letter(r.from), letter(r.to))),
                    Some(_) => ui.label(RichText::new("(same)").color(t.text_dim)),
                    None => ui.label(""),
                };
                ui.end_row();
            }
        });
        ui.label(RichText::new("The segment ends are lettered on the diagram while this dialog is open.").color(t.text_dim));
        if ground {
            ui.horizontal(|ui| {
                if widgets::button(ui, "Slopes from Ground", 140.0)
                    .on_hover_text("Set each segment's slope to its fall over its length, from the lidar elevations at its ends. Change a leg's flow type first: segments follow the flow types.")
                    .clicked()
                {
                    ps.slopes_from_ground();
                }
                if !ps.ground_note.is_empty() {
                    ui.label(RichText::new(&ps.ground_note).color(t.text_dim));
                }
            });
        }
        ui.add_space(6.0);
        let mut limit_changed = false;
        ui.horizontal(|ui| {
            limit_changed |= widgets::check(ui, &mut ps.limit_sheet, "Limit sheet flow to")
                .on_hover_text("Sheet flow ends this far along the path, at a new point if it falls within a leg; the rest continues as shallow concentrated flow. TR-55 (1986) allows up to 300 ft; current NRCS guidance (NEH 630 Ch. 15) recommends 100 ft.")
                .changed();
            let mut shown = u.len(ps.sheet_limit);
            if widgets::num_box(ui, ui.id().with("sheet-limit"), &mut shown, 0, 70.0, Some(10.0)) && shown.is_finite() {
                ps.sheet_limit = u.len_in(shown).clamp(0.0, 1000.0);
                limit_changed = true;
            }
            ui.label(u.len_label());
        });
        if limit_changed {
            ps.reset(&[]);
        }
        ui.horizontal(|ui| {
            if widgets::radio(ui, ps.replace, "Replace the Tc segments").clicked() {
                ps.replace = true;
            }
            if widgets::radio(ui, !ps.replace, "Add after them").clicked() {
                ps.replace = false;
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Resulting segments:").strong());
        for s in &preview {
            let slope = s.kind.slope().map(|v| format!("  slope {v:.4}")).unwrap_or_default();
            ui.label(format!("  {}  {}  {}{slope}", s.description, s.kind.label(), u.fmt_len(s.kind.length())));
        }
        ui.label(RichText::new("Lengths come from the path and slopes from the legs (or an existing segment of the same type); check each segment's surface afterwards (Edit... on the Tc tab).").color(t.text_dim));
        result = ok_cancel_apply(ui, false, "tc");
    });
    match result {
        Buttons::Ok | Buttons::Apply => {
            ps.apply(&mut st.draft);
            st.sel_row = None;
            st.tc_path = None;
        }
        Buttons::Cancel => st.tc_path = None,
        Buttons::None => {}
    }
}

fn tc_editor(ctx: &egui::Context, st: &mut EditState, u: &Units, doc: &Doc) {
    let Some((index, seg)) = &mut st.tc_edit else { return };
    let mut result = Buttons::None;
    let p2_default = doc.project.settings.event().map(|_| 3.0).unwrap_or(3.0);
    let _ = p2_default;
    crate::frame::Win::new(format!("Tc Segment: {}", seg.kind.label())).collapsible(false).resizable(false).show(ctx, |ui| {
        let lf = |ui: &mut Ui, id: &str, label: &str, v: &mut f64| {
            widgets::with_tip(ui, "Horizontal length of this part of the flow path, measured along the path the water takes.", |ui| {
                conv_field(ui, id, label, u.len_label(), v, |x| u.len(x), |x| u.len_in(x), 1, 130.0);
            });
        };
        let sf = |ui: &mut Ui, id: &str, v: &mut f64| {
            widgets::with_tip(ui, "Average land or channel slope along this segment (rise over run, e.g. 0.02 for 2 %).", |ui| {
                conv_field(ui, id, "Slope:", "ft/ft", v, |x| x, |x| x, 4, 130.0);
            });
        };
        ui.horizontal(|ui| {
            widgets::text_field(ui, "Segment ID / Description:", &mut seg.description, 260.0);
        });
        ui.add_space(4.0);
        match &mut seg.kind {
            TcKind::Direct { minutes, length, velocity } => {
                ui.horizontal(|ui| {
                    conv_field(ui, "min", "Tc:", "min", minutes, |x| x, |x| x, 1, 110.0);
                    lf(ui, "len", "Flow Length:", length);
                    conv_field(ui, "vel", "Velocity:", u.vel_label(), velocity, |x| u.vel(x), |x| u.len_in(x), 2, 110.0);
                });
            }
            TcKind::Sheet { length, slope, n, p2, surface } | TcKind::SheetMcCuenSpiess { length, slope, n, p2, surface } => {
                let mut opts: Vec<(String, String)> = tc::SHEET_SURFACES.iter().map(|(s, v)| (s.to_string(), format!("{s}  n={v:.3}"))).collect();
                opts.insert(0, (String::new(), "(custom)".into()));
                let mut sel = surface.clone();
                if widgets::combo_field(ui, "surf", "Surface Description:", &mut sel, &opts, 300.0) {
                    if let Some((_, v)) = tc::SHEET_SURFACES.iter().find(|(s, _)| *s == sel) {
                        *n = *v;
                    }
                    *surface = sel;
                }
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    sf(ui, "slope", slope);
                });
                ui.horizontal(|ui| {
                    widgets::with_tip(ui, "Sheet-flow roughness (TR-55 Table 3-1), much higher than channel n: e.g. 0.011 smooth pavement, 0.15 short grass, 0.40 light woods.", |ui| {
                        conv_field(ui, "n", "Manning's n:", "", n, |x| x, |x| x, 3, 130.0);
                    });
                    widgets::with_tip(ui, "The 2-year, 24-hour rainfall depth at the site (not the design storm). TR-55 uses it in the sheet-flow equation.", |ui| {
                        conv_field(ui, "p2", "2-Year 24-hr Rainfall P2:", u.rain_heading(), p2, |x| u.rain(x), |x| u.rain_in(x), 2, 170.0);
                    });
                });
                if *length > 300.0 {
                    ui.colored_label(Tokens::get(ui.ctx()).warning, "Sheet flow should not exceed 300 feet (TR-55).");
                }
            }
            TcKind::Shallow { length, slope, kv, surface } => {
                let mut opts: Vec<(String, String)> = tc::SHALLOW_SURFACES.iter().map(|(s, v)| (s.to_string(), format!("{s}  Kv={v:.1} fps"))).collect();
                opts.insert(0, (String::new(), "(custom)".into()));
                let mut sel = surface.clone();
                if widgets::combo_field(ui, "surf", "Surface Description:", &mut sel, &opts, 300.0) {
                    if let Some((_, v)) = tc::SHALLOW_SURFACES.iter().find(|(s, _)| *s == sel) {
                        *kv = *v;
                    }
                    *surface = sel;
                }
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    sf(ui, "slope", slope);
                    widgets::with_tip(ui, "Velocity factor in V = Kv × √slope: 20.3 paved, 16.1 unpaved (TR-55), lower for grass and woodland. Choose a surface above to fill it in.", |ui| {
                        conv_field(ui, "kv", "Velocity Factor Kv:", "fps", kv, |x| x, |x| x, 2, 130.0);
                    });
                });
            }
            TcKind::Channel { length, slope, n, section } => {
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    sf(ui, "slope", slope);
                    conv_field(ui, "n", "Manning's n:", "", n, |x| x, |x| x, 3, 100.0);
                    if let Some(v) = lookup::manning_button(ui, "tcn") {
                        *n = v;
                    }
                });
                section_editor(ui, section, u, true);
            }
            TcKind::Lag { length, slope } => {
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    conv_field(ui, "slope", "Average Watershed Slope:", "ft/ft", slope, |x| x, |x| x, 4, 160.0);
                });
                ui.label("Uses the subcatchment's composite CN: Tc = L^0.8 (S+1)^0.7 / (1140 Y^0.5)");
            }
            TcKind::Kirpich { length, slope, factor } => {
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    sf(ui, "slope", slope);
                });
                let opts: Vec<(f64, String)> = tc::KIRPICH_FACTORS.iter().map(|(s, v)| (*v, format!("{v:.1}  {s}"))).collect();
                widgets::combo_field(ui, "kf", "Adjustment Factor:", factor, &opts, 320.0);
            }
            TcKind::Kerby { length, slope, retardance } => {
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    sf(ui, "slope", slope);
                });
                let opts: Vec<(f64, String)> = tc::KERBY_SURFACES.iter().map(|(s, v)| (*v, format!("{v:.2}  {s}"))).collect();
                widgets::combo_field(ui, "kn", "Retardance N:", retardance, &opts, 320.0);
            }
            TcKind::Lake { length, mean_depth } => {
                ui.horizontal(|ui| {
                    lf(ui, "len", "Flow Length:", length);
                    conv_field(ui, "d", "Mean Depth:", u.len_label(), mean_depth, |x| u.len(x), |x| u.len_in(x), 2, 130.0);
                });
            }
        }
        ui.add_space(4.0);
        let r = seg.kind.evaluate(70.0);
        ui.label(RichText::new(format!("Tt = {:.1} min   V = {:.2} {}{}", r.minutes, u.vel(r.velocity), u.vel_label(), r.capacity.map(|c| format!("   Capacity = {}", u.fmt_flow(c))).unwrap_or_default())).strong());
        result = ok_cancel_apply(ui, false, "tc");
    });
    match result {
        Buttons::Ok | Buttons::Apply => {
            let (index, seg) = (index.to_owned(), seg.clone());
            if let NodeData::Subcat(sc) = &mut st.draft.data {
                match index {
                    Some(i) if i < sc.tc.len() => sc.tc[i] = seg,
                    _ => sc.tc.push(seg),
                }
            }
            st.tc_edit = None;
        }
        Buttons::Cancel => st.tc_edit = None,
        Buttons::None => {}
    }
}

/// Shape selector plus dimensions for channels and pipes.
pub fn section_editor(ui: &mut Ui, section: &mut Section, u: &Units, allow_area_perimeter: bool) {
    let kind = |s: &Section| match s {
        Section::Rectangular { .. } => 0,
        Section::Trapezoidal { .. } => 1,
        Section::Parabolic { .. } => 2,
        Section::Pipe { .. } => 3,
        Section::AreaPerimeter { .. } => 4,
        Section::Custom { .. } => 5,
        Section::Rating { .. } => 6,
    };
    let mut k = kind(section);
    let mut opts = vec![
        (0, "Rectangular".to_string()),
        (1, "Trapezoidal / Vee".to_string()),
        (2, "Parabolic".to_string()),
        (3, "Pipe / Conduit".to_string()),
    ];
    if allow_area_perimeter {
        opts.push((4, "Area & Perimeter".to_string()));
    }
    opts.push((5, "Custom Cross-Section".to_string()));
    // Rating tables describe reaches (Tc segments use Manning's equation).
    if !allow_area_perimeter {
        opts.push((6, "Rating Table".to_string()));
    }
    if widgets::combo_field(ui, "shape", "Shape:", &mut k, &opts, 200.0) {
        let depth = section.full_depth().max(1.0);
        *section = match k {
            0 => Section::Rectangular { width: 4.0, depth },
            1 => Section::Trapezoidal { bottom: 4.0, z_left: 2.0, z_right: 2.0, depth },
            2 => Section::Parabolic { width: 6.0, depth },
            3 => Section::circular(1.5),
            4 => Section::AreaPerimeter { area: 10.0, perimeter: 12.0 },
            6 => Section::Rating {
                points: vec![
                    RatingPoint { depth: 0.0, flow: 0.0, area: 0.0 },
                    RatingPoint { depth: 1.0, flow: 10.0, area: 5.0 },
                    RatingPoint { depth: 2.0, flow: 40.0, area: 14.0 },
                ],
                bank_full: 2.0,
            },
            _ => Section::Custom {
                points: vec![
                    XsPoint { offset: 0.0, elev: 2.0, n: 0.035 },
                    XsPoint { offset: 6.0, elev: 0.0, n: 0.030 },
                    XsPoint { offset: 10.0, elev: 0.0, n: 0.035 },
                    XsPoint { offset: 16.0, elev: 2.0, n: 0.035 },
                ],
            },
        };
    }
    let lf = |ui: &mut Ui, id: &str, label: &str, v: &mut f64| {
        conv_field(ui, id, label, u.len_label(), v, |x| u.len(x), |x| u.len_in(x), 2, 110.0)
    };
    let inch = |ui: &mut Ui, id: &str, label: &str, v: &mut f64| {
        conv_field(ui, id, label, u.small_len_label(), v, |x| u.small_len(x), |x| u.small_len_in(x), 1, 110.0)
    };
    ui.horizontal(|ui| match section {
        Section::Rectangular { width, depth } => {
            lf(ui, "w", "Bottom Width:", width);
            lf(ui, "d", "Depth:", depth);
        }
        Section::Trapezoidal { bottom, z_left, z_right, depth } => {
            lf(ui, "b", "Bottom Width:", bottom);
            lf(ui, "d", "Depth:", depth);
            conv_field(ui, "zl", "Side Slope Z (left):", "h:v", z_left, |x| x, |x| x, 2, 120.0);
            conv_field(ui, "zr", "Side Slope Z (right):", "h:v", z_right, |x| x, |x| x, 2, 120.0);
        }
        Section::Parabolic { width, depth } => {
            lf(ui, "w", "Top Width:", width);
            lf(ui, "d", "Depth:", depth);
        }
        Section::Pipe { shape, width, height, fill } => {
            let opts: Vec<(PipeShape, String)> = PipeShape::ALL.iter().map(|s| (*s, s.label().to_string())).collect();
            if widgets::combo_field(ui, "ps", "Pipe Shape:", shape, &opts, 110.0) && *shape == PipeShape::Round {
                *height = *width;
            }
            if *shape == PipeShape::Round {
                if inch(ui, "dia", "Diameter:", width) {
                    *height = *width;
                }
            } else {
                inch(ui, "w", "Width (span):", width);
                inch(ui, "h", "Height (rise):", height);
            }
            inch(ui, "fill", "Inside Fill:", fill);
        }
        Section::AreaPerimeter { area, perimeter } => {
            conv_field(
                ui,
                "a",
                "Flow Area:",
                if u.metric() { "m²" } else { "sq-ft" },
                area,
                |x| if u.metric() { x / wavestorm_core::units::FT_PER_M.powi(2) } else { x },
                |x| if u.metric() { x * wavestorm_core::units::FT_PER_M.powi(2) } else { x },
                2,
                110.0,
            );
            lf(ui, "p", "Wetted Perimeter:", perimeter);
        }
        Section::Custom { points } => {
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{:>3} {:>10} {:>10} {:>7}", "#", "Offset", "Elev", "n")).monospace());
                let mut del = None;
                for (i, p) in points.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:>3}", i + 1)).monospace());
                        let mut o = u.len(p.offset);
                        if widgets::num_box(ui, ui.id().with(("xo", i)), &mut o, 2, 80.0, None) {
                            p.offset = u.len_in(o);
                        }
                        let mut e = u.len(p.elev);
                        if widgets::num_box(ui, ui.id().with(("xe", i)), &mut e, 2, 80.0, None) {
                            p.elev = u.len_in(e);
                        }
                        widgets::num_box(ui, ui.id().with(("xn", i)), &mut p.n, 3, 60.0, None);
                        if widgets::button(ui, "X", 22.0).clicked() {
                            del = Some(i);
                        }
                    });
                }
                if let Some(i) = del {
                    points.remove(i);
                }
                if widgets::button(ui, "Add Point", 80.0).clicked() {
                    let last = points.last().copied().unwrap_or(XsPoint { offset: 0.0, elev: 0.0, n: 0.035 });
                    points.push(XsPoint { offset: last.offset + 5.0, ..last });
                }
            });
        }
        Section::Rating { points, bank_full } => {
            ui.vertical(|ui| {
                lf(ui, "bf", "Bank-Full Depth:", bank_full);
                let area_unit = if u.metric() { "m²" } else { "sf" };
                let area_k = if u.metric() { wavestorm_core::units::FT_PER_M.powi(2) } else { 1.0 };
                ui.label(
                    RichText::new(format!(
                        "{:>3} {:>10} {:>10} {:>10}",
                        "#",
                        format!("Depth ({})", u.len_label()),
                        format!("Flow ({})", u.flow_label()),
                        format!("Area ({area_unit})")
                    ))
                    .monospace(),
                );
                let mut del = None;
                for (i, p) in points.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:>3}", i + 1)).monospace());
                        let mut d = u.len(p.depth);
                        if widgets::num_box(ui, ui.id().with(("rd", i)), &mut d, 2, 80.0, None) {
                            p.depth = u.len_in(d);
                        }
                        let mut q = u.flow(p.flow);
                        if widgets::num_box(ui, ui.id().with(("rq", i)), &mut q, 3, 80.0, None) {
                            p.flow = u.flow_in(q);
                        }
                        let mut a = p.area / area_k;
                        if widgets::num_box(ui, ui.id().with(("ra", i)), &mut a, 2, 80.0, None) {
                            p.area = a * area_k;
                        }
                        if widgets::button(ui, "X", 22.0).clicked() {
                            del = Some(i);
                        }
                    });
                }
                if let Some(i) = del {
                    points.remove(i);
                }
                if widgets::button(ui, "Add Row", 80.0).clicked() {
                    let last = points.last().copied().unwrap_or(RatingPoint { depth: 0.0, flow: 0.0, area: 0.0 });
                    points.push(RatingPoint { depth: last.depth + 1.0, ..last });
                }
            });
        }
    });
    // Sketch.
    sketch_section(ui, section);
}

fn sketch_section(ui: &mut Ui, section: &Section) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 90.0), egui::Sense::hover());
    // Pipes are shown full (as before); channels as an outline only.
    let depth = matches!(section, Section::Pipe { .. }).then(|| section.full_depth());
    crate::section_view::draw(ui.painter(), rect, section, depth, t.text, egui::Color32::from_rgb(0, 230, 240), 2.0);
}

// ------------------------------------------------------------------ reach

fn reach_tab(ui: &mut Ui, st: &mut EditState, u: &Units) {
    let NodeData::Reach(r) = &mut st.draft.data else { return };
    section_editor(ui, &mut r.section, u, false);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        widgets::with_tip(ui, "Manning's roughness of the channel or pipe. Use the lookup button for typical values (e.g. 0.013 concrete pipe, 0.030-0.040 grassed channel). Not used for rating tables.", |ui| {
            conv_field(ui, "n", "Manning's n:", "", &mut r.n, |x| x, |x| x, 3, 100.0);
            if let Some(v) = lookup::manning_button(ui, "rn") {
                r.n = v;
            }
        });
        widgets::with_tip(ui, "Length of the reach along the flow path. Storage is the flow area times this length; Stor-Ind+Trans also delays the outflow by length / peak velocity.", |ui| {
            conv_field(ui, "len", "Length:", u.len_label(), &mut r.length, |x| u.len(x), |x| u.len_in(x), 1, 110.0);
        });
    });
    ui.horizontal(|ui| {
        widgets::with_tip(ui, "Channel bottom (or pipe invert) elevation at the upstream end. Depths and water surface elevations are reported from here.", |ui| {
            conv_field(ui, "in", "Inlet Invert:", u.len_label(), &mut r.inlet_invert, |x| u.len(x), |x| u.len_in(x), 2, 120.0);
        });
        widgets::with_tip(ui, "Channel bottom (or pipe invert) elevation at the downstream end. Together with the length this sets the slope.", |ui| {
            conv_field(ui, "out", "Outlet Invert:", u.len_label(), &mut r.outlet_invert, |x| u.len(x), |x| u.len_in(x), 2, 120.0);
        });
        widgets::with_tip(ui, "Average bed slope. Editing it moves the outlet invert so that slope = (inlet - outlet) / length.", |ui| {
            let mut slope = r.slope();
            if conv_field(ui, "s", "Slope:", "ft/ft", &mut slope, |x| x, |x| x, 4, 110.0) && slope.is_finite() {
                r.outlet_invert = r.inlet_invert - slope * r.length;
            }
        });
    });
    ui.horizontal(|ui| {
        widgets::with_tip(ui, "A constant loss through the channel bed (e.g. infiltration in a dry swale). It is taken from the inflow first and reported as discarded.", |ui| {
            conv_field(ui, "exf", "Constant Exfiltration:", u.flow_label(), &mut r.exfiltration, |x| u.flow(x), |x| u.flow_in(x), 2, 150.0);
        });
        widgets::with_tip(ui, "Optional depth above the invert reported as the defined flood depth, with its flow area and capacity.", |ui| {
            opt_field(ui, "flood", "Flood Depth:", u.len_label(), &mut r.flood_depth, |x| u.len(x), |x| u.len_in(x), 2, 120.0);
        });
    });
    if wavestorm_core::resize::reach_resizable(&r.section) {
        widgets::with_tip(
            ui,
            "Each calculation sets the diameter to the smallest standard size that carries the current event's peak below the crown (or the flood depth). Sizes and the criterion are on Settings > Calculation > Resize.",
            |ui| {
                widgets::check(ui, &mut r.auto_size, "Size automatically");
            },
        );
    }
    let cap = r.section.manning_q(r.section.full_depth(), r.n, r.slope());
    ui.label(RichText::new(format!("Capacity at bank full = {}", u.fmt_flow(cap))).strong());
}

// ------------------------------------------------------------------ pond

fn pond_tab(ui: &mut Ui, st: &mut EditState, u: &Units, tab: &str, _doc: &Doc) {
    let NodeData::Pond(p) = &mut st.draft.data else { return };
    let large = p.large_units;
    let vol = |v: f64| {
        if large {
            u.fmt_volume(v)
        } else {
            format!(
                "{} {}",
                wavestorm_core::units::group(if u.metric() { v / wavestorm_core::units::CF_PER_M3 } else { v }, 0),
                if u.metric() { "m³" } else { "cf" }
            )
        }
    };
    match tab {
        "Storage" => {
            if p.zero_storage {
                let t = Tokens::get(ui.ctx());
                ui.label(
                    RichText::new("Catch basin (General tab): storage is negligible, so outflow equals inflow.")
                        .color(t.hint),
                );
                ui.add_space(2.0);
            }
            let rows: Vec<Vec<String>> = p
                .storage
                .volumes
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let emb = v.embedded_in.map(|j| format!(" (in #{})", j + 1)).unwrap_or_default();
                    vec![
                        u.fmt_elev(v.bottom()),
                        vol(p.storage.available(i)),
                        format!("{}: {}{emb}", v.description, v.shape.label()),
                    ]
                })
                .collect();
            let ev = widgets::list_table(
                ui,
                "storage",
                &[("Invert", 80.0, true), ("Avail.Storage", 100.0, true), ("Storage Description", 300.0, false)],
                &rows,
                &mut st.sel_row,
                150.0,
            );
            let mut edit = ev.double_clicked;
            let mut del = None;
            let sel = st.sel_row.filter(|i| *i < p.storage.volumes.len());
            ui.horizontal(|ui| {
                if widgets::button_enabled(ui, "Edit...", 70.0, sel.is_some()).clicked() {
                    edit = sel;
                }
                if widgets::button_enabled(ui, "Delete", 70.0, sel.is_some()).clicked() {
                    del = sel;
                    st.sel_row = None;
                }
            });
            if let Some(i) = del {
                p.storage.volumes.remove(i);
                for v in &mut p.storage.volumes {
                    v.embedded_in = match v.embedded_in {
                        Some(j) if j == i => None,
                        Some(j) if j > i => Some(j - 1),
                        other => other,
                    };
                }
            }
            if let Some(i) = edit
                && let Some(v) = p.storage.volumes.get(i)
            {
                st.volume_edit = Some((Some(i), v.clone()));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Add storage:");
                let base = p.storage.bottom().unwrap_or(100.0);
                let shapes = [
                    (
                        "Custom Stage Data",
                        VolumeShape::Custom {
                            kind: CustomKind::AreaPrismatic,
                            elevations: vec![base, base + 1.0, base + 2.0],
                            values: vec![1000.0, 2000.0, 3000.0],
                        },
                    ),
                    ("Prismatoid", VolumeShape::Prismatoid { width: 20.0, length: 40.0, height: 4.0, z: 3.0 }),
                    ("Cone/Cylinder", VolumeShape::VerticalCone { diameter: 8.0, height: 6.0, z: 0.0 }),
                    (
                        "Pipe Storage",
                        VolumeShape::Pipe {
                            shape: PipeShape::Round,
                            width: 4.0,
                            height: 4.0,
                            length: 100.0,
                            slope: 0.0,
                        },
                    ),
                    ("Arch Chamber", VolumeShape::Arch { width: 4.0, height: 2.5, length: 50.0 }),
                ];
                for (label, shape) in shapes {
                    if widgets::button(ui, label, 0.0).clicked() {
                        st.volume_edit = Some((None, StorageVolume::new(label, base, shape)));
                    }
                }
                if widgets::button(ui, "Chamber Wizard...", 0.0)
                    .on_hover_text("Lay out an underground chamber field in a stone bed")
                    .clicked()
                {
                    st.chamber = Some(super::chamber::ChamberWizard::new(p.chamber.as_ref(), base));
                }
            });
            if p.zero_storage && !p.storage.is_empty() {
                ui.label("Zero storage: outflow = inflow; the storage listed above is not used.");
            } else if let (Some(b), Some(top)) = (p.storage.bottom(), p.storage.top()) {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Storage {} to {}: {}",
                        u.fmt_elev(b),
                        u.fmt_elev(top),
                        vol(p.storage.storage(top))
                    ))
                    .strong(),
                );
            } else {
                ui.label("No storage: the pond is modelled as a zero-storage junction (outflow = inflow).");
            }
        }
        "Outlets" => {
            let rows: Vec<Vec<String>> = p
                .devices
                .iter()
                .map(|d| {
                    vec![
                        u.fmt_elev(d.invert),
                        if d.description.is_empty() { d.kind.label().to_string() } else { d.description.clone() },
                        d.routing.label(),
                    ]
                })
                .collect();
            let count = p.devices.len();
            let mut act: Option<(OutletAction, usize)> = None;
            let ev = widgets::list_table_menu(
                ui,
                "outlets",
                &[("Invert (feet)", 80.0, true), ("Description", 260.0, false), ("Routing", 100.0, false)],
                &rows,
                &mut st.sel_row,
                150.0,
                &mut |ui, i| {
                    let used = i < count;
                    if ui.button("Edit Outlet...").clicked() {
                        act = Some((OutletAction::Edit, i));
                        ui.close();
                    }
                    if ui.button("Insert").clicked() {
                        act = Some((OutletAction::Insert, i.min(count)));
                        ui.close();
                    }
                    if ui.add_enabled(used, egui::Button::new("Delete")).clicked() {
                        act = Some((OutletAction::Delete, i));
                        ui.close();
                    }
                    ui.separator();
                    if ui.add_enabled(used && i > 0, egui::Button::new("Move Up")).clicked() {
                        act = Some((OutletAction::Up, i));
                        ui.close();
                    }
                    if ui.add_enabled(used && i + 1 < count, egui::Button::new("Move Down")).clicked() {
                        act = Some((OutletAction::Down, i));
                        ui.close();
                    }
                },
            );
            if let Some(i) = ev.double_clicked {
                act = Some((OutletAction::Edit, i));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(vec2(330.0, 44.0), egui::Label::new(RichText::new("Tip: for standpipes and other compound outlets, enter the final outlet device (the barrel) FIRST, then route the other openings to it. Right-click a row to insert, delete or reorder.").color(Tokens::get(ui.ctx()).text_dim)).wrap());
                if widgets::button(ui, "Edit Outlet...", 100.0).clicked() {
                    act = Some((OutletAction::Edit, st.sel_row.unwrap_or(count)));
                }
            });
            if let Some((a, i)) = act {
                match a {
                    OutletAction::Edit => match p.devices.get(i) {
                        Some(d) => st.device_edit = Some(DeviceEditor::new(Some(i), d.clone())),
                        None => st.device_pick = Some(count),
                    },
                    OutletAction::Insert => st.device_pick = Some(i),
                    OutletAction::Delete if i < count => {
                        p.devices.remove(i);
                        remap_routes(&mut p.devices, |j| {
                            if j == i {
                                None
                            } else if j > i {
                                Some(j - 1)
                            } else {
                                Some(j)
                            }
                        });
                        st.sel_row = None;
                    }
                    OutletAction::Up | OutletAction::Down => {
                        let k = if a == OutletAction::Up { i.wrapping_sub(1) } else { i + 1 };
                        if i < count && k < count {
                            p.devices.swap(i, k);
                            remap_routes(&mut p.devices, |j| {
                                Some(if j == i {
                                    k
                                } else if j == k {
                                    i
                                } else {
                                    j
                                })
                            });
                            st.sel_row = Some(k);
                        }
                    }
                    OutletAction::Delete => {}
                }
            }
        }
        "Tailwater" => {
            for (k, name) in ["Primary", "Secondary", "Tertiary"].iter().enumerate() {
                widgets::group(ui, &format!("{name} Tailwater"), |ui| {
                    ui.horizontal(|ui| {
                        let cur = p.tailwater[k];
                        if widgets::radio(ui, matches!(cur, Tailwater::Free), "Free discharge").clicked() {
                            p.tailwater[k] = Tailwater::Free;
                        }
                        if widgets::radio(ui, matches!(cur, Tailwater::Fixed(_)), "Fixed elevation").clicked() {
                            p.tailwater[k] = Tailwater::Fixed(p.storage.bottom().unwrap_or(0.0));
                        }
                        if widgets::radio(ui, matches!(cur, Tailwater::Differential(_)), "Differential").clicked() {
                            p.tailwater[k] = Tailwater::Differential(1.0);
                        }
                        if widgets::radio(ui, matches!(cur, Tailwater::Dynamic), "Dynamic (downstream node)").clicked()
                        {
                            p.tailwater[k] = Tailwater::Dynamic;
                        }
                        match &mut p.tailwater[k] {
                            Tailwater::Fixed(e) => {
                                conv_field(
                                    ui,
                                    &format!("tw{k}"),
                                    "Elevation:",
                                    u.len_label(),
                                    e,
                                    |x| u.len(x),
                                    |x| u.len_in(x),
                                    2,
                                    110.0,
                                );
                            }
                            Tailwater::Differential(d) => {
                                conv_field(
                                    ui,
                                    &format!("tw{k}"),
                                    "Below HW by:",
                                    u.len_label(),
                                    d,
                                    |x| u.len(x),
                                    |x| u.len_in(x),
                                    2,
                                    110.0,
                                );
                            }
                            _ => {}
                        }
                    });
                });
            }
            ui.label(RichText::new("Dynamic tailwater uses the downstream pond's (or link's) water surface; select Dyn-Stor-Ind routing on the calculation settings.").color(Tokens::get(ui.ctx()).text_dim));
        }
        "Advanced" => {
            ui.horizontal(|ui| {
                widgets::with_tip(ui, "Water level at the start of the calculation, e.g. the permanent pool of a wet pond. Blank starts the pond empty.", |ui| {
                    opt_field(ui, "start", "Starting Elevation:", u.len_label(), &mut p.start_elevation, |x| u.len(x), |x| u.len_in(x), 2, 150.0);
                });
                widgets::with_tip(ui, "The level at which the pond floods (e.g. top of berm). It is shown in reports for comparison with the peak elevation; it does not change the routing.", |ui| {
                    opt_field(ui, "flood", "Flood Elevation:", u.len_label(), &mut p.flood_elevation, |x| u.len(x), |x| u.len_in(x), 2, 150.0);
                });
            });
            ui.label("Leave the starting elevation blank to start at the bottom of storage.");
        }
        _ => {}
    }
}

fn volume_editor(ctx: &egui::Context, st: &mut EditState, u: &Units) {
    let Some((index, vol)) = &mut st.volume_edit else { return };
    let count = match &st.draft.data {
        NodeData::Pond(p) => p.storage.volumes.len(),
        _ => 0,
    };
    let mut result = Buttons::None;
    crate::frame::Win::new(format!("Storage Volume: {}", vol.shape.label())).collapsible(false).resizable(true).show(
        ctx,
        |ui| {
            let lf = |ui: &mut Ui, id: &str, label: &str, v: &mut f64| {
                conv_field(ui, id, label, u.len_label(), v, |x| u.len(x), |x| u.len_in(x), 2, 110.0)
            };
            ui.horizontal(|ui| {
                widgets::text_field(ui, "Description:", &mut vol.description, 220.0);
                if !matches!(vol.shape, VolumeShape::Custom { .. }) {
                    lf(ui, "inv", "Invert:", &mut vol.invert);
                }
            });
            ui.horizontal(|ui| match &mut vol.shape {
                VolumeShape::Prismatoid { width, length, height, z } => {
                    lf(ui, "w", "Width:", width);
                    lf(ui, "l", "Length:", length);
                    lf(ui, "h", "Height:", height);
                    conv_field(ui, "z", "Side Slope Z:", "h:v", z, |x| x, |x| x, 2, 100.0);
                }
                VolumeShape::VerticalCone { diameter, height, z } => {
                    lf(ui, "d", "Diameter:", diameter);
                    lf(ui, "h", "Height:", height);
                    conv_field(ui, "z", "Side Slope Z:", "h:v", z, |x| x, |x| x, 2, 100.0);
                }
                VolumeShape::Pipe { shape, width, height, length, slope } => {
                    let opts: Vec<(PipeShape, String)> =
                        PipeShape::ALL.iter().map(|s| (*s, s.label().to_string())).collect();
                    if widgets::combo_field(ui, "ps", "Shape:", shape, &opts, 110.0) && *shape == PipeShape::Round {
                        *height = *width;
                    }
                    let inch = |ui: &mut Ui, id: &str, label: &str, v: &mut f64| {
                        conv_field(
                            ui,
                            id,
                            label,
                            u.small_len_label(),
                            v,
                            |x| u.small_len(x),
                            |x| u.small_len_in(x),
                            1,
                            100.0,
                        )
                    };
                    if inch(ui, "w", if *shape == PipeShape::Round { "Diameter:" } else { "Width:" }, width)
                        && *shape == PipeShape::Round
                    {
                        *height = *width;
                    }
                    if *shape != PipeShape::Round {
                        inch(ui, "h", "Height:", height);
                    }
                    lf(ui, "l", "Length:", length);
                    conv_field(ui, "s", "Slope:", "ft/ft", slope, |x| x, |x| x, 4, 100.0);
                }
                VolumeShape::Arch { width, height, length } => {
                    lf(ui, "w", "Width:", width);
                    lf(ui, "h", "Height:", height);
                    lf(ui, "l", "Length:", length);
                }
                VolumeShape::Custom { kind, elevations, values } => {
                    ui.vertical(|ui| {
                        let opts: Vec<(CustomKind, String)> =
                            CustomKind::ALL.iter().map(|k| (*k, k.label().to_string())).collect();
                        widgets::combo_field(ui, "ck", "Data Type:", kind, &opts, 220.0);
                        let is_area = matches!(kind, CustomKind::AreaPrismatic | CustomKind::AreaConic);
                        type Conv<'a> = Box<dyn Fn(f64) -> f64 + 'a>;
                        let (val_label, to, from): (String, Conv, Conv) = if is_area {
                            (
                                format!("Surf.Area ({})", if u.metric() { "m²" } else { "sq-ft" }),
                                Box::new(|v| if u.metric() { v / wavestorm_core::units::FT_PER_M.powi(2) } else { v }),
                                Box::new(|v| if u.metric() { v * wavestorm_core::units::FT_PER_M.powi(2) } else { v }),
                            )
                        } else {
                            (
                                format!("Storage ({})", if u.metric() { "m³" } else { "cu-ft" }),
                                Box::new(|v| if u.metric() { v / wavestorm_core::units::CF_PER_M3 } else { v }),
                                Box::new(|v| if u.metric() { v * wavestorm_core::units::CF_PER_M3 } else { v }),
                            )
                        };
                        ui.label(
                            RichText::new(format!(
                                "{:>3} {:>12} {:>16}",
                                "#",
                                format!("Elev ({})", if u.metric() { "m" } else { "ft" }),
                                val_label
                            ))
                            .monospace(),
                        );
                        let mut del = None;
                        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                            for i in 0..elevations.len().min(values.len()) {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:>3}", i + 1)).monospace());
                                    let mut e = u.len(elevations[i]);
                                    if widgets::num_box(ui, ui.id().with(("ce", i)), &mut e, 2, 90.0, None) {
                                        elevations[i] = u.len_in(e);
                                    }
                                    let mut v = to(values[i]);
                                    if widgets::num_box(ui, ui.id().with(("cv", i)), &mut v, 0, 110.0, None) {
                                        values[i] = from(v).max(0.0);
                                    }
                                    if widgets::button(ui, "X", 22.0).clicked() {
                                        del = Some(i);
                                    }
                                });
                            }
                        });
                        if let Some(i) = del {
                            elevations.remove(i);
                            values.remove(i);
                        }
                        if widgets::button(ui, "Add Stage", 80.0).clicked() {
                            let e = elevations.last().copied().unwrap_or(100.0) + 1.0;
                            let v = values.last().copied().unwrap_or(0.0);
                            elevations.push(e);
                            values.push(v);
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                conv_field(ui, "voids", "Voids:", "%", &mut vol.voids_pct, |x| x, |x| x.clamp(0.0, 100.0), 1, 90.0);
                conv_field(ui, "mult", "Multiplier:", "", &mut vol.multiplier, |x| x, |x| x.max(0.0), 0, 90.0);
                let mut opts: Vec<(Option<usize>, String)> = vec![(None, "(not embedded)".into())];
                for i in 0..count {
                    if Some(i) != *index {
                        opts.push((Some(i), format!("Volume #{}", i + 1)));
                    }
                }
                widgets::combo_field(ui, "emb", "Embedded in:", &mut vol.embedded_in, &opts, 140.0);
            });
            result = ok_cancel_apply(ui, false, "pond");
        },
    );
    match result {
        Buttons::Ok | Buttons::Apply => {
            let (index, vol) = (*index, vol.clone());
            if let NodeData::Pond(p) = &mut st.draft.data {
                match index {
                    Some(i) if i < p.storage.volumes.len() => p.storage.volumes[i] = vol,
                    _ => p.storage.volumes.push(vol),
                }
            }
            st.volume_edit = None;
        }
        Buttons::Cancel => st.volume_edit = None,
        Buttons::None => {}
    }
}

// ------------------------------------------------------------------ link

fn link_tab(ui: &mut Ui, st: &mut EditState, u: &Units, tab: &str, actions: &mut Vec<WindowAction>, events: &[String]) {
    let id = st.node;
    let NodeData::Link(l) = &mut st.draft.data else { return };
    match tab {
        "Manual" => {
            ui.horizontal(|ui| {
                let manual = matches!(l.source, LinkSource::Manual(_));
                let inflows = matches!(l.source, LinkSource::Inflows);
                let file = matches!(l.source, LinkSource::Table { .. });
                if widgets::radio(ui, inflows, "Sum of inflows only").clicked() {
                    l.source = LinkSource::Inflows;
                }
                if widgets::radio(ui, manual, "Enter hydrograph manually").clicked() && !manual {
                    l.source =
                        LinkSource::Manual(ManualHydrograph { t0: 0.0, dt: 0.5, flows: vec![0.0], per_event: vec![] });
                    st.manual_grid = None;
                }
                if widgets::radio(ui, file, "Import from CSV file").clicked() {
                    actions.push(WindowAction::PickCsvForLink(id));
                }
            });
            ui.add_space(6.0);
            match &mut l.source {
                LinkSource::Manual(m) => {
                    let g = st.manual_grid.get_or_insert_with(|| ManualGrid::from_manual(m, events, u));
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(150.0);
                            let mut multi = g.multi;
                            if widgets::check(ui, &mut multi, "Multi-Event").clicked() {
                                g.set_multi(multi, events);
                            }
                            ui.add_enabled_ui(false, |ui| {
                                ui.label("Event:");
                                ui.add_sized(vec2(140.0, 20.0), egui::Label::new(""));
                            });
                            conv_field(ui, "t0", "Starting time (to):", "hours", &mut m.t0, |x| x, |x| x, 2, 140.0);
                            conv_field(
                                ui,
                                "dt",
                                "Time step (dt):",
                                "hours",
                                &mut m.dt,
                                |x| x,
                                |x| x.max(1e-4),
                                2,
                                140.0,
                            );
                            conv_field(
                                ui,
                                "area",
                                "Inflow Area:",
                                u.area_heading(),
                                &mut l.inflow_area,
                                |x| u.area(x),
                                |x| u.area_in(x),
                                3,
                                140.0,
                            );
                            conv_field(
                                ui,
                                "imp",
                                "Impervious Area:",
                                "%",
                                &mut l.impervious_pct,
                                |x| x,
                                |x| x.clamp(0.0, 100.0),
                                2,
                                140.0,
                            );
                            ui.add_space(4.0);
                            if widgets::button(ui, "Interpolate", 100.0).clicked() {
                                g.interpolate();
                            }
                        });
                        ui.vertical(|ui| {
                            let rows = g.rows();
                            let ncols = g.cols.len();
                            egui::ScrollArea::vertical().max_height(260.0).id_salt("manual_grid").show(ui, |ui| {
                                egui::Grid::new("manual_flows").spacing(vec2(2.0, 2.0)).show(ui, |ui| {
                                    ui.label(RichText::new("Time").strong());
                                    for n in &g.names {
                                        ui.label(RichText::new(if g.multi { n.as_str() } else { "Flow" }).strong());
                                    }
                                    ui.end_row();
                                    ui.label("(hours)");
                                    for _ in 0..ncols {
                                        ui.label(format!("({})", u.flow_label()));
                                    }
                                    ui.end_row();
                                    for r in 0..=rows {
                                        ui.label(format!("{:.2}", m.t0 + r as f64 * m.dt));
                                        for c in &mut g.cols {
                                            if c.len() <= r {
                                                c.resize(r + 1, String::new());
                                            }
                                            widgets::text_box(ui, &mut c[r], 70.0);
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                            // The spare blank row is not a flow line.
                            let n = g
                                .cols
                                .iter()
                                .map(|c| c.iter().rposition(|s| !s.trim().is_empty()).map_or(0, |i| i + 1))
                                .max()
                                .unwrap_or(0);
                            ui.label(format!("{n} Flow lines present"));
                        });
                    });
                }
                LinkSource::Table { name, columns, selected, times } => {
                    ui.label(format!("File: {name} ({} rows, {} hydrographs)", times.len(), columns.len()));
                    let mut opts: Vec<(Option<String>, String)> =
                        vec![(None, "(MultiEvent: match event names)".into())];
                    for (c, _) in columns.iter() {
                        opts.push((Some(c.clone()), c.clone()));
                    }
                    widgets::combo_field(ui, "col", "Hydrograph:", selected, &opts, 260.0);
                    conv_field(
                        ui,
                        "area",
                        "Inflow Area:",
                        u.area_heading(),
                        &mut l.inflow_area,
                        |x| u.area(x),
                        |x| u.area_in(x),
                        3,
                        130.0,
                    );
                }
                LinkSource::Inflows => {
                    ui.label("The link outflow is the sum of the nodes routed into it.");
                }
            }
        }
        "Advanced" => {
            let a = &mut l.adjust;
            ui.horizontal(|ui| {
                opt_field(
                    ui,
                    "th",
                    "Flow Threshold (primary gets flow above):",
                    u.flow_label(),
                    &mut a.threshold,
                    |x| u.flow(x),
                    |x| u.flow_in(x),
                    2,
                    250.0,
                );
                opt_field(
                    ui,
                    "lim",
                    "Flow Limit (primary capped at):",
                    u.flow_label(),
                    &mut a.limit,
                    |x| u.flow(x),
                    |x| u.flow_in(x),
                    2,
                    200.0,
                );
            });
            ui.horizontal(|ui| {
                conv_field(ui, "mult", "Discharge Multiplier:", "", &mut a.multiplier, |x| x, |x| x.max(0.0), 3, 140.0);
                conv_field(ui, "tm", "Time Multiplier:", "", &mut a.time_multiplier, |x| x, |x| x.max(0.0), 3, 120.0);
                conv_field(ui, "lag", "Time Lag:", "hours", &mut a.time_lag, |x| x, |x| x.max(0.0), 2, 110.0);
            });
            ui.horizontal(|ui| {
                opt_field(ui, "st", "Start Time:", "hours", &mut a.start_time, |x| x, |x| x, 2, 110.0);
                opt_field(ui, "et", "End Time:", "hours", &mut a.end_time, |x| x, |x| x, 2, 110.0);
                opt_field(
                    ui,
                    "sv",
                    "Slice Volume:",
                    u.volume_heading(),
                    &mut a.slice_volume,
                    |x| u.volume(x),
                    |x| u.volume_in(x),
                    3,
                    140.0,
                );
            });
            ui.label(
                RichText::new("Any flow removed from the primary outflow appears as the secondary outflow.")
                    .color(Tokens::get(ui.ctx()).text_dim),
            );
        }
        "Elevation" => {
            let e = &mut l.elevation;
            ui.horizontal(|ui| {
                if widgets::radio(ui, matches!(e, LinkElevation::None), "None").clicked() {
                    *e = LinkElevation::None;
                }
                if widgets::radio(ui, matches!(e, LinkElevation::Fixed(_)), "Fixed").clicked() {
                    *e = LinkElevation::Fixed(100.0);
                }
                if widgets::radio(ui, matches!(e, LinkElevation::Tidal { .. }), "Tidal").clicked() {
                    *e = LinkElevation::Tidal { mean: 100.0, amplitude: 2.0, period: 12.42, phase: 0.0 };
                }
                if widgets::radio(ui, matches!(e, LinkElevation::Table(_)), "Table").clicked() {
                    *e = LinkElevation::Table(vec![(0.0, 100.0), (24.0, 100.0)]);
                }
            });
            match e {
                LinkElevation::Fixed(v) => {
                    conv_field(
                        ui,
                        "fe",
                        "Tailwater Elevation:",
                        u.len_label(),
                        v,
                        |x| u.len(x),
                        |x| u.len_in(x),
                        2,
                        150.0,
                    );
                }
                LinkElevation::Tidal { mean, amplitude, period, phase } => {
                    ui.horizontal(|ui| {
                        conv_field(
                            ui,
                            "m",
                            "Mean Elevation:",
                            u.len_label(),
                            mean,
                            |x| u.len(x),
                            |x| u.len_in(x),
                            2,
                            120.0,
                        );
                        conv_field(
                            ui,
                            "a",
                            "Amplitude:",
                            u.len_label(),
                            amplitude,
                            |x| u.len(x),
                            |x| u.len_in(x),
                            2,
                            110.0,
                        );
                        conv_field(ui, "p", "Period:", "hours", period, |x| x, |x| x, 2, 100.0);
                        conv_field(ui, "ph", "Phase:", "hours", phase, |x| x, |x| x, 2, 100.0);
                    });
                }
                LinkElevation::Table(pts) => {
                    let mut del = None;
                    for (i, p) in pts.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            widgets::num_box(ui, ui.id().with(("lt", i)), &mut p.0, 2, 80.0, None);
                            let mut e = u.len(p.1);
                            if widgets::num_box(ui, ui.id().with(("le", i)), &mut e, 2, 90.0, None) {
                                p.1 = u.len_in(e);
                            }
                            if widgets::button(ui, "X", 22.0).clicked() {
                                del = Some(i);
                            }
                        });
                    }
                    if let Some(i) = del {
                        pts.remove(i);
                    }
                    if widgets::button(ui, "Add Row", 80.0).clicked() {
                        let last = pts.last().copied().unwrap_or((0.0, 100.0));
                        pts.push((last.0 + 1.0, last.1));
                    }
                }
                LinkElevation::None => {
                    ui.label("No tailwater is defined by this link.");
                }
            }
        }
        _ => {}
    }
}

fn text_tab(ui: &mut Ui, st: &mut EditState) {
    let NodeData::Text(t) = &mut st.draft.data else { return };
    ui.label("Text:");
    crate::clip::text_menu(&ui.add_sized(vec2(ui.available_width(), 140.0), egui::TextEdit::multiline(&mut t.text)));
    ui.horizontal(|ui| {
        let mut size = t.size as f64;
        if conv_field(ui, "size", "Font Size:", "pt", &mut size, |x| x, |x| x.clamp(4.0, 120.0), 0, 100.0) {
            t.size = size as f32;
        }
        widgets::check(ui, &mut t.border, "Border");
    });
}
