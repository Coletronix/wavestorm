//! WAVEStorm user interface (egui). The same code runs on the desktop and in the browser.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod applog;
pub mod chart;
pub mod clip;
pub mod diagram;
pub mod dialogs;
pub mod doc;
pub mod frame;
pub mod glass;
pub mod help;
pub mod icons;
pub mod issue;
pub mod library;
pub mod logo;
pub mod net;
pub mod platform;
pub mod prefs;
pub mod recovery;
pub mod reports;
pub mod samples;
pub mod section_view;
pub mod theme;
pub mod underlay;
pub mod update;
pub mod widgets;
pub mod windows;

use diagram::{CanvasAction, Interaction, Tool};
use doc::Doc;
use egui::{Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use icons::Glyph;
use platform::{Incoming, Platform, Purpose};
use prefs::Prefs;
use theme::Tokens;
use wavestorm_core::project::{Node, NodeData, NodeId, NodeType, Project};
use wavestorm_core::{geo, terrain};
use windows::{Window, WindowAction};

/// A downloaded image to place as the background: north-up, `feet_per_pixel` on the ground.
struct PlacedImage {
    file_name: String,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    feet_per_pixel: f64,
    geo: geo::GeoRef,
}

/// The application.
pub struct WaveStormApp {
    pub docs: Vec<Doc>,
    pub active: usize,
    /// The id of the theme in use (`theme::library`).
    pub theme: String,
    pub prefs: Prefs,
    /// Save preference changes (off for headless runs).
    persist_prefs: bool,
    pub platform: Platform,
    /// Web requests (address lookup, map images, soils).
    pub net: net::Net,
    pub tool: Tool,
    pub interaction: Interaction,
    palette_drag: Option<NodeType>,
    status: String,
    clipboard: Vec<Node>,
    /// Text to put on the system clipboard this frame.
    clip_out: Option<String>,
    save_prompt: Option<SavePrompt>,
    context: Option<ContextMenu>,
    error: Option<String>,
    styled: bool,
    /// The theme library generation the style was made from.
    theme_generation: u64,
    untitled: usize,
    canvas_rect: Rect,
    last_backup: f64,
    last_autosave: f64,
    recovery: recovery::Recovery,
    /// The window title last sent to the platform.
    window_title: String,
    /// The rainfall library generation open projects last adopted storms from.
    library_seen: u64,
    /// The startup check for a newer release has been started (or was not wanted).
    update_checked: bool,
    /// A newer release to offer in the update popup.
    pub update: Option<update::Release>,
    /// Help > Check for Updates, while checking or when the answer is not a newer release.
    pub update_check: Option<update::Check>,
    /// The Help > Report an Issue window, while open.
    pub report_issue: Option<issue::ReportIssue>,
    /// The status line and error last written to the app log.
    logged_status: String,
    logged_error: Option<String>,
}

impl Default for WaveStormApp {
    fn default() -> Self {
        Self::new()
    }
}

impl WaveStormApp {
    /// The app for automated runs (tests, snapshots): it never opens native file dialogs and
    /// neither reads nor writes the user's preferences.
    pub fn headless() -> Self {
        Self::with(Platform::headless(), Prefs::default(), false)
    }

    pub fn new() -> Self {
        applog::install();
        doc::set_background(true);
        applog::record(&issue::environment("(starting)"));
        Self::with(Platform::default(), Prefs::load(), true)
    }

    fn with(platform: Platform, prefs: Prefs, persist_prefs: bool) -> Self {
        // The projects open at the end of the last session come back (with any unsaved changes);
        // with none to reopen, nothing is open. Automated runs start with the sample project.
        let (docs, active, restore_notice) = if persist_prefs {
            recovery::take()
        } else {
            let mut doc = Doc::new(samples::sample_project(), None);
            doc.dirty = false;
            (vec![doc], 0, None)
        };
        let unsaved = docs.iter().filter(|d| d.dirty).count();
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let status = match (persist_prefs, docs.len(), unsaved) {
            (false, _, _) | (true, 0, _) => "Ready".to_string(),
            (true, n, 0) => format!("Reopened {n} project{} from your last session", plural(n)),
            (true, n, u) => format!(
                "Reopened {n} project{} from your last session, {u} with unsaved changes (save or export to keep them)",
                plural(n)
            ),
        };
        library::init(&prefs.rainfall_folder, persist_prefs);
        theme::library::init(persist_prefs);
        // Projects reopened from the last session get library storms like freshly opened ones.
        let mut docs = docs;
        for d in &mut docs {
            if library::adopt(&mut d.project) > 0 {
                d.recalc();
            }
        }
        WaveStormApp {
            docs,
            active,
            theme: prefs.theme.clone(),
            prefs,
            persist_prefs,
            platform,
            // Automated runs never go online.
            net: net::Net::new(persist_prefs),
            tool: Tool::Select,
            interaction: Interaction::default(),
            palette_drag: None,
            status,
            clipboard: Vec::new(),
            clip_out: None,
            save_prompt: None,
            context: None,
            error: restore_notice,
            styled: false,
            theme_generation: 0,
            untitled: 1,
            canvas_rect: Rect::NOTHING,
            last_backup: 0.0,
            last_autosave: 0.0,
            recovery: recovery::Recovery::default(),
            window_title: String::new(),
            library_seen: library::generation(),
            // Automated runs and the browser version (always the deployed one) never check.
            update_checked: !persist_prefs || cfg!(target_arch = "wasm32"),
            update: None,
            update_check: None,
            report_issue: None,
            logged_status: String::new(),
            logged_error: None,
        }
    }

    /// Help > Check for Updates: asks GitHub now and always answers, even when this is the
    /// latest version or GitHub cannot be reached.
    fn check_for_update_now(&mut self, ctx: &egui::Context) {
        self.update = None;
        if cfg!(target_arch = "wasm32") {
            // The browser version is the deployed one.
            self.update_check = Some(update::Check::Current);
            return;
        }
        self.update_check = Some(update::Check::Checking);
        self.net.start(ctx, net::Fetch::LatestRelease);
    }

    /// The Help > Check for Updates result and the Report an Issue window, when shown.
    fn help_windows(&mut self, ctx: &egui::Context) {
        if let Some(check) = &self.update_check
            && !update::check_popup(ctx, check)
        {
            self.update_check = None;
        }
        if let Some(st) = &self.report_issue {
            match issue::show(ctx, st) {
                issue::Choice::None => {}
                issue::Choice::Close => self.report_issue = None,
                issue::Choice::Opened => {
                    self.status = "Opened GitHub's new-issue form in your web browser".into();
                }
                issue::Choice::Copied => self.status = "The app log was copied to the clipboard".into(),
            }
        }
    }

    /// The Help menu's first items (also on the start page).
    fn help_top_items(&mut self, ui: &mut Ui) {
        if ui
            .button("Report an Issue...")
            .on_hover_text("Open a new GitHub issue with your version and the app log filled in")
            .clicked()
        {
            self.report_issue = Some(issue::ReportIssue::new(&theme::library::name(&self.theme)));
        }
        if ui.button("Check for Updates...").on_hover_text("Ask GitHub whether a newer version is out").clicked() {
            self.check_for_update_now(ui.ctx());
        }
    }

    /// Automatic sizing: takes finished results, and while the active project is being sized
    /// shows its progress in a window that keeps the project from being edited, with Cancel.
    fn sizing_window(&mut self, ctx: &egui::Context) {
        for d in &mut self.docs {
            d.poll_sizing();
        }
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(job) = &doc.sizing else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let progress = job.progress();
        let metric = doc.project.units.metric();
        let size = |d: f64| {
            let s = doc.project.units.small_len(d);
            if metric { format!("{s:.0} cm") } else { format!("{s:.0}\"") }
        };
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("sizing")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(egui::RichText::new("Sizing Pipes and Culverts").strong());
            ui.add_space(6.0);
            let (text, frac) = match &progress {
                Some(g) => (
                    format!(
                        "{}: trying {} (calculation {} of at most {})",
                        g.node,
                        size(g.trying),
                        g.done + 1,
                        g.total
                    ),
                    g.done as f32 / g.total.max(1) as f32,
                ),
                None => ("Starting...".to_string(), 0.0),
            };
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(text);
            });
            ui.add_space(4.0);
            ui.add(egui::ProgressBar::new(frac).desired_width(380.0));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Each size tried is a full calculation of the current event. The project can't be edited until \
                     sizing is done.",
                )
                .small(),
            );
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                if widgets::button(ui, "Cancel", 80.0)
                    .on_hover_text("Stop sizing; marked pipes and culverts keep their current sizes")
                    .clicked()
                {
                    cancel = true;
                }
            });
        });
        if cancel {
            doc.cancel_sizing();
            self.status = "Automatic sizing cancelled: marked pipes and culverts keep their sizes".into();
        }
    }

    /// Writes new status-line text and error messages to the app log (Report an Issue).
    fn log_changes(&mut self, ctx: &egui::Context) {
        applog::set_time(ctx.input(|i| i.time));
        if self.status != self.logged_status {
            self.logged_status = self.status.clone();
            applog::record(&self.status);
        }
        if self.error != self.logged_error {
            self.logged_error = self.error.clone();
            if let Some(e) = &self.error {
                applog::record(&format!("Message box: {e}"));
            }
        }
    }

    /// Asks once, at startup, whether a newer release is out (unless turned off in Settings >
    /// General). Quietly: the status line keeps its startup text.
    fn check_for_update(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.update_checked, true) || !self.prefs.check_updates {
            return;
        }
        self.net.start(ctx, net::Fetch::LatestRelease);
    }

    /// The update popup, while there is a newer release to offer.
    fn update_popup(&mut self, ctx: &egui::Context) {
        let Some(release) = &self.update else { return };
        match update::popup(ctx, release) {
            update::Choice::None => {}
            update::Choice::Close => self.update = None,
            update::Choice::StopChecking => {
                self.update = None;
                let prefs = Prefs { check_updates: false, ..self.prefs.clone() };
                self.set_prefs(prefs);
                self.status = "WAVEStorm no longer checks for updates at startup (Settings > General)".into();
            }
        }
    }

    /// After the rainfall library changes (files imported, folder chosen or rescanned), open
    /// projects copy in the library storms and unit hydrographs they use but lacked, so a
    /// "rainfall not found" project calculates without being reopened (issue #6).
    fn adopt_library_changes(&mut self) {
        let generation = library::generation();
        if generation == self.library_seen {
            return;
        }
        self.library_seen = generation;
        for d in &mut self.docs {
            d.edit("Rainfall Library", |p| {
                library::adopt(p);
            });
        }
    }

    /// The status line text (for tests and automation).
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Where the diagram was drawn last frame (screen coordinates), for tests.
    pub fn canvas_rect(&self) -> Rect {
        self.canvas_rect
    }

    pub fn doc(&mut self) -> &mut Doc {
        if self.docs.is_empty() {
            self.docs.push(Doc::new(Project::default(), None));
        }
        self.active = self.active.min(self.docs.len() - 1);
        &mut self.docs[self.active]
    }

    pub fn new_project(&mut self) {
        let p = Project { title: format!("Untitled {}", self.untitled), ..Project::default() };
        self.untitled += 1;
        self.docs.push(Doc::new(p, None));
        self.active = self.docs.len() - 1;
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for item in self.platform.take() {
            if let Err(e) = self.handle_incoming(ctx, item) {
                self.error = Some(e);
            }
        }
        for reply in self.net.take() {
            // The update check answers whether or not a project is open; a failure (offline,
            // rate limited) is not worth mentioning.
            if reply.fetch == net::Fetch::LatestRelease {
                // Asked from the Help menu: always answered.
                if self.update_check == Some(update::Check::Checking) {
                    match update::check_reply(&reply.result, env!("CARGO_PKG_VERSION")) {
                        Ok(release) => {
                            self.update = Some(release);
                            self.update_check = None;
                        }
                        Err(check) => self.update_check = Some(check),
                    }
                } else if let Ok(body) = &reply.result {
                    self.update = update::newer_release(&String::from_utf8_lossy(body), env!("CARGO_PKG_VERSION"));
                }
                continue;
            }
            if self.docs.is_empty() {
                continue;
            }
            if let Err(e) = self.handle_reply(ctx, reply) {
                self.status = e.lines().next().unwrap_or_default().to_string();
                self.error = Some(e);
            }
        }
    }

    /// A finished web request: an address found, a map image to place, soils or elevations.
    fn handle_reply(&mut self, ctx: &egui::Context, reply: net::Reply) -> Result<(), String> {
        // The capture date is a footnote to the map: without it, nothing is said.
        if let net::Fetch::ImageryDate { source, .. } = &reply.fetch {
            let date = reply.result.ok().and_then(|b| geo::parse_imagery_date(*source, &String::from_utf8_lossy(&b)));
            if let Some(date) = date {
                let note = format!("{}: {date}.", source.label());
                for w in &mut self.doc().windows {
                    if let Window::Locate(s) = w {
                        s.message = format!("{}\n{note}", s.message);
                    }
                }
                self.status = format!("{} {note}", self.status);
            }
            return Ok(());
        }
        let failed = reply.result.is_err();
        let result = reply.result.and_then(|bytes| match &reply.fetch {
            net::Fetch::Geocode(_) => {
                let (place, name) = wavestorm_core::geo::parse_geocode(&String::from_utf8_lossy(&bytes))?;
                for w in &mut self.doc().windows {
                    if let Window::Locate(s) = w {
                        s.found(place, name.clone());
                    }
                }
                self.status = format!("Found {name}");
                Ok(())
            }
            net::Fetch::Map { source, center, width_ft, height_ft, place } => {
                self.load_map(*source, *center, *width_ft, *height_ft, place, bytes)?;
                if source.date_url(*center).is_some() {
                    self.net.start(ctx, net::Fetch::ImageryDate { source: *source, center: *center });
                }
                Ok(())
            }
            net::Fetch::Terrain { center, width_ft, height_ft, place, background } => {
                self.load_terrain(*center, *width_ft, *height_ft, place, *background, &bytes)
            }
            net::Fetch::ImageryDate { .. } | net::Fetch::LatestRelease => Ok(()),
            net::Fetch::Noaa { lon_lat } => {
                let name = format!("NOAA Atlas 14 ({}).csv", wavestorm_core::geo::format_lat_lon(*lon_lat));
                let doc = self.doc();
                if !doc.windows.iter().any(|w| matches!(w, Window::EventLookup(_))) {
                    let s = dialogs::storm::EventLookup::new(doc);
                    doc.windows.push(Window::EventLookup(s));
                }
                for w in &mut doc.windows {
                    if let Window::EventLookup(s) = w {
                        s.load_file(&name, &bytes)?;
                    }
                }
                self.status = format!("Loaded {name}");
                Ok(())
            }
            net::Fetch::Soils { aoi, drained } => {
                let map = wavestorm_core::soils::parse_sda(
                    &String::from_utf8_lossy(&bytes),
                    aoi,
                    *drained,
                    &dialogs::misc::today(),
                )?;
                let units = map.units.len();
                self.doc().edit("Get Soils", |p| p.soils = Some(map.clone()));
                let msg = format!(
                    "{units} soil map unit{} found. Apply to Subcatchments sets their soil groups.",
                    if units == 1 { "" } else { "s" }
                );
                for w in &mut self.doc().windows {
                    if let Window::Soils(s) = w {
                        s.aoi = None;
                        s.message = msg.clone();
                    }
                }
                self.status = msg;
                Ok(())
            }
        });
        if let Err(e) = &result {
            // Show the problem where the request was made, too.
            for w in &mut self.doc().windows {
                match w {
                    Window::Locate(s)
                        if matches!(
                            reply.fetch,
                            net::Fetch::Geocode(_) | net::Fetch::Map { .. } | net::Fetch::Terrain { .. }
                        ) =>
                    {
                        s.message = e.clone()
                    }
                    Window::Soils(s) if matches!(reply.fetch, net::Fetch::Soils { .. }) => s.message = e.clone(),
                    Window::EventLookup(s) if matches!(reply.fetch, net::Fetch::Noaa { .. }) => s.set_message(e),
                    _ => {}
                }
            }
            if !failed {
                // A readable answer that says no: the window shows it; no error box.
                self.status = e.clone();
                return Ok(());
            }
        }
        result
    }

    /// Makes a downloaded map image the background, georeferenced and to scale. A calibrated
    /// diagram keeps its scale (the image is sized to it); otherwise the image fills the view.
    fn load_map(
        &mut self,
        source: wavestorm_core::geo::MapSource,
        center: wavestorm_core::geo::LonLat,
        width_ft: f64,
        height_ft: f64,
        place: &str,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        let req = wavestorm_core::geo::map_request(source, center, width_ft, height_ft)?;
        let raster = underlay::rasterize(&bytes, 0, 150.0)?;
        if raster.width != req.width_px || raster.height != req.height_px {
            return Err(format!(
                "The map image is {} x {} pixels, not the {} x {} asked for; it cannot be placed.",
                raster.width, raster.height, req.width_px, req.height_px
            ));
        }
        let file_name = format!("{} - {}.jpg", source.label(), place.chars().take(60).collect::<String>());
        let placed = PlacedImage {
            file_name,
            bytes,
            width: req.width_px,
            height: req.height_px,
            feet_per_pixel: req.feet_per_pixel,
            geo: req.geo,
        };
        self.place_background(placed, center, "Load Aerial Photo", None);
        self.status = format!(
            "{} loaded and placed ({}). Credit: {}.",
            source.label(),
            wavestorm_core::geo::format_lat_lon(center),
            source.credit()
        );
        Ok(())
    }

    /// Stores downloaded 3DEP elevations in the project and, with `background`, makes their
    /// shaded relief with contours the background (one undo step).
    fn load_terrain(
        &mut self,
        center: geo::LonLat,
        width_ft: f64,
        height_ft: f64,
        place: &str,
        background: bool,
        bytes: &[u8],
    ) -> Result<(), String> {
        let req = terrain::dem_request(center, width_ft, height_ft)?;
        let grid = terrain::parse_dem(bytes, &req, center, &dialogs::misc::today())?;
        let u = self.doc().project.units;
        let range = grid.range().map_or(String::new(), |[lo, hi]| {
            format!(", ground {} to {} {}", u.fmt_len(lo), u.fmt_len(hi), u.len_label())
        });
        let gaps = match grid.coverage() {
            c if c < 0.99 => format!(" {:.0} % of the area has no elevations.", (1.0 - c) * 100.0),
            _ => String::new(),
        };
        let cells = format!("{} x {} cells of {}", grid.width, grid.height, u.fmt_len(grid.feet_per_pixel));
        if background {
            let relief = terrain::render_relief(&grid, geo::MAX_MAP_PIXELS)
                .ok_or("There are no 3DEP elevations for this place.")?;
            let img = image::RgbaImage::from_raw(relief.width, relief.height, relief.rgba)
                .ok_or("The shaded relief could not be drawn.")?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|e| format!("The shaded relief could not be drawn ({e})."))?;
            let contours = format!(
                "contours every {} {}, heavier every {}",
                u.fmt_len(relief.interval),
                u.len_label(),
                u.fmt_len(relief.index)
            );
            let file_name =
                format!("Lidar shaded relief, {contours} - {}.png", place.chars().take(60).collect::<String>());
            let placed = PlacedImage {
                file_name,
                bytes: png,
                width: relief.width,
                height: relief.height,
                feet_per_pixel: relief.feet_per_pixel,
                geo: relief.geo,
            };
            self.place_background(placed, center, "Load Lidar Relief", Some(grid));
            self.status = format!(
                "Lidar shaded relief loaded and placed ({contours}{range}). Credit: {}.{gaps}",
                terrain::CREDIT
            );
        } else {
            let placed = self
                .doc()
                .project
                .diagram
                .underlay
                .as_ref()
                .is_some_and(|ul| ul.geo.is_some() && ul.feet_per_unit.is_some());
            self.doc().edit("Get Elevations", |p| p.terrain = Some(grid));
            self.status = format!(
                "Elevations loaded ({cells}{range}). Credit: {}.{gaps}{}",
                terrain::CREDIT,
                if placed { "" } else { " Place the background (Aerial Photo or Georeference) to use them." }
            );
        }
        let note =
            format!("Elevations loaded ({cells}{range}); drawn Tc flow paths take their slopes from them.{gaps}");
        for w in &mut self.doc().windows {
            if let Window::Locate(s) = w {
                // Added to what the map download said (its reply may come first).
                s.message = if s.message.is_empty() || s.message.starts_with("Downloading") {
                    note.clone()
                } else {
                    format!("{}\n{note}", s.message)
                };
            }
        }
        Ok(())
    }

    /// Makes a downloaded, georeferenced image the background, to scale (undo step `label`, which
    /// also stores `terrain` when given). A calibrated diagram keeps its scale (the image is
    /// sized to it); otherwise the image fills the view.
    fn place_background(
        &mut self,
        img: PlacedImage,
        center: geo::LonLat,
        label: &str,
        terrain: Option<terrain::Terrain>,
    ) {
        let canvas = self.canvas_rect;
        let doc = self.doc();
        let (w, h) = (img.width as f64, img.height as f64);
        let old_fpu = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit);
        let view = canvas.is_finite().then(|| {
            (diagram::to_world(&doc.view, canvas, canvas.min), diagram::to_world(&doc.view, canvas, canvas.max))
        });
        let (c, fit_scale) = match view {
            Some((a, b)) if b.x > a.x && b.y > a.y => (
                [((a.x + b.x) / 2.0) as f64, ((a.y + b.y) / 2.0) as f64],
                0.9 * ((b.x - a.x) as f64 / w).min((b.y - a.y) as f64 / h),
            ),
            _ => ([600.0, 400.0], 1200.0 / w),
        };
        let (scale, fpu) = match old_fpu {
            Some(f) => (img.feet_per_pixel / f, f),
            None => (fit_scale, img.feet_per_pixel / fit_scale),
        };
        // Over an earlier north-up georeferenced background the photo lines up with it, so the
        // drawings keep their places.
        let lined_up = doc
            .project
            .diagram
            .underlay
            .as_ref()
            .filter(|u| u.geo.is_some_and(|g| g.bearing.abs() < 0.01))
            .and_then(|u| wavestorm_core::geo::from_lon_lat(u, center));
        let c = lined_up.unwrap_or(c);
        let has_drawings = doc.project.nodes.iter().any(|n| n.outline.is_some() || n.tc_path.is_some());
        doc.edit(label, |p| {
            p.diagram.underlay = Some(wavestorm_core::project::Underlay {
                file_name: img.file_name,
                bytes: img.bytes,
                page: 0,
                origin: [c[0] - w * scale / 2.0, c[1] - h * scale / 2.0],
                scale,
                rotation: 0.0,
                feet_per_unit: Some(fpu),
                opacity: 0.85,
                visible: true,
                locked: false,
                geo: Some(img.geo),
            });
            if terrain.is_some() {
                p.terrain = terrain;
            }
            if old_fpu.is_none() {
                wavestorm_core::drawing::sync_all(p);
            }
        });
        doc.underlay_key = None;
        doc.fit_pending = view.is_none();
        let note = if lined_up.is_some() {
            "Background loaded, lined up with the previous one."
        } else if has_drawings {
            "Background loaded. Existing drawings were not placed on it: to keep them where they are, \
             undo and georeference your own background instead (Background > Georeference)."
        } else {
            "Background loaded and placed; trace subcatchments on it."
        };
        for w in &mut doc.windows {
            if let Window::Locate(s) = w {
                s.message = note.into();
            }
        }
    }

    /// Starts a web request and says so on the status line.
    fn fetch(&mut self, ctx: &egui::Context, fetch: net::Fetch) {
        self.status = fetch.busy_text().into();
        self.net.start(ctx, fetch);
    }

    /// Lists what reading `file` assumed, skipped or did not use in the Import Report window:
    /// never only on the status line, where it is easily missed (issue #8).
    fn import_notes(&mut self, file: &str, notes: Vec<String>, hcp: bool) {
        if notes.is_empty() || self.docs.is_empty() {
            return;
        }
        self.status =
            format!("{} ({} import note{})", self.status, notes.len(), if notes.len() == 1 { "" } else { "s" });
        applog::record(&format!("Import Report for {file}:\n- {}", notes.join("\n- ")));
        let doc = self.doc();
        doc.windows.retain(|w| !matches!(w, Window::ImportReport(_)));
        doc.windows.push(Window::ImportReport(dialogs::misc::ImportReportState {
            file: file.to_string(),
            lines: notes,
            hcp,
        }));
    }

    fn handle_incoming(&mut self, _ctx: &egui::Context, item: Incoming) -> Result<(), String> {
        match item.purpose {
            Purpose::OpenProject => {
                let Opened { mut project, hcp: is_hcp, mut warnings, newer } =
                    project_from_bytes(&item.name, item.bytes)?;
                // Library storms the events use become part of the project, so a project made
                // elsewhere (or imported) calculates without first visiting Calculation Settings.
                let adopted = library::adopt(&mut project);
                warnings.retain(|w| !project.storms.iter().any(|s| w.contains(&format!("storm \"{}\"", s.name))));
                // Replace an untouched empty first project.
                if self.docs.len() == 1 && !self.docs[0].dirty && self.docs[0].project.nodes.is_empty() {
                    self.docs.clear();
                }
                // An already open file is switched to rather than opened twice.
                if let Some(i) =
                    item.path.as_ref().and_then(|p| self.docs.iter().position(|d| d.path.as_ref() == Some(p)))
                {
                    self.active = i;
                    self.status = format!("{} is already open", item.name);
                    return Ok(());
                }
                platform::recent::push(&item.name, item.path.as_deref(), &project);
                let mut doc = Doc::new(project, item.path);
                doc.hcp = is_hcp;
                if let Some(v) = &newer {
                    self.error = wavestorm_core::project::newer_release_note(v);
                }
                doc.newer = newer;
                // An interchange file names its storms instead of storing them, so only a
                // `.waves` project has changed.
                doc.dirty |= adopted > 0 && !is_hcp;
                self.docs.push(doc);
                self.active = self.docs.len() - 1;
                self.status = format!("Opened {}", item.name);
                self.import_notes(&item.name, warnings, is_hcp);
            }
            Purpose::MergeProject => {
                let text = String::from_utf8(item.bytes)
                    .map_err(|_| "The file is not a WAVEStorm project (not text).".to_string())?;
                let other = Project::from_json(&text)?;
                let mut added = 0;
                self.doc().edit("Project Merge", |p| added = wavestorm_core::exchange::merge(p, &other));
                self.status = format!("[3] Added {added} nodes from {}", item.name);
            }
            Purpose::ImportTr20 => {
                let text = String::from_utf8_lossy(&item.bytes).into_owned();
                let imp = wavestorm_core::tr20::import(&text)?;
                let nodes = imp.project.nodes.len();
                let notes = imp.notes.len();
                let mut doc = Doc::new(imp.project, None);
                doc.dirty = true;
                if notes > 0 {
                    doc.windows.push(Window::Notes(dialogs::misc::NotesState::new(&doc.project)));
                }
                self.docs.push(doc);
                self.active = self.docs.len() - 1;
                self.status = format!(
                    "Imported {} from TR-20: {nodes} nodes{}",
                    item.name,
                    if notes > 0 { format!(", {notes} notes (see Project Notes)") } else { String::new() }
                );
            }
            Purpose::NoaaCsv => {
                // A lookup table (*-Rain.txt), an IDF file or a NOAA Atlas 14 CSV.
                let doc = self.doc();
                let lookup =
                    doc.windows.iter_mut().find_map(|w| if let Window::EventLookup(s) = w { Some(s) } else { None });
                match lookup {
                    Some(s) => s.load_file(&item.name, &item.bytes)?,
                    None => {
                        let mut s = dialogs::storm::EventLookup::new(doc);
                        s.load_file(&item.name, &item.bytes)?;
                        doc.windows.push(Window::EventLookup(s));
                    }
                }
                self.status = format!("Loaded {}", item.name);
            }
            Purpose::RainLib => self.status = library::import(&item.name, &item.bytes)?,
            Purpose::Theme => {
                let ids = theme::library::import(&item.name, &item.bytes)?;
                if let Some(first) = ids.first() {
                    self.choose_theme(first);
                }
                let names: Vec<String> = ids.iter().map(|id| theme::library::name(id)).collect();
                self.status = format!("Added theme{} {}", if names.len() == 1 { "" } else { "s" }, names.join(", "));
            }
            Purpose::ImportSubareas => {
                let text = String::from_utf8_lossy(&item.bytes).into_owned();
                let mut result = Ok((0, 0, Vec::new()));
                self.doc()
                    .edit("Import Sub-Areas", |p| result = wavestorm_core::exchange::import_subareas_noted(p, &text));
                let (created, updated, notes) = result?;
                self.status = format!("Imported sub-areas: {created} subcatchments added, {updated} updated");
                self.import_notes(&item.name, notes, false);
            }
            Purpose::Underlay => {
                let pages = underlay::page_count(&item.bytes);
                if pages == 0 {
                    return Err(format!("{} could not be read as an image or PDF.", item.name));
                }
                let raster = underlay::rasterize(&item.bytes, 0, 150.0)?;
                let canvas = self.canvas_rect;
                let doc = self.doc();
                let (w, h) = (raster.width.max(1) as f64, raster.height.max(1) as f64);
                // The image starts sized to the diagram as it is in view (90 %, centred), so it
                // relates to the symbols on screen; the placement tool then adjusts it.
                let view = canvas.is_finite().then(|| {
                    (diagram::to_world(&doc.view, canvas, canvas.min), diagram::to_world(&doc.view, canvas, canvas.max))
                });
                let (origin, scale) = match view {
                    Some((a, b)) if b.x > a.x && b.y > a.y => {
                        let s = 0.9 * ((b.x - a.x) as f64 / w).min((b.y - a.y) as f64 / h);
                        let c = [((a.x + b.x) / 2.0) as f64, ((a.y + b.y) / 2.0) as f64];
                        ([c[0] - w * s / 2.0, c[1] - h * s / 2.0], s)
                    }
                    _ => ([0.0, 0.0], 1200.0 / w),
                };
                let fit = view.is_none();
                doc.edit("Load Background", |p| {
                    p.diagram.underlay = Some(wavestorm_core::project::Underlay {
                        file_name: item.name.clone(),
                        bytes: item.bytes.clone(),
                        page: 0,
                        origin,
                        scale,
                        rotation: 0.0,
                        feet_per_unit: None,
                        opacity: 0.85,
                        visible: true,
                        locked: false,
                        geo: None,
                    });
                });
                doc.underlay_key = None;
                doc.fit_pending = fit;
                doc.windows.push(Window::Calibrate(dialogs::misc::CalibrateState::intro()));
                self.start_place_underlay();
                self.status = format!(
                    "Background loaded: {} ({} page{}). Drag it to move it or a corner to resize it, press Enter when done, then calibrate (Diagram > Background > Calibrate Scale).",
                    item.name,
                    pages,
                    if pages == 1 { "" } else { "s" }
                );
            }
            Purpose::RatingCsv => {
                let rows = dialogs::outlet::parse_rating(&String::from_utf8_lossy(&item.bytes))?;
                let n = rows.len();
                let ed = self
                    .doc()
                    .windows
                    .iter_mut()
                    .find_map(|w| if let Window::Edit(e) = w { e.device_edit.as_mut() } else { None });
                let ok = ed.is_some_and(|ed| dialogs::outlet::set_rating(&mut ed.device.kind, rows));
                if !ok {
                    return Err("Open a pump or special outlet editor before loading a rating file.".into());
                }
                self.status = format!("Loaded {n} rows from {}", item.name);
            }
            Purpose::LinkCsv => {
                let text = String::from_utf8_lossy(&item.bytes).into_owned();
                let ((times, columns), notes) = wavestorm_core::link::parse_csv_noted(&text)?;
                let sel = self.doc().selection.first().copied();
                let doc = self.doc();
                let link = sel.filter(|id| matches!(doc.project.node(*id).map(|n| &n.data), Some(NodeData::Link(_))));
                let Some(id) = link else {
                    return Err(format!("{} was not loaded: select one link node first.", item.name));
                };
                doc.edit("Link Import", |p| {
                    if let Some(Node { data: NodeData::Link(l), .. }) = p.node_mut(id) {
                        l.source = wavestorm_core::link::LinkSource::Table {
                            name: item.name.clone(),
                            times,
                            columns,
                            selected: None,
                        };
                    }
                });
                self.status = format!("Loaded {}", item.name);
                self.import_notes(&item.name, notes, false);
            }
        }
        Ok(())
    }

    /// Rebuilds the underlay texture when the background changes.
    fn sync_underlay(&mut self, ctx: &egui::Context) {
        if self.docs.is_empty() {
            return;
        }
        let doc = self.doc();
        let key = doc.project.diagram.underlay.as_ref().map(|u| (u.bytes.len(), u.page));
        if key == doc.underlay_key {
            return;
        }
        doc.underlay_key = key;
        doc.underlay_tex = None;
        if let Some(u) = &doc.project.diagram.underlay {
            match underlay::rasterize(&u.bytes, u.page, 150.0) {
                Ok(r) => doc.underlay_tex = Some(underlay::texture(ctx, "underlay", &r)),
                Err(e) => self.error = Some(format!("[470] Warning: Background image failed: {e}")),
            }
        }
    }

    pub fn save(&mut self, save_as: bool) {
        let hcp = self.doc().hcp;
        self.save_format(save_as, hcp);
    }

    /// Save As in the reference application's interchange format (`.hcp`).
    pub fn save_hcp(&mut self) {
        self.save_format(true, true);
    }

    /// Saves, first asking when the save would lose something: what the `.hcp` format cannot
    /// hold, or what a newer WAVEStorm release put in the project.
    fn save_format(&mut self, save_as: bool, hcp: bool) {
        let doc = self.doc();
        let losses = if hcp { new_hcp_losses(doc) } else { Vec::new() };
        let newer = doc.newer.clone();
        if !losses.is_empty() || newer.is_some() {
            self.save_prompt = Some(SavePrompt { save_as, hcp, losses, newer });
            return;
        }
        self.write_project(save_as, hcp);
    }

    /// The question asked by [`Self::save_format`].
    fn save_prompt_dialog(&mut self, ctx: &egui::Context) {
        let Some(sp) = self.save_prompt.clone() else { return };
        enum Choice {
            Anyway,
            Waves,
            Cancel,
        }
        let mut choice = None;
        crate::frame::Win::new("Save")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                if let Some(v) = &sp.newer {
                    ui.label(format!(
                        "This project was saved by WAVEStorm {v}, a newer version than this one ({}). \
                         Saving it with this version removes anything this version does not know.",
                        wavestorm_core::project::VERSION
                    ));
                    ui.add_space(6.0);
                }
                if !sp.losses.is_empty() {
                    ui.label("The .hcp format has no place for the following, so they will not be in the file:");
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for l in &sp.losses {
                            ui.label(format!("  \u{2022} {l}"));
                        }
                    });
                    ui.add_space(4.0);
                    ui.label("Save as a WAVEStorm project (.waves) to keep everything.");
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if sp.hcp && widgets::button(ui, "Save as .waves...", 120.0).clicked() {
                        choice = Some(Choice::Waves);
                    }
                    let anyway = if sp.hcp { "Save as .hcp Anyway" } else { "Save Anyway" };
                    if widgets::button(ui, anyway, 130.0).clicked() {
                        choice = Some(Choice::Anyway);
                    }
                    if widgets::button(ui, "Cancel", 80.0).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        choice = Some(Choice::Cancel);
                    }
                });
            });
        let Some(choice) = choice else { return };
        self.save_prompt = None;
        match choice {
            Choice::Anyway => {
                let doc = self.doc();
                doc.hcp_accepted.extend(sp.losses);
                doc.newer = None;
                self.write_project(sp.save_as, sp.hcp);
            }
            Choice::Waves => self.save_format(true, false),
            Choice::Cancel => self.status = "Save cancelled".into(),
        }
    }

    fn write_project(&mut self, save_as: bool, hcp: bool) {
        let platform = self.platform.clone();
        let doc = self.doc();
        let (bytes, ext) = if hcp {
            (wavestorm_core::hcp::export_bytes(&doc.project), "hcp")
        } else {
            match doc.project.to_json() {
                Ok(j) => (j.into_bytes(), "waves"),
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        };
        let name = format!("{}.{ext}", sanitize(&doc.project.title));
        let path = if save_as { None } else { doc.path.clone() };
        match platform.save(&name, path.as_deref(), &bytes, ext) {
            Ok(Some(p)) => {
                doc.hcp = hcp;
                doc.path = Some(p.clone());
                doc.dirty = false;
                platform::recent::push(&name, Some(&p), &doc.project);
                self.status = format!("Saved {p}");
            }
            Ok(None) => {
                if cfg!(target_arch = "wasm32") {
                    doc.dirty = false;
                    platform::recent::push(&name, None, &doc.project);
                    self.status = format!("Downloaded {name}");
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Replaces the rainfall events, or adds them (an event with the same name is updated).
    /// Open Calculation Settings drafts get the same change so their OK does not undo it.
    pub fn set_events(&mut self, events: Vec<wavestorm_core::rainfall::RainEvent>, replace: bool) {
        let n = events.len();
        let merge = |list: &mut Vec<wavestorm_core::rainfall::RainEvent>, current: &mut usize| {
            if replace {
                *list = events.clone();
                *current = 0;
            } else {
                for e in &events {
                    match list.iter_mut().find(|x| x.name == e.name) {
                        Some(x) => *x = e.clone(),
                        None => list.push(e.clone()),
                    }
                }
            }
        };
        let doc = self.doc();
        doc.edit("Rainfall Event Lookup", |p| {
            merge(&mut p.settings.events, &mut p.settings.current_event);
            // Library storms used by the new events become part of the project.
            library::adopt(p);
        });
        for w in doc.windows.iter_mut() {
            if let Window::Settings(s) = w {
                merge(&mut s.draft.events, &mut s.draft.current_event);
            }
        }
        self.status = format!("{} {n} rainfall events", if replace { "Created" } else { "Added" });
    }

    /// Applies new preferences and saves them for later sessions.
    fn set_prefs(&mut self, prefs: Prefs) {
        if prefs.theme != self.theme {
            self.theme = prefs.theme.clone();
            self.styled = false;
        }
        if self.persist_prefs && prefs != self.prefs {
            prefs.save();
        }
        self.prefs = prefs;
    }

    /// Keeps unsaved work safe: the recovery copy in local storage (desktop and browser, see
    /// `recovery`), and on the desktop the timed backup (`<project>.bak`) and, when turned on in
    /// the General settings, autosave of changed projects to their own files.
    fn autosave(&mut self, ctx: &egui::Context) {
        // Storage problems risk work, so they get a dialog, not just the status line.
        if self.persist_prefs
            && let Some(problem) = self.recovery.update(ctx, &self.docs, self.active)
        {
            self.error = Some(problem);
        }
        if let Some(problem) = platform::store::take_problem() {
            self.error = Some(problem);
        }
        let now = ctx.input(|i| i.time);
        // Timers only matter while a saved project has unsaved changes; then wake up once when
        // the next one is due (the app is otherwise idle and would not notice the time pass).
        let pending = self.docs.iter().any(|d| d.dirty && d.path.is_some());
        let mut next: Option<f64> = None;
        if let Some(interval) = self.prefs.backup_interval() {
            if now - self.last_backup >= interval {
                self.last_backup = now;
                #[cfg(not(target_arch = "wasm32"))]
                for d in &self.docs {
                    if let (true, Some(path)) = (d.dirty, &d.path)
                        && let Ok(json) = d.project.to_json()
                    {
                        let _ = std::fs::write(format!("{path}.bak"), json);
                    }
                }
            }
            next = Some(self.last_backup + interval);
        }
        if let Some(interval) = self.prefs.autosave_interval() {
            if now - self.last_autosave >= interval {
                self.last_autosave = now;
                let saved = self.save_changed_to_files();
                if saved > 0 {
                    self.status = format!("Autosaved {saved} project{}", if saved == 1 { "" } else { "s" });
                }
            }
            next = Some(next.map_or(self.last_autosave + interval, |n| n.min(self.last_autosave + interval)));
        }
        if pending && let Some(at) = next {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.05)));
        }
    }

    /// Saves every changed project that has a file to that file (in its own format); returns
    /// how many were saved. Desktop only.
    fn save_changed_to_files(&mut self) -> usize {
        #[cfg(target_arch = "wasm32")]
        {
            0
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut saved = 0;
            for d in &mut self.docs {
                let Some(path) = d.path.clone().filter(|_| d.dirty) else { continue };
                // Never lose data unasked: such projects wait for the user to save them.
                if d.newer.is_some() || (d.hcp && !new_hcp_losses(d).is_empty()) {
                    self.status =
                        format!("Not autosaved: {} would lose data in its file format; save it yourself", d.title());
                    continue;
                }
                let bytes = if d.hcp {
                    Ok(wavestorm_core::hcp::export_bytes(&d.project))
                } else {
                    d.project.to_json().map(String::into_bytes)
                };
                // Like Save: through a temporary file, so an interrupted autosave never
                // truncates the project.
                let ext = if d.hcp { "hcp" } else { "waves" };
                match bytes.map(|b| platform::write_replacing(std::path::Path::new(&path), &b, ext)) {
                    Ok(Ok(())) => {
                        d.dirty = false;
                        saved += 1;
                    }
                    Ok(Err(e)) | Err(e) => self.status = format!("Autosave of {path} failed: {e}"),
                }
            }
            saved
        }
    }

    fn open_window(&mut self, w: Window) {
        if let Window::ProjectReport(mut st) = w {
            if self.prefs.multiple_project_reports {
                let doc = self.doc();
                st.serial = doc
                    .windows
                    .iter()
                    .filter_map(|o| if let Window::ProjectReport(s) = o { Some(s.serial + 1) } else { None })
                    .max()
                    .unwrap_or(0);
                doc.windows.push(Window::ProjectReport(st));
                return;
            }
            return self.open_window_replacing(Window::ProjectReport(st));
        }
        self.open_window_replacing(w);
    }

    /// Opens `w`, replacing an open window of the same kind (node reports keep their state).
    fn open_window_replacing(&mut self, w: Window) {
        let doc = self.doc();
        // One window per node report/edit, and one of each settings window.
        let existing = doc.windows.iter().position(|o| o.same_kind(&w) && o.node() == w.node());
        if let Some(i) = existing {
            let old = doc.windows.remove(i);
            // Keep an existing report's tab; replace dialogs.
            if matches!(old, Window::Report(_)) {
                doc.windows.push(old);
                return;
            }
        }
        doc.windows.push(w);
    }

    /// After each recalculation: summarise it in the status bar and, when it produced messages
    /// that were not there before, open the Messages window (as the reference does).
    fn announce_calculation(&mut self) {
        use wavestorm_core::calc::Severity;
        let auto = self.prefs.show_messages;
        let doc = self.doc();
        if doc.calc_serial == doc.announced {
            return;
        }
        doc.announced = doc.calc_serial;
        let lines = wavestorm_core::report::message_lines(&doc.project, &doc.results);
        let count = |s: Severity| lines.iter().filter(|(v, _)| *v == s).count();
        let (e, w, h) = (count(Severity::Error), count(Severity::Warning), count(Severity::Hint));
        let fresh = lines.iter().any(|(s, l)| *s >= Severity::Hint && !doc.seen_messages.contains(l));
        doc.seen_messages = lines.into_iter().map(|(_, l)| l).collect();
        let nodes = doc.results.nodes.len();
        let event = doc.results.event.clone();
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        self.status = if e + w + h == 0 {
            format!("Calculated {} for {event}: no messages", plural(nodes, "node"))
        } else {
            format!(
                "Calculated {} for {event}: {}, {}, {}",
                plural(nodes, "node"),
                plural(e, "error"),
                plural(w, "warning"),
                plural(h, "hint")
            )
        };
        if fresh && auto && !self.doc().windows.iter().any(|w| matches!(w, Window::Messages)) {
            self.doc().windows.push(Window::Messages);
        }
    }

    fn open_report(&mut self, id: NodeId) {
        let Some(n) = self.doc().project.node(id).cloned() else { return };
        if n.node_type() == NodeType::Text {
            self.open_window(Window::Edit(dialogs::node::EditState::new(&n)));
            return;
        }
        self.open_window(Window::Report(reports::ReportState::new(id)));
    }

    fn open_edit(&mut self, id: NodeId) {
        if let Some(n) = self.doc().project.node(id).cloned() {
            self.open_window(Window::Edit(dialogs::node::EditState::new(&n)));
        }
    }

    fn delete_selection(&mut self) {
        let doc = self.doc();
        let sel = doc.selection.clone();
        if sel.is_empty() {
            return;
        }
        doc.edit("Node Delete", |p| {
            for id in &sel {
                p.remove_node(*id);
            }
        });
        doc.windows.retain(|w| w.node().is_none_or(|n| !sel.contains(&n)));
        doc.selection.clear();
    }

    /// Copies the selected nodes (an empty selection keeps what was copied before).
    fn copy_selection(&mut self) {
        let doc = self.doc();
        let nodes: Vec<Node> = doc.selection.iter().filter_map(|id| doc.project.node(*id).cloned()).collect();
        if nodes.is_empty() {
            return;
        }
        // Also on the system clipboard, for pasting into another window.
        self.clip_out = Some(clip::to_text(&nodes));
        self.status = format!("Copied {} node(s)", nodes.len());
        self.clipboard = nodes;
    }

    fn cut_selection(&mut self) {
        if !self.doc().selection.is_empty() {
            self.copy_selection();
            self.delete_selection();
        }
    }

    /// Pastes the copied nodes centred on diagram point `at`, or beside the originals.
    /// `system` is the system clipboard's text when known: nodes copied in another window win.
    fn paste(&mut self, at: Option<Pos2>, system: Option<&str>) {
        if let Some(nodes) = system.and_then(clip::from_text) {
            self.clipboard = nodes;
        }
        let nodes = self.clipboard.clone();
        if nodes.is_empty() {
            return;
        }
        let [dx, dy] = clip::paste_shift(&nodes, at.map(|p| [p.x as f64, p.y as f64]));
        let doc = self.doc();
        let mut ids = Vec::new();
        doc.edit("Node Paste", |p| {
            let mut map = std::collections::HashMap::new();
            for n in &nodes {
                // Only the node and its data: drawings (outline, sub-areas, Tc path) stay with
                // the original.
                let mut n = n.clone();
                clip::strip_drawings(&mut n);
                let id = p.add_node(n.node_type(), [n.pos[0] + dx, n.pos[1] + dy]);
                map.insert(n.id, id);
                if let Some(m) = p.node_mut(id) {
                    m.data = n.data;
                    m.name = n.name;
                    m.notes = n.notes;
                }
                ids.push(id);
            }
            // Keep routing between pasted nodes.
            for n in &nodes {
                if let Some(&id) = map.get(&n.id) {
                    let outs: Vec<Option<NodeId>> =
                        n.outflows.iter().map(|o| o.and_then(|t| map.get(&t).copied())).collect();
                    if let Some(m) = p.node_mut(id) {
                        for (k, o) in outs.into_iter().enumerate() {
                            if let Some(slot) = m.outflows.get_mut(k) {
                                *slot = o;
                            }
                        }
                    }
                }
            }
        });
        doc.selection = ids;
        self.status = format!("Pasted {} node(s)", nodes.len());
    }

    /// The diagram point under the pointer, when the pointer is on the diagram (not over a
    /// dialog in front of it).
    fn pointer_on_diagram(&self, ctx: &egui::Context) -> Option<Pos2> {
        let p = ctx.pointer_hover_pos()?;
        let over_window = ctx.layer_id_at(p).is_some_and(|l| l.order != egui::Order::Background);
        if over_window || !self.canvas_rect.contains(p) {
            return None;
        }
        self.interaction.hover_world
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // While sizing runs the project is not to be changed (the sizing window says so).
        if self.docs.get(self.active).is_some_and(|d| d.sizing.is_some()) {
            return;
        }
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if self.docs.is_empty() {
            // Only opening and creating projects make sense with none open.
            if cmd && pressed(Key::O) {
                self.platform.pick(Purpose::OpenProject);
            } else if cmd && pressed(Key::N) {
                self.new_project();
            }
            return;
        }
        if let Some(c) = clip::command(ctx) {
            match c {
                clip::Command::Copy => self.copy_selection(),
                clip::Command::Cut => self.cut_selection(),
                clip::Command::Paste(text) => self.paste(self.pointer_on_diagram(ctx), text.as_deref()),
            }
        } else if cmd && pressed(Key::Z) {
            if shift {
                self.doc().redo()
            } else {
                self.doc().undo()
            };
        } else if cmd && pressed(Key::Y) {
            self.doc().redo();
        } else if cmd && pressed(Key::S) {
            self.save(shift);
        } else if cmd && pressed(Key::O) {
            self.platform.pick(Purpose::OpenProject);
        } else if cmd && pressed(Key::N) {
            self.new_project();
        } else if pressed(Key::F1) {
            self.open_window(Window::Help(help::HelpState::topic("start")));
        } else if cmd && pressed(Key::A) {
            let doc = self.doc();
            doc.selection = doc.project.nodes.iter().map(|n| n.id).collect();
        }
    }

    // ---------------------------------------------------------------- menus

    /// New, Open..., Recent Projects and Open Sample Project (Project menu and start page menu).
    fn open_items(&mut self, ui: &mut Ui) {
        if ui.button("New").clicked() {
            self.new_project();
        }
        if ui.button("Open...").clicked() {
            self.platform.pick(Purpose::OpenProject);
        }
        ui.menu_button("Recent Projects", |ui| {
            let recent = platform::recent::list();
            if recent.is_empty() {
                ui.add_enabled(false, egui::Button::new("(none yet)"));
            }
            for e in recent {
                if ui.button(e.label()).clicked() {
                    self.open_recent(&e);
                    ui.close();
                }
            }
        });
        if ui.button("Open Sample Project").clicked() {
            self.open_sample();
        }
    }

    fn open_sample(&mut self) {
        self.docs.push(Doc::new(samples::sample_project(), None));
        self.active = self.docs.len() - 1;
    }

    /// Opens a recent project; one whose file is gone is reported and dropped from the list.
    fn open_recent(&mut self, e: &platform::recent::Entry) {
        match e.bytes() {
            Some(bytes) => self.platform.push(Incoming {
                purpose: Purpose::OpenProject,
                name: e.name.clone(),
                path: e.path.clone(),
                bytes,
            }),
            None => {
                platform::recent::forget(e);
                self.error = Some(format!(
                    "{} can no longer be opened (it was moved, renamed or deleted), so it was removed from the recent projects.",
                    e.label()
                ));
            }
        }
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Project", |ui| {
                self.open_items(ui);
                if ui.button("Close").clicked() {
                    self.close_active();
                }
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save(false);
                }
                if ui.button("Save As...").clicked() {
                    self.save(true);
                }
                if ui.button("Save as .hcp (interchange)...").clicked() {
                    self.save_hcp();
                }
                if ui.button("Add (Merge) Project...").clicked() {
                    self.platform.pick(Purpose::MergeProject);
                }
                ui.separator();
                ui.menu_button("Import", |ui| {
                    if ui.button("Sub-Areas (CSV)...").clicked() {
                        self.platform.pick(Purpose::ImportSubareas);
                        ui.close();
                    }
                    if ui
                        .button("TR-20 Input File...")
                        .on_hover_text("Create a new project from a legacy TR-20 input deck")
                        .clicked()
                    {
                        self.platform.pick(Purpose::ImportTr20);
                        ui.close();
                    }
                });
                ui.menu_button("Export", |ui| {
                    if ui.button("Sub-Areas (CSV)...").clicked() {
                        let doc = self.doc();
                        let text = wavestorm_core::exchange::export_subareas(&doc.project);
                        let name = format!("{} subareas.csv", sanitize(&doc.project.title));
                        if let Err(e) = self.platform.save(&name, None, text.as_bytes(), "csv") {
                            self.error = Some(e);
                        }
                        ui.close();
                    }
                    if ui.button("Diagram (EMF)...").clicked() {
                        let doc = self.doc();
                        let background = underlay::print_background(&doc.project);
                        let bytes = wavestorm_core::printing::diagram_emf(
                            &doc.project,
                            &doc.results,
                            &dialogs::misc::today(),
                            background,
                        );
                        let name = format!("{} diagram.emf", sanitize(&doc.project.title));
                        if let Err(e) = self.platform.save(&name, None, &bytes, "emf") {
                            self.error = Some(e);
                        }
                        ui.close();
                    }
                    if ui.button("Node Listing (text)...").clicked() {
                        self.export_text();
                        ui.close();
                    }
                    if ui.button("All Hydrographs (CSV)...").clicked() {
                        self.export_csv();
                        ui.close();
                    }
                });
                ui.separator();
                if ui.button("Notes...").clicked() {
                    let st = dialogs::misc::NotesState::new(&self.doc().project);
                    self.open_window(Window::Notes(st));
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
            ui.menu_button("Diagram", |ui| {
                if ui.button("Zoom In").clicked() {
                    self.zoom(1.25);
                }
                if ui.button("Zoom Out").clicked() {
                    self.zoom(0.8);
                }
                if ui.button("Zoom All").clicked() {
                    self.zoom_all(false);
                }
                if ui.button("Zoom Selected").clicked() {
                    self.zoom_all(true);
                }
                ui.separator();
                if ui.button("Select All").clicked() {
                    let doc = self.doc();
                    doc.selection = doc.project.nodes.iter().map(|n| n.id).collect();
                }
                let doc = self.doc();
                let mut grid = doc.project.diagram.show_grid;
                if ui.checkbox(&mut grid, "Show Grid").changed() {
                    doc.edit("Diagram Settings", |p| p.diagram.show_grid = grid);
                }
                let mut snap = doc.project.diagram.snap_to_grid;
                if ui.checkbox(&mut snap, "Snap to Grid").changed() {
                    doc.edit("Diagram Settings", |p| p.diagram.snap_to_grid = snap);
                }
                ui.separator();
                ui.menu_button("Background", |ui| {
                    if ui.button("Load Image or PDF...").clicked() {
                        self.platform.pick(Purpose::Underlay);
                        ui.close();
                    }
                    if ui
                        .button("Aerial Photo...")
                        .on_hover_text(
                            "Find the site by address or coordinates and download a georeferenced aerial photo",
                        )
                        .clicked()
                    {
                        self.open_locate();
                        ui.close();
                    }
                    let has = self.doc().project.diagram.underlay.is_some();
                    if ui
                        .add_enabled(has, egui::Button::new("Georeference..."))
                        .on_hover_text(
                            "Give two points of the background their latitude and longitude (also sets the scale)",
                        )
                        .clicked()
                    {
                        self.start_georef();
                        ui.close();
                    }
                    if ui.add_enabled(has, egui::Button::new("Calibrate Scale")).clicked() {
                        self.tool = Tool::Calibrate { points: Vec::new() };
                        self.status = "Click two points a known distance apart on the background".into();
                        ui.close();
                    }
                    if ui.add_enabled(has, egui::Button::new("Move / Resize Background")).clicked() {
                        self.start_place_underlay();
                        ui.close();
                    }
                    if ui.add_enabled(has, egui::Button::new("Background Settings...")).clicked() {
                        self.open_window(Window::Underlay(dialogs::misc::UnderlayState::default()));
                        ui.close();
                    }
                    if ui.add_enabled(has, egui::Button::new("Remove Background")).clicked() {
                        self.doc().edit("Remove Background", |p| p.diagram.underlay = None);
                        ui.close();
                    }
                });
                if ui.button("Trace Subcatchment").clicked() {
                    self.start_trace();
                }
                if ui.button("Pond Estimator").clicked() {
                    self.start_pond();
                }
                if ui
                    .button("Soils...")
                    .on_hover_text("Hydrologic soil groups from the NRCS soil survey for an area of interest")
                    .clicked()
                {
                    self.open_soils();
                }
                if ui.button("Measure Length").clicked() {
                    self.tool = Tool::Measure { points: Vec::new() };
                    self.status = "Click points along the path; double-click or Enter to finish".into();
                }
                ui.separator();
                if ui.button("Diagram Settings...").clicked() {
                    let st = dialogs::misc::DiagramState::new(&self.doc().project);
                    self.open_window(Window::Diagram(st));
                }
            });
            ui.menu_button("Node", |ui| {
                ui.menu_button("Create", |ui| {
                    for t in [NodeType::Subcat, NodeType::Reach, NodeType::Pond, NodeType::Link, NodeType::Text] {
                        if ui.button(t.label()).clicked() {
                            self.create_node(t);
                            ui.close();
                        }
                    }
                });
                let sel = self.doc().selection.first().copied();
                if ui.add_enabled(sel.is_some(), egui::Button::new("Edit...")).clicked()
                    && let Some(id) = sel
                {
                    self.open_edit(id);
                }
                if ui.add_enabled(sel.is_some(), egui::Button::new("Report...")).clicked()
                    && let Some(id) = sel
                {
                    self.open_report(id);
                }
                if ui.add_enabled(sel.is_some(), egui::Button::new("Delete")).clicked() {
                    self.delete_selection();
                }
                ui.separator();
                if ui.add_enabled(sel.is_some(), shortcut_button("Cut", "Ctrl+X")).clicked() {
                    self.cut_selection();
                }
                if ui.add_enabled(sel.is_some(), shortcut_button("Copy", "Ctrl+C")).clicked() {
                    self.copy_selection();
                }
                if ui.add_enabled(!self.clipboard.is_empty(), shortcut_button("Paste", "Ctrl+V")).clicked() {
                    self.paste(None, None);
                }
                ui.separator();
                let doc = self.doc();
                let undo_label = doc.undo.last().map(|e| format!("Undo {}", e.label)).unwrap_or_else(|| "Undo".into());
                let redo_label = doc.redo.last().map(|e| format!("Redo {}", e.label)).unwrap_or_else(|| "Redo".into());
                let (can_undo, can_redo) = (!doc.undo.is_empty(), !doc.redo.is_empty());
                if ui.add_enabled(can_undo, egui::Button::new(undo_label)).clicked() {
                    self.doc().undo();
                }
                if ui.add_enabled(can_redo, egui::Button::new(redo_label)).clicked() {
                    self.doc().redo();
                }
                if ui.button("Undo History...").clicked() {
                    self.open_window(Window::Undo(dialogs::misc::UndoState::default()));
                }
            });
            ui.menu_button("View", |ui| {
                if ui.button("Messages").clicked() {
                    self.open_window(Window::Messages);
                }
                if ui.button("Project Reports").clicked() {
                    self.open_window(Window::ProjectReport(reports::ProjectReportState::default()));
                }
                if ui.button("Comparison Report").clicked() {
                    let sel = self.doc().selection.clone();
                    self.open_window(Window::Compare(reports::CompareState::new(sel)));
                }
                ui.separator();
                if ui.button("Storm Distributions...").clicked() {
                    self.open_window(Window::Storms(reports::CurveState::storms()));
                }
                if ui.button("Unit Hydrographs...").clicked() {
                    self.open_window(Window::Storms(reports::CurveState::uhs()));
                }
                if ui.button("IDF Curves...").clicked() {
                    self.open_window(Window::Storms(reports::CurveState::idf()));
                }
                ui.separator();
                self.theme_menu(ui);
            });
            ui.menu_button("Print", |ui| {
                if ui.button("Report (PDF)...").clicked() {
                    let st = dialogs::misc::PrintState::new(&self.doc().project);
                    self.open_window(Window::Print(st));
                    ui.close();
                }
                if ui.button("Diagram (PDF)...").clicked() {
                    let o = wavestorm_core::printing::PrintOptions {
                        diagram: true,
                        node_listing: false,
                        area_listing: false,
                        summaries: false,
                        graphs: false,
                        tables: false,
                        hsg_report: false,
                        date: dialogs::misc::today(),
                        only: Vec::new(),
                        background: None,
                    };
                    self.print_pdf(&o);
                    ui.close();
                }
                if ui.button("Report to Text File...").clicked() {
                    self.export_text();
                    ui.close();
                }
                if ui.button("Hydrographs to CSV...").clicked() {
                    self.export_csv();
                    ui.close();
                }
            });
            ui.menu_button("Settings", |ui| {
                if ui.button("Calculation...").clicked() {
                    let st = dialogs::settings::SettingsState::new(&self.doc().project);
                    self.open_window(Window::Settings(st));
                }
                if ui.button("Units...").clicked() {
                    let st = dialogs::misc::UnitsState::new(&self.doc().project);
                    self.open_window(Window::Units(st));
                }
                if ui.button("Diagram...").clicked() {
                    let st = dialogs::misc::DiagramState::new(&self.doc().project);
                    self.open_window(Window::Diagram(st));
                }
                if ui.button("Land-Use...").clicked() {
                    let st = dialogs::misc::LandUseState::new(&self.doc().project);
                    self.open_window(Window::LandUse(st));
                }
                if ui.button("IDF Curve...").clicked() {
                    let st = dialogs::storm::IdfEditor::new(self.doc());
                    self.open_window(Window::Idf(st));
                }
                if ui
                    .button("Rainfall Event Lookup...")
                    .on_hover_text("Create rainfall events from a NOAA Atlas 14 table")
                    .clicked()
                {
                    let st = dialogs::storm::EventLookup::new(self.doc());
                    self.open_window(Window::EventLookup(st));
                }
                ui.separator();
                if ui.button("General...").clicked() {
                    let st = dialogs::misc::GeneralState { draft: self.prefs.clone() };
                    self.open_window(Window::General(st));
                }
            });
            ui.menu_button("Help", |ui| {
                self.help_top_items(ui);
                ui.separator();
                if ui.button("Contents").clicked() {
                    self.open_window(Window::Help(help::HelpState::topic("start")));
                }
                if ui.button("Mouse and Keyboard").clicked() {
                    self.open_window(Window::Help(help::HelpState::topic("mouse")));
                }
                if ui.button("Calculation Methods").clicked() {
                    self.open_window(Window::Help(help::HelpState::topic("runoff")));
                }
                ui.separator();
                if ui.button("About WAVEStorm").clicked() {
                    self.open_window(Window::About);
                }
            });
        });
    }

    fn close_active(&mut self) {
        if self.docs.is_empty() {
            return;
        }
        self.docs.remove(self.active);
        // Closing the last project leaves nothing open (the start page shows).
        self.active = self.active.min(self.docs.len().saturating_sub(1));
        self.tool = Tool::Select;
        if self.docs.is_empty() {
            self.status = "No project open".into();
        }
    }

    fn create_node(&mut self, t: NodeType) {
        let canvas = self.canvas_rect;
        let c = if canvas.is_finite() {
            diagram::to_world(&self.doc().view, canvas, canvas.center())
        } else {
            pos2(200.0, 200.0)
        };
        self.create_node_at(t, c);
    }

    fn create_node_at(&mut self, t: NodeType, c: Pos2) {
        let doc = self.doc();
        let mut id = 0;
        doc.edit("Node Create", |p| id = p.add_node(t, [c.x as f64, c.y as f64]));
        doc.selection = vec![id];
    }

    fn start_trace(&mut self) {
        self.start_outline(None);
    }

    /// Starts tracing an outline: for a new subcatchment, or to give subcatchment `node` a new one.
    fn start_outline(&mut self, node: Option<NodeId>) {
        let has_scale = self.doc().project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).is_some();
        if let Some(id) = node {
            self.doc().selection = vec![id];
        }
        self.tool = Tool::Trace { points: Vec::new(), node };
        self.status = if has_scale {
            "Click the outline corners; click the first point, double-click or press Enter to close (Backspace undoes a point)".into()
        } else {
            "No calibrated background: areas will use 1 diagram unit = 1 ft. Calibrate the background first for real areas.".into()
        };
    }

    /// Starts the pond estimator: draw the pond's top; its depth and side slope come next.
    fn start_pond(&mut self) {
        let has_scale = self.doc().project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).is_some();
        self.tool = Tool::Pond { points: Vec::new() };
        self.status = if has_scale {
            "Click the corners of the top of the pond; click the first point, double-click or press Enter to close"
                .into()
        } else {
            "No calibrated background: areas will use 1 diagram unit = 1 ft. Calibrate the background first for real areas.".into()
        };
    }

    /// Starts drawing a sub-area inside subcatchment `id`'s outline.
    fn start_subarea(&mut self, id: NodeId) {
        self.doc().selection = vec![id];
        self.tool = Tool::SubArea { node: id, points: Vec::new() };
        let doc = self.doc();
        let soils = doc.project.soils.as_ref().is_some_and(|m| m.visible) && doc.soil_layer.is_some();
        self.status = if soils {
            format!(
                "Click the sub-area's corners inside the outline; click the first point, double-click or press Enter to close. \
                 Soil boundaries: {} (S switches; two points on one boundary follow it)",
                if doc.soil_snap { "snapping" } else { "off" }
            )
        } else {
            "Click the sub-area's corners inside the outline (they snap to nearby corners and edges); click the first point, double-click or press Enter to close".into()
        };
    }

    /// Starts moving / resizing the background.
    fn start_place_underlay(&mut self) {
        self.tool = Tool::PlaceUnderlay;
        self.status = "Drag the background to move it, or a corner to resize it; drawings follow it. Press Enter or Esc when done.".into();
    }

    /// A finished outline for an existing subcatchment: its sub-areas must still fit inside it;
    /// the areas follow the new outline (scaled, or the remainder recomputed).
    fn redraw_outline(&mut self, id: NodeId, points: Vec<Pos2>) {
        let outline: Vec<[f64; 2]> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let doc = self.doc();
        let fpu = wavestorm_core::drawing::feet_per_unit(&doc.project);
        let Some(n) = doc.project.node(id) else { return };
        let mut trial = n.clone();
        trial.outline = Some(outline.clone());
        if let Some(problem) = diagram::drawings_problem(&trial) {
            self.error = Some(format!(
                "{problem} Redraw the outline around all the drawn sub-areas, or delete those that no longer fit."
            ));
            return;
        }
        let old = match (&n.outline, &n.data) {
            (Some(o), _) => wavestorm_core::drawing::polygon_area(o) * fpu * fpu,
            (None, NodeData::Subcat(sc)) => sc.areas.iter().map(|a| a.area).sum(),
            _ => 0.0,
        };
        doc.edit("Draw Outline", |p| {
            if let Some(n) = p.node_mut(id) {
                n.outline = Some(outline.clone());
                if let NodeData::Subcat(sc) = &mut n.data {
                    wavestorm_core::drawing::outline_changed(sc, &outline, old, fpu);
                }
            }
        });
        self.refresh_drafts(id);
        self.status = "Outline updated; the areas follow it".into();
    }

    /// Adds a drawn sub-area to subcatchment `id` (CN 98 to start) and opens the Area tab with
    /// the new row selected and the curve-number lookup open, to pick its cover. A sub-area on
    /// one soil group of the soil map gets that group, so the lookup only needs the cover.
    fn add_subarea(&mut self, id: NodeId, points: Vec<Pos2>) {
        let outline: Vec<[f64; 2]> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let doc = self.doc();
        let fpu = wavestorm_core::drawing::feet_per_unit(&doc.project);
        let soil = wavestorm_core::soils::project_soils(&doc.project)
            .and_then(|s| wavestorm_core::soils::single_group(&outline, &s));
        let mut row = 0;
        doc.edit("Draw Sub-Area", |p| {
            if let Some(n) = p.node_mut(id) {
                let main = n.outline.clone();
                if let NodeData::Subcat(sc) = &mut n.data {
                    let desc = match soil {
                        Some(g) => format!("Drawn sub-area on HSG {} (choose its cover)", g.letter()),
                        None => "Drawn sub-area (choose its cover)".into(),
                    };
                    let mut a = wavestorm_core::cn::SubArea::new(0.0, 98.0, &desc);
                    a.hsg = soil;
                    a.outline = Some(outline.clone());
                    sc.areas.push(a);
                    row = sc.areas.len() - 1;
                    wavestorm_core::drawing::sync_subareas(sc, main.as_deref(), fpu);
                }
            }
        });
        self.refresh_drafts(id);
        self.open_edit(id);
        for w in &mut self.doc().windows {
            if let Window::Edit(e) = w
                && e.node == id
            {
                e.tab = 1;
                e.sel_row = Some(row);
                e.cn_lookup.open = true;
            }
        }
        self.status = match soil {
            Some(g) => format!(
                "Sub-area added on HSG {} soil: pick its ground cover. The remainder row is the outline less the drawn sub-areas.",
                g.letter()
            ),
            None => "Sub-area added: pick its ground cover. The remainder row is the outline less the drawn sub-areas."
                .into(),
        };
    }

    /// Refreshes open edit dialogs of node `id` after its drawings changed on the diagram.
    fn refresh_drafts(&mut self, id: NodeId) {
        let Some(n) = self.doc().project.node(id).cloned() else { return };
        for w in &mut self.doc().windows {
            if let Window::Edit(e) = w
                && e.node == id
            {
                e.draft = n.clone();
            }
        }
    }

    /// Screen position of a diagram point (for tests and automation).
    pub fn world_to_screen(&mut self, w: Pos2) -> Pos2 {
        let canvas = self.canvas_rect;
        diagram::to_screen(&self.doc().view, canvas, w)
    }

    /// Screen tip and back of an outflow's arrowhead (for tests and automation).
    pub fn arrowhead_screen(&mut self, from: NodeId, k: usize) -> Option<(Pos2, Pos2)> {
        let canvas = self.canvas_rect;
        diagram::arrowhead(self.doc(), canvas, from, k)
    }

    fn zoom(&mut self, f: f32) {
        let canvas = self.canvas_rect;
        if canvas.is_finite() {
            diagram::zoom_about(self.doc(), canvas, canvas.center(), f);
        }
    }

    fn zoom_all(&mut self, selected: bool) {
        let canvas = self.canvas_rect;
        if !canvas.is_finite() {
            return;
        }
        let doc = self.doc();
        let sel = doc.selection.clone();
        diagram::fit_view(doc, canvas, if selected && !sel.is_empty() { Some(&sel) } else { None });
    }

    fn print_pdf(&mut self, opts: &wavestorm_core::printing::PrintOptions) {
        let doc = self.doc();
        let mut opts = opts.clone();
        if opts.diagram {
            opts.background = underlay::print_background(&doc.project);
        }
        let bytes = wavestorm_core::printing::report_pdf(&doc.project, &doc.results, &opts);
        let name = format!("{} report.pdf", sanitize(&doc.project.title));
        match self.platform.save(&name, None, &bytes, "pdf") {
            Ok(Some(p)) => self.status = format!("Report saved to {p}"),
            Ok(None) => {}
            Err(e) => self.error = Some(e),
        }
    }

    fn export_text(&mut self) {
        let doc = self.doc();
        let mut lines = vec![doc.project.title.clone(), doc.results.event_heading.clone(), String::new()];
        lines.extend(wavestorm_core::report::node_listing(&doc.project, &doc.results));
        let ids: Vec<NodeId> = doc.project.nodes.iter().map(|n| n.id).collect();
        for id in ids {
            if let Some(n) = doc.project.node(id) {
                if n.node_type() == NodeType::Text {
                    continue;
                }
                lines.push(String::new());
                lines.push("-".repeat(100));
                lines.extend(wavestorm_core::report::node_summary(&doc.project, &doc.results, n));
            }
        }
        let name = format!("{} report.txt", sanitize(&doc.project.title));
        let text = lines.join("\n");
        if let Err(e) = self.platform.save(&name, None, text.as_bytes(), "txt") {
            self.error = Some(e);
        }
    }

    fn export_csv(&mut self) {
        let doc = self.doc();
        let r = &doc.results;
        let mut cols: Vec<(String, Vec<f64>)> = Vec::new();
        for n in &doc.project.nodes {
            if let Some(res) = r.node(n.id)
                && n.node_type() != NodeType::Text
            {
                cols.push((format!("{} Inflow (cfs)", n.label()), res.inflow.q.clone()));
                cols.push((format!("{} Outflow (cfs)", n.label()), res.outflow.q.clone()));
            }
        }
        let mut out = String::from("Time (hours)");
        for (h, _) in &cols {
            out.push(',');
            out.push_str(h);
        }
        out.push('\n');
        for i in 0..r.n {
            out.push_str(&format!("{:.4}", r.t0 + i as f64 * r.dt));
            for (_, v) in &cols {
                out.push_str(&format!(",{:.4}", v.get(i).copied().unwrap_or(0.0)));
            }
            out.push('\n');
        }
        let name = format!("{} hydrographs.csv", sanitize(&doc.project.title));
        if let Err(e) = self.platform.save(&name, None, out.as_bytes(), "csv") {
            self.error = Some(e);
        }
    }

    // ---------------------------------------------------------------- toolbars

    /// Whether a tool command is the current tool (drawn latched).
    fn cmd_active(&self, c: Cmd) -> bool {
        match c {
            Cmd::Select => self.tool == Tool::Select,
            Cmd::Calibrate => matches!(self.tool, Tool::Calibrate { .. }),
            Cmd::Trace => matches!(self.tool, Tool::Trace { .. }),
            Cmd::Pond => matches!(self.tool, Tool::Pond { .. }),
            Cmd::Measure => matches!(self.tool, Tool::Measure { .. }),
            Cmd::TcPath => matches!(self.tool, Tool::TcPath { .. }),
            Cmd::SubArea => matches!(self.tool, Tool::SubArea { .. }),
            Cmd::PlaceUnderlay => self.tool == Tool::PlaceUnderlay,
            _ => false,
        }
    }

    /// The one selected subcatchment, if it has a drawn outline.
    fn selected_outlined(&self) -> Option<NodeId> {
        let doc = self.docs.get(self.active)?;
        self.selected_subcat().filter(|id| doc.project.node(*id).is_some_and(|n| n.outline.is_some()))
    }

    /// The one selected subcatchment, if exactly one is selected.
    fn selected_subcat(&self) -> Option<NodeId> {
        let doc = self.docs.get(self.active)?;
        match doc.selection.as_slice() {
            [id] => doc.project.node(*id).filter(|n| n.node_type() == NodeType::Subcat).map(|n| n.id),
            _ => None,
        }
    }

    /// Whether a command can run now (its button is greyed out otherwise).
    fn cmd_enabled(&self, c: Cmd) -> bool {
        match c {
            Cmd::TcPath => self.selected_subcat().is_some() || self.cmd_active(c),
            Cmd::SubArea => self.selected_outlined().is_some() || self.cmd_active(c),
            Cmd::PlaceUnderlay => self.docs.get(self.active).is_some_and(|d| d.project.diagram.underlay.is_some()),
            _ => true,
        }
    }

    /// Runs a toolbar / dock command.
    fn run(&mut self, c: Cmd) {
        match c {
            Cmd::ZoomIn => self.zoom(1.25),
            Cmd::ZoomOut => self.zoom(0.8),
            Cmd::ZoomAll => self.zoom_all(false),
            Cmd::ZoomSelected | Cmd::Find => self.zoom_all(true),
            Cmd::Delete => self.delete_selection(),
            Cmd::Edit => {
                if let Some(id) = self.doc().selection.first().copied() {
                    self.open_edit(id);
                }
            }
            Cmd::Report => {
                if let Some(id) = self.doc().selection.first().copied() {
                    self.open_report(id);
                }
            }
            Cmd::Compare => {
                let sel = self.doc().selection.clone();
                self.open_window(Window::Compare(reports::CompareState::new(sel)));
            }
            Cmd::ProjectReports => self.open_window(Window::ProjectReport(reports::ProjectReportState::default())),
            Cmd::Print => {
                let st = dialogs::misc::PrintState::new(&self.doc().project);
                self.open_window(Window::Print(st));
            }
            Cmd::PrintDiagram => {
                let o = wavestorm_core::printing::PrintOptions {
                    diagram: true,
                    node_listing: false,
                    area_listing: false,
                    summaries: false,
                    graphs: false,
                    tables: false,
                    hsg_report: false,
                    date: dialogs::misc::today(),
                    only: Vec::new(),
                    background: None,
                };
                self.print_pdf(&o);
            }
            Cmd::Notes => {
                let st = dialogs::misc::NotesState::new(&self.doc().project);
                self.open_window(Window::Notes(st));
            }
            Cmd::Calculation => {
                let st = dialogs::settings::SettingsState::new(&self.doc().project);
                self.open_window(Window::Settings(st));
            }
            Cmd::Help => self.open_window(Window::Help(help::HelpState::topic("start"))),
            Cmd::Select => self.tool = Tool::Select,
            Cmd::Units => {
                let st = dialogs::misc::UnitsState::new(&self.doc().project);
                self.open_window(Window::Units(st));
            }
            Cmd::LandUse => {
                let st = dialogs::misc::LandUseState::new(&self.doc().project);
                self.open_window(Window::LandUse(st));
            }
            Cmd::Diagram => {
                let st = dialogs::misc::DiagramState::new(&self.doc().project);
                self.open_window(Window::Diagram(st));
            }
            Cmd::General => {
                let st = dialogs::misc::GeneralState { draft: self.prefs.clone() };
                self.open_window(Window::General(st));
            }
            Cmd::Idf => {
                let st = dialogs::storm::IdfEditor::new(self.doc());
                self.open_window(Window::Idf(st));
            }
            Cmd::Messages => self.open_window(Window::Messages),
            Cmd::Underlay => self.platform.pick(Purpose::Underlay),
            Cmd::Calibrate => {
                self.tool = Tool::Calibrate { points: Vec::new() };
                self.status = "Click two points a known distance apart on the background".into();
            }
            Cmd::Trace => self.start_trace(),
            Cmd::Pond => self.start_pond(),
            Cmd::Measure => {
                self.tool = Tool::Measure { points: Vec::new() };
                self.status = "Click points along the path; double-click or Enter to finish".into();
            }
            Cmd::TcPath => {
                if let Some(id) = self.selected_subcat() {
                    self.start_tc_path(id);
                }
            }
            Cmd::SubArea => {
                if let Some(id) = self.selected_outlined() {
                    self.start_subarea(id);
                }
            }
            Cmd::PlaceUnderlay => self.start_place_underlay(),
            Cmd::Undo => {
                self.doc().undo();
            }
            Cmd::Redo => {
                self.doc().redo();
            }
        }
    }

    /// A tool button for `c`; runs it when clicked.
    fn cmd_button(&mut self, ui: &mut Ui, c: Cmd) {
        let enabled = self.cmd_enabled(c);
        let tip = if enabled { c.tip() } else { c.disabled_tip() };
        if widgets::tool_button_enabled(ui, tip, self.cmd_active(c), enabled, |p, r, t| {
            icons::draw_glyph(p, c.glyph(), r, t)
        })
        .clicked()
        {
            self.run(c);
        }
    }

    /// The rainfall event selector.
    fn event_combo(&mut self, ui: &mut Ui, width: f32) {
        let doc = self.doc();
        let events: Vec<(usize, String)> =
            doc.project.settings.events.iter().enumerate().map(|(i, e)| (i, e.name.clone())).collect();
        let mut cur = doc.project.settings.current_event;
        if widgets::combo(ui, "event", &mut cur, &events, width) {
            doc.edit("Select Event", |p| p.settings.current_event = cur);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let groups: [&[Cmd]; 5] = [
                &[Cmd::ZoomIn, Cmd::ZoomOut, Cmd::ZoomAll, Cmd::ZoomSelected],
                &[Cmd::Find, Cmd::Delete, Cmd::Edit],
                &[Cmd::Report, Cmd::Compare, Cmd::ProjectReports],
                &[Cmd::Print, Cmd::PrintDiagram],
                &[Cmd::Notes, Cmd::Calculation],
            ];
            for (i, group) in groups.into_iter().enumerate() {
                if i > 0 {
                    separator(ui);
                }
                for c in group {
                    self.cmd_button(ui, *c);
                }
            }
            ui.add_space(6.0);
            self.event_combo(ui, 120.0);
            ui.add_space(6.0);
            self.cmd_button(ui, Cmd::Help);
        });
    }

    fn right_toolbar(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let groups: [&[Cmd]; 3] = [
                &[
                    Cmd::Select,
                    Cmd::Units,
                    Cmd::LandUse,
                    Cmd::Calculation,
                    Cmd::Diagram,
                    Cmd::General,
                    Cmd::Idf,
                    Cmd::Print,
                    Cmd::Messages,
                ],
                &[
                    Cmd::Underlay,
                    Cmd::PlaceUnderlay,
                    Cmd::Calibrate,
                    Cmd::Trace,
                    Cmd::SubArea,
                    Cmd::Pond,
                    Cmd::Measure,
                    Cmd::TcPath,
                ],
                &[Cmd::Undo, Cmd::Redo],
            ];
            for (i, group) in groups.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                for c in group {
                    self.cmd_button(ui, *c);
                }
            }
        });
    }

    fn palette(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = if t.glass { 8.0 } else { 6.0 };
            for nt in [NodeType::Subcat, NodeType::Reach, NodeType::Pond, NodeType::Link, NodeType::Text] {
                let size = if t.glass { vec2(62.0, 60.0) } else { vec2(52.0, 46.0) };
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                let p = ui.painter();
                let caption = match nt {
                    NodeType::Subcat => "Subcat",
                    NodeType::Reach => "Reach",
                    NodeType::Pond => "Pond",
                    NodeType::Link => "Link",
                    NodeType::Text => "Text",
                };
                if t.glass {
                    // A glass tile: the symbol above its caption.
                    let kind = if resp.hovered() { glass::Surface::Hover } else { glass::Surface::Rail };
                    glass::surface(p, rect, 12.0, kind, &t);
                    icons::draw_node(p, nt, rect.center() - vec2(0.0, 7.0), 32.0, "", resp.hovered(), false, &t);
                    p.text(
                        pos2(rect.center().x, rect.max.y - 9.0),
                        Align2::CENTER_CENTER,
                        caption,
                        FontId::proportional(11.0),
                        if resp.hovered() { t.text } else { t.text_dim },
                    );
                } else {
                    if resp.hovered() {
                        widgets::bevel(p, rect, true, &t);
                    }
                    icons::draw_node(p, nt, rect.center(), 44.0, "", false, false, &t);
                    p.text(
                        rect.center() + vec2(0.0, if nt == NodeType::Pond { 6.0 } else { 0.0 }),
                        Align2::CENTER_CENTER,
                        caption,
                        FontId::proportional(11.0),
                        t.node_text,
                    );
                }
                if resp.drag_started() {
                    self.palette_drag = Some(nt);
                }
                if resp.clicked() {
                    self.create_node(nt);
                }
                let hint = format!("Drag onto the diagram to create a {}", nt.label().to_lowercase());
                if resp.hovered() {
                    widgets::set_status_hint(ui.ctx(), &hint);
                }
                resp.on_hover_text(hint);
            }
        });
        if let (Some(nt), Some(pos)) = (self.palette_drag, ui.ctx().pointer_hover_pos()) {
            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("palette-drag"));
            let p = ui.ctx().layer_painter(layer);
            let d = (self.doc().project.diagram.symbol_size as f32 * self.doc().view.zoom).clamp(20.0, 120.0);
            icons::draw_node(&p, nt, pos, d, "", false, false, &t);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let doc = self.doc();
        let count = doc.project.nodes.iter().filter(|n| n.node_type() != NodeType::Text).count();
        let world = self.interaction.hover_world;
        let doc = &self.docs[self.active.min(self.docs.len() - 1)];
        let scale = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit);
        let (x, y) = match (world, scale) {
            (Some(w), Some(s)) => (format!("X={:.1}'", w.x as f64 * s), format!("Y={:.1}'", w.y as f64 * s)),
            (Some(w), None) => (format!("X={:.2}", w.x / 100.0), format!("Y={:.2}", w.y / 100.0)),
            _ => (String::new(), String::new()),
        };
        let errors =
            doc.results.messages.iter().filter(|m| m.severity >= wavestorm_core::calc::Severity::Warning).count();
        let tool = self.tool.name();
        ui.horizontal(|ui| {
            let cell = |ui: &mut Ui, text: &str, w: f32| {
                let (r, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
                widgets::bevel(ui.painter(), r, false, &t);
                ui.painter().with_clip_rect(r.shrink(2.0)).text(
                    r.left_center() + vec2(4.0, 0.0),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(12.0),
                    t.text,
                );
            };
            let w = ui.available_width() - 2.0 * 96.0 - 150.0 - 120.0 - 16.0;
            // A hovered toolbar or palette button describes itself here.
            let hint = widgets::take_status_hint(ui.ctx());
            cell(ui, hint.as_deref().unwrap_or(&self.status), w.max(100.0));
            cell(ui, tool, 120.0);
            cell(ui, &format!("{count} nodes, {errors} warnings"), 150.0);
            cell(ui, &x, 96.0);
            cell(ui, &y, 96.0);
        });
    }

    fn project_tabs(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut switch = None;
            if t.glass {
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            for (i, d) in self.docs.iter().enumerate() {
                let mark = if !d.dirty {
                    ""
                } else if t.glass {
                    " •"
                } else {
                    " *"
                };
                let label = format!("{}{mark}", d.title());
                let w = ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), FontId::proportional(12.5), t.text).size().x)
                    + if t.glass { 24.0 } else { 18.0 };
                let (r, resp) = ui.allocate_exact_size(vec2(w, if t.glass { 28.0 } else { 20.0 }), Sense::click());
                let p = ui.painter();
                let active = i == self.active;
                if t.glass {
                    widgets::pill_tab(p, r, active, resp.hovered(), &label, FontId::proportional(12.5), &t);
                } else {
                    p.rect_filled(r, 0.0, if active { t.face } else { t.face.gamma_multiply(0.94) });
                    widgets::bevel(p, r, !active, &t);
                    p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.5), t.text);
                }
                if resp.clicked() {
                    switch = Some(i);
                }
            }
            if let Some(i) = switch {
                self.active = i;
            }
        });
    }

    // ---------------------------------------------------------------- canvas actions

    fn canvas_actions(&mut self, actions: Vec<CanvasAction>, ctx: &egui::Context) {
        for a in actions {
            match a {
                CanvasAction::OpenReport(id) => {
                    let described =
                        self.doc().results.node(id).is_some_and(|r| r.inflow.has_flow() || r.outflow.has_flow());
                    if described { self.open_report(id) } else { self.open_edit(id) }
                }
                CanvasAction::OpenEdit(id) => self.open_edit(id),
                CanvasAction::Delete => self.delete_selection(),
                CanvasAction::ContextNode(id) => self.open_context(ctx, Some(id)),
                CanvasAction::ContextCanvas => self.open_context(ctx, None),
                CanvasAction::Calibrated(a, b) => {
                    let doc = self.doc();
                    doc.windows.push(Window::Calibrate(dialogs::misc::CalibrateState::distance(a, b)));
                }
                CanvasAction::Georef(a, b) => {
                    let st = dialogs::site::GeorefState::new(self.doc(), a, b);
                    self.open_window(Window::Georef(st));
                }
                CanvasAction::AoiTraced(points) => {
                    let aoi: Vec<[f64; 2]> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
                    if !self.doc().windows.iter().any(|w| matches!(w, Window::Soils(_))) {
                        let st = dialogs::site::SoilsState::new(self.doc());
                        self.open_window(Window::Soils(st));
                    }
                    for w in &mut self.doc().windows {
                        if let Window::Soils(s) = w {
                            s.aoi = Some(aoi.clone());
                            s.message = "Area of interest drawn: Get Soils asks for its soils.".into();
                        }
                    }
                }
                CanvasAction::Traced(None, points) => self.finish_trace(points),
                CanvasAction::Traced(Some(id), points) => self.redraw_outline(id, points),
                CanvasAction::PondTraced(points) => {
                    let st = dialogs::misc::PondEstimateState::new(&points, &self.doc().project);
                    self.open_window(Window::PondEstimate(st));
                }
                CanvasAction::SubArea(id, points) => self.add_subarea(id, points),
                CanvasAction::ShapeEdited(id) => {
                    self.refresh_drafts(id);
                    self.status = "Drawing updated; areas and Tc lengths follow it".into();
                }
                CanvasAction::Message(m) => self.status = m,
                CanvasAction::Measured(points) => {
                    let len = diagram::polyline_length(&points) as f64;
                    let doc = self.doc();
                    let fpu = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).unwrap_or(1.0);
                    let u = doc.project.units;
                    self.status = format!("Measured length = {}", u.fmt_len(len * fpu));
                }
                CanvasAction::TcPath(id, points) => self.finish_tc_path(id, points),
                CanvasAction::Convert(id, t) => self.convert(id, t),
                CanvasAction::ClearOutflows(id) => self.doc().edit("Node Reroute", |p| {
                    if let Some(n) = p.node_mut(id) {
                        n.outflows = [None; 3];
                    }
                }),
            }
        }
    }

    fn finish_trace(&mut self, points: Vec<Pos2>) {
        let doc = self.doc();
        let fpu = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).unwrap_or(1.0);
        let area_sf = diagram::polygon_area(&points) as f64 * fpu * fpu;
        let c = diagram::polygon_centroid(&points);
        let outline: Vec<[f64; 2]> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let mut id = 0;
        doc.edit("Trace Subcatchment", |p| {
            id = p.add_node(NodeType::Subcat, [c.x as f64, c.y as f64]);
            if let Some(n) = p.node_mut(id) {
                n.outline = Some(outline.clone());
                if let NodeData::Subcat(sc) = &mut n.data {
                    sc.areas.push(wavestorm_core::cn::SubArea::new(area_sf, 61.0, "Open Space, Good, HSG B"));
                }
            }
        });
        doc.selection = vec![id];
        let u = doc.project.units;
        self.status = format!(
            "Created subcatchment with area {} (traced). Edit it to set ground cover and Tc.",
            u.fmt_area(area_sf)
        );
        self.open_edit(id);
    }

    fn convert(&mut self, id: NodeId, t: NodeType) {
        self.doc().edit("Node Convert", |p| {
            let number = p.next_number(t);
            if let Some(n) = p.node_mut(id) {
                n.data = NodeData::empty(t);
                n.number = number;
                // Outflows the new type does not have are cleared.
                n.outflows.iter_mut().skip(t.outflow_count()).for_each(|o| *o = None);
            }
        });
        self.doc().windows.retain(|w| w.node() != Some(id));
    }

    /// Opens the diagram's right-click menu at the pointer: for node `node`, or for empty space.
    fn open_context(&mut self, ctx: &egui::Context, node: Option<NodeId>) {
        if let (Some(screen), Some(world)) = (ctx.pointer_hover_pos(), self.interaction.hover_world) {
            self.context = Some(ContextMenu { node, screen, world });
        }
    }

    fn context_menu(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.context else { return };
        let node = match menu.node {
            Some(id) => match self.doc().project.node(id).cloned() {
                Some(n) => Some(n),
                None => {
                    self.context = None;
                    return;
                }
            },
            None => None,
        };
        let t = Tokens::get(ctx);
        let mut close = false;
        let resp = egui::Area::new(egui::Id::new("diagram-context"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.screen)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(t.face).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    close = match &node {
                        Some(n) => self.node_menu_items(ui, n, menu.world, ctx),
                        None => self.canvas_menu_items(ui, menu.world),
                    };
                });
            });
        // A press in a submenu (another foreground layer) is not outside the menu.
        let in_popup = |p: Pos2| ctx.layer_id_at(p).is_some_and(|l| l.order == egui::Order::Foreground);
        let clicked_elsewhere = ctx.input(|i| i.pointer.any_pressed())
            && !resp.response.contains_pointer()
            && !ctx.pointer_interact_pos().is_some_and(in_popup);
        if close || clicked_elsewhere || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.context = None;
        }
    }

    /// Paste, with the number of copied nodes in its hover text.
    fn paste_item(&mut self, ui: &mut Ui, at: Pos2) -> bool {
        let n = self.clipboard.len();
        let tip =
            if n == 0 { "Copy nodes first (Ctrl+C)".to_string() } else { format!("Paste {n} copied node(s) here") };
        let clicked = ui.add_enabled(n > 0, shortcut_button("Paste", "Ctrl+V")).on_hover_text(tip).clicked();
        if clicked {
            self.paste(Some(at), None);
        }
        clicked
    }

    /// The right-click menu on empty diagram space at diagram point `at`; true when an item ran.
    fn canvas_menu_items(&mut self, ui: &mut Ui, at: Pos2) -> bool {
        let mut close = false;
        close |= self.paste_item(ui, at);
        ui.menu_button("Create Here", |ui| {
            for t in [NodeType::Subcat, NodeType::Reach, NodeType::Pond, NodeType::Link, NodeType::Text] {
                if ui.button(t.label()).clicked() {
                    self.create_node_at(t, at);
                    close = true;
                }
            }
        });
        ui.separator();
        let doc = self.doc();
        let (has_nodes, has_sel) = (!doc.project.nodes.is_empty(), !doc.selection.is_empty());
        if ui.add_enabled(has_nodes, shortcut_button("Select All", "Ctrl+A")).clicked() {
            let doc = self.doc();
            doc.selection = doc.project.nodes.iter().map(|n| n.id).collect();
            close = true;
        }
        if ui.add_enabled(has_sel, egui::Button::new("Select None")).clicked() {
            self.doc().selection.clear();
            close = true;
        }
        if ui.add_enabled(has_nodes, egui::Button::new("Zoom All")).clicked() {
            self.zoom_all(false);
            close = true;
        }
        ui.separator();
        let doc = self.doc();
        let undo_label = doc.undo.last().map(|e| format!("Undo {}", e.label)).unwrap_or_else(|| "Undo".into());
        let redo_label = doc.redo.last().map(|e| format!("Redo {}", e.label)).unwrap_or_else(|| "Redo".into());
        let (can_undo, can_redo) = (!doc.undo.is_empty(), !doc.redo.is_empty());
        if ui.add_enabled(can_undo, shortcut_button(&undo_label, "Ctrl+Z")).clicked() {
            self.doc().undo();
            close = true;
        }
        if ui.add_enabled(can_redo, shortcut_button(&redo_label, "Ctrl+Y")).clicked() {
            self.doc().redo();
            close = true;
        }
        ui.separator();
        if ui.button("Diagram Settings...").clicked() {
            let st = dialogs::misc::DiagramState::new(&self.doc().project);
            self.open_window(Window::Diagram(st));
            close = true;
        }
        close
    }

    /// The right-click menu on node `n` (clicked at diagram point `at`); true when an item ran.
    fn node_menu_items(&mut self, ui: &mut Ui, n: &Node, at: Pos2, ctx: &egui::Context) -> bool {
        let id = n.id;
        let mut close = false;
        ui.label(egui::RichText::new(n.title()).strong());
        ui.separator();
        if ui.button("Edit...").clicked() {
            self.open_edit(id);
            close = true;
        }
        if ui.button("Report...").clicked() {
            self.open_report(id);
            close = true;
        }
        ui.separator();
        if ui.add(shortcut_button("Cut", "Ctrl+X")).clicked() {
            self.cut_selection();
            close = true;
        }
        if ui.add(shortcut_button("Copy", "Ctrl+C")).clicked() {
            self.copy_selection();
            close = true;
        }
        close |= self.paste_item(ui, at);
        if ui.add(shortcut_button("Delete", "Del")).clicked() {
            self.delete_selection();
            close = true;
        }
        ui.separator();
        if ui.button("Remove Outflow Routing").clicked() {
            self.canvas_actions(vec![CanvasAction::ClearOutflows(id)], ctx);
            close = true;
        }
        if matches!(n.node_type(), NodeType::Reach | NodeType::Pond | NodeType::Link) {
            ui.menu_button("Convert to", |ui| {
                for to in [NodeType::Reach, NodeType::Pond, NodeType::Link] {
                    if to != n.node_type() && ui.button(to.label()).clicked() {
                        self.convert(id, to);
                        close = true;
                    }
                }
            });
        }
        if n.node_type() == NodeType::Subcat {
            let has = n.outline.is_some();
            if ui
                .button(if has { "Redraw Outline" } else { "Draw Outline" })
                .on_hover_text("Trace this subcatchment's outline on the diagram; its areas follow it")
                .clicked()
            {
                self.start_outline(Some(id));
                close = true;
            }
            if has
                && ui
                    .button("Draw Sub-Area")
                    .on_hover_text(
                        "Draw an area of different cover inside the outline; the rest of the outline is the remainder",
                    )
                    .clicked()
            {
                self.start_subarea(id);
                close = true;
            }
            if has && ui.button("Update Area from Outline").clicked() {
                self.area_from_outline(id);
                close = true;
            }
        }
        if n.node_type() == NodeType::Subcat
            && ui
                .button("Draw Tc Flow Path")
                .on_hover_text("Measure the Tc segment lengths from a path drawn on the diagram")
                .clicked()
        {
            self.start_tc_path(id);
            close = true;
        }
        close
    }

    fn area_from_outline(&mut self, id: NodeId) {
        let doc = self.doc();
        let fpu = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).unwrap_or(1.0);
        doc.edit("Area from Outline", |p| {
            if let Some(n) = p.node_mut(id) {
                let Some(o) = n.outline.clone() else { return };
                if let NodeData::Subcat(sc) = &mut n.data {
                    // The rows' total becomes the outline's area (scaled in proportion), or a
                    // drawn subcatchment recomputes its remainder.
                    let current: f64 = sc.areas.iter().map(|a| a.area).sum();
                    wavestorm_core::drawing::outline_changed(sc, &o, current, fpu);
                }
            }
        });
        self.refresh_drafts(id);
    }

    fn window_actions(&mut self, actions: Vec<WindowAction>, ctx: &egui::Context) {
        for a in actions {
            match a {
                WindowAction::OpenReport(id) => self.open_report(id),
                WindowAction::OpenEdit(id) => self.open_edit(id),
                WindowAction::OpenWindow(w) => self.open_window(w),
                WindowAction::PickCsvForLink(id) => {
                    self.doc().selection = vec![id];
                    self.platform.pick(Purpose::LinkCsv);
                }
                WindowAction::Status(s) => self.status = s,
                WindowAction::Help(topic) => self.open_window(Window::Help(help::HelpState::topic(topic))),
                WindowAction::PrintPdf(o) => self.print_pdf(&o),
                WindowAction::SetPrefs(p) => self.set_prefs(p),
                WindowAction::PickFile(purpose) => self.platform.pick(purpose),
                WindowAction::SaveFile { name, bytes, ext } => match self.platform.save(&name, None, &bytes, ext) {
                    Ok(Some(path)) => self.status = format!("Saved {path}"),
                    Ok(None) => {}
                    Err(e) => self.error = Some(e),
                },
                WindowAction::SetEvents { events, replace } => self.set_events(events, replace),
                WindowAction::DrawTcPath(id) => self.start_tc_path(id),
                WindowAction::DrawOutline(id) => self.start_outline(Some(id)),
                WindowAction::DrawSubArea(id) => self.start_subarea(id),
                WindowAction::PlaceUnderlay => self.start_place_underlay(),
                WindowAction::Fetch(f) => self.fetch(ctx, f),
                WindowAction::DrawAoi => self.start_aoi(),
                WindowAction::RefreshDrafts => {
                    let ids: Vec<NodeId> = self.doc().project.nodes.iter().map(|n| n.id).collect();
                    for id in ids {
                        self.refresh_drafts(id);
                    }
                }
            }
        }
    }

    /// Starts drawing the soil survey's area of interest.
    fn start_aoi(&mut self) {
        self.tool = Tool::Aoi { points: Vec::new() };
        self.status = "Click the corners of the area of interest (around the whole site); click the first point, double-click or press Enter to close".into();
    }

    /// Starts the two-point georeference: pick two points whose latitude and longitude are known.
    fn start_georef(&mut self) {
        self.tool = Tool::Georef { points: Vec::new() };
        self.status =
            "Click two points on the background whose latitude and longitude you know (far apart is best)".into();
    }

    fn open_soils(&mut self) {
        let st = dialogs::site::SoilsState::new(self.doc());
        self.open_window(Window::Soils(st));
    }

    fn open_locate(&mut self) {
        let st = dialogs::site::LocateState::new(self.doc());
        self.open_window(Window::Locate(st));
    }

    /// Starts drawing subcatchment `id`'s Tc flow path on the diagram.
    fn start_tc_path(&mut self, id: NodeId) {
        self.doc().selection = vec![id];
        self.tool = Tool::TcPath { node: id, points: Vec::new() };
        let calibrated = self.doc().project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit).is_some();
        self.status = if calibrated {
            "Click along the Tc flow path from its most distant point to the outlet; double-click or Enter to finish (Backspace undoes a point, Esc cancels)".into()
        } else {
            "No calibrated background: lengths will use 1 diagram unit = 1 ft. Click the flow path; double-click or Enter to finish.".into()
        };
    }

    /// A finished Tc flow path: opens (or returns to) the subcatchment's edit dialog on the Tc
    /// tab with the path ready to divide into segments.
    fn finish_tc_path(&mut self, id: NodeId, points: Vec<Pos2>) {
        let points: Vec<[f64; 2]> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let fpu = self.doc().project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit);
        let surface = terrain::Surface::new(&self.doc().project);
        if !self.doc().windows.iter().any(|w| matches!(w, Window::Edit(e) if e.node == id)) {
            self.open_edit(id);
        }
        for w in &mut self.doc().windows {
            if let Window::Edit(e) = w
                && e.node == id
            {
                e.tab = 2;
                // A newly drawn path starts from fresh flow types.
                e.tc_path = Some(dialogs::node::TcPathState::new(points.clone(), fpu, &[], surface.clone()));
            }
        }
        self.status = "Choose the flow type of each leg of the path, then OK".into();
    }

    fn error_dialog(&mut self, ctx: &egui::Context) {
        let Some(msg) = self.error.clone() else { return };
        let mut open = true;
        crate::frame::Win::new("WAVEStorm")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(&msg);
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    if widgets::button(ui, "OK", 80.0).clicked() {
                        open = false;
                    }
                });
            });
        if !open {
            self.error = None;
        }
    }

    /// Draws the diagram into `inner` with scrollbars in `vbar`/`hbar`; `full` is the area
    /// windows are kept inside.
    fn canvas(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        full: Rect,
        inner: Rect,
        vbar: Rect,
        hbar: Rect,
    ) -> Vec<CanvasAction> {
        let mut actions = Vec::new();
        self.canvas_rect = inner;
        frame::set_canvas(ctx, full);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let idx = self.active.min(self.docs.len().saturating_sub(1));
        if let Some(doc) = self.docs.get_mut(idx) {
            actions = diagram::show(&mut child, doc, &mut self.tool, &mut self.interaction, &mut self.palette_drag);
            diagram::scrollbars(ui, doc, inner, vbar, hbar);
        }
        if self.palette_drag.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.palette_drag = None;
        }
        actions
    }

    /// The classic layout: menu bar, toolbar, node palette, settings column, diagram with
    /// classic scrollbars, project tabs and a bevelled status bar.
    fn classic_chrome(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &Tokens) -> Vec<CanvasAction> {
        egui::Panel::top("menu")
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(2, 1)))
            .show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar")
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(4, 3)))
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(2, 2)))
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::bottom("tabs")
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin { left: 64, right: 2, top: 0, bottom: 2 }))
            .show(ui, |ui| self.project_tabs(ui));
        egui::Panel::left("palette")
            .exact_size(64.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(4, 6)))
            .show(ui, |ui| column_scroll(ui, "palette", |ui| self.palette(ui)));
        egui::Panel::right("settings-bar")
            .exact_size(34.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(4, 6)))
            .show(ui, |ui| column_scroll(ui, "settings-bar", |ui| self.right_toolbar(ui)));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::same(2)))
            .show(ui, |ui| {
                let outer = ui.available_rect_before_wrap();
                widgets::bevel(ui.painter(), outer, false, t);
                let full = outer.shrink(2.0);
                let sb = 16.0;
                let inner = Rect::from_min_max(full.min, pos2(full.max.x - sb, full.max.y - sb));
                let vbar = Rect::from_min_max(pos2(inner.max.x, full.min.y), pos2(full.max.x, inner.max.y));
                let hbar = Rect::from_min_max(pos2(full.min.x, inner.max.y), pos2(inner.max.x, full.max.y));
                ui.painter().rect_filled(Rect::from_min_max(inner.max, full.max), 0.0, t.face);
                self.canvas(ui, ctx, full, inner, vbar, hbar)
            })
            .inner
    }

    /// The glass layout (modernised, glass theme only). Rounded glass islands float over an
    /// aurora backdrop: a header (logo, menus, project tabs, event, undo/redo, help), the node
    /// palette as glass tiles on the left, the settings column on the right, and the diagram
    /// between them with a floating tool dock at its bottom edge (the canvas-first pattern that
    /// docks panels and floats only the tool bar). The status line is plain text with a
    /// clickable messages chip.
    fn glass_chrome(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &Tokens) -> Vec<CanvasAction> {
        glass::backdrop(&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect(), t);
        let island = |l: i8, r: i8, top: i8, b: i8| {
            egui::Frame::NONE.inner_margin(egui::Margin { left: l, right: r, top, bottom: b })
        };
        egui::Panel::top("glass-header").exact_size(56.0).frame(island(8, 8, 8, 4)).show(ui, |ui| {
            let rect = ui.max_rect();
            glass::surface(ui.painter(), rect, 16.0, glass::Surface::Rail, t);
            theme::decor::panel(ui.painter(), rect);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(12.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            self.glass_header(&mut child);
        });
        egui::Panel::bottom("glass-status")
            .exact_size(26.0)
            .frame(island(16, 16, 0, 4))
            .show(ui, |ui| self.glass_status(ui));
        egui::Panel::left("glass-palette").exact_size(86.0).resizable(false).frame(island(8, 4, 4, 4)).show(ui, |ui| {
            let rect = ui.max_rect();
            glass::surface(ui.painter(), rect, 16.0, glass::Surface::Rail, t);
            theme::decor::panel(ui.painter(), rect);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(0.0, 10.0))));
            child.vertical_centered(|ui| ui.label(egui::RichText::new("NODES").size(10.0).color(t.text_dim)));
            child.add_space(2.0);
            column_scroll(&mut child, "glass-palette", |ui| self.palette(ui));
        });
        egui::Panel::right("glass-settings").exact_size(58.0).resizable(false).frame(island(4, 8, 4, 4)).show(
            ui,
            |ui| {
                let rect = ui.max_rect();
                glass::surface(ui.painter(), rect, 16.0, glass::Surface::Rail, t);
                theme::decor::panel(ui.painter(), rect);
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(vec2(0.0, 10.0)))
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                child.spacing_mut().item_spacing.y = 4.0;
                column_scroll(&mut child, "glass-settings", |ui| {
                    ui.vertical_centered(|ui| {
                        for c in [Cmd::Units, Cmd::LandUse, Cmd::Calculation, Cmd::Diagram, Cmd::General, Cmd::Idf] {
                            self.cmd_button(ui, c);
                        }
                        let y = ui.cursor().min.y + 6.0;
                        glass::groove(ui.painter(), pos2(rect.min.x + 10.0, y), pos2(rect.max.x - 10.0, y), t);
                        ui.add_space(12.0);
                        for c in [Cmd::Notes, Cmd::Messages, Cmd::Print] {
                            self.cmd_button(ui, c);
                        }
                    });
                });
            },
        );
        egui::CentralPanel::default()
            .frame(island(4, 4, 4, 4))
            .show(ui, |ui| {
                let full = ui.available_rect_before_wrap();
                let sb = 8.0;
                let vbar = Rect::from_min_max(
                    pos2(full.max.x - sb - 3.0, full.min.y + 14.0),
                    pos2(full.max.x - 3.0, full.max.y - sb - 6.0),
                );
                let hbar = Rect::from_min_max(
                    pos2(full.min.x + 14.0, full.max.y - sb - 3.0),
                    pos2(full.max.x - sb - 6.0, full.max.y - 3.0),
                );
                let actions = self.canvas(ui, ctx, full, full, vbar, hbar);
                // The diagram is a recess in the glass: inner shadow, lit lip, iridescent rim.
                glass::recess(ui.painter(), full, 16.0, t);
                ui.painter().add(egui::Shape::Path(egui::epaint::PathShape::closed_line(
                    glass::rounded(full.expand(1.0), 17.0),
                    glass::iris_stroke(&t.glass_iris, 1.0, 0.3),
                )));
                self.glass_dock(ui, full);
                actions
            })
            .inner
    }

    /// The glass header: logo, menus, project tabs; event, undo/redo and help on the right.
    fn glass_header(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let full = ui.max_rect();
        // The menu bar takes all the width it is given, so give it just its buttons' width.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let pad = 4.0 + ui.spacing().item_spacing.x;
        let menus_w: f32 = ["Project", "Diagram", "Node", "View", "Print", "Settings", "Help"]
            .iter()
            .map(|s| ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), t.text).size().x) + pad)
            .sum();
        let logo = logo::texture(ui.ctx(), t.is_dark());
        let logo_w = logo.as_ref().map(|tex| 40.0 * tex.size_vec2().x / tex.size_vec2().y.max(1.0) + 6.0);
        // What gives way as the window narrows, in order: the "Event" caption, the logo, the
        // event box's width. The menus and buttons always keep their room; the project tabs
        // take what is left, scrolling sideways when they need more.
        let buttons_w = 3.0 * 34.0 + 8.0;
        let roomy = |extra: f32| full.width() >= menus_w + 14.0 + buttons_w + extra + 160.0;
        let show_caption = roomy(140.0 + 44.0 + logo_w.unwrap_or(0.0));
        let show_logo = logo_w.is_some_and(|w| roomy(140.0 + w));
        // At the narrowest the Help button goes (Help is also a menu) and the event box takes
        // what is left beside a "Projects" menu (about 90 px).
        let show_help = full.width() >= menus_w + 14.0 + buttons_w + 8.0 + 104.0 + 90.0;
        let combo_w = if roomy(140.0) {
            140.0
        } else if show_help {
            104.0
        } else {
            (full.width() - menus_w - 14.0 - (buttons_w - 34.0) - 8.0 - 90.0).clamp(72.0, 104.0)
        };

        // Right cluster first, so it always has its room.
        let mut right = ui
            .new_child(egui::UiBuilder::new().max_rect(full).layout(egui::Layout::right_to_left(egui::Align::Center)));
        right.spacing_mut().item_spacing.x = 4.0;
        if show_help {
            self.cmd_button(&mut right, Cmd::Help);
        }
        self.cmd_button(&mut right, Cmd::Redo);
        self.cmd_button(&mut right, Cmd::Undo);
        right.add_space(8.0);
        self.event_combo(&mut right, combo_w);
        if show_caption {
            right.label(egui::RichText::new("Event").size(12.0).color(t.text_dim));
        }
        let right_w = right.min_rect().width();

        let left_rect = Rect::from_min_max(full.min, pos2((full.max.x - right_w - 8.0).max(full.min.x), full.max.y));
        let mut left = ui.new_child(
            egui::UiBuilder::new().max_rect(left_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if let (true, Some(tex)) = (show_logo, &logo) {
            let size = tex.size_vec2();
            left.add(egui::Image::new(tex).fit_to_exact_size(vec2(40.0 * size.x / size.y.max(1.0), 40.0)));
            left.add_space(6.0);
        }
        let (r, _) = left.allocate_exact_size(vec2(menus_w, 28.0), Sense::hover());
        let mut menus =
            left.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        self.menu_bar(&mut menus);
        let (r, _) = left.allocate_exact_size(vec2(14.0, 28.0), Sense::hover());
        glass::groove(left.painter(), pos2(r.center().x, r.min.y + 4.0), pos2(r.center().x, r.max.y - 4.0), &t);
        // The tabs as `project_tabs` lays them out (label at 12.5 pt + 24 px, 4 px apart).
        let tab_font = FontId::proportional(12.5);
        let needed: f32 = self
            .docs
            .iter()
            .map(|d| {
                let label = format!("{}{}", d.title(), if d.dirty { " •" } else { "" });
                left.fonts_mut(|f| f.layout_no_wrap(label, tab_font.clone(), t.text).size().x) + 28.0
            })
            .sum();
        if needed <= left.available_width() {
            self.project_tabs(&mut left);
        } else {
            // Too narrow for tabs: the open projects in a menu.
            left.menu_button("Projects", |ui| {
                let mut switch = None;
                for (i, d) in self.docs.iter().enumerate() {
                    let mark = if d.dirty { " •" } else { "" };
                    if ui.selectable_label(i == self.active, format!("{}{mark}", d.title())).clicked() {
                        switch = Some(i);
                    }
                }
                if let Some(i) = switch {
                    self.active = i;
                    ui.close();
                }
            });
        }
    }

    /// The floating tool dock centred on the bottom edge of the diagram.
    fn glass_dock(&mut self, ui: &mut Ui, canvas: Rect) {
        let t = Tokens::get(ui.ctx());
        let groups: [&[Cmd]; 4] = [
            &[
                Cmd::Select,
                Cmd::Trace,
                Cmd::SubArea,
                Cmd::Pond,
                Cmd::Measure,
                Cmd::TcPath,
                Cmd::Calibrate,
                Cmd::Underlay,
                Cmd::PlaceUnderlay,
            ],
            &[Cmd::ZoomOut, Cmd::ZoomIn, Cmd::ZoomAll, Cmd::ZoomSelected],
            &[Cmd::Edit, Cmd::Delete],
            &[Cmd::Report, Cmd::Compare, Cmd::ProjectReports, Cmd::PrintDiagram],
        ];
        let zoom_w = 46.0;
        let (sep_w, row_h) = (15.0, 36.0);
        let group_w = |g: &[Cmd]| g.len() as f32 * 34.0 + if g.contains(&Cmd::ZoomIn) { zoom_w + 4.0 } else { 0.0 };
        // Groups go on one row while they fit across the diagram, then wrap onto more rows.
        let max_w = (canvas.width() - 24.0 - 16.0).max(34.0);
        let mut rows: Vec<Vec<&[Cmd]>> = vec![Vec::new()];
        let mut row_w = 0.0;
        for g in groups {
            let add = group_w(g) + if row_w > 0.0 { sep_w } else { 0.0 };
            if row_w > 0.0 && row_w + add > max_w {
                rows.push(Vec::new());
                row_w = 0.0;
            }
            row_w += group_w(g) + if row_w > 0.0 { sep_w } else { 0.0 };
            if let Some(r) = rows.last_mut() {
                r.push(g);
            }
        }
        let row_width = |r: &[&[Cmd]]| r.iter().map(|g| group_w(g)).sum::<f32>() + sep_w * (r.len().max(1) - 1) as f32;
        let width = rows.iter().map(|r| row_width(r)).fold(0.0, f32::max) + 16.0;
        let height = rows.len() as f32 * row_h + 8.0;
        let rect = Rect::from_min_size(
            pos2(canvas.center().x - width / 2.0, canvas.max.y - 12.0 - height),
            vec2(width.min(canvas.width() - 24.0), height),
        );
        glass::surface(ui.painter(), rect, 18.0, glass::Surface::Float, &t);
        theme::decor::panel(ui.painter(), rect);
        for (k, row) in rows.into_iter().enumerate() {
            let w = row_width(&row);
            let row_rect = Rect::from_min_size(
                pos2(rect.center().x - w / 2.0, rect.min.y + 4.0 + k as f32 * row_h),
                vec2(w + 4.0, row_h),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new().max_rect(row_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 4.0;
            self.dock_row(&mut child, &row, zoom_w, &t);
        }
    }

    /// One row of the glass dock: its groups of buttons with grooves between them.
    fn dock_row(&mut self, child: &mut Ui, groups: &[&[Cmd]], zoom_w: f32, t: &Tokens) {
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                let (r, _) = child.allocate_exact_size(vec2(11.0, 26.0), Sense::hover());
                glass::groove(child.painter(), pos2(r.center().x, r.min.y), pos2(r.center().x, r.max.y), t);
            }
            for c in group.iter() {
                self.cmd_button(child, *c);
                if *c == Cmd::ZoomIn {
                    let zoom = self.doc().view.zoom;
                    let (r, resp) = child.allocate_exact_size(vec2(zoom_w, 24.0), Sense::click());
                    glass::well(child.painter(), r, 8.0, if resp.hovered() { t.light } else { t.field }, t);
                    child.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{:.0}%", zoom * 100.0),
                        FontId::proportional(12.0),
                        t.text_dim,
                    );
                    if resp.on_hover_text("Zoom to 100%").clicked() {
                        let factor = 1.0 / zoom.max(1e-3);
                        self.zoom(factor);
                    }
                }
            }
        }
    }

    /// The glass status line: the current status or hint, then the tool, node count, messages
    /// chip (opens Messages) and pointer coordinates.
    fn glass_status(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let doc = self.doc();
        let count = doc.project.nodes.iter().filter(|n| n.node_type() != NodeType::Text).count();
        let (warnings, errors) = doc.results.messages.iter().fold((0, 0), |(w, e), m| match m.severity {
            wavestorm_core::calc::Severity::Warning => (w + 1, e),
            s if s >= wavestorm_core::calc::Severity::Error => (w, e + 1),
            _ => (w, e),
        });
        let scale = doc.project.diagram.underlay.as_ref().and_then(|u| u.feet_per_unit);
        let coords = match (self.interaction.hover_world, scale) {
            (Some(w), Some(s)) => format!("X {:.1}'   Y {:.1}'", w.x as f64 * s, w.y as f64 * s),
            (Some(w), None) => format!("X {:.2}   Y {:.2}", w.x / 100.0, w.y / 100.0),
            _ => String::new(),
        };
        let hint = widgets::take_status_hint(ui.ctx());
        let status = hint.unwrap_or_else(|| self.status.clone());
        let tool = self.tool.name();
        let mut open_messages = false;
        ui.horizontal_centered(|ui| {
            let font = FontId::proportional(12.0);
            ui.add(egui::Label::new(egui::RichText::new(status).font(font.clone()).color(t.text_dim)).truncate());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.label(egui::RichText::new(coords).font(font.clone()).color(t.text_dim));
                // Messages chip.
                let (dot, text) = if errors > 0 {
                    (t.error, format!("{errors} error{}", if errors == 1 { "" } else { "s" }))
                } else if warnings > 0 {
                    (t.warning, format!("{warnings} warning{}", if warnings == 1 { "" } else { "s" }))
                } else {
                    (t.subcat[1], "No warnings".to_string())
                };
                let w = ui.fonts_mut(|f| f.layout_no_wrap(text.clone(), font.clone(), t.text).size().x) + 28.0;
                let (r, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
                let p = ui.painter();
                glass::surface(
                    p,
                    r,
                    10.0,
                    if resp.hovered() { glass::Surface::Hover } else { glass::Surface::Key },
                    &t,
                );
                glass::glow(p, pos2(r.min.x + 11.0, r.center().y), 8.0, glass::alpha(dot, 0.5));
                glass::bead(p, pos2(r.min.x + 11.0, r.center().y), 3.5, dot, &t);
                p.text(pos2(r.min.x + 20.0, r.center().y), Align2::LEFT_CENTER, text, font.clone(), t.text);
                open_messages = resp.on_hover_text("Show calculation messages").clicked();
                ui.label(egui::RichText::new(format!("{count} nodes")).font(font.clone()).color(t.text_dim));
                ui.label(egui::RichText::new(tool).font(font.clone()).color(t.text_dim));
            });
        });
        if open_messages {
            self.open_window(Window::Messages);
        }
    }

    /// Draws the whole application.
    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.style(&ctx);
        widgets::set_tips_enabled(&ctx, self.prefs.show_tips);
        let t = Tokens::get(&ctx);
        self.check_for_update(&ctx);
        self.receive(&ctx);
        if let Some(problem) = clip::deliver(&ctx) {
            self.error = Some(problem);
        }
        self.adopt_library_changes();
        self.sync_underlay(&ctx);
        if !self.docs.is_empty() {
            diagram::sync_soil_layer(self.doc());
        }
        self.autosave(&ctx);
        self.shortcuts(&ctx);
        if self.docs.is_empty() {
            self.start_page(ui, &ctx, &t);
            self.update_popup(&ctx);
            self.help_windows(&ctx);
            self.error_dialog(&ctx);
            self.log_changes(&ctx);
            self.set_title(&ctx, "WAVEStorm".into());
            return;
        }

        let actions = if t.glass { self.glass_chrome(ui, &ctx, &t) } else { self.classic_chrome(ui, &ctx, &t) };
        self.canvas_actions(actions, &ctx);
        self.context_menu(&ctx);
        let idx = self.active.min(self.docs.len().saturating_sub(1));
        let wactions = match self.docs.get_mut(idx) {
            Some(doc) => windows::show_all(&ctx, doc),
            None => Vec::new(),
        };
        self.window_actions(wactions, &ctx);
        self.sizing_window(&ctx);
        self.announce_calculation();
        if let Some(topic) = widgets::take_help_request(&ctx) {
            self.open_window(Window::Help(help::HelpState::topic(topic)));
        }
        self.update_popup(&ctx);
        self.help_windows(&ctx);
        self.save_prompt_dialog(&ctx);
        self.error_dialog(&ctx);
        self.log_changes(&ctx);
        if let Some(text) = self.clip_out.take() {
            ctx.copy_text(text);
        }
        let title = format!("{} - WAVEStorm", self.doc().title());
        self.set_title(&ctx, title);
        let _ = Stroke::NONE;
        let _ = Color32::BLACK;
    }

    /// Sets the window title. Only sent when it changes: every viewport command also requests
    /// another frame, which would keep the app repainting forever (and lagging behind the mouse).
    fn set_title(&mut self, ctx: &egui::Context, title: String) {
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Installs the chosen theme when it, or the installed themes, changed. A theme that can't
    /// be used (removed, or extending one that is gone) gives way to Classic, with a message.
    fn style(&mut self, ctx: &egui::Context) {
        let generation = theme::library::generation();
        if self.styled && generation == self.theme_generation {
            return;
        }
        let chosen = theme::library::tokens(&self.theme).and_then(|t| Ok((t, theme::library::decor(&self.theme)?)));
        let (tokens, decor) = chosen.unwrap_or_else(|e| {
            self.status = format!("{e} Showing the Classic theme instead.");
            (theme::library::classic(), None)
        });
        tokens.apply(ctx);
        theme::decor::install(ctx, decor);
        self.styled = true;
        self.theme_generation = generation;
    }

    /// Switches to theme `id` and remembers it.
    fn choose_theme(&mut self, id: &str) {
        self.set_prefs(Prefs { theme: id.to_string(), ..self.prefs.clone() });
        // Open General Settings windows show the theme in use.
        for d in &mut self.docs {
            for w in &mut d.windows {
                if let Window::General(s) = w {
                    s.draft.theme = id.to_string();
                }
            }
        }
    }

    /// The Theme submenu (View menu and the start page): the built-in themes, then the user's.
    fn theme_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Theme", |ui| {
            let themes = theme::library::list();
            for (i, l) in themes.iter().enumerate() {
                if i > 0 && !l.builtin && themes[i - 1].builtin {
                    ui.separator();
                }
                let mut r = ui.radio(self.theme == l.id, &l.name);
                if !l.description.is_empty() {
                    r = r.on_hover_text(&l.description);
                }
                if r.clicked() {
                    self.choose_theme(&l.id);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Import Theme...").on_hover_text("Add a theme file (.json) or a zip of them").clicked() {
                self.platform.pick(Purpose::Theme);
                ui.close();
            }
        });
    }

    /// With no project open: a menu bar (Project and View), the status line, and a start page
    /// with New, Open..., Open Sample Project and the recent projects.
    fn start_page(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &Tokens) {
        if t.glass {
            glass::backdrop(&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect(), t);
        }
        let bar = if t.glass {
            egui::Frame::NONE.inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 8 })
        } else {
            egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(2, 1))
        };
        egui::Panel::top("start-menu").frame(bar).show(ui, |ui| {
            if t.glass {
                let rect = ui.max_rect().expand2(vec2(12.0, 6.0));
                glass::surface(ui.painter(), rect, 16.0, glass::Surface::Rail, t);
                theme::decor::panel(ui.painter(), rect);
            }
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Project", |ui| {
                    self.open_items(ui);
                    ui.separator();
                    if ui.button("Import TR-20 Input File...").clicked() {
                        self.platform.pick(Purpose::ImportTr20);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                });
                ui.menu_button("View", |ui| self.theme_menu(ui));
                ui.menu_button("Help", |ui| self.help_top_items(ui));
            });
        });
        let status = if t.glass {
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 4))
        } else {
            egui::Frame::NONE.fill(t.face).inner_margin(egui::Margin::symmetric(6, 3))
        };
        egui::Panel::bottom("start-status").frame(status).show(ui, |ui| {
            ui.label(egui::RichText::new(&self.status).size(12.0).color(t.text_dim));
        });
        let fill = if t.glass { Color32::TRANSPARENT } else { t.face };
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(fill)).show(ui, |ui| {
            let width = 560.0f32.min(ui.available_width() - 32.0);
            let recent = platform::recent::list();
            let height = 330.0 + 26.0 * recent.len().clamp(1, 8) as f32;
            let card =
                Rect::from_center_size(ui.max_rect().center(), vec2(width, height.min(ui.available_height() - 24.0)));
            if t.glass {
                glass::surface(ui.painter(), card, 18.0, glass::Surface::Float, t);
            } else {
                ui.painter().rect_filled(card, t.radius as f32, t.face);
                widgets::bevel(ui.painter(), card, true, t);
            }
            theme::decor::panel(ui.painter(), card);
            let mut inner = ui.new_child(
                egui::UiBuilder::new().max_rect(card.shrink(24.0)).layout(egui::Layout::top_down(egui::Align::Center)),
            );
            logo::show(&mut inner, 360.0);
            inner.add_space(8.0);
            inner.label(egui::RichText::new("No project is open").size(16.0).color(t.text));
            inner.add_space(12.0);
            inner.horizontal(|ui| {
                ui.add_space(((width - 48.0) - 3.0 * 150.0 - 2.0 * 8.0).max(0.0) / 2.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::button(ui, "New Project", 150.0).clicked() {
                    self.new_project();
                }
                if widgets::button(ui, "Open Project...", 150.0).clicked() {
                    self.platform.pick(Purpose::OpenProject);
                }
                if widgets::button(ui, "Open Sample Project", 150.0).clicked() {
                    self.open_sample();
                }
            });
            inner.add_space(16.0);
            inner.label(egui::RichText::new("Recent projects").strong().color(t.text));
            inner.add_space(4.0);
            if recent.is_empty() {
                inner.label(
                    egui::RichText::new(if cfg!(target_arch = "wasm32") {
                        "Projects you open or download appear here."
                    } else {
                        "Projects you open or save appear here."
                    })
                    .color(t.text_dim),
                );
            }
            for e in recent.iter().take(8) {
                let resp = inner
                    .add(egui::Button::new(egui::RichText::new(e.label()).color(t.text)).frame(false))
                    .on_hover_text("Open this project");
                if resp.clicked() {
                    self.open_recent(e);
                }
            }
        });
    }
}

