//! The routing diagram: nodes, routing arrows, the background underlay and drawing tools.

use crate::doc::{Doc, View};
use crate::icons;
use crate::theme::Tokens;
use egui::{Align2, Color32, FontId, Key, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use wavestorm_core::drawing::{self, Pt};
use wavestorm_core::project::{NodeData, NodeId, NodeType, Project};

/// The active diagram tool.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tool {
    #[default]
    Select,
    /// Pick two points on the background, then enter the real distance between them.
    Calibrate { points: Vec<Pos2> },
    /// Click the corners of a subcatchment outline; close to create the subcatchment (or, with
    /// `node`, to give that subcatchment this outline).
    Trace { points: Vec<Pos2>, node: Option<NodeId> },
    /// Click the corners of a pond's top; close to estimate its storage (depth and side slope
    /// are asked for next).
    Pond { points: Vec<Pos2> },
    /// Measure a polyline length.
    Measure { points: Vec<Pos2> },
    /// Draw subcatchment `node`'s Tc flow path, from its most distant point to the outlet; each
    /// clicked point can start a new Tc segment.
    TcPath { node: NodeId, points: Vec<Pos2> },
    /// Draw a sub-area inside subcatchment `node`'s outline (points are kept inside it and snap
    /// to nearby corners and edges).
    SubArea { node: NodeId, points: Vec<Pos2> },
    /// Move the background (drag it) or resize it (drag a corner); drawings follow it.
    PlaceUnderlay,
    /// Pick two points on the background, then enter their latitude and longitude.
    Georef { points: Vec<Pos2> },
    /// Click the corners of the soil survey's area of interest.
    Aoi { points: Vec<Pos2> },
}

impl Tool {
    pub fn name(&self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Calibrate { .. } => "Calibrate",
            Tool::Trace { node: None, .. } => "Trace Subcatchment",
            Tool::Trace { node: Some(_), .. } => "Draw Outline",
            Tool::Pond { .. } => "Pond Estimator",
            Tool::Measure { .. } => "Measure",
            Tool::TcPath { .. } => "Tc Flow Path",
            Tool::SubArea { .. } => "Draw Sub-Area",
            Tool::PlaceUnderlay => "Place Background",
            Tool::Georef { .. } => "Georeference",
            Tool::Aoi { .. } => "Area of Interest",
        }
    }
}

/// A drawn shape of a subcatchment that can be edited point by point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeRef {
    Outline,
    /// The drawn sub-area in row `i` of the Area tab.
    SubArea(usize),
    TcPath,
}

impl ShapeRef {
    fn closed(self) -> bool {
        !matches!(self, ShapeRef::TcPath)
    }

    fn label(self) -> &'static str {
        match self {
            ShapeRef::Outline => "Edit Outline",
            ShapeRef::SubArea(_) => "Edit Sub-Area",
            ShapeRef::TcPath => "Edit Tc Path",
        }
    }
}

/// Which handle of the background is being dragged in [`Tool::PlaceUnderlay`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlaceMode {
    Move,
    /// Uniform resize about the opposite corner (world position).
    Resize {
        anchor: Pos2,
        start_dist: f32,
    },
}

/// Transient interaction state (not saved).
#[derive(Default)]
pub struct Interaction {
    pub drag: Option<Drag>,
    pub rubber: Option<(Pos2, Pos2)>,
    pub hover_world: Option<Pos2>,
    pub hover_node: Option<NodeId>,
    /// While drawing a sub-area: the number of points after each click (a click that follows a
    /// soil boundary adds several), so Backspace removes a whole click.
    pub clicks: Vec<usize>,
}

pub enum Drag {
    /// Moving the selection; `before` restores for undo.
    Nodes {
        before: Project,
        last: Pos2,
        cloned: bool,
    },
    /// Dragging the head of node `from`'s outflow `k`.
    Reroute {
        from: NodeId,
        k: usize,
        at: Pos2,
    },
    Pan,
    /// Moving or resizing the background: the transform so far is `k` (scale about the anchor)
    /// or the last pointer position (move).
    Underlay {
        mode: PlaceMode,
        last: Pos2,
        k: f32,
        before: Project,
    },
    /// Dragging point `index` of a drawn shape of subcatchment `node`.
    Vertex {
        node: NodeId,
        shape: ShapeRef,
        index: usize,
        before: Project,
    },
}

/// Requests from the canvas to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasAction {
    OpenReport(NodeId),
    OpenEdit(NodeId),
    Delete,
    ContextNode(NodeId),
    /// Right-click on empty diagram space.
    ContextCanvas,
    /// Finished calibration: two world points.
    Calibrated(Pos2, Pos2),
    /// Two world points picked for georeferencing.
    Georef(Pos2, Pos2),
    /// Finished area of interest (world coordinates).
    AoiTraced(Vec<Pos2>),
    /// Finished trace: outline in world coordinates, for a new subcatchment or the given one.
    Traced(Option<NodeId>, Vec<Pos2>),
    /// Finished pond footprint (world coordinates), for the pond estimator.
    PondTraced(Vec<Pos2>),
    Measured(Vec<Pos2>),
    /// Finished Tc flow path for a subcatchment (world coordinates, upstream end first).
    TcPath(NodeId, Vec<Pos2>),
    /// Finished sub-area inside a subcatchment's outline (already checked).
    SubArea(NodeId, Vec<Pos2>),
    /// A drawn shape of this subcatchment was edited on the diagram (areas and Tc lengths are
    /// already updated); open dialogs should pick it up.
    ShapeEdited(NodeId),
    /// A message for the status line.
    Message(String),
    Convert(NodeId, NodeType),
    ClearOutflows(NodeId),
}

/// Moves node `n` by (`dx`, `dy`) diagram units, with its drawings: a subcatchment's outline,
/// Tc flow path and drawn sub-areas travel with its symbol.
/// The pointer position that drags follow this frame. When the primary button went up this
/// frame it is where it was released: the pointer may have moved on within the same frame
/// (events arrive together after a slow frame, such as one that recalculated a large project),
/// and that movement must not nudge what was dropped (user report: a dropped node "settled" a
/// little, seconds later).
fn drag_pointer(ui: &Ui) -> Option<Pos2> {
    ui.input(|i| {
        let released = i.events.iter().find_map(|e| match e {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } => Some(*pos),
            _ => None,
        });
        released.or(i.pointer.interact_pos())
    })
}

pub fn move_node(n: &mut wavestorm_core::project::Node, dx: f64, dy: f64) {
    n.pos[0] += dx;
    n.pos[1] += dy;
    let mv = |pts: &mut Vec<Pt>| pts.iter_mut().for_each(|q| *q = [q[0] + dx, q[1] + dy]);
    n.outline.as_mut().map(mv);
    n.tc_path.as_mut().map(mv);
    if let NodeData::Subcat(sc) = &mut n.data {
        sc.areas.iter_mut().filter_map(|a| a.outline.as_mut()).for_each(mv);
    }
}

pub fn to_screen(view: &View, canvas: Rect, w: Pos2) -> Pos2 {
    canvas.min + view.offset + w.to_vec2() * view.zoom
}

pub fn to_world(view: &View, canvas: Rect, s: Pos2) -> Pos2 {
    ((s - canvas.min - view.offset) / view.zoom).to_pos2()
}

fn wp(p: [f64; 2]) -> Pos2 {
    pos2(p[0] as f32, p[1] as f32)
}

/// Point where the segment from the symbol centre `c` towards `toward` leaves the symbol.
fn boundary_point(t: NodeType, c: Pos2, d: f32, toward: Pos2) -> Pos2 {
    let pts = icons::node_outline(t, c, d);
    let dir = toward - c;
    if dir.length_sq() < 1e-6 {
        return c;
    }
    let mut best = c;
    let mut best_t = f32::INFINITY;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let e = b - a;
        let den = dir.x * e.y - dir.y * e.x;
        if den.abs() < 1e-9 {
            continue;
        }
        let w = a - c;
        let t = (w.x * e.y - w.y * e.x) / den;
        let u = (w.x * dir.y - w.y * dir.x) / den;
        if t > 0.0 && (0.0..=1.0).contains(&u) && t < best_t {
            best_t = t;
            best = c + dir * t;
        }
    }
    best
}

/// The node under a world position, topmost first.
pub fn node_at(project: &Project, w: Pos2, d: f32) -> Option<NodeId> {
    project.nodes.iter().rev().find(|n| (wp(n.pos) - w).length() <= d * 0.5).map(|n| n.id)
}

/// Polygon area by the shoelace formula (world units²).
pub fn polygon_area(pts: &[Pos2]) -> f32 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        a += p.x * q.y - q.x * p.y;
    }
    (a * 0.5).abs()
}

pub fn polygon_centroid(pts: &[Pos2]) -> Pos2 {
    let (mut cx, mut cy, mut a) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        let cross = (p.x * q.y - q.x * p.y) as f64;
        a += cross;
        cx += (p.x + q.x) as f64 * cross;
        cy += (p.y + q.y) as f64 * cross;
    }
    if a.abs() < 1e-9 {
        let n = pts.len().max(1) as f32;
        return pos2(pts.iter().map(|p| p.x).sum::<f32>() / n, pts.iter().map(|p| p.y).sum::<f32>() / n);
    }
    pos2((cx / (3.0 * a)) as f32, (cy / (3.0 * a)) as f32)
}

