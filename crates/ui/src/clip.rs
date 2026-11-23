//! Copying and pasting diagram nodes, and the right-click edit menu of text fields.
//!
//! Copied nodes are kept by the app and also written to the system clipboard as tagged JSON, so
//! they paste into another WAVEStorm window too. Writing text there also means the platform
//! always has something to paste, which is what turns Ctrl+V into a paste event on the desktop.
//!
//! egui text fields take Ctrl+X/C/V but have no menu, and many people paste with the right
//! mouse button (issue #7). [`text_menu`] gives a field Cut, Copy, Paste and Select All. A
//! chosen item focuses the field and becomes the matching input event on the next frame
//! ([`deliver`]), so the field edits its text exactly as it would for the keyboard shortcut.

use egui::{Event, Id, Key, Modifiers, PointerButton, Response, text::CCursorRange, text_edit::TextEditState};
use serde::{Deserialize, Serialize};
use wavestorm_core::project::{Node, NodeData};

/// Gap between copies pasted without a target point and their originals (diagram units).
pub const PASTE_OFFSET: f64 = 30.0;

#[derive(Serialize, Deserialize)]
struct ClipNodes {
    #[serde(rename = "wavestorm-nodes")]
    nodes: Vec<Node>,
}

/// The system-clipboard text for copied nodes.
pub fn to_text(nodes: &[Node]) -> String {
    serde_json::to_string(&ClipNodes { nodes: nodes.to_vec() }).unwrap_or_default()
}

/// Nodes from system-clipboard text written by [`to_text`]; `None` for any other text.
pub fn from_text(text: &str) -> Option<Vec<Node>> {
    if !text.trim_start().starts_with('{') || !text.contains("\"wavestorm-nodes\"") {
        return None;
    }
    wavestorm_core::json::from_str::<ClipNodes>(text).ok().map(|c| c.nodes).filter(|n| !n.is_empty())
}

/// How far to move copies of `nodes`: so their centre lands on `at`, or down-right of the
/// originals when there is no target point.
pub fn paste_shift(nodes: &[Node], at: Option<[f64; 2]>) -> [f64; 2] {
    match at {
        Some(at) if !nodes.is_empty() => {
            let k = nodes.len() as f64;
            let cx = nodes.iter().map(|n| n.pos[0]).sum::<f64>() / k;
            let cy = nodes.iter().map(|n| n.pos[1]).sum::<f64>() / k;
            [at[0] - cx, at[1] - cy]
        }
        _ => [PASTE_OFFSET, PASTE_OFFSET],
    }
}

/// Drops what was drawn on the diagram for a node (outline, Tc path, drawn sub-areas), keeping
/// its data: a pasted copy is a new node, not a second drawing over the same ground. Sub-area
/// rows keep their areas and become ordinary typed rows.
pub fn strip_drawings(n: &mut Node) {
    n.outline = None;
    n.tc_path = None;
    n.tc_path_breaks.clear();
    if let NodeData::Subcat(sc) = &mut n.data {
        for a in &mut sc.areas {
            a.outline = None;
            a.remainder = false;
        }
    }
}

/// A cut, copy or paste request from the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Copy,
    Cut,
    /// With the system clipboard's text when the platform supplied it.
    Paste(Option<String>),
}

/// This frame's cut/copy/paste shortcut, if any.
///
/// On the desktop the windowing layer turns Ctrl+X/C/V (and the platform's other clipboard
/// keys) into clipboard events instead of key presses. In the browser the key presses arrive
/// (the matching clipboard events follow later, and only with text), so read the keys there.
pub fn command(ctx: &egui::Context) -> Option<Command> {
    if cfg!(target_arch = "wasm32") {
        ctx.input(|i| {
            let cmd = i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt;
            if !cmd {
                None
            } else if i.key_pressed(egui::Key::C) {
                Some(Command::Copy)
            } else if i.key_pressed(egui::Key::X) {
                Some(Command::Cut)
            } else if i.key_pressed(egui::Key::V) {
                Some(Command::Paste(None))
            } else {
                None
            }
        })
    } else {
        ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Copy => Some(Command::Copy),
                Event::Cut => Some(Command::Cut),
                Event::Paste(text) => Some(Command::Paste(Some(text.clone()))),
                _ => None,
            })
        })
    }
}

/// An item chosen from a text field's right-click menu.
#[derive(Debug, Clone, Copy, PartialEq)]
enum MenuEdit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Where the chosen edit waits for the next frame: the field's id and the edit.
fn pending_key() -> Id {
    Id::new("text-menu-edit")
}

/// Gives a text field (the response of its `TextEdit`) a right-click menu with Cut, Copy,
/// Paste and Select All. Call it for every text field, right after adding it.
pub fn text_menu(resp: &Response) {
    let ctx = &resp.ctx;
    let id = resp.id;
    // A right press moves the cursor to the pointer, which would drop the selection the menu
    // is meant to act on: put back the one the field had on the frame before.
    let saved_key = id.with("text-menu-selection");
    let right_press = resp.hovered() && ctx.input(|i| i.pointer.button_pressed(PointerButton::Secondary));
    if let Some(mut st) = TextEditState::load(ctx, id) {
        if right_press {
            if let Some(Some(r)) = ctx.data(|d| d.get_temp::<Option<CCursorRange>>(saved_key)) {
                st.cursor.set_char_range(Some(r));
                st.store(ctx, id);
            }
        } else if !resp.context_menu_opened() {
            let r = st.cursor.char_range().filter(|_| resp.has_focus());
            ctx.data_mut(|d| d.insert_temp(saved_key, r));
        }
    }
    resp.context_menu(|ui| {
        let selected =
            TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range()).is_some_and(|r| !r.is_empty());
        let mut chosen = None;
        if ui.add_enabled(selected, egui::Button::new("Cut")).clicked() {
            chosen = Some(MenuEdit::Cut);
        }
        if ui.add_enabled(selected, egui::Button::new("Copy")).clicked() {
            chosen = Some(MenuEdit::Copy);
        }
        if ui.button("Paste").clicked() {
            chosen = Some(MenuEdit::Paste);
        }
        ui.separator();
        if ui.button("Select All").clicked() {
            chosen = Some(MenuEdit::SelectAll);
        }
        if let Some(edit) = chosen {
            ui.memory_mut(|m| m.request_focus(id));
            ui.data_mut(|d| d.insert_temp(pending_key(), (id, edit)));
            if edit == MenuEdit::Paste {
                request_clipboard(ui.ctx());
            }
            ui.close();
            ui.ctx().request_repaint();
        }
    });
}

