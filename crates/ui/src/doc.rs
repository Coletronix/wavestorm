//! An open project: data, undo history, results and view state.

use crate::windows::Window;
use egui::{TextureHandle, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use wavestorm_core::calc::{self, Results};
use wavestorm_core::project::{NodeId, Project};
use wavestorm_core::resize;

/// Whether the Events tabs calculate in the background (the app turns this on; automated runs
/// leave it off so their results are there at once).
static BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn set_background(on: bool) {
    BACKGROUND.store(on, Ordering::Relaxed);
}

/// Every rainfall event of a project, calculated one at a time: on a worker thread on the
/// desktop, one event per frame in the browser (no threads there), so the window keeps
/// responding and can show progress. A large project takes seconds per event.
pub struct EventsJob {
    total: usize,
    done: Arc<Mutex<Vec<Results>>>,
    /// Set when the project changes: the worker stops after the event it is on.
    cancel: Arc<AtomicBool>,
    /// For calculating in steps (browser).
    stepped: Option<Project>,
}

impl EventsJob {
    fn start(project: &Project) -> EventsJob {
        let total = project.settings.events.len();
        let done = Arc::new(Mutex::new(Vec::with_capacity(total)));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut job = EventsJob { total, done: done.clone(), cancel: cancel.clone(), stepped: None };
        if cfg!(target_arch = "wasm32") {
            job.stepped = Some(project.clone());
            return job;
        }
        let p = project.clone();
        let spawned = std::thread::Builder::new().name("events".into()).spawn(move || {
            for e in &p.settings.events {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let r = calc::calculate_event(&p, e);
                done.lock().unwrap_or_else(PoisonError::into_inner).push(r);
            }
        });
        if spawned.is_err() {
            // No thread to be had: calculate in steps instead.
            job.stepped = Some(project.clone());
        }
        job
    }

    /// Events done, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        (self.finished(), self.total)
    }

    /// Events finished so far.
    fn finished(&self) -> usize {
        self.done.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Calculates the next event when working in steps.
    fn step(&mut self) {
        let Some(p) = &self.stepped else { return };
        let next = self.finished();
        if let Some(e) = p.settings.events.get(next) {
            let r = calc::calculate_event(p, e);
            self.done.lock().unwrap_or_else(PoisonError::into_inner).push(r);
        }
    }

    /// All the results, once every event is done.
    fn take(&mut self) -> Option<Vec<Results>> {
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        (done.len() >= self.total).then(|| std::mem::take(&mut *done))
    }
}

impl Drop for EventsJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Automatic pipe and culvert sizing (Calculation Settings > Resize) on a worker thread: each
/// size tried is a full calculation, so it can take many seconds. The app shows its progress in
/// a window that keeps the project from being edited meanwhile, with a Cancel button.
pub struct SizingJob {
    /// The project as it was when sizing started: the result is used only if it still is.
    input: Project,
    progress: Arc<Mutex<Option<resize::Progress>>>,
    result: Arc<Mutex<Option<(Project, Results)>>>,
    cancel: Arc<AtomicBool>,
}

impl SizingJob {
    /// Starts sizing a copy of `project`; `None` when no thread can be had.
    fn start(project: &Project) -> Option<SizingJob> {
        if cfg!(target_arch = "wasm32") {
            return None;
        }
        let job = SizingJob {
            input: project.clone(),
            progress: Arc::new(Mutex::new(None)),
            result: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let (mut p, progress, result, cancel) =
            (project.clone(), job.progress.clone(), job.result.clone(), job.cancel.clone());
        std::thread::Builder::new()
            .name("sizing".into())
            .spawn(move || {
                let r = resize::calculate_with(&mut p, &mut |g| {
                    *progress.lock().unwrap_or_else(PoisonError::into_inner) = Some(g.clone());
                    !cancel.load(Ordering::Relaxed)
                });
                if let Some(r) = r {
                    *result.lock().unwrap_or_else(PoisonError::into_inner) = Some((p, r));
                }
            })
            .ok()?;
        Some(job)
    }

    /// The latest progress report (none before the first trial).
    pub fn progress(&self) -> Option<resize::Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn take(&self) -> Option<(Project, Results)> {
        self.result.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl Drop for SizingJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Whether a calculation resized anything (message 59).
fn resized(r: &Results) -> bool {
    r.messages.iter().any(|m| m.code == 59)
}

/// Diagram view: world → screen is `canvas.min + offset + world * zoom`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { offset: egui::vec2(40.0, 40.0), zoom: 1.0 }
    }
}

/// One undo step.
#[derive(Clone)]
pub struct UndoEntry {
    pub label: String,
    pub project: Project,
}

pub struct Doc {
    pub project: Project,
    pub path: Option<String>,
    pub dirty: bool,
    pub undo: Vec<UndoEntry>,
    pub redo: Vec<UndoEntry>,
    pub max_undo: usize,
    pub results: Results,
    /// Results for every event (Events tabs), computed on demand.
    pub all_results: Option<Vec<Results>>,
    /// The calculation of `all_results`, while it runs.
    pub events_job: Option<EventsJob>,
    /// Automatic sizing in progress; `results` are from before it until it finishes.
    pub sizing: Option<SizingJob>,
    pub view: View,
    pub selection: Vec<NodeId>,
    pub windows: Vec<Window>,
    pub underlay_tex: Option<TextureHandle>,
    /// Bytes length + page the texture was made from (to detect changes).
    pub underlay_key: Option<(usize, usize)>,
    /// The soil map as drawn on the diagram (rebuilt when the map or background changes).
    pub soil_layer: Option<crate::diagram::SoilLayer>,
    /// Sub-areas being drawn snap to and follow soil boundaries (while the soils are shown).
    pub soil_snap: bool,
    pub fit_pending: bool,
    /// Bumped by every recalculation; the app compares it with `announced` to report results.
    pub calc_serial: u64,
    pub announced: u64,
    /// Message lines of the last announced calculation (to detect new ones).
    pub seen_messages: Vec<String>,
    /// The project was opened from (or last saved as) an interchange `.hcp` file, so Save writes
    /// that format again.
    pub hcp: bool,
    /// The newer WAVEStorm release that saved this project (see `Project::open_json`): saving
    /// it here asks first, as this version would drop what it does not know.
    pub newer: Option<String>,
    /// What an `.hcp` save would lose that the user already agreed to; Save asks again only
    /// when something new would be lost.
    pub hcp_accepted: Vec<String>,
}

impl Doc {
    pub fn new(mut project: Project, path: Option<String>) -> Doc {
        // Sizing in the background: nothing to show (or announce) until it is done.
        let sizing = if BACKGROUND.load(Ordering::Relaxed) && resize::has_targets(&project) {
            SizingJob::start(&project)
        } else {
            None
        };
        let results = if sizing.is_some() { Results::default() } else { resize::calculate(&mut project) };
        let calc_serial = if sizing.is_some() { 0 } else { 1 };
        Doc {
            sizing,
            project,
            path,
            dirty: resized(&results),
            undo: Vec::new(),
            redo: Vec::new(),
            max_undo: 50,
            results,
            all_results: None,
            events_job: None,
            view: View::default(),
            selection: Vec::new(),
            windows: Vec::new(),
            underlay_tex: None,
            underlay_key: None,
            soil_layer: None,
            soil_snap: true,
            fit_pending: true,
            calc_serial,
            announced: 0,
            seen_messages: Vec::new(),
            hcp: false,
            newer: None,
            hcp_accepted: Vec::new(),
        }
    }

    /// The name on the project's tab and the window title: the file name (without extension)
    /// once the project has a file, else the project title.
    pub fn title(&self) -> String {
        let stem = self.path.as_deref().and_then(|p| std::path::Path::new(p).file_stem()).and_then(|s| s.to_str());
        match stem {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => self.project.title.clone(),
        }
    }

    /// Applies an edit as one undo step and recalculates.
    pub fn edit(&mut self, label: &str, f: impl FnOnce(&mut Project)) {
        let before = self.project.clone();
        f(&mut self.project);
        if self.project == before {
            return;
        }
        self.undo.push(UndoEntry { label: label.into(), project: before });
        if self.undo.len() > self.max_undo {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.changed();
    }

    /// Records an undo step for a change already made (e.g. during a drag).
    pub fn commit_from(&mut self, label: &str, before: Project) {
        if self.project == before {
            return;
        }
        self.undo.push(UndoEntry { label: label.into(), project: before });
        if self.undo.len() > self.max_undo {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.changed();
    }

    /// Marks the project changed: dirty, recalculated.
    pub fn changed(&mut self) {
        self.dirty = true;
        self.recalc();
    }

    /// Recalculates the current event, first resizing the pipes and culverts marked for
    /// automatic sizing (the new sizes are written into the project).
    pub fn recalc(&mut self) {
        // Results for the old project are of no use (dropping a job stops its worker).
        self.all_results = None;
        self.events_job = None;
        self.sizing = None;
        if BACKGROUND.load(Ordering::Relaxed) && resize::has_targets(&self.project) {
            self.sizing = SizingJob::start(&self.project);
            if self.sizing.is_some() {
                return;
            }
        }
        self.results = resize::calculate(&mut self.project);
        if resized(&self.results) {
            self.dirty = true;
        }
        self.calc_serial += 1;
    }

    /// Takes the results of a finished sizing: the new sizes go into the project, as a
    /// calculation without sizing in the background would have put them. If the project changed
    /// meanwhile, sizing starts again for the project as it is now.
    pub fn poll_sizing(&mut self) {
        let Some(job) = &self.sizing else { return };
        let Some((sized, results)) = job.take() else { return };
        if self.project != job.input {
            self.recalc();
            return;
        }
        self.sizing = None;
        self.project = sized;
        if resized(&results) {
            self.dirty = true;
        }
        self.results = results;
        self.all_results = None;
        self.events_job = None;
        self.calc_serial += 1;
    }

    /// Stops a sizing in progress: marked items keep their sizes, the project is calculated
    /// with them, and a warning says they were not checked.
    pub fn cancel_sizing(&mut self) {
        if self.sizing.take().is_none() {
            return;
        }
        let mut r = calc::calculate(&self.project);
        let at = r.messages.iter().position(|m| m.code == 31).unwrap_or(r.messages.len());
        r.messages.insert(
            at,
            calc::Message {
                code: 59,
                severity: calc::Severity::Warning,
                node: None,
                text: "Automatic sizing was cancelled: pipes and culverts marked for sizing keep their sizes, which \
                       were not checked"
                    .into(),
            },
        );
        self.results = r;
        self.all_results = None;
        self.events_job = None;
        self.calc_serial += 1;
    }

    /// Makes progress on the results for every event (Events tabs). `None` once they are in
    /// `all_results`; otherwise how many of how many events are done. Without background
    /// calculation (automated runs) they are calculated here and now.
    pub fn progress_all_results(&mut self) -> Option<(usize, usize)> {
        if self.all_results.is_some() {
            return None;
        }
        // Sizing may still change the project: the events wait for it.
        if self.sizing.is_some() {
            return Some((0, self.project.settings.events.len()));
        }
        if !BACKGROUND.load(Ordering::Relaxed) {
            self.all_results = Some(calc::calculate_all(&self.project));
            return None;
        }
        // Stepping waits a frame after starting, so the progress shows before the first event.
        let fresh = self.events_job.is_none();
        let job = self.events_job.get_or_insert_with(|| EventsJob::start(&self.project));
        if !fresh {
            job.step();
        }
        if let Some(all) = job.take() {
            self.all_results = Some(all);
            self.events_job = None;
            return None;
        }
        Some((job.finished(), job.total))
    }

    pub fn undo(&mut self) -> bool {
        let Some(e) = self.undo.pop() else { return false };
        let now = std::mem::replace(&mut self.project, e.project);
        self.redo.push(UndoEntry { label: e.label, project: now });
        self.selection.retain(|id| self.project.node(*id).is_some());
        self.changed();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(e) = self.redo.pop() else { return false };
        let now = std::mem::replace(&mut self.project, e.project);
        self.undo.push(UndoEntry { label: e.label, project: now });
        self.selection.retain(|id| self.project.node(*id).is_some());
        self.changed();
        true
    }

    pub fn is_selected(&self, id: NodeId) -> bool {
        self.selection.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_shows_the_file_name_once_saved() {
        let mut d = Doc::new(Project { title: "Untitled 1".into(), ..Project::default() }, None);
        assert_eq!(d.title(), "Untitled 1");
        // Save As to a new name: the tab follows the file.
        d.path = Some("/home/me/projects/Mill Creek.waves".into());
        assert_eq!(d.title(), "Mill Creek");
        d.path = Some("C:\\work\\site.hcp".into());
        assert!(d.title() == "site" || d.title() == "C:\\work\\site", "{}", d.title());
    }
}