pub fn polyline_length(pts: &[Pos2]) -> f32 {
    pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// Draws and handles the diagram. `palette_drop` is a node type being dragged from the palette.
pub fn show(
    ui: &mut Ui,
    doc: &mut Doc,
    tool: &mut Tool,
    it: &mut Interaction,
    palette_drop: &mut Option<NodeType>,
) -> Vec<CanvasAction> {
    let t = Tokens::get(ui.ctx());
    let mut actions = Vec::new();
    let (canvas, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(canvas);
    if t.glass {
        crate::glass::canvas(&painter, canvas, &t);
    } else {
        painter.rect_filled(canvas, 0.0, t.canvas);
    }
    let d = doc.project.diagram.symbol_size as f32;
    if doc.fit_pending && canvas.width() > 50.0 {
        fit_view(doc, canvas, None);
        doc.fit_pending = false;
    }
    let view = doc.view;
    let pointer = ui.input(|i| i.pointer.hover_pos());
    it.hover_world = pointer.filter(|p| canvas.contains(*p)).map(|p| to_world(&view, canvas, p));

    // Zoom with the wheel (about the pointer), pinch, or ctrl+wheel; shift+wheel pans.
    if resp.hovered() {
        let (scroll, zoom, shift) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.shift));
        let mut factor = zoom;
        if (zoom - 1.0).abs() < 1e-4 && scroll.y != 0.0 && !shift {
            factor = (scroll.y * 0.0025).exp();
        }
        if shift && scroll != Vec2::ZERO {
            doc.view.offset += vec2(scroll.y + scroll.x, 0.0);
        }
        if (factor - 1.0).abs() > 1e-4
            && let Some(p) = pointer
        {
            zoom_about(doc, canvas, p, factor);
        }
    }

    draw_grid(&painter, doc, canvas, &t);
    draw_underlay(&painter, doc, canvas);
    draw_soils(&painter, doc, canvas, &t);
    draw_outlines(&painter, doc, canvas, &t);
    // Tc flow paths: one being divided in an open edit dialog (lettered as it is now divided),
    // else the stored path of each selected subcatchment.
    let mut pending = Vec::new();
    for w in &doc.windows {
        if let crate::windows::Window::Edit(e) = w
            && let Some(ps) = &e.tc_path
        {
            let (points, legs) = ps.resolved();
            let labels = wavestorm_core::tc::path_labels(
                points.len(),
                &wavestorm_core::tc::path_breaks(&wavestorm_core::tc::path_runs(&legs)),
            );
            let flows: Vec<_> = legs.iter().map(|l| Some(l.flow)).collect();
            let pts: Vec<Pos2> = points.iter().map(|q| wp(*q)).collect();
            draw_tc_path(&painter, doc, canvas, &pts, None, &labels, &flows, &t);
            pending.push(e.node);
        }
    }
    for n in doc.project.nodes.iter().filter(|n| doc.is_selected(n.id) && !pending.contains(&n.id)) {
        if let Some(path) = &n.tc_path {
            let pts: Vec<Pos2> = path.iter().map(|q| wp(*q)).collect();
            let labels = drawing::tc_path_labels(n);
            let flows = drawing::tc_leg_flows(n);
            draw_tc_path(&painter, doc, canvas, &pts, None, &labels, &flows, &t);
        }
    }
    draw_arrows(&painter, doc, canvas, it, &t);
    draw_nodes(&painter, doc, canvas, it, &t);
    if matches!(tool, Tool::Select) {
        draw_shape_handles(&painter, doc, canvas, &t);
    }

    let view = doc.view;
    let world_ptr = pointer.map(|p| to_world(&view, canvas, p));
    it.hover_node = world_ptr.filter(|_| resp.hovered()).and_then(|w| node_at(&doc.project, w, d));

    // Palette drop.
    if palette_drop.is_some()
        && ui.input(|i| i.pointer.any_released())
        && let (Some(kind), Some(p)) = (palette_drop.take(), pointer)
        && canvas.contains(p)
    {
        let w = to_world(&doc.view, canvas, p);
        let w = snap(doc, w);
        let mut new_id = 0;
        doc.edit("Node Create", |pr| new_id = pr.add_node(kind, [w.x as f64, w.y as f64]));
        doc.selection = vec![new_id];
    }

    match tool {
        Tool::Select => select_tool(ui, doc, canvas, &resp, it, &mut actions),
        Tool::PlaceUnderlay => place_underlay(ui, doc, canvas, &resp, it, &painter, &t, &mut actions),
        Tool::Calibrate { .. } | Tool::Measure { .. } | Tool::Georef { .. } => {
            let georef = matches!(tool, Tool::Georef { .. });
            let calibrate = georef || matches!(tool, Tool::Calibrate { .. });
            let mut finished = None;
            if let Tool::Calibrate { points } | Tool::Measure { points } | Tool::Georef { points } = tool {
                let need = if calibrate { 2 } else { usize::MAX };
                if resp.clicked()
                    && let Some(w) = world_ptr
                {
                    points.push(w);
                }
                let finish = (calibrate && points.len() >= need)
                    || (!calibrate
                        && (resp.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter)))
                        && points.len() >= 2);
                draw_polyline(&painter, doc, canvas, points, world_ptr, false, Color32::from_rgb(220, 30, 30));
                if finish {
                    finished = Some(if georef {
                        CanvasAction::Georef(points[0], points[1])
                    } else if calibrate {
                        CanvasAction::Calibrated(points[0], points[1])
                    } else {
                        CanvasAction::Measured(points.clone())
                    });
                }
            }
            if let Some(a) = finished {
                actions.push(a);
                *tool = Tool::Select;
            }
        }
        Tool::TcPath { node, points } => {
            if resp.clicked()
                && let Some(w) = world_ptr
            {
                // The second click of a double-click lands on the last point; don't repeat it.
                if points
                    .last()
                    .is_none_or(|l| (to_screen(&doc.view, canvas, *l) - to_screen(&doc.view, canvas, w)).length() > 3.0)
                {
                    points.push(w);
                }
            }
            if ui.input(|i| i.key_pressed(Key::Backspace)) {
                points.pop();
            }
            let finish = (resp.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter))) && points.len() >= 2;
            // While drawing, every clicked point is lettered.
            let labels: Vec<Option<String>> =
                (0..points.len()).map(|i| Some(wavestorm_core::tc::point_label(i))).collect();
            draw_tc_path(&painter, doc, canvas, points, if finish { None } else { world_ptr }, &labels, &[], &t);
            if finish {
                actions.push(CanvasAction::TcPath(*node, points.clone()));
                *tool = Tool::Select;
            }
        }
        Tool::Trace { points, node } => {
            // Corners snap to other outlines' corners, so neighbouring subcatchments can share them.
            let cursor = world_ptr.map(|w| snap_to_drawings(doc, canvas, w, None, None));
            let close = closing(ui, doc, canvas, &resp, points, cursor) && points.len() >= 3;
            draw_polyline(&painter, doc, canvas, points, if close { None } else { cursor }, true, t.subcat.1);
            if close {
                actions.push(CanvasAction::Traced(*node, points.clone()));
                *tool = Tool::Select;
            }
        }
        Tool::Pond { points } => {
            let cursor = world_ptr.map(|w| snap_to_drawings(doc, canvas, w, None, None));
            let close = closing(ui, doc, canvas, &resp, points, cursor) && points.len() >= 3;
            draw_polyline(&painter, doc, canvas, points, if close { None } else { cursor }, true, t.pond.1);
            if close {
                actions.push(CanvasAction::PondTraced(points.clone()));
                *tool = Tool::Select;
            }
        }
        Tool::Aoi { points } => {
            let cursor = world_ptr.map(|w| snap_to_drawings(doc, canvas, w, None, None));
            let close = closing(ui, doc, canvas, &resp, points, cursor) && points.len() >= 3;
            draw_polyline(&painter, doc, canvas, points, if close { None } else { cursor }, true, AOI_COLOR);
            if close {
                actions.push(CanvasAction::AoiTraced(points.clone()));
                *tool = Tool::Select;
            }
        }
        Tool::SubArea { node, points } => {
            let id = *node;
            let outline: Vec<Pt> = doc.project.node(id).and_then(|n| n.outline.clone()).unwrap_or_default();
            if outline.len() < 3 {
                actions.push(CanvasAction::Message("Draw the subcatchment's outline before its sub-areas.".into()));
                *tool = Tool::Select;
            } else {
                if ui.input(|i| i.key_pressed(Key::S) && i.modifiers.is_none()) && soil_rings(doc, true).is_some() {
                    doc.soil_snap = !doc.soil_snap;
                    actions.push(CanvasAction::Message(
                        if doc.soil_snap {
                            "Snapping to soil boundaries (S turns it off)"
                        } else {
                            "Not snapping to soil boundaries (S turns it on)"
                        }
                        .into(),
                    ));
                }
                let soils = soil_rings(doc, false);
                // Points stay inside the outline and snap to nearby corners and edges: of the
                // drawings first, then of the soil map units.
                let cursor = world_ptr.map(|w| {
                    let s = snap_to_drawings(doc, canvas, w, Some(id), None);
                    let s = match &soils {
                        Some(rings) if s == w => snap_to_rings(doc, canvas, w, rings),
                        _ => s,
                    };
                    wp(drawing::clamp_inside(pt(s), &outline))
                });
                // Two points on the same soil boundary: the edge between them follows it, the
                // shortest way that stays inside the outline, clear of the other sub-areas and
                // of the line drawn so far (otherwise the edge stays straight).
                let tol = 1.0 / doc.view.zoom as f64;
                let others = subarea_outlines(doc, id, None);
                let others: Vec<&[Pt]> = others.iter().map(Vec::as_slice).collect();
                let follow = |a: Pos2, b: Pos2, drawn: &[Pos2]| -> Vec<Pos2> {
                    let Some(rings) = &soils else { return Vec::new() };
                    let drawn: Vec<Pt> = drawn.iter().map(|q| pt(*q)).collect();
                    rings
                        .iter()
                        .filter_map(|r| drawing::follow_ring(r, pt(a), pt(b), tol))
                        .filter(|arc| !arc.is_empty())
                        .map(|arc| {
                            let chain: Vec<Pt> =
                                std::iter::once(pt(a)).chain(arc.iter().copied()).chain([pt(b)]).collect();
                            (drawing::polyline_length(&chain), arc, chain)
                        })
                        .filter(|(_, _, chain)| drawing::path_clear(chain, &outline, &others, &drawn))
                        .min_by(|x, y| x.0.total_cmp(&y.0))
                        .map(|(_, arc, _)| arc.into_iter().map(wp).collect())
                        .unwrap_or_default()
                };
                if points.is_empty() {
                    it.clicks.clear();
                }
                let before = points.len();
                let mut close = closing(ui, doc, canvas, &resp, points, cursor);
                if points.len() == before + 1 {
                    if before >= 1 {
                        // The drawn line so far, without the new point's own leg.
                        let arc = follow(points[before - 1], points[before], &points[..before]);
                        for (k, q) in arc.into_iter().enumerate() {
                            points.insert(before + k, q);
                        }
                    }
                    it.clicks.push(points.len());
                } else if points.len() + 1 == before {
                    // Backspace: remove the whole last click (a followed run, not just its end).
                    it.clicks.retain(|c| *c <= points.len());
                    points.truncate(it.clicks.last().copied().unwrap_or(0));
                }
                if close {
                    let shape: Vec<Pt> = points.iter().map(|q| pt(*q)).collect();
                    // Closing back to the first point can follow a boundary too, when the result
                    // is a valid sub-area; otherwise the straight closing edge is used.
                    let arc = match (points.last(), points.first()) {
                        (Some(l), Some(f)) => follow(*l, *f, points),
                        _ => Vec::new(),
                    };
                    let followed: Vec<Pt> = shape.iter().copied().chain(arc.iter().map(|q| pt(*q))).collect();
                    if !arc.is_empty() && drawing::subarea_problem(&followed, &outline, &others).is_none() {
                        points.extend(arc);
                    } else if let Some(problem) = drawing::subarea_problem(&shape, &outline, &others) {
                        actions.push(CanvasAction::Message(format!(
                            "{problem} Adjust the points (Backspace removes the last click) or press Esc."
                        )));
                        close = false;
                    }
                }
                let next = match doc.project.node(id).map(|n| &n.data) {
                    Some(NodeData::Subcat(sc)) => sc.areas.len(),
                    _ => 0,
                };
                // The rubber band to the pointer shows the boundary it would follow.
                let mut shown = points.clone();
                if !close && let (Some(l), Some(c)) = (points.last(), cursor) {
                    shown.extend(follow(*l, c, points));
                }
                draw_polyline(
                    &painter,
                    doc,
                    canvas,
                    &shown,
                    if close { None } else { cursor },
                    true,
                    subarea_color(next, &t),
                );
                if close {
                    actions.push(CanvasAction::SubArea(id, points.clone()));
                    *tool = Tool::Select;
                }
            }
        }
    }
    if *tool == Tool::PlaceUnderlay && ui.input(|i| i.key_pressed(Key::Enter)) && it.drag.is_none() {
        *tool = Tool::Select;
        actions.push(CanvasAction::Message("Background placed".into()));
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) && *tool != Tool::Select {
        *tool = Tool::Select;
    }
    actions
}