/// Asks the platform for the clipboard text, which arrives as a paste event on a later frame.
fn request_clipboard(ctx: &egui::Context) {
    #[cfg(not(target_arch = "wasm32"))]
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    #[cfg(target_arch = "wasm32")]
    web::read_clipboard(ctx);
}

/// Carries out the edit chosen from a text field's menu on the previous frame, as the input
/// event the field would get from the keyboard. Call it once a frame before any widget is drawn.
/// Returns a problem to show the user (the browser refused to read the clipboard).
pub fn deliver(ctx: &egui::Context) -> Option<String> {
    let mut problem = None;
    let pending = ctx.data(|d| d.get_temp::<(Id, MenuEdit)>(pending_key()));
    if let Some((id, edit)) = pending {
        let event = match edit {
            MenuEdit::Cut => Some(Event::Cut),
            MenuEdit::Copy => Some(Event::Copy),
            MenuEdit::SelectAll => Some(Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }),
            MenuEdit::Paste => match pasted() {
                // The browser has not answered yet.
                None => return None,
                Some(Ok(text)) => text.map(Event::Paste),
                Some(Err(e)) => {
                    problem = Some(e);
                    None
                }
            },
        };
        ctx.data_mut(|d| d.remove::<(Id, MenuEdit)>(pending_key()));
        if let Some(event) = event {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.input_mut(|i| i.events.push(event));
        }
    }
    problem
}

/// The clipboard text asked for by [`request_clipboard`]: `None` while waiting for it, `Ok(None)`
/// when the platform delivers it as an input event itself (the desktop does, on the next frame).
#[cfg(not(target_arch = "wasm32"))]
fn pasted() -> Option<Result<Option<String>, String>> {
    Some(Ok(None))
}

#[cfg(target_arch = "wasm32")]
fn pasted() -> Option<Result<Option<String>, String>> {
    web::take_clipboard().map(|r| r.map(Some))
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use wasm_bindgen::JsCast;

    thread_local! {
        /// The browser's answer to the last clipboard read: its text, or why it gave none.
        static ANSWER: RefCell<Option<Result<String, String>>> = const { RefCell::new(None) };
    }

    const REFUSED: &str = "The browser did not let WAVEStorm read the clipboard. Click in the field and press \
                           Ctrl+V (Cmd+V on a Mac) to paste instead.";

    /// `navigator.clipboard.readText()`, called by name: web-sys only has it behind its
    /// unstable-API flag.
    fn read_text() -> Option<js_sys::Promise> {
        let nav = web_sys::window()?.navigator();
        let clip = js_sys::Reflect::get(&nav, &"clipboard".into()).ok()?;
        let f = js_sys::Reflect::get(&clip, &"readText".into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
        f.call0(&clip).ok()?.dyn_into::<js_sys::Promise>().ok()
    }

    pub fn read_clipboard(ctx: &egui::Context) {
        let Some(promise) = read_text() else {
            ANSWER.with(|a| *a.borrow_mut() = Some(Err(REFUSED.into())));
            return;
        };
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match wasm_bindgen_futures::JsFuture::from(promise).await {
                Ok(v) => Ok(v.as_string().unwrap_or_default()),
                Err(_) => Err(REFUSED.to_string()),
            };
            ANSWER.with(|a| *a.borrow_mut() = Some(answer));
            ctx.request_repaint();
        });
    }

    pub fn take_clipboard() -> Option<Result<String, String>> {
        ANSWER.with(|a| a.borrow_mut().take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavestorm_core::project::{NodeType, Project};

    fn two_nodes() -> Vec<Node> {
        let mut p = Project::default();
        let a = p.add_node(NodeType::Subcat, [0.0, 0.0]);
        let b = p.add_node(NodeType::Pond, [100.0, 50.0]);
        p.node_mut(a).unwrap().outflows[0] = Some(b);
        p.nodes.clone()
    }

    #[test]
    fn clipboard_text_round_trips() {
        let nodes = two_nodes();
        let text = to_text(&nodes);
        assert_eq!(from_text(&text), Some(nodes));
    }

    #[test]
    fn other_text_is_not_nodes() {
        assert_eq!(from_text("hello"), None);
        assert_eq!(from_text("{\"a\": 1}"), None);
        assert_eq!(from_text("{\"wavestorm-nodes\": []}"), None);
    }

    #[test]
    fn paste_centres_on_the_target_point() {
        let nodes = two_nodes();
        assert_eq!(paste_shift(&nodes, Some([250.0, 125.0])), [200.0, 100.0]);
        assert_eq!(paste_shift(&nodes, None), [PASTE_OFFSET, PASTE_OFFSET]);
    }
}