/// Commands behind the toolbar, settings column and glass dock buttons.
/// An open right-click menu on the diagram: on a node, or on empty space.
#[derive(Debug, Clone, Copy)]
struct ContextMenu {
    node: Option<NodeId>,
    /// Where it opened, on screen and on the diagram.
    screen: Pos2,
    world: Pos2,
}

/// A menu item with its keyboard shortcut shown at the right.
fn shortcut_button(label: &str, keys: &str) -> egui::Button<'static> {
    egui::Button::new(label.to_string()).shortcut_text(keys.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    ZoomIn,
    ZoomOut,
    ZoomAll,
    ZoomSelected,
    Find,
    Delete,
    Edit,
    Report,
    Compare,
    ProjectReports,
    Print,
    PrintDiagram,
    Notes,
    Calculation,
    Help,
    Select,
    Units,
    LandUse,
    Diagram,
    General,
    Idf,
    Messages,
    Underlay,
    Calibrate,
    Trace,
    Pond,
    Measure,
    TcPath,
    SubArea,
    PlaceUnderlay,
    Undo,
    Redo,
}

impl Cmd {
    fn glyph(self) -> Glyph {
        match self {
            Cmd::ZoomIn => Glyph::ZoomIn,
            Cmd::ZoomOut => Glyph::ZoomOut,
            Cmd::ZoomAll => Glyph::ZoomFit,
            Cmd::ZoomSelected => Glyph::ZoomSelected,
            Cmd::Find => Glyph::Find,
            Cmd::Delete => Glyph::Delete,
            Cmd::Edit => Glyph::Edit,
            Cmd::Report => Glyph::Report,
            Cmd::Compare => Glyph::Compare,
            Cmd::ProjectReports => Glyph::ProjectReport,
            Cmd::Print => Glyph::Print,
            Cmd::PrintDiagram => Glyph::PrintDiagram,
            Cmd::Notes => Glyph::Notes,
            Cmd::Calculation => Glyph::Calculator,
            Cmd::Help => Glyph::Help,
            Cmd::Select => Glyph::Pointer,
            Cmd::Units => Glyph::Units,
            Cmd::LandUse => Glyph::LandUse,
            Cmd::Diagram => Glyph::DiagramSettings,
            Cmd::General => Glyph::General,
            Cmd::Idf => Glyph::Idf,
            Cmd::Messages => Glyph::Messages,
            Cmd::Underlay => Glyph::Underlay,
            Cmd::Calibrate => Glyph::Calibrate,
            Cmd::Trace => Glyph::Trace,
            Cmd::Pond => Glyph::Pond,
            Cmd::Measure => Glyph::Measure,
            Cmd::TcPath => Glyph::TcPath,
            Cmd::SubArea => Glyph::SubArea,
            Cmd::PlaceUnderlay => Glyph::PlaceUnderlay,
            Cmd::Undo => Glyph::Undo,
            Cmd::Redo => Glyph::Redo,
        }
    }