fn pt(p: Pos2) -> Pt {
    [p.x as f64, p.y as f64]
}

/// Click handling shared by the polygon tools: a click adds `cursor` as a point (or closes the
/// polygon when it lands on the first point); a double-click or Enter closes it; Backspace
/// removes the last point. Returns true when the polygon should close.
fn closing(ui: &Ui, doc: &Doc, canvas: Rect, resp: &Response, points: &mut Vec<Pos2>, cursor: Option<Pos2>) -> bool {
    let mut close = false;
    if let Some(w) = cursor {
        let near_first = points.len() >= 3
            && (to_screen(&doc.view, canvas, points[0]) - to_screen(&doc.view, canvas, w)).length() < 8.0;
        if resp.double_clicked() && points.len() >= 3 {
            close = true;
        } else if resp.clicked() {
            if near_first {
                close = true;
            } else if points
                .last()
                .is_none_or(|l| (to_screen(&doc.view, canvas, *l) - to_screen(&doc.view, canvas, w)).length() > 3.0)
            {
                points.push(w);
            }
        }
    }
    if ui.input(|i| i.key_pressed(Key::Enter)) && points.len() >= 3 {
        close = true;
    }
    if ui.input(|i| i.key_pressed(Key::Backspace)) {
        points.pop();
    }
    close
}

/// The colour of the drawn sub-area in Area row `i` (the remainder uses the subcatchment colour).
pub fn subarea_color(i: usize, t: &Tokens) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(245, 158, 11),
        Color32::from_rgb(59, 130, 246),
        Color32::from_rgb(168, 85, 247),
        Color32::from_rgb(236, 72, 153),
        Color32::from_rgb(20, 184, 166),
        Color32::from_rgb(132, 204, 22),
        Color32::from_rgb(249, 115, 22),
        Color32::from_rgb(14, 165, 233),
    ];
    icons::ink(t, PALETTE[i % PALETTE.len()])
}

/// The drawn sub-area outlines of subcatchment `id`, except row `skip`.
fn subarea_outlines(doc: &Doc, id: NodeId, skip: Option<usize>) -> Vec<Vec<Pt>> {
    match doc.project.node(id).map(|n| &n.data) {
        Some(NodeData::Subcat(sc)) => {
            // Rows split by soil group share a drawing: each drawing counts once, and skipping a
            // row skips its twins too.
            let skipped = skip.and_then(|i| sc.areas.get(i)).and_then(|a| a.outline.as_ref());
            let mut out: Vec<Vec<Pt>> = Vec::new();
            for o in sc.areas.iter().filter_map(|a| a.outline.as_ref()) {
                if Some(o) != skipped && !out.contains(o) {
                    out.push(o.clone());
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// The points of one of a node's drawn shapes.
pub fn shape_points(n: &wavestorm_core::project::Node, s: ShapeRef) -> Option<&Vec<Pt>> {
    match s {
        ShapeRef::Outline => n.outline.as_ref(),
        ShapeRef::TcPath => n.tc_path.as_ref(),
        ShapeRef::SubArea(i) => match &n.data {
            NodeData::Subcat(sc) => sc.areas.get(i).and_then(|a| a.outline.as_ref()),
            _ => None,
        },
    }
}

/// Applies `f` to the points of one of a node's shapes and returns its result. A sub-area split
/// by soil group has the same drawing on several Area rows: they all change together, so the
/// copies never drift apart.
fn edit_shape<R>(
    n: &mut wavestorm_core::project::Node,
    s: ShapeRef,
    mut f: impl FnMut(&mut Vec<Pt>) -> R,
) -> Option<R> {
    match s {
        ShapeRef::Outline => n.outline.as_mut().map(f),
        ShapeRef::TcPath => n.tc_path.as_mut().map(f),
        ShapeRef::SubArea(i) => {
            let NodeData::Subcat(sc) = &mut n.data else { return None };
            let shared = sc.areas.get(i)?.outline.clone()?;
            let mut out = None;
            for (j, a) in sc.areas.iter_mut().enumerate() {
                if let Some(o) = a.outline.as_mut().filter(|o| **o == shared) {
                    let r = f(o);
                    if j == i {
                        out = Some(r);
                    }
                }
            }
            out
        }
    }
}

/// The shapes of a node that can be edited, in drawing order.
fn shapes_of(n: &wavestorm_core::project::Node) -> Vec<ShapeRef> {
    let mut v = Vec::new();
    if n.outline.is_some() {
        v.push(ShapeRef::Outline);
    }
    if let NodeData::Subcat(sc) = &n.data {
        v.extend(sc.areas.iter().enumerate().filter(|(_, a)| a.outline.is_some()).map(|(i, _)| ShapeRef::SubArea(i)));
    }
    if n.tc_path.is_some() {
        v.push(ShapeRef::TcPath);
    }
    v
}

/// Snaps `w` to a corner of a drawn outline or sub-area within 8 px (any subcatchment's, so
/// neighbours can share corners), else to an edge of `node`'s own drawings within 6 px. `skip`
/// leaves out the point being dragged.
fn snap_to_drawings(
    doc: &Doc,
    canvas: Rect,
    w: Pos2,
    node: Option<NodeId>,
    skip: Option<(NodeId, ShapeRef, usize)>,
) -> Pos2 {
    let s = to_screen(&doc.view, canvas, w);
    let near = |q: Pos2| (to_screen(&doc.view, canvas, q) - s).length();
    let mut best: Option<(f32, Pos2)> = None;
    for n in &doc.project.nodes {
        for shape in shapes_of(n).into_iter().filter(|sh| *sh != ShapeRef::TcPath) {
            let Some(pts) = shape_points(n, shape) else { continue };
            for (i, q) in pts.iter().enumerate() {
                if skip == Some((n.id, shape, i)) {
                    continue;
                }
                let d = near(wp(*q));
                if d < 8.0 && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, wp(*q)));
                }
            }
        }
    }
    if let Some((_, q)) = best {
        return q;
    }
    if let Some(n) = node.and_then(|id| doc.project.node(id)) {
        for shape in shapes_of(n).into_iter().filter(|sh| *sh != ShapeRef::TcPath) {
            if skip.is_some_and(|(id, sh, _)| id == n.id && sh == shape) {
                continue;
            }
            let Some(pts) = shape_points(n, shape) else { continue };
            let q = wp(drawing::nearest_on_boundary(pt(w), pts));
            let d = near(q);
            if d < 6.0 && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, q));
            }
        }
    }
    best.map_or(w, |(_, q)| q)
}

/// The soil map unit boundaries (outer rings and holes, diagram units) that drawing snaps to:
/// while the soils are shown and snapping is on (or regardless of the setting with `any`).
fn soil_rings(doc: &Doc, any: bool) -> Option<Vec<&Vec<Pt>>> {
    let shown = doc.project.soils.as_ref().is_some_and(|m| m.visible);
    let layer = doc.soil_layer.as_ref().filter(|_| shown && (any || doc.soil_snap))?;
    Some(layer.shapes.iter().flat_map(|s| s.rings.iter()).collect())
}

/// `w` snapped to the nearest ring corner within 8 px, else the nearest ring edge within 6 px.
fn snap_to_rings(doc: &Doc, canvas: Rect, w: Pos2, rings: &[&Vec<Pt>]) -> Pos2 {
    let s = to_screen(&doc.view, canvas, w);
    let near = |q: Pt| (to_screen(&doc.view, canvas, wp(q)) - s).length();
    let corner = rings.iter().flat_map(|r| r.iter()).map(|q| (near(*q), *q)).filter(|(d, _)| *d < 8.0);
    if let Some((_, q)) = corner.min_by(|a, b| a.0.total_cmp(&b.0)) {
        return wp(q);
    }
    rings
        .iter()
        .map(|r| drawing::nearest_on_boundary(pt(w), r))
        .map(|q| (near(q), q))
        .filter(|(d, _)| *d < 6.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(w, |(_, q)| wp(q))
}

/// The background image's rectangle in diagram units.
fn underlay_rect(doc: &Doc) -> Option<Rect> {
    let (u, tex) = (doc.project.diagram.underlay.as_ref()?, doc.underlay_tex.as_ref()?);
    Some(Rect::from_min_size(wp(u.origin), tex.size_vec2() * u.scale as f32))
}

/// Moves or resizes the background with the pointer: drag inside it to move, drag a corner to
/// resize (keeping its proportions, about the opposite corner). Every drawing moves and scales
/// with it so it stays registered, and the calibration is kept (real sizes do not change).
#[allow(clippy::too_many_arguments)]
fn place_underlay(
    ui: &mut Ui,
    doc: &mut Doc,
    canvas: Rect,
    resp: &Response,
    it: &mut Interaction,
    painter: &egui::Painter,
    t: &Tokens,
    actions: &mut Vec<CanvasAction>,
) {
    let Some(rect) = underlay_rect(doc) else { return };
    if doc.project.diagram.underlay.as_ref().is_some_and(|u| u.locked) {
        actions.push(CanvasAction::Message("The background is locked (Background Settings).".into()));
        return;
    }
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let screen: Vec<Pos2> = corners.iter().map(|c| to_screen(&doc.view, canvas, *c)).collect();
    // Frame and corner handles.
    let r = Rect::from_two_pos(screen[0], screen[2]);
    painter.rect_stroke(r, 0.0, Stroke::new(1.5, t.hint), egui::StrokeKind::Middle);
    for c in &screen {
        let h = Rect::from_center_size(*c, vec2(10.0, 10.0));
        painter.rect_filled(h, 2.0, t.canvas);
        painter.rect_stroke(h, 2.0, Stroke::new(1.5, t.hint), egui::StrokeKind::Inside);
    }
    let pointer = drag_pointer(ui);
    let corner_at = |p: Pos2| screen.iter().position(|c| (*c - p).length() < 9.0);
    if it.drag.is_none()
        && let Some(hp) = ui.input(|i| i.pointer.hover_pos())
    {
        if corner_at(hp).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        } else if r.contains(hp) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        }
    }
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(p0) = ui.input(|i| i.pointer.press_origin())
    {
        let mode = match corner_at(p0) {
            Some(i) => {
                let (corner, anchor) = (corners[i], corners[(i + 2) % 4]);
                Some(PlaceMode::Resize { anchor, start_dist: (corner - anchor).length().max(1e-3) })
            }
            None if r.contains(p0) => Some(PlaceMode::Move),
            None => None,
        };
        if let Some(mode) = mode {
            it.drag = Some(Drag::Underlay {
                mode,
                last: to_world(&doc.view, canvas, p0),
                k: 1.0,
                before: doc.project.clone(),
            });
        }
    }
    if let (Some(Drag::Underlay { mode, last, k, .. }), Some(p)) = (&mut it.drag, pointer) {
        let w = to_world(&doc.view, canvas, p);
        // The change since the last frame, as a scale `inc` about `about` plus a shift.
        let (about, inc, shift) = match *mode {
            PlaceMode::Move => {
                let d = w - *last;
                *last = w;
                (Pos2::ZERO, 1.0f64, [d.x as f64, d.y as f64])
            }
            PlaceMode::Resize { anchor, start_dist } => {
                let k_new = ((w - anchor).length() / start_dist).max(0.02);
                let inc = (k_new / *k) as f64;
                *k = k_new;
                (anchor, inc, [0.0, 0.0])
            }
        };
        let a = pt(about);
        let f = move |q: Pt| [a[0] + (q[0] - a[0]) * inc + shift[0], a[1] + (q[1] - a[1]) * inc + shift[1]];
        if let Some(u) = &mut doc.project.diagram.underlay {
            u.origin = f(u.origin);
            u.scale *= inc;
            u.feet_per_unit = u.feet_per_unit.map(|fpu| fpu / inc);
        }
        drawing::transform(&mut doc.project, &f);
    }
    if (resp.drag_stopped() || (matches!(it.drag, Some(Drag::Underlay { .. })) && !ui.input(|i| i.pointer.any_down())))
        && let Some(Drag::Underlay { mode, before, .. }) = it.drag.take()
    {
        doc.commit_from(if mode == PlaceMode::Move { "Move Background" } else { "Resize Background" }, before);
    }
}

