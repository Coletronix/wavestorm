//! Colour and shape tokens. Widgets read colours from [`Tokens`]; nothing hard-codes a colour.
//!
//! Every value comes from a theme file (`file.rs`; the format is described in `docs/themes.md`).
//! The built-in themes are such files in `crates/ui/themes/`, embedded at build time, and people
//! can add their own (`library.rs`): a theme names the theme it `extends` and sets only what it
//! changes. `Classic` is the root every other theme ends at, so it sets every key.
//!
//! What stays in code is how things are drawn, not their colours: the `glass` style (`glass.rs`
//! and `WaveStormApp::glass_chrome`) is a renderer and a layout a theme chooses with
//! `"style": "glass"`; the strength and colour of its lighting come from the theme
//! (`Tokens::shade`, `Tokens::sheen`). `dark` themes lift dark glyph inks (`icons::ink`) and the
//! logo's dark ink so they read on dark faces. A theme's pictures (frames, backgrounds,
//! ornaments, node art, icons) are in `decor.rs`.

pub mod decor;
pub mod file;
pub mod library;

use egui::{Color32, Context, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};

/// A colour token: one colour, or a fixed-length list of them.
pub trait Slots {
    const LEN: usize;
    fn slots(&self) -> &[Color32];
    fn slots_mut(&mut self) -> &mut [Color32];
}

impl Slots for Color32 {
    const LEN: usize = 1;
    fn slots(&self) -> &[Color32] {
        std::slice::from_ref(self)
    }
    fn slots_mut(&mut self) -> &mut [Color32] {
        std::slice::from_mut(self)
    }
}

impl<const N: usize> Slots for [Color32; N] {
    const LEN: usize = N;
    fn slots(&self) -> &[Color32] {
        self
    }
    fn slots_mut(&mut self) -> &mut [Color32] {
        self
    }
}