    /// The tip of a greyed-out button: why it can't run now.
    fn disabled_tip(self) -> &'static str {
        match self {
            Cmd::TcPath => "Draw Tc flow path: select one subcatchment first",
            Cmd::SubArea => "Draw sub-area: select one subcatchment that has a drawn outline first",
            Cmd::PlaceUnderlay => "Move / resize background: load a background first",
            _ => self.tip(),
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Cmd::ZoomIn => "Zoom In",
            Cmd::ZoomOut => "Zoom Out",
            Cmd::ZoomAll => "Zoom All",
            Cmd::ZoomSelected => "Zoom Selected",
            Cmd::Find => "Find node (select and zoom)",
            Cmd::Delete => "Delete selected node(s)",
            Cmd::Edit => "Edit selected node",
            Cmd::Report => "Node Report",
            Cmd::Compare => "Comparison Report",
            Cmd::ProjectReports => "Project Reports",
            Cmd::Print => "Print report (PDF)",
            Cmd::PrintDiagram => "Print routing diagram (PDF)",
            Cmd::Notes => "Project Notes",
            Cmd::Calculation => "Calculation Settings",
            Cmd::Help => "Help",
            Cmd::Select => "Select",
            Cmd::Units => "Units",
            Cmd::LandUse => "Land-Use Settings",
            Cmd::Diagram => "Diagram Settings",
            Cmd::General => "General Settings",
            Cmd::Idf => "IDF Curve",
            Cmd::Messages => "Messages",
            Cmd::Underlay => "Load background image or PDF",
            Cmd::Calibrate => "Calibrate background scale",
            Cmd::Trace => "Trace a subcatchment outline",
            Cmd::Pond => {
                "Pond estimator: draw the top of a pond, enter its depth and side slope, and get a pond with its storage"
            }
            Cmd::Measure => "Measure length",
            Cmd::TcPath => "Draw the selected subcatchment's Tc flow path (segment lengths are measured from it)",
            Cmd::SubArea => {
                "Draw a sub-area of different cover inside the selected subcatchment's outline (the rest is the remainder)"
            }
            Cmd::PlaceUnderlay => "Move or resize the background (drawings follow it)",
            Cmd::Undo => "Undo",
            Cmd::Redo => "Redo",
        }
    }
}