fn snap(doc: &Doc, w: Pos2) -> Pos2 {
    let g = doc.project.diagram.grid as f32;
    if doc.project.diagram.snap_to_grid && g > 0.0 { pos2((w.x / g).round() * g, (w.y / g).round() * g) } else { w }
}

pub fn zoom_about(doc: &mut Doc, canvas: Rect, screen: Pos2, factor: f32) {
    let before = to_world(&doc.view, canvas, screen);
    doc.view.zoom = (doc.view.zoom * factor).clamp(0.02, 40.0);
    let after = to_screen(&doc.view, canvas, before);
    doc.view.offset += screen - after;
}

/// Fits all nodes (or the given ids) and the underlay in view.
pub fn fit_view(doc: &mut Doc, canvas: Rect, only: Option<&[NodeId]>) {
    let d = doc.project.diagram.symbol_size as f32;
    let mut bb = Rect::NOTHING;
    for n in &doc.project.nodes {
        if only.is_some_and(|o| !o.contains(&n.id)) {
            continue;
        }
        let c = wp(n.pos);
        bb = bb.union(Rect::from_center_size(c, vec2(d * 2.5, d * 1.8)).translate(vec2(0.0, d * 0.3)));
        if let Some(o) = &n.outline {
            for p in o {
                bb.extend_with(wp(*p));
            }
        }
    }
    if only.is_none()
        && let (Some(u), Some(tex)) = (&doc.project.diagram.underlay, &doc.underlay_tex)
        && u.visible
    {
        let s = tex.size_vec2() * u.scale as f32;
        bb = bb.union(Rect::from_min_size(wp(u.origin), s));
    }
    if !bb.is_finite() || bb.width() <= 0.0 {
        doc.view = View::default();
        return;
    }
    let zoom = (canvas.width() / bb.width()).min(canvas.height() / bb.height()).clamp(0.05, 4.0) * 0.95;
    doc.view.zoom = zoom;
    doc.view.offset = canvas.size() / 2.0 - bb.center().to_vec2() * zoom;
}

fn draw_grid(p: &egui::Painter, doc: &Doc, canvas: Rect, t: &Tokens) {
    if !doc.project.diagram.show_grid {
        return;
    }
    let g = doc.project.diagram.grid as f32 * doc.view.zoom;
    if g < 6.0 {
        return;
    }
    let origin = canvas.min + doc.view.offset;
    let mut x = origin.x - ((origin.x - canvas.min.x) / g).floor() * g;
    while x < canvas.max.x {
        let mut y = origin.y - ((origin.y - canvas.min.y) / g).floor() * g;
        while y < canvas.max.y {
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(1.5, 1.5)), 0.0, t.shadow);
            y += g;
        }
        x += g;
    }
}

fn draw_underlay(p: &egui::Painter, doc: &Doc, canvas: Rect) {
    let (Some(u), Some(tex)) = (&doc.project.diagram.underlay, &doc.underlay_tex) else { return };
    if !u.visible {
        return;
    }
    let size = tex.size_vec2() * u.scale as f32;
    let min = to_screen(&doc.view, canvas, wp(u.origin));
    let rect = Rect::from_min_size(min, size * doc.view.zoom);
    let tint = Color32::from_white_alpha((u.opacity.clamp(0.05, 1.0) * 255.0) as u8);
    p.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
}

/// Outline colour of the soil survey's area of interest.
pub const AOI_COLOR: Color32 = Color32::from_rgb(200, 40, 160);

/// Map colour of a hydrologic soil group (green A to red D; grey when unrated).
pub fn hsg_color(g: Option<wavestorm_core::cn::Hsg>) -> Color32 {
    let (r, gr, b) = wavestorm_core::soils::group_rgb(g);
    Color32::from_rgb(r, gr, b)
}

/// One soil map unit polygon ready to paint.
pub struct SoilShape {
    pub group: Option<wavestorm_core::cn::Hsg>,
    pub label: String,
    /// Outer ring then holes (diagram units).
    pub rings: Vec<Vec<Pt>>,
    tris: Vec<[usize; 3]>,
    label_at: Option<Pt>,
}

/// The project's soil map projected onto the diagram, kept until the map or the background's
/// placement changes (projecting and triangulating every frame would be wasteful).
pub struct SoilLayer {
    key: (wavestorm_core::project::Underlay, wavestorm_core::soils::SoilMap),
    pub shapes: Vec<SoilShape>,
    pub aoi: Vec<Pt>,
}

/// Rebuilds `doc.soil_layer` when the soil map or the background placement changed.
pub fn sync_soil_layer(doc: &mut Doc) {
    let (Some(map), Some(u)) = (&doc.project.soils, &doc.project.diagram.underlay) else {
        doc.soil_layer = None;
        return;
    };
    // The image bytes don't affect placement; leave them out of the key.
    let mut u = u.clone();
    u.bytes = Vec::new();
    if doc.soil_layer.as_ref().is_some_and(|l| l.key.0 == u && l.key.1 == *map) {
        return;
    }
    let Some(to) = wavestorm_core::geo::projector(&u) else {
        doc.soil_layer = None;
        return;
    };
    let shapes = map
        .polygons
        .iter()
        .map(|poly| {
            let rings: Vec<Vec<Pt>> = poly.rings.iter().map(|r| r.iter().map(|q| to(*q)).collect()).collect();
            let outer = rings.first().cloned().unwrap_or_default();
            let holes: Vec<&[Pt]> = rings.iter().skip(1).map(Vec::as_slice).collect();
            let group = map.group_of(&poly.mukey);
            let symbol = map.unit(&poly.mukey).map(|u| u.symbol.clone()).unwrap_or_default();
            SoilShape {
                group,
                label: format!("{symbol} ({})", group.map_or('-', |g| g.letter())),
                tris: drawing::triangulate(&outer),
                label_at: drawing::label_spot(&outer, &holes).map(|(p, _)| p),
                rings,
            }
        })
        .collect();
    let aoi = map.aoi.iter().map(|q| to(*q)).collect();
    doc.soil_layer = Some(SoilLayer { key: (u.clone(), map.clone()), shapes, aoi });
}

/// The soil map units (coloured by soil group, labelled with symbol and group) and the area of
/// interest: the fetched one, and one being prepared in the Soils window.
fn draw_soils(p: &egui::Painter, doc: &Doc, canvas: Rect, t: &Tokens) {
    let dashed = |pts: &[Pt]| {
        let mut s: Vec<Pos2> = pts.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect();
        if let Some(f) = s.first().copied() {
            s.push(f);
        }
        p.extend(Shape::dashed_line(&s, Stroke::new(2.0, AOI_COLOR), 8.0, 5.0));
    };
    if let (Some(layer), Some(map)) = (&doc.soil_layer, &doc.project.soils)
        && map.visible
    {
        for s in &layer.shapes {
            let Some(outer) = s.rings.first() else { continue };
            let c = hsg_color(s.group);
            let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 60);
            let mut mesh = egui::Mesh::default();
            for q in outer {
                mesh.colored_vertex(to_screen(&doc.view, canvas, wp(*q)), fill);
            }
            for [a, b, cc] in &s.tris {
                mesh.add_triangle(*a as u32, *b as u32, *cc as u32);
            }
            p.add(Shape::mesh(mesh));
            for r in &s.rings {
                let pts: Vec<Pos2> = r.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect();
                p.add(Shape::closed_line(pts, Stroke::new(1.2, c)));
            }
        }
        for s in &layer.shapes {
            let Some(at) = s.label_at else { continue };
            let Some(outer) = s.rings.first() else { continue };
            let r = Rect::from_points(&outer.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect::<Vec<_>>());
            if r.width().min(r.height()) < 40.0 || !canvas.intersects(r) {
                continue;
            }
            let at = to_screen(&doc.view, canvas, wp(at));
            let ink = if t.is_dark() { Color32::WHITE } else { Color32::from_rgb(40, 40, 40) };
            p.text(at, Align2::CENTER_CENTER, &s.label, FontId::proportional(11.0), ink);
        }
        dashed(&layer.aoi);
    }
    for w in &doc.windows {
        if let crate::windows::Window::Soils(s) = w
            && let Some(aoi) = &s.aoi
        {
            dashed(aoi);
        }
    }
}

/// Fills a simple (possibly concave) polygon given in diagram units.
fn fill_polygon(p: &egui::Painter, doc: &Doc, canvas: Rect, poly: &[Pt], fill: Color32) {
    let mut mesh = egui::Mesh::default();
    for q in poly {
        mesh.colored_vertex(to_screen(&doc.view, canvas, wp(*q)), fill);
    }
    for [a, b, c] in drawing::triangulate(poly) {
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    p.add(Shape::mesh(mesh));
}

/// Subcatchment outlines and their drawn sub-areas. The outline's fill (the subcatchment
/// colour) shows the remainder; each drawn sub-area has its own colour (as on the Area tab)
/// and, when there is room, its curve number.
fn draw_outlines(p: &egui::Painter, doc: &Doc, canvas: Rect, t: &Tokens) {
    let obstacles = drawing::label_obstacles(&doc.project);
    let soft: Vec<&[Pt]> = obstacles.iter().map(Vec::as_slice).collect();
    for n in &doc.project.nodes {
        let Some(o) = &n.outline else { continue };
        if o.len() < 3 {
            continue;
        }
        let pts: Vec<Pos2> = o.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect();
        let sel = doc.is_selected(n.id);
        let a = |c: Color32, k: u8| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), k);
        // Ponds drawn with the pond estimator show their footprint in the pond colour.
        let edge = if matches!(n.data, NodeData::Pond(_)) { t.pond.1 } else { t.subcat.1 };
        fill_polygon(p, doc, canvas, o, a(edge, if sel { 60 } else { 34 }));
        if let NodeData::Subcat(sc) = &n.data {
            for (i, area) in sc.areas.iter().enumerate() {
                let Some(so) = &area.outline else { continue };
                // Rows split by soil group share one drawing: paint it once.
                if drawing::shape_row(sc, i) != i {
                    continue;
                }
                let c = subarea_color(i, t);
                fill_polygon(p, doc, canvas, so, a(c, if sel { 110 } else { 80 }));
                let sp: Vec<Pos2> = so.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect();
                p.add(Shape::closed_line(sp, Stroke::new(1.5, c)));
            }
            // Curve-number labels: each drawn sub-area, and the remainder (placed clear of them),
            // away from node symbols and Tc paths where they fit.
            let drawn: Vec<&[Pt]> = sc.areas.iter().filter_map(|a| a.outline.as_deref()).collect();
            for (shape, cn) in drawing::cn_regions(sc) {
                let (region, hard) = match shape {
                    Some(so) => (so, &[][..]),
                    None => (o.as_slice(), drawn.as_slice()),
                };
                // Skip the search for shapes too small (or too far off screen) to label.
                let r =
                    Rect::from_points(&region.iter().map(|q| to_screen(&doc.view, canvas, wp(*q))).collect::<Vec<_>>());
                if r.width().min(r.height()) < 16.0 || !canvas.intersects(r) {
                    continue;
                }
                let label = format!("CN {}", wavestorm_core::units::group(cn, 0));
                let font = FontId::proportional(11.0);
                let width = p.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE).size().x;
                // The label must fit: its half-width (roughly) and half-height inside the clearance.
                let fits = |clear: f64| {
                    let clear = clear as f32 * doc.view.zoom;
                    clear >= 8.0 && clear >= width * 0.45
                };
                let (at, clear) = drawing::place_label(region, hard, &soft, fits);
                if !fits(clear) {
                    continue;
                }
                let at = to_screen(&doc.view, canvas, wp(at));
                p.text(
                    at + vec2(0.8, 0.8),
                    Align2::CENTER_CENTER,
                    &label,
                    font.clone(),
                    if t.is_dark() { Color32::BLACK } else { Color32::WHITE },
                );
                p.text(
                    at,
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    if t.is_dark() { Color32::WHITE } else { icons::ink(t, Color32::from_rgb(20, 20, 20)) },
                );
            }
        }
        p.add(Shape::closed_line(pts, Stroke::new(if sel { 2.5 } else { 1.5 }, edge)));
    }
}