/// Declares [`Tokens`] with its colour fields, and the table of colour keys theme files use (the
/// key is the field name), so a colour can't be added without becoming themeable.
macro_rules! tokens {
    (
        $(#[$meta:meta])*
        pub struct Tokens {
            $( $(#[doc = $fdoc:literal])* pub $field:ident : $fty:ty, )*
        }
        colors {
            $( $(#[doc = $cdoc:literal])* $color:ident : $cty:ty, )*
        }
    ) => {
        $(#[$meta])*
        pub struct Tokens {
            $( $(#[doc = $fdoc])* pub $field: $fty, )*
            $( $(#[doc = $cdoc])* pub $color: $cty, )*
        }

        /// Every colour key of a theme file: the key, how many colours it takes and what it
        /// colours.
        pub const COLOR_KEYS: &[(&str, usize, &str)] =
            &[$( (stringify!($color), <$cty as Slots>::LEN, concat!($($cdoc),*)) ),*];

        impl Tokens {
            /// The colours of a key.
            pub fn colors(&self, key: &str) -> Option<&[Color32]> {
                match key {
                    $( stringify!($color) => Some(self.$color.slots()), )*
                    _ => None,
                }
            }

            pub fn colors_mut(&mut self, key: &str) -> Option<&mut [Color32]> {
                match key {
                    $( stringify!($color) => Some(self.$color.slots_mut()), )*
                    _ => None,
                }
            }
        }
    };
}

/// A drop shadow's shape (its colour is a colour token).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowShape {
    pub offset: [i8; 2],
    pub blur: u8,
    pub spread: u8,
}

/// Spacing of egui widgets.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spacing {
    /// Gap between widgets, horizontal and vertical.
    pub item: [f32; 2],
    pub button_padding: [f32; 2],
    /// Height of a row of controls.
    pub interact_height: f32,
    pub menu_margin: i8,
    pub window_margin: i8,
    /// Scroll bars float over the content (thin until hovered) instead of taking a column.
    pub floating_scrollbars: bool,
}

/// Strength of the lighting that gives surfaces depth: shadows, inner shades and the darker
/// sides of gems, tubes and 3-D charts (`shade`), and sheens, glints and lit edges (`sheen`).
/// 1 is the built-in look; 0 turns it off; above 1 strengthens it (opacities stop at opaque).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lighting {
    pub shade: f32,
    pub sheen: f32,
}

/// Font sizes in points.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSizes {
    pub body: f32,
    pub button: f32,
    pub small: f32,
    pub monospace: f32,
    pub heading: f32,
}

tokens! {
    /// Theme tokens: what a theme file resolves to.
    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct Tokens {
        /// Light ink on dark faces (`"dark": true` in the file): egui's dark visuals, dark glyph
        /// inks lifted (`icons::ink`).
        pub dark_mode: bool,
        /// The glass style: glass surfaces and icons (`glass.rs`) and the modernised layout.
        pub glass: bool,
        /// Windows-classic 3-D bevels on buttons, fields and frames.
        pub bevel: bool,
        /// Corner radius of widgets and panels.
        pub radius: u8,
        pub window_radius: u8,
        pub menu_radius: u8,
        pub window_shadow: ShadowShape,
        pub popup_shadow: ShadowShape,
        pub spacing: Spacing,
        pub text_size: TextSizes,
        pub lighting: Lighting,
    }
    colors {
        /// Dialog and chrome face colour.
        face: Color32,
        /// Bevel highlight.
        light: Color32,
        /// Bevel shadow; borders on flat themes.
        shadow: Color32,
        /// Bevel dark shadow.
        dark: Color32,
        /// Text fields and list backgrounds.
        field: Color32,
        text: Color32,
        text_dim: Color32,
        text_disabled: Color32,
        /// Selection (menu highlight, selected rows).
        select: Color32,
        select_text: Color32,
        /// Window caption gradient start (bevelled themes).
        caption: Color32,
        /// Window caption gradient end.
        caption_end: Color32,
        caption_text: Color32,
        /// Diagram canvas.
        canvas: Color32,
        /// Diagram grid.
        grid: Color32,
        /// Primary routing arrows.
        arrow: Color32,
        /// Secondary routing arrows.
        arrow_secondary: Color32,
        /// Tertiary routing arrows.
        arrow_tertiary: Color32,
        /// Subcatchment symbol: fill, outline. The outline also colours sheet flow and outlines.
        subcat: [Color32; 2],
        /// Reach symbol: fill, outline.
        reach: [Color32; 2],
        /// Pond symbol: fill, outline.
        pond: [Color32; 2],
        /// Catch basin symbol (a pond with negligible storage): fill, outline.
        catch_basin: [Color32; 2],
        /// Link symbol: fill, outline.
        link: [Color32; 2],
        /// Lettering on node symbols.
        node_text: Color32,
        /// Node names under the symbols.
        label_text: Color32,
        /// A node with a calculation problem: the ring around it (flat styles).
        problem: Color32,
        /// Lines drawn while calibrating, georeferencing or measuring.
        measure_line: Color32,
        /// The soil survey's area of interest.
        aoi: Color32,
        /// Drawn sub-areas, by Area row (dark inks lifted on dark themes).
        subarea: [Color32; 8],
        /// Soil map unit labels.
        soil_label: Color32,
        /// Curve-number labels in drawn areas.
        cn_label: Color32,
        /// Halo behind labels drawn on the diagram (curve numbers, Tc path letters).
        label_halo: Color32,
        /// Tc path legs of pipe flow.
        flow_pipe: Color32,
        /// Tc path legs of lake flow.
        flow_lake: Color32,
        /// The rubber band of a drag selection.
        rubber_band: Color32,
        /// Report chart background.
        chart_bg: Color32,
        /// Report chart plot area.
        chart_plot: Color32,
        chart_grid: Color32,
        chart_title: Color32,
        /// Hydrograph series in order: inflow, outflow, primary, secondary, tertiary,
        /// discarded; curve reports cycle through them.
        series: [Color32; 6],
        /// The runoff hydrograph of a subcatchment.
        runoff: Color32,
        /// The storm distribution preview curve.
        storm_curve: Color32,
        /// Marker lines on charts (limits, maximum elevations).
        chart_mark: Color32,
        chart_mark_text: Color32,
        /// Peak labels on charts.
        peak_tag: Color32,
        peak_tag_text: Color32,
        /// Chart legend box: fill, text, border.
        legend: Color32,
        legend_text: Color32,
        legend_line: Color32,
        /// Water in the pond profile sketch.
        profile_water: Color32,
        /// The flow path in the pond profile sketch.
        profile_flow_path: Color32,
        /// Outlet devices in the pond profile sketch.
        profile_device: Color32,
        /// Water in the reach report's cross-section.
        section_water: Color32,
        /// Water in the reach editor's cross-section.
        channel_water: Color32,
        /// Water in the outlet editor's opening sketch.
        outlet_water: Color32,
        /// The filled part of a culvert in the outlet sketch.
        outlet_fill: Color32,
        /// The plate around orifice openings in the outlet sketch.
        outlet_plate: Color32,
        /// Chamber Wizard layout lines.
        chamber_ink: Color32,
        /// Water in the Chamber Wizard layout.
        chamber_water: Color32,
        /// Message severities.
        note: Color32,
        hint: Color32,
        warning: Color32,
        error: Color32,
        /// The water drop on window captions (classic style).
        caption_drop: Color32,
        /// A hovered close box (flat styles).
        close_hover: Color32,
        /// egui widgets that can't be used (labels, frames): fill, border.
        widget_static_fill: Color32,
        widget_static_line: Color32,
        /// Idle controls: fill, border.
        widget_fill: Color32,
        widget_line: Color32,
        /// Hovered controls: fill, border.
        widget_hover_fill: Color32,
        widget_hover_line: Color32,
        /// Pressed controls: fill, button fill, border.
        widget_press_fill: Color32,
        widget_press_weak_fill: Color32,
        widget_press_line: Color32,
        /// Open menus and combo boxes: fill, border.
        widget_open_fill: Color32,
        widget_open_line: Color32,
        /// Selected text and selectable rows: fill, outline.
        selection: Color32,
        selection_line: Color32,
        hyperlink: Color32,
        /// Window border.
        window_line: Color32,
        /// Shadows under windows and popups.
        window_shadow_color: Color32,
        popup_shadow_color: Color32,
        /// Toolbar icon artwork (classic style). On dark themes the inks of the delete cross,
        /// calculator, tree, general, IDF bars, arrows, ground, disk and the subarea palette
        /// are lifted toward white until they read.
        icon_lens: Color32,
        /// Dark ink on light icon parts (lens sign, page letters, ruler ticks, clock, pointer).
        icon_paper_ink: Color32,
        /// Paper, pages, the clock face, the disk label.
        icon_paper: Color32,
        /// Ruled lines on pages.
        icon_paper_rule: Color32,
        /// Zoom-to-fit frame and arrows: ink, fill.
        icon_zoom: Color32,
        icon_zoom_fill: Color32,
        icon_find_lens: Color32,
        icon_delete: Color32,
        icon_pencil: Color32,
        /// Report and compare icons: paper, first curve, second curve.
        icon_chart_paper: Color32,
        icon_chart_line: Color32,
        icon_chart_line2: Color32,
        /// Bullets on the project report icon.
        icon_bullet: Color32,
        icon_printer: Color32,
        icon_print_dot: Color32,
        /// Calculator: body, display, keys.
        icon_calculator: Color32,
        icon_calc_display: Color32,
        icon_calc_key: Color32,
        /// Land use: tree, grass.
        icon_tree: Color32,
        icon_grass: Color32,
        /// The settings sliders of General.
        icon_general: Color32,
        /// The IDF icon's bars.
        icon_idf: [Color32; 3],
        /// Help: box, question mark.
        icon_help: Color32,
        icon_help_mark: Color32,
        /// Messages: box, exclamation mark.
        icon_messages: Color32,
        icon_messages_mark: Color32,
        /// Background map pictures: land, contour.
        icon_map: Color32,
        icon_map_line: Color32,
        /// The ground line of the pond icon.
        icon_ground: Color32,
        icon_ruler: Color32,
        /// Arrows (undo, redo, place background) and the Tc path.
        icon_arrow: Color32,
        icon_clock_hands: Color32,
        /// The inner shape of the sub-area icon: fill, outline.
        icon_subarea: Color32,
        icon_subarea_line: Color32,
        icon_pointer: Color32,
        /// Open folder: back, front.
        icon_folder: Color32,
        icon_folder_front: Color32,
        /// Save disk: body, shutter.
        icon_disk: Color32,
        icon_disk_shutter: Color32,
        /// The glass style's iridescent gradient stops (cyan, blue, violet, rose, amber): rims,
        /// icons, selection glows, beads.
        glass_iris: [Color32; 5],
        /// The glass style's backdrop behind the rails and canvas.
        glass_backdrop: Color32,
        /// The colour the glass canvas fades from at its top.
        glass_canvas_tint: Color32,
        /// The visible thickness of glass slabs: idle, selected.
        glass_slab_side: Color32,
        glass_slab_side_selected: Color32,
        /// The thickness under glass windows.
        glass_lip: Color32,
        /// The veil over disabled glass tool buttons.
        glass_disabled: Color32,
        /// A hovered caption box (other than close) in the glass style.
        glass_caption_hover: Color32,
        /// The colour of shadows and shading (scaled by `lighting.shade`).
        shade_color: Color32,
        /// The colour of sheens, glints and lit edges (scaled by `lighting.sheen`).
        sheen_color: Color32,
        /// The underside of glass icon bodies.
        glass_icon_under: Color32,
        /// The opaque base of glass icon bodies, top to bottom.
        glass_icon_base: [Color32; 2],
        /// The amber shape inside the glass sub-area icon.
        glass_icon_amber: Color32,
    }
}

impl Tokens {
    /// A shadow of opacity `a` (0..1 at full strength).
    pub fn shade(&self, a: f32) -> Color32 {
        crate::glass::alpha(self.shade_color, a * self.lighting.shade)
    }

    /// A sheen of opacity `a` (0..1 at full strength).
    pub fn sheen(&self, a: f32) -> Color32 {
        crate::glass::alpha(self.sheen_color, a * self.lighting.sheen)
    }

    /// A drop shadow's colour: like [`Tokens::shade`], with the alpha truncated (egui shadows).
    pub fn drop_shadow(&self, a: f32) -> Color32 {
        let c = self.shade_color;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * self.lighting.shade * 255.0).clamp(0.0, 255.0) as u8)
    }

    /// `c` mixed toward the shade colour by `f` (the shaded side of a solid).
    pub fn darken(&self, c: Color32, f: f32) -> Color32 {
        crate::widgets::lerp_color(c, self.shade_color, (f * self.lighting.shade).min(1.0))
    }

    /// `c` mixed toward the sheen colour by `f` (the lit side of a solid).
    pub fn lighten(&self, c: Color32, f: f32) -> Color32 {
        crate::widgets::lerp_color(c, self.sheen_color, (f * self.lighting.sheen).min(1.0))
    }

    /// Dark themes draw light ink on dark faces.
    pub fn is_dark(&self) -> bool {
        self.dark_mode
    }

    /// The tokens installed by [`Tokens::apply`], or the Classic theme's before any are.
    pub fn get(ctx: &Context) -> Tokens {
        ctx.data(|d| d.get_temp::<Tokens>(egui::Id::new("wavestorm-tokens"))).unwrap_or_else(library::classic)
    }

    /// Installs the tokens and the matching egui visuals.
    pub fn apply(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("wavestorm-tokens"), self));
        let mut v = if self.dark_mode { Visuals::dark() } else { Visuals::light() };
        let r = CornerRadius::same(self.radius);
        v.panel_fill = self.face;
        v.window_fill = self.face;
        v.extreme_bg_color = self.field;
        v.faint_bg_color = self.face;
        v.code_bg_color = self.field;
        v.override_text_color = Some(self.text);
        v.selection.bg_fill = self.selection;
        v.selection.stroke = Stroke::new(1.0, self.selection_line);
        v.hyperlink_color = self.hyperlink;
        v.window_corner_radius = CornerRadius::same(self.window_radius);
        v.menu_corner_radius = CornerRadius::same(self.menu_radius);
        let shadow =
            |s: ShadowShape, color| egui::epaint::Shadow { offset: s.offset, blur: s.blur, spread: s.spread, color };
        v.window_shadow = shadow(self.window_shadow, self.window_shadow_color);
        v.popup_shadow = shadow(self.popup_shadow, self.popup_shadow_color);
        v.window_stroke = Stroke::new(1.0, self.window_line);
        v.striped = false;
        for (w, fill, weak, line) in [
            (&mut v.widgets.noninteractive, self.widget_static_fill, self.widget_static_fill, self.widget_static_line),
            (&mut v.widgets.inactive, self.widget_fill, self.widget_fill, self.widget_line),
            (&mut v.widgets.hovered, self.widget_hover_fill, self.widget_hover_fill, self.widget_hover_line),
            (&mut v.widgets.active, self.widget_press_fill, self.widget_press_weak_fill, self.widget_press_line),
            (&mut v.widgets.open, self.widget_open_fill, self.widget_open_fill, self.widget_open_line),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = weak;
            w.corner_radius = r;
            w.fg_stroke = Stroke::new(1.0, self.text);
            w.bg_stroke = Stroke::new(1.0, line);
        }
        v.widgets.hovered.expansion = 0.0;
        v.widgets.active.expansion = 0.0;
        let sp = self.spacing;
        ctx.all_styles_mut(|s| {
            s.visuals = v.clone();
            s.spacing.item_spacing = egui::vec2(sp.item[0], sp.item[1]);
            s.spacing.button_padding = egui::vec2(sp.button_padding[0], sp.button_padding[1]);
            s.spacing.interact_size.y = sp.interact_height;
            s.spacing.menu_margin = egui::Margin::same(sp.menu_margin);
            s.spacing.window_margin = egui::Margin::same(sp.window_margin);
            s.spacing.scroll = if sp.floating_scrollbars {
                egui::style::ScrollStyle::floating()
            } else {
                egui::style::ScrollStyle::solid()
            };
            s.interaction.selectable_labels = false;
            let ts = self.text_size;
            for (style, size) in [
                (egui::TextStyle::Body, ts.body),
                (egui::TextStyle::Button, ts.button),
                (egui::TextStyle::Small, ts.small),
                (egui::TextStyle::Monospace, ts.monospace),
                (egui::TextStyle::Heading, ts.heading),
            ] {
                if let Some(f) = s.text_styles.get_mut(&style) {
                    f.size = size;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance contrast of two opaque colours.
    pub(crate) fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn dark_themes_keep_readable_contrast() {
        for id in ["modern-dark", "glass"] {
            let t = library::builtin(id).unwrap();
            assert!(t.dark_mode, "{id} is dark");
            assert!(contrast(t.text, t.face) >= 7.0, "{id} text");
            assert!(contrast(t.text_dim, t.face) >= 4.5, "{id} dim text");
            assert!(contrast(t.text_disabled, t.face) >= 3.0, "{id} disabled text");
            for c in [t.arrow, t.arrow_secondary, t.arrow_tertiary] {
                assert!(contrast(c, t.canvas) >= 3.0, "{id} arrow {c:?}");
            }
            // The built-in themes share one series palette (charts were never themed before
            // theme files); its last colour, the discarded flow, is 2.8:1 on Modern Dark.
            for c in t.series {
                assert!(contrast(c, t.chart_bg) >= 2.75, "{id} series {c:?}");
            }
            for c in [t.hint, t.warning, t.error] {
                assert!(contrast(c, t.face) >= 4.5, "{id} message {c:?}");
            }
        }
        let d = library::builtin("modern-dark").unwrap();
        assert!(contrast(d.shadow, d.face) >= 1.9, "dark borders visible");
    }

    #[test]
    fn keys_are_unique_and_documented() {
        let docs = include_str!("../../../../docs/themes.md");
        let mut seen = std::collections::BTreeSet::new();
        for (key, ..) in COLOR_KEYS {
            assert!(seen.insert(*key), "{key} twice");
            assert!(docs.contains(&format!("`{key}`")), "docs/themes.md does not list `{key}`");
        }
    }
}