/// A tool column that scrolls when the window is too short to show all of it. Dragging does
/// not scroll it, so palette items can still be dragged onto the diagram.
fn column_scroll<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: egui::scroll_area::DragScroll::Never,
            ..Default::default()
        })
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, add)
        .inner
}

fn separator(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 24.0), Sense::hover());
    let x = r.center().x;
    ui.painter().line_segment([pos2(x, r.min.y + 2.0), pos2(x, r.max.y - 2.0)], Stroke::new(1.0, t.shadow));
    if t.bevel {
        ui.painter()
            .line_segment([pos2(x + 1.0, r.min.y + 2.0), pos2(x + 1.0, r.max.y - 2.0)], Stroke::new(1.0, t.light));
    }
}

/// What an `.hcp` save of `doc` would lose that the user has not yet agreed to.
fn new_hcp_losses(doc: &Doc) -> Vec<String> {
    wavestorm_core::hcp_check::losses(&doc.project).into_iter().filter(|l| !doc.hcp_accepted.contains(l)).collect()
}

/// A save waiting for the user to confirm what it would lose.
#[derive(Debug, Clone)]
struct SavePrompt {
    save_as: bool,
    hcp: bool,
    /// What the `.hcp` format would not keep.
    losses: Vec<String>,
    /// The newer release that saved the project.
    newer: Option<String>,
}