/// A routing arrowhead: white with a coloured edge, or in the glass theme a little glass
/// pyramid (its two faces lit and shaded from the top-left, with a cast shadow).
fn arrow_head(p: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, stroke: Stroke, t: &Tokens) {
    let dir = dir.normalized();
    let side = vec2(-dir.y, dir.x);
    let back = tip - dir * size;
    let (l, r) = (back + side * size * 0.45, back - side * size * 0.45);
    if !t.glass {
        p.add(Shape::convex_polygon(vec![tip, l, r], Color32::WHITE, stroke));
        return;
    }
    let drop = vec2(1.0, 2.5);
    p.add(Shape::convex_polygon(
        vec![tip + drop, l + drop, r + drop],
        crate::glass::alpha(Color32::BLACK, 0.5),
        Stroke::NONE,
    ));
    let light = vec2(-0.6, -0.8);
    let lit = |s: Vec2| {
        if s.dot(light) > 0.0 {
            crate::widgets::lerp_color(stroke.color, Color32::WHITE, 0.45)
        } else {
            crate::widgets::lerp_color(stroke.color, Color32::BLACK, 0.35)
        }
    };
    // The ridge runs from the tip back along the axis, slightly raised toward the light.
    let ridge = back + dir * size * 0.2;
    let mut mesh = egui::Mesh::default();
    for (a, s) in [(l, side), (r, -side)] {
        let i = mesh.vertices.len() as u32;
        let c = lit(s);
        mesh.colored_vertex(tip, crate::widgets::lerp_color(c, Color32::WHITE, 0.2));
        mesh.colored_vertex(a, c);
        mesh.colored_vertex(ridge, crate::widgets::lerp_color(c, stroke.color, 0.5));
        mesh.add_triangle(i, i + 1, i + 2);
    }
    // The back face between the two wings.
    let i = mesh.vertices.len() as u32;
    let back_col = crate::widgets::lerp_color(stroke.color, Color32::BLACK, 0.5);
    mesh.colored_vertex(l, back_col);
    mesh.colored_vertex(r, back_col);
    mesh.colored_vertex(ridge, crate::widgets::lerp_color(stroke.color, Color32::BLACK, 0.2));
    mesh.add_triangle(i, i + 1, i + 2);
    p.add(Shape::mesh(mesh));
    p.add(Shape::closed_line(
        vec![tip, l, r],
        Stroke::new(0.8, crate::widgets::lerp_color(stroke.color, Color32::WHITE, 0.3)),
    ));
}

/// A routing line: plain, or in the glass theme a lit glass tube — a soft glow, a cast
/// shadow, dark edges, the coloured body and a highlight along the side facing the light.
/// Dashed lines keep their dashes (all layers dash in step).
fn route_line(p: &egui::Painter, a: Pos2, b: Pos2, s: Stroke, dashed: bool, t: &Tokens) {
    if !t.glass {
        line(p, a, b, s, dashed);
        return;
    }
    let dir = (b - a).normalized();
    let mut up = vec2(-dir.y, dir.x);
    if up.dot(vec2(-0.6, -0.8)) < 0.0 {
        up = -up;
    }
    let w = s.width;
    p.line_segment([a, b], Stroke::new(w * 5.0, crate::glass::alpha(s.color, 0.10)));
    let drop = vec2(1.0, w + 1.5);
    line(p, a + drop, b + drop, Stroke::new(w + 0.5, crate::glass::alpha(Color32::BLACK, 0.5)), dashed);
    line(p, a, b, Stroke::new(w + 1.6, crate::widgets::lerp_color(s.color, Color32::BLACK, 0.55)), dashed);
    line(p, a, b, s, dashed);
    let hl = up * w * 0.28;
    line(
        p,
        a + hl,
        b + hl,
        Stroke::new((w * 0.38).max(0.7), crate::widgets::lerp_color(s.color, Color32::WHITE, 0.75)),
        dashed,
    );
}

/// Where a routing line stops so the glass tube ends inside its arrowhead.
fn line_end(tip: Pos2, from: Pos2, head: f32, t: &Tokens) -> Pos2 {
    if t.glass { tip - (tip - from).normalized() * head * 0.75 } else { tip }
}

/// Screen geometry of node `n`'s outflow `k`: (start, end) with `end` at the arrowhead.
fn arrow_geom(doc: &Doc, canvas: Rect, from: NodeId, k: usize) -> Option<(Pos2, Pos2)> {
    let d = doc.project.diagram.symbol_size as f32;
    let n = doc.project.node(from)?;
    let target = doc.project.node(n.outflows.get(k).copied().flatten()?)?;
    let (a, b) = (wp(n.pos), wp(target.pos));
    let start = boundary_point(n.node_type(), a, d, b);
    let end = boundary_point(target.node_type(), b, d, a);
    let (s, e) = (to_screen(&doc.view, canvas, start), to_screen(&doc.view, canvas, end));
    // Several outflows to the same node are drawn side by side.
    let same: Vec<usize> = (0..3).filter(|j| n.outflows[*j] == Some(target.id)).collect();
    if same.len() > 1 {
        let pos = same.iter().position(|j| *j == k).unwrap_or(0) as f32 - (same.len() - 1) as f32 / 2.0;
        let dir = (e - s).normalized();
        let off = egui::vec2(-dir.y, dir.x) * pos * 7.0;
        return Some((s + off, e + off));
    }
    Some((s, e))
}

fn route_stroke(k: usize, t: &Tokens, zoom: f32) -> (Stroke, bool) {
    // Glass tubes are a little thicker so their shading reads.
    let w = (1.3 * zoom.sqrt()).clamp(1.0, 2.5) * if t.glass { 1.5 } else { 1.0 };
    match k {
        0 => (Stroke::new(w, t.arrow), false),
        1 => (Stroke::new(w, t.arrow_secondary), true),
        _ => (Stroke::new(w, t.arrow_tertiary), true),
    }
}

fn draw_arrows(p: &egui::Painter, doc: &Doc, canvas: Rect, it: &Interaction, t: &Tokens) {
    let head = (doc.project.diagram.symbol_size as f32 * 0.22 * doc.view.zoom).clamp(6.0, 18.0);
    for n in &doc.project.nodes {
        for k in 0..n.node_type().outflow_count() {
            if let Some(Drag::Reroute { from, k: dk, at }) = &it.drag
                && *from == n.id
                && *dk == k
            {
                let a = to_screen(&doc.view, canvas, wp(n.pos));
                let (s, dashed) = route_stroke(k, t, doc.view.zoom);
                route_line(p, a, line_end(*at, a, head, t), s, dashed, t);
                arrow_head(p, *at, *at - a, head, s, t);
                continue;
            }
            if let Some((a, b)) = arrow_geom(doc, canvas, n.id, k) {
                let (s, dashed) = route_stroke(k, t, doc.view.zoom);
                route_line(p, a, line_end(b, a, head, t), s, dashed, t);
                arrow_head(p, b, b - a, head, s, t);
            }
        }
    }
}

fn line(p: &egui::Painter, a: Pos2, b: Pos2, s: Stroke, dashed: bool) {
    if dashed {
        p.extend(Shape::dashed_line(&[a, b], s, 7.0, 4.0));
    } else {
        p.line_segment([a, b], s);
    }
}

/// Where the outflow handle of an unconnected outflow `k` sits (screen).
fn handle_pos(doc: &Doc, canvas: Rect, from: NodeId, k: usize) -> Option<Pos2> {
    let d = doc.project.diagram.symbol_size as f32 * doc.view.zoom;
    let n = doc.project.node(from)?;
    if let Some((_, b)) = arrow_geom(doc, canvas, from, k) {
        return Some(b);
    }
    let c = to_screen(&doc.view, canvas, wp(n.pos));
    let off = [vec2(0.75, -0.15), vec2(0.6, 0.55), vec2(0.0, 0.85)];
    Some(c + off.get(k).copied().unwrap_or(Vec2::ZERO) * d)
}

/// Screen tip and back centre of the arrowhead of node `from`'s outflow `k` (for automation).
pub fn arrowhead(doc: &Doc, canvas: Rect, from: NodeId, k: usize) -> Option<(Pos2, Pos2)> {
    let d = doc.project.diagram.symbol_size as f32 * doc.view.zoom;
    let (a, tip) = arrow_geom(doc, canvas, from, k)?;
    Some((tip, tip - (tip - a).normalized() * (d * 0.22).clamp(6.0, 18.0)))
}

/// Distance from `p` to the segment `a`–`b`.
fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let f = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * f - p).length()
}

/// The arrowhead (outflow handle) under screen point `p`: node and outflow index. Arrows of
/// every node with outflows count, plus the loose handles of selected nodes. The whole head is
/// the target (tip back along the arrow by its drawn size, with a few pixels of slack), and
/// the nearest wins when heads overlap.
fn handle_at(doc: &Doc, canvas: Rect, p: Pos2) -> Option<(NodeId, usize)> {
    let d = doc.project.diagram.symbol_size as f32 * doc.view.zoom;
    let connected_head = (d * 0.22).clamp(6.0, 18.0);
    let loose_head = (d * 0.2).clamp(6.0, 14.0);
    let mut best: Option<((NodeId, usize), f32)> = None;
    for n in &doc.project.nodes {
        let selected = doc.is_selected(n.id);
        for k in 0..n.node_type().outflow_count() {
            let connected = n.outflows.get(k).copied().flatten().is_some();
            if !connected && !selected {
                continue;
            }
            let Some(tip) = handle_pos(doc, canvas, n.id, k) else { continue };
            let (from, head) = match arrow_geom(doc, canvas, n.id, k) {
                Some((a, _)) => (a, connected_head),
                None => (to_screen(&doc.view, canvas, wp(n.pos)), loose_head),
            };
            let back = tip - (tip - from).normalized() * head;
            let dist = dist_to_segment(p, tip, back);
            let reach = (head * 0.55).max(8.0);
            if dist <= reach && best.is_none_or(|(_, b)| dist < b) {
                best = Some(((n.id, k), dist));
            }
        }
    }
    best.map(|(h, _)| h)
}

fn draw_nodes(p: &egui::Painter, doc: &Doc, canvas: Rect, it: &Interaction, t: &Tokens) {
    let d = doc.project.diagram.symbol_size as f32 * doc.view.zoom;
    let font = (d * 0.27).clamp(6.0, 22.0);
    for n in &doc.project.nodes {
        let c = to_screen(&doc.view, canvas, wp(n.pos));
        if !canvas.expand(d * 3.0).contains(c) {
            continue;
        }
        let sel = doc.is_selected(n.id);
        match &n.data {
            NodeData::Text(tx) => {
                // The dialog's 4-120 pt range, enforced here for sizes read from files: the glyph
                // rasteriser panics on enormous fonts.
                let pt = if tx.size.is_finite() { tx.size.clamp(4.0, 120.0) } else { 12.0 };
                let size = (pt * doc.view.zoom).clamp(4.0, 2000.0);
                let galley = p.layout(tx.text.clone(), FontId::proportional(size), t.label_text, f32::INFINITY);
                let r = Rect::from_center_size(c, galley.size() + vec2(8.0, 6.0));
                if t.glass {
                    // A glass plaque (when bordered) and lettering with a cast shadow.
                    if tx.border || sel {
                        crate::glass::surface(
                            p,
                            r,
                            6.0,
                            if sel { crate::glass::Surface::Selected } else { crate::glass::Surface::Key },
                            t,
                        );
                    }
                    p.galley_with_override_text_color(
                        r.min + vec2(4.8, 4.4),
                        galley.clone(),
                        crate::glass::alpha(Color32::BLACK, 0.75),
                    );
                } else if tx.border || sel {
                    p.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { t.select } else { t.shadow }),
                        egui::StrokeKind::Inside,
                    );
                }
                p.galley(r.min + vec2(4.0, 3.0), galley, t.label_text);
            }
            data => {
                let external = matches!(data, NodeData::Link(l) if !matches!(l.source, wavestorm_core::link::LinkSource::Inflows)
                    || !matches!(l.elevation, wavestorm_core::link::LinkElevation::None));
                let problem = doc.results.nodes.get(&n.id).is_some_and(|r| r.undefined.is_some())
                    || doc
                        .results
                        .messages
                        .iter()
                        .any(|m| m.node == Some(n.id) && m.severity >= wavestorm_core::calc::Severity::Error);
                let catch_basin = matches!(data, NodeData::Pond(pond) if pond.zero_storage);
                icons::draw_node_look(p, n.node_type(), c, d, &n.label(), sel, external, problem, catch_basin, t);
                if !n.name.is_empty() {
                    let galley = p.layout(n.name.clone(), FontId::proportional(font * 0.85), t.label_text, d * 3.2);
                    let top = c.y
                        + d * 0.5
                        + 3.0
                        + if external { d * 0.24 } else { 0.0 }
                        + if t.glass { d * 0.09 } else { 0.0 };
                    let at = pos2(c.x - galley.size().x / 2.0, top);
                    if t.glass {
                        p.galley_with_override_text_color(
                            at + vec2(0.7, 1.2),
                            galley.clone(),
                            crate::glass::alpha(Color32::BLACK, 0.8),
                        );
                    }
                    p.galley(at, galley, t.label_text);
                }
            }
        }
        // Outflow handles for unconnected outflows of selected or hovered nodes.
        if sel || it.hover_node == Some(n.id) {
            for k in 0..n.node_type().outflow_count() {
                if n.outflows[k].is_none()
                    && let Some(h) = handle_pos(doc, canvas, n.id, k)
                {
                    let (s, dashed) = route_stroke(k, t, doc.view.zoom);
                    let from = boundary_point(n.node_type(), c, d, h);
                    let size = (d * 0.2).clamp(6.0, 14.0);
                    route_line(p, from, line_end(h, from, size, t), s, dashed, t);
                    arrow_head(p, h, h - c, size, s, t);
                }
            }
        }
    }
}

/// A Tc flow path: a dashed line in the hint colour with a dot at each segment break and an
/// arrowhead at the outlet end; `cursor` extends it to the pointer while drawing.
/// The colour of a Tc flow type on the diagram (and the flow-path dialog's swatches).
pub fn flow_color(f: wavestorm_core::tc::PathFlow, t: &Tokens) -> Color32 {
    use wavestorm_core::tc::PathFlow;
    match f {
        PathFlow::Sheet => t.subcat.1,
        PathFlow::Shallow => t.reach.1,
        PathFlow::Channel => t.pond.1,
        PathFlow::Pipe => icons::ink(t, Color32::from_rgb(140, 70, 210)),
        PathFlow::Lake => icons::ink(t, Color32::from_rgb(0, 150, 160)),
    }
}

/// `labels[i]` is point `i`'s letter (None: a point inside a segment, drawn smaller and
/// unlettered); `flows[i]` colours leg `i` by its flow type (None: the neutral hint colour).
#[allow(clippy::too_many_arguments)]
fn draw_tc_path(
    p: &egui::Painter,
    doc: &Doc,
    canvas: Rect,
    pts: &[Pos2],
    cursor: Option<Pos2>,
    labels: &[Option<String>],
    flows: &[Option<wavestorm_core::tc::PathFlow>],
    t: &Tokens,
) {
    let mut s: Vec<Pos2> = pts.iter().map(|q| to_screen(&doc.view, canvas, *q)).collect();
    if let Some(c) = cursor {
        s.push(to_screen(&doc.view, canvas, c));
    }
    let color = t.hint;
    let leg_color = |i: usize| flows.get(i).copied().flatten().map_or(color, |f| flow_color(f, t));
    let stroke = Stroke::new(2.0, color);
    for (i, w) in s.windows(2).enumerate() {
        if t.glass {
            p.extend(Shape::dashed_line(
                &[w[0] + vec2(0.8, 2.0), w[1] + vec2(0.8, 2.0)],
                Stroke::new(2.5, crate::glass::alpha(Color32::BLACK, 0.5)),
                8.0,
                5.0,
            ));
        }
        let typed = flows.get(i).copied().flatten().is_some();
        p.extend(Shape::dashed_line(&[w[0], w[1]], Stroke::new(if typed { 2.6 } else { 2.0 }, leg_color(i)), 8.0, 5.0));
    }
    // Segment ends are lettered A, B, C, … (the Tc segments are described "A to B", …).
    for (i, q) in s.iter().enumerate().take(pts.len()) {
        let Some(Some(label)) = labels.get(i) else {
            p.circle_filled(*q, 2.0, color);
            continue;
        };
        p.circle_filled(*q, 3.5, t.canvas);
        p.circle_stroke(*q, 3.5, stroke);
        let at = *q + vec2(6.0, -6.0);
        let font = FontId::proportional(12.5);
        p.text(
            at + vec2(1.0, 1.0),
            Align2::LEFT_BOTTOM,
            label,
            font.clone(),
            if t.is_dark() { Color32::BLACK } else { Color32::WHITE },
        );
        p.text(at, Align2::LEFT_BOTTOM, label, font, color);
    }
    if let [.., a, b] = s.as_slice()
        && (*b - *a).length() > 1.0
    {
        arrow_head(p, *b, *b - *a, 10.0, Stroke::new(2.0, leg_color(s.len().saturating_sub(2))), t);
    }
}

fn draw_polyline(
    p: &egui::Painter,
    doc: &Doc,
    canvas: Rect,
    pts: &[Pos2],
    cursor: Option<Pos2>,
    closed_preview: bool,
    color: Color32,
) {
    let mut s: Vec<Pos2> = pts.iter().map(|q| to_screen(&doc.view, canvas, *q)).collect();
    if let Some(c) = cursor {
        s.push(to_screen(&doc.view, canvas, c));
    }
    if closed_preview && s.len() >= 3 {
        let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40);
        // Ear-clipped like the finished fills: a fan from the centre overlaps itself (and
        // spills outside) on concave shapes.
        let mut mesh = egui::Mesh::default();
        for q in &s {
            mesh.colored_vertex(*q, fill);
        }
        let poly: Vec<Pt> = s.iter().map(|q| pt(*q)).collect();
        for [a, b, c] in drawing::triangulate(&poly) {
            mesh.add_triangle(a as u32, b as u32, c as u32);
        }
        p.add(Shape::mesh(mesh));
        p.add(Shape::closed_line(s.clone(), Stroke::new(2.0, color)));
    } else if s.len() >= 2 {
        p.add(Shape::line(s.clone(), Stroke::new(2.0, color)));
    }
    for q in s.iter().take(pts.len()) {
        p.rect_filled(Rect::from_center_size(*q, vec2(6.0, 6.0)), 0.0, color);
    }
}

/// A handle of a drawn shape: a point, or the middle of an edge (dragging it adds a point).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Handle {
    Vertex(NodeId, ShapeRef, usize),
    /// The middle of edge `i` (from point `i` to the next).
    Mid(NodeId, ShapeRef, usize),
}

/// The subcatchment whose drawings can be edited: the only selected node, if it has drawings.
fn editable_node(doc: &Doc) -> Option<&wavestorm_core::project::Node> {
    match doc.selection.as_slice() {
        [id] => doc.project.node(*id).filter(|n| !shapes_of(n).is_empty()),
        _ => None,
    }
}

/// The midpoints of a shape's edges (the closing edge too for polygons).
fn midpoints(pts: &[Pt], closed: bool) -> Vec<Pt> {
    let n = pts.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    (0..edges).map(|i| (pts[i], pts[(i + 1) % n])).map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]).collect()
}

/// The shape handle under screen point `p` (points first; the Tc path and sub-areas before
/// the outline they lie on).
fn shape_handle_at(doc: &Doc, canvas: Rect, p: Pos2) -> Option<Handle> {
    let n = editable_node(doc)?;
    let mut shapes = shapes_of(n);
    shapes.reverse();
    let near = |q: Pt, r: f32| (to_screen(&doc.view, canvas, wp(q)) - p).length() < r;
    for s in &shapes {
        if let Some(i) = shape_points(n, *s).and_then(|pts| pts.iter().position(|q| near(*q, 7.0))) {
            return Some(Handle::Vertex(n.id, *s, i));
        }
    }
    for s in &shapes {
        if let Some(i) =
            shape_points(n, *s).and_then(|pts| midpoints(pts, s.closed()).iter().position(|q| near(*q, 6.0)))
        {
            return Some(Handle::Mid(n.id, *s, i));
        }
    }
    None
}

/// The colour of a drawn shape of node `n`.
fn shape_color(s: ShapeRef, t: &Tokens) -> Color32 {
    match s {
        ShapeRef::Outline => t.subcat.1,
        ShapeRef::SubArea(i) => subarea_color(i, t),
        ShapeRef::TcPath => t.hint,
    }
}