/// A project file as read by [`project_from_bytes`].
pub struct Opened {
    pub project: Project,
    /// It was in the interchange format (`.hcp`).
    pub hcp: bool,
    /// Import warnings.
    pub warnings: Vec<String>,
    /// The newer WAVEStorm release that saved it, if one did.
    pub newer: Option<String>,
}

/// Reads a project file's bytes: a `.waves` project (JSON) or the reference application's
/// interchange format (`.hcp`, by extension or content).
pub fn project_from_bytes(name: &str, bytes: Vec<u8>) -> Result<Opened, String> {
    let is_hcp = name.to_ascii_lowercase().ends_with(".hcp") || wavestorm_core::hcp::looks_like_hcp(&bytes);
    if is_hcp {
        let (project, warnings) = wavestorm_core::hcp::import_bytes(&bytes)?;
        Ok(Opened { project, hcp: true, warnings, newer: None })
    } else {
        let text =
            String::from_utf8(bytes).map_err(|_| "The file is not a WAVEStorm project (not text).".to_string())?;
        let (project, newer) = Project::open_json(&text)?;
        Ok(Opened { project, hcp: false, warnings: Vec::new(), newer })
    }
}

fn sanitize(s: &str) -> String {
    let s: String =
        s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    if s.trim().is_empty() { "project".into() } else { s.trim().to_string() }
}