/// Point and midpoint handles of the editable subcatchment's drawings.
fn draw_shape_handles(p: &egui::Painter, doc: &Doc, canvas: Rect, t: &Tokens) {
    let Some(n) = editable_node(doc) else { return };
    for s in shapes_of(n) {
        let Some(pts) = shape_points(n, s) else { continue };
        let c = shape_color(s, t);
        for q in midpoints(pts, s.closed()) {
            p.circle_filled(to_screen(&doc.view, canvas, wp(q)), 2.5, crate::glass::alpha(c, 0.55));
        }
        for q in pts {
            let r = Rect::from_center_size(to_screen(&doc.view, canvas, wp(*q)), vec2(7.0, 7.0));
            p.rect_filled(r, 1.0, t.canvas);
            p.rect_stroke(r, 1.0, Stroke::new(1.5, c), egui::StrokeKind::Inside);
        }
    }
}

/// Why a subcatchment's drawings are not acceptable after an edit, if they are not: every
/// drawn sub-area must lie inside the outline without overlapping another.
pub fn drawings_problem(n: &wavestorm_core::project::Node) -> Option<&'static str> {
    let NodeData::Subcat(sc) = &n.data else { return None };
    let outline = n.outline.as_deref()?;
    // Each drawing once: rows split by soil group share theirs.
    let mut shapes: Vec<&[Pt]> = Vec::new();
    for s in sc.areas.iter().filter_map(|a| a.outline.as_deref()) {
        if !shapes.contains(&s) {
            shapes.push(s);
        }
    }
    (0..shapes.len()).find_map(|i| {
        let others: Vec<&[Pt]> = shapes.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, s)| *s).collect();
        drawing::subarea_problem(shapes[i], outline, &others)
    })
}

/// A point dropped on (or within 3 pixels of) the point before or after it in its shape is
/// the same corner twice: the dragged one is removed, as long as the shape keeps enough points.
fn merge_dropped_point(doc: &mut Doc, canvas: Rect, node: NodeId, shape: ShapeRef, index: usize) -> bool {
    let Some(pts) = doc.project.node(node).and_then(|n| shape_points(n, shape)).cloned() else { return false };
    let n = pts.len();
    let (min, closed) = if shape == ShapeRef::TcPath { (2, false) } else { (3, true) };
    if n <= min || index >= n {
        return false;
    }
    let s = |q: Pt| to_screen(&doc.view, canvas, wp(q));
    let at = s(pts[index]);
    let mut neighbours = Vec::new();
    if index > 0 {
        neighbours.push(index - 1);
    } else if closed {
        neighbours.push(n - 1);
    }
    if index + 1 < n {
        neighbours.push(index + 1);
    } else if closed {
        neighbours.push(0);
    }
    if !neighbours.iter().any(|j| (s(pts[*j]) - at).length() <= 3.0) {
        return false;
    }
    let Some(nd) = doc.project.node_mut(node) else { return false };
    if shape == ShapeRef::TcPath {
        drawing::remove_path_point(nd, index)
    } else {
        edit_shape(nd, shape, |p| {
            p.remove(index);
        })
        .is_some()
    }
}

/// Settles an edit of a drawn shape: undoes it if a sub-area would leave the outline or
/// overlap another; otherwise re-measures (a changed outline scales an undrawn subcatchment's
/// areas, a drawn one recomputes its remainder; Tc segments take their new lengths) and
/// records one undo step.
fn finish_shape_edit(doc: &mut Doc, node: NodeId, shape: ShapeRef, before: Project, actions: &mut Vec<CanvasAction>) {
    if let Some(problem) = doc.project.node(node).and_then(drawings_problem) {
        doc.project = before;
        actions.push(CanvasAction::Message(format!("{problem} The edit was undone.")));
        return;
    }
    let fpu = drawing::feet_per_unit(&doc.project);
    let old = before
        .node(node)
        .and_then(|b| b.outline.as_deref())
        .map(|o| drawing::polygon_area(o) * fpu * fpu)
        .unwrap_or(0.0);
    if let Some(n) = doc.project.node_mut(node) {
        let outline = n.outline.clone();
        if let (ShapeRef::Outline, Some(o), NodeData::Subcat(sc)) = (shape, &outline, &mut n.data) {
            drawing::outline_changed(sc, o, old, fpu);
        }
        drawing::sync_node(n, fpu);
        // An estimated pond's storage follows its footprint, unless the depth no longer fits.
        if let (Some(o), NodeData::Pond(pond)) = (&n.outline, &n.data)
            && let Some(Err(e)) = pond.estimate.map(|est| drawing::pond_storage(o, fpu, &est))
        {
            doc.commit_from(shape.label(), before);
            // After ShapeEdited, whose status line this replaces.
            actions.push(CanvasAction::ShapeEdited(node));
            actions.push(CanvasAction::Message(format!("Pond storage not re-estimated: {e}")));
            return;
        }
    }
    doc.commit_from(shape.label(), before);
    actions.push(CanvasAction::ShapeEdited(node));
}

fn select_tool(
    ui: &mut Ui,
    doc: &mut Doc,
    canvas: Rect,
    resp: &Response,
    it: &mut Interaction,
    actions: &mut Vec<CanvasAction>,
) {
    let d = doc.project.diagram.symbol_size as f32;
    let (pointer, mods) = (drag_pointer(ui), ui.input(|i| i.modifiers));
    let world = pointer.map(|p| to_world(&doc.view, canvas, p));

    // Drag start.
    if resp.drag_started_by(egui::PointerButton::Middle)
        || (resp.drag_started_by(egui::PointerButton::Primary) && ui.input(|i| i.key_down(Key::Space)))
    {
        it.drag = Some(Drag::Pan);
    } else if resp.drag_started_by(egui::PointerButton::Primary)
        && let (Some(p), Some(_w)) = (resp.interact_pointer_pos(), world)
    {
        // A drag only "starts" once the pointer has moved a few pixels, so hit-test where the
        // button went down, not where the pointer is now. Arrowheads come before node bodies.
        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
        let start_world = to_world(&doc.view, canvas, start);
        if let Some(h) = shape_handle_at(doc, canvas, start) {
            // A point of a drawn shape: drag it; a midpoint inserts a new point there first.
            let before = doc.project.clone();
            let (node, shape, index) = match h {
                Handle::Vertex(n, s, i) => (n, s, i),
                Handle::Mid(n, s, edge) => {
                    if let Some(nd) = doc.project.node_mut(n) {
                        if s == ShapeRef::TcPath {
                            drawing::insert_path_point(nd, edge, pt(start_world));
                        } else {
                            edit_shape(nd, s, |pts| pts.insert(edge + 1, pt(start_world)));
                        }
                    }
                    (n, s, edge + 1)
                }
            };
            it.drag = Some(Drag::Vertex { node, shape, index, before });
        } else if let Some((from, k)) = handle_at(doc, canvas, start) {
            it.drag = Some(Drag::Reroute { from, k, at: p });
        } else if let Some(id) = node_at(&doc.project, start_world, d) {
            if !doc.is_selected(id) {
                if mods.ctrl || mods.command || mods.shift {
                    doc.selection.push(id);
                } else {
                    doc.selection = vec![id];
                }
            }
            let before = doc.project.clone();
            let mut cloned = false;
            if mods.ctrl || mods.command {
                // Ctrl-drag clones the selection.
                let ids = doc.selection.clone();
                let mut new_ids = Vec::new();
                for id in ids {
                    if let Some(n) = doc.project.node(id).cloned() {
                        let nid = doc.project.add_node(n.node_type(), n.pos);
                        if let Some(m) = doc.project.node_mut(nid) {
                            m.data = n.data.clone();
                            m.name = n.name.clone();
                            m.notes = n.notes.clone();
                        }
                        new_ids.push(nid);
                    }
                }
                doc.selection = new_ids;
                cloned = true;
            }
            it.drag = Some(Drag::Nodes { before, last: start_world, cloned });
        } else {
            if !(mods.ctrl || mods.shift) {
                doc.selection.clear();
            }
            it.rubber = Some((start, p));
        }
    }

    // Drag progress.
    if let (Some(drag), Some(p)) = (&mut it.drag, pointer) {
        match drag {
            Drag::Pan => doc.view.offset += resp.drag_delta(),
            Drag::Nodes { last, .. } => {
                let w = to_world(&doc.view, canvas, p);
                let delta = w - *last;
                *last = w;
                let sel = doc.selection.clone();
                let (dx, dy) = (delta.x as f64, delta.y as f64);
                for id in sel {
                    if let Some(n) = doc.project.node_mut(id) {
                        move_node(n, dx, dy);
                    }
                }
            }
            Drag::Reroute { at, .. } => *at = p,
            Drag::Underlay { .. } => {}
            Drag::Vertex { node, shape, index, .. } => {
                let (node, shape, index) = (*node, *shape, *index);
                let w = to_world(&doc.view, canvas, p);
                let placed = match shape {
                    ShapeRef::Outline => pt(snap_to_drawings(doc, canvas, w, None, Some((node, shape, index)))),
                    ShapeRef::SubArea(_) => {
                        let snapped = pt(snap_to_drawings(doc, canvas, w, Some(node), Some((node, shape, index))));
                        match doc.project.node(node).and_then(|n| n.outline.as_ref()) {
                            Some(o) => drawing::clamp_inside(snapped, o),
                            None => snapped,
                        }
                    }
                    ShapeRef::TcPath => pt(w),
                };
                let fpu = drawing::feet_per_unit(&doc.project);
                if let Some(n) = doc.project.node_mut(node) {
                    edit_shape(n, shape, |pts| {
                        if let Some(q) = pts.get_mut(index) {
                            *q = placed;
                        }
                    });
                    // Live feedback for drawn sub-areas and Tc lengths; outlines settle on release.
                    if shape != ShapeRef::Outline {
                        drawing::sync_node(n, fpu);
                    }
                }
            }
        }
    }
    if let (Some((_, b)), Some(p)) = (&mut it.rubber, pointer) {
        *b = p;
        let (a, b2) = (it.rubber.map(|r| r.0).unwrap_or(p), p);
        let r = Rect::from_two_pos(a, b2);
        let t = Tokens::get(ui.ctx());
        let edge = if t.is_dark() { t.hint } else { Color32::from_rgb(10, 36, 106) };
        ui.painter().rect(
            r,
            if t.glass { 4.0 } else { 0.0 },
            Color32::from_rgba_unmultiplied(edge.r(), edge.g(), edge.b(), 24),
            Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
    }

    // Drag end.
    if resp.drag_stopped() || (it.drag.is_some() && !ui.input(|i| i.pointer.any_down())) {
        match it.drag.take() {
            Some(Drag::Vertex { node, shape, before, index }) => {
                let merged = merge_dropped_point(doc, canvas, node, shape, index);
                finish_shape_edit(doc, node, shape, before, actions);
                if merged {
                    actions.push(CanvasAction::Message("Points dropped on each other were merged into one".into()));
                }
            }
            Some(Drag::Nodes { before, cloned, .. }) => {
                if doc.project.diagram.snap_to_grid {
                    let sel = doc.selection.clone();
                    for id in sel {
                        if let Some(n) = doc.project.node(id).map(|n| wp(n.pos)) {
                            let s = snap(doc, n);
                            if let Some(m) = doc.project.node_mut(id) {
                                m.pos = [s.x as f64, s.y as f64];
                            }
                        }
                    }
                }
                doc.commit_from(if cloned { "Node Clone" } else { "Node Move" }, before);
            }
            Some(Drag::Reroute { from, k, at }) => {
                let w = to_world(&doc.view, canvas, at);
                let target = node_at(&doc.project, w, d).filter(|t| *t != from);
                let ok = target.and_then(|t| doc.project.node(t)).is_some_and(|n| n.node_type().accepts_inflow());
                doc.edit("Node Reroute", |pr| {
                    if let Some(n) = pr.node_mut(from)
                        && let Some(slot) = n.outflows.get_mut(k)
                    {
                        *slot = if ok { target } else { None };
                    }
                });
            }
            _ => {}
        }
        if let Some((a, b)) = it.rubber.take() {
            let r = Rect::from_two_pos(a, b);
            for n in &doc.project.nodes {
                if r.contains(to_screen(&doc.view, canvas, wp(n.pos))) && !doc.selection.contains(&n.id) {
                    doc.selection.push(n.id);
                }
            }
        }
    }

    // Show which arrowheads can be grabbed.
    if matches!(it.drag, Some(Drag::Reroute { .. })) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if it.drag.is_none()
        && resp.hovered()
        && let Some(hp) = ui.input(|i| i.pointer.hover_pos())
        && handle_at(doc, canvas, hp).is_some()
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    // Clicks.
    if resp.clicked()
        && let Some(w) = world
    {
        match node_at(&doc.project, w, d) {
            Some(id) if mods.ctrl || mods.shift => {
                if let Some(i) = doc.selection.iter().position(|s| *s == id) {
                    doc.selection.remove(i);
                } else {
                    doc.selection.push(id);
                }
            }
            Some(id) => doc.selection = vec![id],
            None => doc.selection.clear(),
        }
    }
    if resp.double_clicked()
        && let Some(id) = world.and_then(|w| node_at(&doc.project, w, d))
    {
        actions.push(CanvasAction::OpenReport(id));
    }
    // Right-click a point of a drawn shape to delete it.
    if resp.secondary_clicked()
        && let Some(p) = pointer
        && let Some(Handle::Vertex(node, shape, index)) = shape_handle_at(doc, canvas, p)
    {
        let before = doc.project.clone();
        let removed = doc.project.node_mut(node).is_some_and(|n| match shape {
            ShapeRef::TcPath => drawing::remove_path_point(n, index),
            _ => edit_shape(n, shape, |pts| {
                let ok = pts.len() > 3 && index < pts.len();
                if ok {
                    pts.remove(index);
                }
                ok
            })
            .unwrap_or(false),
        });
        if removed {
            finish_shape_edit(doc, node, shape, before, actions);
        } else {
            actions.push(CanvasAction::Message("A shape keeps at least three points (a Tc path two).".into()));
        }
        return;
    }
    // Pointer over a shape's point: show that it can be dragged.
    if it.drag.is_none()
        && let Some(hp) = ui.input(|i| i.pointer.hover_pos())
        && resp.hovered()
        && let Some(h) = shape_handle_at(doc, canvas, hp)
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        crate::widgets::set_status_hint(
            ui.ctx(),
            match h {
                Handle::Vertex(..) => "Drag to move this point; right-click to delete it",
                Handle::Mid(..) => "Drag to add a point here",
            },
        );
    }
    if resp.secondary_clicked()
        && let Some(id) = world.and_then(|w| node_at(&doc.project, w, d))
    {
        if !doc.is_selected(id) {
            doc.selection = vec![id];
        }
        actions.push(CanvasAction::ContextNode(id));
    } else if resp.secondary_clicked() && world.is_some() {
        actions.push(CanvasAction::ContextCanvas);
    }
    if resp.hovered()
        && ui.input(|i| i.key_pressed(Key::Delete))
        && !doc.selection.is_empty()
        && !ui.ctx().egui_wants_keyboard_input()
    {
        actions.push(CanvasAction::Delete);
    }
    if let Some(id) = it.hover_node
        && let Some(n) = doc.project.node(id)
    {
        resp.clone().on_hover_text_at_pointer(n.title());
    }
}

/// Classic scrollbars for the diagram: `canvas` is the diagram area, `vbar`/`hbar` the strips.
pub fn scrollbars(ui: &mut Ui, doc: &mut Doc, canvas: Rect, vbar: Rect, hbar: Rect) {
    let t = Tokens::get(ui.ctx());
    let d = doc.project.diagram.symbol_size as f32;
    let view_world =
        Rect::from_min_max(to_world(&doc.view, canvas, canvas.min), to_world(&doc.view, canvas, canvas.max));
    let mut content = view_world;
    for n in &doc.project.nodes {
        content = content.union(Rect::from_center_size(wp(n.pos), vec2(d * 6.0, d * 6.0)));
    }
    if let (Some(u), Some(tex)) = (&doc.project.diagram.underlay, &doc.underlay_tex) {
        content = content.union(Rect::from_min_size(wp(u.origin), tex.size_vec2() * u.scale as f32));
    }
    if t.glass {
        overlay_scrollbars(ui, doc, vbar, hbar, content, view_world);
        return;
    }
    for (bar, vertical) in [(vbar, true), (hbar, false)] {
        let p = ui.painter();
        p.rect_filled(bar, 0.0, t.face.gamma_multiply(0.92));
        let arrow = 16.0f32;
        let (a1, a2, track) = if vertical {
            (
                Rect::from_min_size(bar.min, vec2(bar.width(), arrow)),
                Rect::from_min_size(pos2(bar.min.x, bar.max.y - arrow), vec2(bar.width(), arrow)),
                Rect::from_min_max(pos2(bar.min.x, bar.min.y + arrow), pos2(bar.max.x, bar.max.y - arrow)),
            )
        } else {
            (
                Rect::from_min_size(bar.min, vec2(arrow, bar.height())),
                Rect::from_min_size(pos2(bar.max.x - arrow, bar.min.y), vec2(arrow, bar.height())),
                Rect::from_min_max(pos2(bar.min.x + arrow, bar.min.y), pos2(bar.max.x - arrow, bar.max.y)),
            )
        };
        let (c0, c1, v0, v1) = if vertical {
            (content.min.y, content.max.y, view_world.min.y, view_world.max.y)
        } else {
            (content.min.x, content.max.x, view_world.min.x, view_world.max.x)
        };
        let span = (c1 - c0).max(1e-3);
        let len = if vertical { track.height() } else { track.width() };
        let start = (v0 - c0) / span * len;
        let size = ((v1 - v0) / span * len).max(14.0).min(len);
        let thumb = if vertical {
            Rect::from_min_size(pos2(track.min.x, track.min.y + start), vec2(track.width(), size))
        } else {
            Rect::from_min_size(pos2(track.min.x + start, track.min.y), vec2(size, track.height()))
        };
        for (r, dir) in [(a1, -1.0f32), (a2, 1.0)] {
            let resp = ui.interact(r, ui.id().with(("sb", vertical, dir as i32)), Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(r, 0.0, t.face);
            crate::widgets::bevel(p, r, !resp.is_pointer_button_down_on(), &t);
            let c = r.center();
            let tri = if vertical {
                if dir < 0.0 {
                    vec![c + vec2(-4.0, 2.0), c + vec2(4.0, 2.0), c + vec2(0.0, -2.0)]
                } else {
                    vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 2.0)]
                }
            } else if dir < 0.0 {
                vec![c + vec2(2.0, -4.0), c + vec2(2.0, 4.0), c + vec2(-2.0, 0.0)]
            } else {
                vec![c + vec2(-2.0, -4.0), c + vec2(-2.0, 4.0), c + vec2(2.0, 0.0)]
            };
            p.add(Shape::convex_polygon(tri, t.text, Stroke::NONE));
            if resp.clicked() || resp.is_pointer_button_down_on() && resp.dragged() {
                let step = 30.0 * dir;
                if vertical { doc.view.offset.y -= step } else { doc.view.offset.x -= step }
            }
        }
        let resp = ui.interact(thumb, ui.id().with(("thumb", vertical)), Sense::drag());
        let p = ui.painter();
        p.rect_filled(thumb, 0.0, t.face);
        crate::widgets::bevel(p, thumb, true, &t);
        if resp.dragged() {
            let delta = if vertical { resp.drag_delta().y } else { resp.drag_delta().x };
            let world = delta / len * span;
            let screen = world * doc.view.zoom;
            if vertical { doc.view.offset.y -= screen } else { doc.view.offset.x -= screen }
        }
        // Clicking the track pages the view.
        let track_resp = ui.interact(track, ui.id().with(("track", vertical)), Sense::click());
        if track_resp.clicked()
            && let Some(pp) = track_resp.interact_pointer_pos()
        {
            let before = if vertical { pp.y < thumb.min.y } else { pp.x < thumb.min.x };
            let page = if vertical { canvas.height() } else { canvas.width() } * 0.9 * if before { -1.0 } else { 1.0 };
            if vertical { doc.view.offset.y -= page } else { doc.view.offset.x -= page }
        }
    }
}

/// Glass-theme scrollbars: thin pill thumbs over the canvas edges, no arrows or track; they
/// brighten under the pointer and drag like the classic thumbs.
fn overlay_scrollbars(ui: &mut Ui, doc: &mut Doc, vbar: Rect, hbar: Rect, content: Rect, view_world: Rect) {
    for (bar, vertical) in [(vbar, true), (hbar, false)] {
        let (c0, c1, v0, v1) = if vertical {
            (content.min.y, content.max.y, view_world.min.y, view_world.max.y)
        } else {
            (content.min.x, content.max.x, view_world.min.x, view_world.max.x)
        };
        let span = (c1 - c0).max(1e-3);
        let len = if vertical { bar.height() } else { bar.width() };
        let start = (v0 - c0) / span * len;
        let size = ((v1 - v0) / span * len).max(24.0).min(len);
        if size >= len - 0.5 {
            continue;
        }
        let thumb = if vertical {
            Rect::from_min_size(pos2(bar.min.x, bar.min.y + start), vec2(bar.width(), size))
        } else {
            Rect::from_min_size(pos2(bar.min.x + start, bar.min.y), vec2(size, bar.height()))
        };
        let resp = ui.interact(thumb.expand(3.0), ui.id().with(("glass-thumb", vertical)), Sense::drag());
        let hot = resp.hovered() || resp.dragged();
        let t = Tokens::get(ui.ctx());
        crate::glass::surface(
            ui.painter(),
            thumb,
            4.0,
            if hot { crate::glass::Surface::Hover } else { crate::glass::Surface::Key },
            &t,
        );
        if resp.dragged() {
            let delta = if vertical { resp.drag_delta().y } else { resp.drag_delta().x };
            let screen = delta / len * span * doc.view.zoom;
            if vertical { doc.view.offset.y -= screen } else { doc.view.offset.x -= screen }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_helpers() {
        let sq = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert!((polygon_area(&sq) - 100.0).abs() < 1e-4);
        assert!((polygon_centroid(&sq) - pos2(5.0, 5.0)).length() < 1e-4);
        assert!((polyline_length(&sq) - 30.0).abs() < 1e-4);
        let b = boundary_point(NodeType::Reach, pos2(0.0, 0.0), 100.0, pos2(100.0, 0.0));
        assert!((b.x - 36.0).abs() < 1e-3);
        let view = View { offset: vec2(5.0, 7.0), zoom: 2.0 };
        let canvas = Rect::from_min_size(pos2(10.0, 20.0), vec2(500.0, 400.0));
        let w = pos2(3.0, 4.0);
        assert!((to_world(&view, canvas, to_screen(&view, canvas, w)) - w).length() < 1e-5);
    }
}