impl eframe::App for WaveStormApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

/// Drives the app from a short command (used by the offscreen snapshot tool and tests):
/// `report:1P`, `edit:1S`, `tab:<n>`, `select:1R`, `settings`, `settings-tab:<n>`, `messages`,
/// `project-report`, `storms`, `uhs`, `units`, `theme:<id>` (`classic`, `modern`, `dark` or `modern-dark`, `glass`, or an installed theme's id), `compare`, `new`,
/// `table`, `inflows` (tabular hydrograph with inflow columns), `general`,
/// `profile:<labels,…>`, `import-tr20:<path>` and `lookup:<NOAA csv path>` (desktop); drawing
/// tools: `trace`, `outline:1S`, `subarea:1S`, `tc-path:1S`, `place-background`, `close`;
/// `update:<version>` shows the update popup; `report-issue` opens Help > Report an Issue.
pub fn script(app: &mut WaveStormApp, cmd: &str) {
    let (verb, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
    let find = |app: &mut WaveStormApp, label: &str| app.doc().project.by_label(label).map(|n| n.id);
    match verb.trim() {
        "report" => {
            if let Some(id) = find(app, arg) {
                app.open_report(id);
            }
        }
        "edit" => {
            if let Some(id) = find(app, arg) {
                app.open_edit(id);
            }
        }
        // Opens the chamber wizard of the pond whose edit dialog is open last.
        "chamber" => {
            if let Some(Window::Edit(e)) = app.doc().windows.last_mut()
                && let wavestorm_core::project::NodeData::Pond(p) = &e.draft.data
            {
                e.chamber =
                    Some(dialogs::chamber::ChamberWizard::new(p.chamber.as_ref(), p.storage.bottom().unwrap_or(100.0)));
            }
        }
        "select" => {
            if let Some(id) = find(app, arg) {
                app.doc().selection = vec![id];
            }
        }
        "tc-path" => {
            if let Some(id) = find(app, arg) {
                app.start_tc_path(id);
            }
        }
        "subarea" => {
            if let Some(id) = find(app, arg) {
                app.start_subarea(id);
            }
        }
        "outline" => {
            if let Some(id) = find(app, arg) {
                app.start_outline(Some(id));
            }
        }
        "place-background" => app.start_place_underlay(),
        "tab" => {
            let n: usize = arg.parse().unwrap_or(0);
            if let Some(w) = app.doc().windows.last_mut() {
                match w {
                    Window::Report(r) => {
                        r.tab = [
                            reports::Tab::Summary,
                            reports::Tab::Hydrograph,
                            reports::Tab::Discharge,
                            reports::Tab::Storage,
                            reports::Tab::Events,
                            reports::Tab::Sizing,
                            reports::Tab::Profile,
                            reports::Tab::Tr55,
                        ][n.min(7)];
                    }
                    Window::Edit(e) => e.tab = n,
                    Window::Settings(s) => s.tab = n,
                    Window::ProjectReport(s) => s.tab = n,
                    Window::LandUse(s) => s.tab = n,
                    _ => {}
                }
            }
        }
        // "device:2" opens outlet number 2 of the pond being edited; "device:new Pump" starts a new one.
        "device" => {
            if let Some(Window::Edit(e)) = app.doc().windows.last_mut()
                && let NodeData::Pond(p) = &e.draft.data
            {
                if let Some(name) = arg.trim().strip_prefix("new ") {
                    if let Some((label, kind)) =
                        dialogs::outlet::templates().into_iter().find(|(l, _)| *l == name.trim())
                    {
                        let base = p.storage.bottom().unwrap_or(100.0);
                        let dev = wavestorm_core::outlets::OutletDevice::new(
                            label,
                            base,
                            wavestorm_core::outlets::Routing::Primary,
                            kind,
                        );
                        e.device_edit = Some(dialogs::outlet::DeviceEditor::new(None, dev));
                    }
                } else if let Some(i) = arg.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1))
                    && let Some(d) = p.devices.get(i)
                {
                    e.device_edit = Some(dialogs::outlet::DeviceEditor::new(Some(i), d.clone()));
                }
            }
        }
        "table" => {
            if let Some(Window::Report(r)) = app.doc().windows.last_mut() {
                r.table = true;
            }
        }
        "inflows" => {
            if let Some(Window::Report(r)) = app.doc().windows.last_mut() {
                r.table = true;
                r.inflows = true;
            }
        }
        "settings" => {
            let st = dialogs::settings::SettingsState::new(&app.doc().project);
            app.open_window(Window::Settings(st));
        }
        "units" => {
            let st = dialogs::misc::UnitsState::new(&app.doc().project);
            app.open_window(Window::Units(st));
        }
        "messages" => app.open_window(Window::Messages),
        // Test hook: give a link a small multi-event manual hydrograph (label of the link).
        "linkmanual" => {
            if let Some(id) = find(app, arg) {
                let events: Vec<String> =
                    app.doc().project.settings.events.iter().take(3).map(|e| e.name.clone()).collect();
                if let Some(wavestorm_core::project::NodeData::Link(l)) =
                    app.doc().project.node_mut(id).map(|n| &mut n.data)
                {
                    let col = |k: f64| {
                        (0..8)
                            .map(|i| if i % 2 == 0 { k * i as f64 } else { f64::NAN })
                            .filter(|q| q.is_finite())
                            .collect::<Vec<f64>>()
                    };
                    l.source = wavestorm_core::link::LinkSource::Manual(wavestorm_core::link::ManualHydrograph {
                        t0: 10.0,
                        dt: 0.5,
                        flows: col(1.0),
                        per_event: events.iter().enumerate().map(|(i, n)| (n.clone(), col(1.0 + i as f64))).collect(),
                    });
                    l.inflow_area = 43_560.0;
                    l.impervious_pct = 35.0;
                }
            }
        }
        "landuse" => {
            let st = dialogs::misc::LandUseState::new(&app.doc().project);
            app.open_window(Window::LandUse(st));
        }
        "project-report" => app.open_window(Window::ProjectReport(reports::ProjectReportState {
            tab: arg.trim().parse().unwrap_or(0),
            ..Default::default()
        })),
        "rainlib" => library::set_folder(arg),
        "lookup-open" => {
            let st = dialogs::storm::EventLookup::new(app.doc());
            app.open_window(Window::EventLookup(st));
        }
        "general" => {
            let st = dialogs::misc::GeneralState { draft: app.prefs.clone() };
            app.open_window(Window::General(st));
        }
        #[cfg(not(target_arch = "wasm32"))]
        "import-tr20" | "lookup" | "open" => match std::fs::read(arg) {
            Ok(bytes) => {
                let purpose = match verb.trim() {
                    "lookup" => Purpose::NoaaCsv,
                    "open" => Purpose::OpenProject,
                    _ => Purpose::ImportTr20,
                };
                app.platform.push(Incoming { purpose, name: arg.to_string(), path: None, bytes });
            }
            Err(e) => app.error = Some(format!("Cannot read {arg}: {e}")),
        },
        "storms" => app.open_window(Window::Storms(reports::CurveState::storms())),
        "storms-events" => {
            let mut st = reports::CurveState::storms();
            st.event_depths = true;
            app.open_window(Window::Storms(st));
        }
        "uhs" => app.open_window(Window::Storms(reports::CurveState::uhs())),
        "idf" => {
            // Test hook: give a project without an IDF curve a sample one first.
            if app.doc().project.settings.idf.is_none() {
                let events = vec![
                    ("2-Year".to_string(), 60.0, 10.0, 0.80),
                    ("10-Year".to_string(), 90.0, 11.0, 0.80),
                    ("100-Year".to_string(), 130.0, 12.0, 0.80),
                ];
                app.doc().project.settings.idf =
                    Some(wavestorm_core::project::IdfCurve { name: "Sample IDF".into(), events, tables: Vec::new() });
            }
            app.open_window(Window::Storms(reports::CurveState::idf()));
        }
        "compare" => {
            let sel: Vec<NodeId> = app
                .doc()
                .project
                .nodes
                .iter()
                .filter(|n| n.node_type() != NodeType::Text)
                .map(|n| n.id)
                .take(3)
                .collect();
            app.open_window(Window::Compare(reports::CompareState::new(sel)));
        }
        "profile" => {
            // Comparison-report profile of the listed nodes, e.g. `profile:2S,1R,1P`.
            let sel: Vec<NodeId> = arg.split(',').filter_map(|l| find(app, l.trim())).collect();
            let mut st = reports::CompareState::new(sel);
            st.tab = 2;
            app.open_window(Window::Compare(st));
        }
        "theme" => {
            app.theme = match arg {
                "dark" => "modern-dark".to_string(),
                id if theme::library::tokens(id).is_ok() => id.to_string(),
                _ => theme::library::DEFAULT.to_string(),
            };
            app.styled = false;
        }
        "new" => app.new_project(),
        "close" => app.close_active(),
        "trace" => app.start_trace(),
        "pond" => {
            // `pond` starts the tool; `pond:x0,y0,x1,y1` opens the estimator for that rectangle.
            let v: Vec<f32> = arg.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            match v.as_slice() {
                [x0, y0, x1, y1] => {
                    let pts = [pos2(*x0, *y0), pos2(*x1, *y0), pos2(*x1, *y1), pos2(*x0, *y1)];
                    let st = dialogs::misc::PondEstimateState::new(&pts, &app.doc().project);
                    app.open_window(Window::PondEstimate(st));
                }
                _ => app.start_pond(),
            }
        }
        "help" => app.open_window(Window::Help(help::HelpState::topic(if arg.is_empty() { "start" } else { arg }))),
        "about" => app.open_window(Window::About),
        "report-issue" => app.report_issue = Some(issue::ReportIssue::new(&theme::library::name(&app.theme))),
        // `update:0.11.0`: the popup as if GitHub had named that release.
        "update" => {
            let tag = if arg.is_empty() { "99.0.0" } else { arg };
            let body = format!(r#"{{"tag_name":"v{tag}","html_url":"{}"}}"#, update::RELEASES_URL);
            app.net.push(net::Reply { fetch: net::Fetch::LatestRelease, result: Ok(body.into_bytes()) });
        }
        "print" => {
            let st = dialogs::misc::PrintState::new(&app.doc().project);
            app.open_window(Window::Print(st));
        }
        "aerial" => app.open_locate(),
        "georef" => app.start_georef(),
        "soils" => app.open_soils(),
        "calibrate" => app.tool = Tool::Calibrate { points: Vec::new() },
        "measure" => app.tool = Tool::Measure { points: Vec::new() },
        _ => {}
    }
}
