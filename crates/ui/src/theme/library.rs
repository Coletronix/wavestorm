//! The installed themes: the built-in theme files (`crates/ui/themes/`, embedded at build time)
//! and the user's own. On the desktop the user's themes are the `.json` files in the `themes`
//! folder of the configuration folder (`~/.config/wavestorm/themes` on Linux), so a theme can be
//! dropped in, edited there and reloaded; in the browser they are kept in the browser's storage.
//! Importing copies a theme file, or every theme in a `.zip`, into that place.

use super::Tokens;
use super::file::{self, ThemeFile};
use crate::platform::store;
use std::sync::{Mutex, OnceLock, PoisonError};

/// The built-in themes, in menu order: (id, file text).
const BUILTIN: [(&str, &str); 4] = [
    ("classic", include_str!("../../themes/classic.json")),
    ("modern", include_str!("../../themes/modern.json")),
    ("modern-dark", include_str!("../../themes/modern-dark.json")),
    ("glass", include_str!("../../themes/glass.json")),
];

/// The theme used when none is chosen or the chosen one can't be used.
pub const DEFAULT: &str = file::ROOT;
/// The store prefix of the user's themes (`themes/<name>`; a folder on the desktop).
const PREFIX: &str = "themes/";
/// Most themes kept, and most files read from one zip.
const MAX_THEMES: usize = 64;

fn builtin_files() -> &'static [ThemeFile] {
    static FILES: OnceLock<Vec<ThemeFile>> = OnceLock::new();
    FILES.get_or_init(|| {
        // `tests::builtins_resolve_and_list_in_order` keeps these readable.
        BUILTIN
            .iter()
            .filter_map(|(id, text)| match file::parse(text) {
                Ok(f) if f.id == *id => Some(f),
                Ok(f) => {
                    log::error!("built-in theme {id} has the id {}", f.id);
                    None
                }
                Err(e) => {
                    log::error!("built-in theme {id}: {e}");
                    None
                }
            })
            .collect()
    })
}

fn builtin_file(id: &str) -> Option<&'static ThemeFile> {
    builtin_files().iter().find(|f| f.id == id)
}

/// The tokens of a built-in theme.
pub fn builtin(id: &str) -> Option<Tokens> {
    static TOKENS: OnceLock<Vec<(String, Tokens)>> = OnceLock::new();
    TOKENS
        .get_or_init(|| {
            builtin_files()
                .iter()
                .filter_map(|f| match file::resolve(&f.id, &builtin_file) {
                    Ok(t) => Some((f.id.clone(), t)),
                    Err(e) => {
                        log::error!("built-in theme: {e}");
                        None
                    }
                })
                .collect()
        })
        .iter()
        .find(|(i, _)| i == id)
        .map(|(_, t)| *t)
}

/// The Classic theme's tokens.
pub fn classic() -> Tokens {
    builtin(DEFAULT).unwrap_or_default()
}

/// Whether `id` is a built-in theme.
pub fn is_builtin(id: &str) -> bool {
    builtin_file(id).is_some()
}

/// One of the user's themes.
#[derive(Clone)]
struct UserTheme {
    file: ThemeFile,
    /// The file as written, kept so a reimport or export keeps its layout.
    text: String,
    /// Where it is stored (`themes/<name>`).
    key: String,
}

#[derive(Default)]
struct State {
    user: Vec<UserTheme>,
    /// Files that could not be read, described.
    problems: Vec<String>,
    /// Read and write the user's themes (off for automated runs).
    persist: bool,
    /// Bumped whenever the set of themes changes, so the app restyles.
    generation: u64,
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default())).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the library: with `persist`, reads the user's themes.
pub fn init(persist: bool) {
    let mut s = lock();
    s.persist = persist;
    s.user.clear();
    s.problems.clear();
    s.generation += 1;
    drop(s);
    if persist {
        reload();
    }
}

/// Reads the user's themes again (after editing a file in the themes folder).
pub fn reload() {
    let mut s = lock();
    if !s.persist {
        return;
    }
    s.user.clear();
    s.problems.clear();
    let mut keys = store::list(PREFIX);
    keys.sort();
    for key in keys.into_iter().take(MAX_THEMES) {
        let Some(text) = store::read(&key) else { continue };
        let name = key.trim_start_matches(PREFIX).to_string();
        match file::parse(&text) {
            Ok(f) if is_builtin(&f.id) => {
                s.problems.push(format!("{name}: the id \"{}\" belongs to a built-in theme", f.id));
            }
            Ok(f) if s.user.iter().any(|u| u.file.id == f.id) => {
                s.problems.push(format!("{name}: another file already has the id \"{}\"", f.id));
            }
            Ok(file) => s.user.push(UserTheme { file, text, key }),
            Err(e) => s.problems.push(format!("{name}: {e}")),
        }
    }
    s.generation += 1;
    let state = &mut *s;
    for u in &state.user {
        if let Err(e) = resolve_in(&state.user, &u.file.id) {
            state.problems.push(e);
        }
    }
}

/// Bumped whenever the installed themes change.
pub fn generation() -> u64 {
    lock().generation
}

/// Files in the themes folder that could not be used, described.
pub fn problems() -> Vec<String> {
    lock().problems.clone()
}

/// A theme as listed in menus.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub description: String,
    pub builtin: bool,
}

/// Every theme: the built-in ones in their order, then the user's by name.
pub fn list() -> Vec<Listed> {
    let s = lock();
    let mut user: Vec<Listed> = s
        .user
        .iter()
        .map(|u| Listed {
            id: u.file.id.clone(),
            name: u.file.name.clone(),
            description: u.file.description.clone(),
            builtin: false,
        })
        .collect();
    user.sort_by_key(|l| l.name.to_lowercase());
    builtin_files()
        .iter()
        .map(|f| Listed { id: f.id.clone(), name: f.name.clone(), description: f.description.clone(), builtin: true })
        .chain(user)
        .collect()
}

/// The name of theme `id` (the id itself when it is not installed).
pub fn name(id: &str) -> String {
    list().into_iter().find(|l| l.id == id).map_or_else(|| id.to_string(), |l| l.name)
}

fn resolve_in(user: &[UserTheme], id: &str) -> Result<Tokens, String> {
    let lookup = |id: &str| builtin_file(id).or_else(|| user.iter().find(|u| u.file.id == id).map(|u| &u.file));
    file::resolve(id, &lookup)
}

/// The tokens of theme `id`.
pub fn tokens(id: &str) -> Result<Tokens, String> {
    if let Some(t) = builtin(id) {
        return Ok(t);
    }
    resolve_in(&lock().user, id)
}

/// Adds the themes in `bytes` (a theme file, or a `.zip` of them) and keeps them. Returns the
/// ids added, first the one to switch to.
pub fn import(name: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
    let texts: Vec<(String, String)> = if bytes.starts_with(b"PK") {
        let entries = unzip(bytes)?;
        let themes: Vec<(String, String)> = entries
            .into_iter()
            .filter(|(n, _)| n.to_lowercase().ends_with(".json") && !n.starts_with("__MACOSX/"))
            .map(|(n, b)| String::from_utf8(b).map(|t| (n.clone(), t)).map_err(|_| format!("{n} is not text")))
            .collect::<Result<_, _>>()?;
        if themes.is_empty() {
            return Err(format!("{name} holds no theme files (.json)."));
        }
        themes
    } else {
        let text = String::from_utf8(bytes.to_vec()).map_err(|_| format!("{name} is not a theme file."))?;
        vec![(name.to_string(), text)]
    };
    let mut files = Vec::new();
    for (n, text) in texts {
        let text = text.trim_start_matches('\u{feff}').to_string();
        let f = file::parse(&text).map_err(|e| format!("{n}: {e}"))?;
        if is_builtin(&f.id) {
            return Err(format!(
                "{n}: \"{}\" is the id of a built-in theme. Give the theme another \"id\" (or name) to add it.",
                f.id
            ));
        }
        if files.iter().any(|(g, _): &(ThemeFile, String)| g.id == f.id) {
            return Err(format!("{name} holds two themes with the id \"{}\".", f.id));
        }
        files.push((f, text));
    }
    let mut s = lock();
    // Check the new set resolves (themes in one zip may extend each other) before keeping any.
    let mut user = s.user.clone();
    for (f, text) in &files {
        let key =
            user.iter().find(|u| u.file.id == f.id).map_or_else(|| format!("{PREFIX}{}", f.id), |u| u.key.clone());
        user.retain(|u| u.file.id != f.id);
        user.push(UserTheme { file: f.clone(), text: text.clone(), key });
    }
    if user.len() > MAX_THEMES {
        return Err(format!("At most {MAX_THEMES} themes can be added; remove some first."));
    }
    for (f, _) in &files {
        resolve_in(&user, &f.id)?;
    }
    if s.persist {
        for u in user.iter().filter(|u| files.iter().any(|(f, _)| f.id == u.file.id)) {
            store::try_write(&u.key, &u.text).map_err(|e| format!("Cannot keep theme {}: {e}", u.file.name))?;
        }
    }
    s.user = user;
    s.problems.retain(|p| !files.iter().any(|(f, _)| p.contains(&format!("\"{}\"", f.id))));
    s.generation += 1;
    Ok(files.into_iter().map(|(f, _)| f.id).collect())
}

/// Removes one of the user's themes. Themes extending it stop working until it is back.
pub fn remove(id: &str) {
    let mut s = lock();
    if let Some(i) = s.user.iter().position(|u| u.file.id == id) {
        let u = s.user.remove(i);
        if s.persist {
            store::remove(&u.key);
        }
        s.generation += 1;
    }
}

/// Theme `id` as a file to share: (file name, text). A user theme is written as it was
/// imported unless it extends other user themes, which are then folded into it so the file
/// stands alone (it extends the nearest built-in theme instead).
pub fn export(id: &str) -> Option<(String, String)> {
    if let Some(&(_, text)) = BUILTIN.iter().find(|(b, _)| *b == id) {
        return Some((format!("{id}.json"), text.to_string()));
    }
    let s = lock();
    let u = s.user.iter().find(|u| u.file.id == id)?;
    let lookup = |id: &str| builtin_file(id).or_else(|| s.user.iter().find(|u| u.file.id == id).map(|u| &u.file));
    let chain = file::chain(id, &lookup).ok()?;
    let own = chain.iter().take_while(|f| !is_builtin(&f.id)).count();
    if own <= 1 {
        return Some((format!("{id}.json"), u.text.clone()));
    }
    let mut flat = file::merge(&chain[..own]);
    flat.extends = chain.get(own).map(|f| f.id.clone());
    Some((format!("{id}.json"), file::to_text(&flat)))
}

/// The folder holding the user's themes (desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn folder() -> Option<std::path::PathBuf> {
    store::config_file(PREFIX.trim_end_matches('/'))
}

/// The files of a zip archive: (name, contents). Stored and deflated entries are read; anything
/// over the size caps is refused.
fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bad = || "The zip file is damaged or uses a format WAVEStorm can't read.".to_string();
    let u16_at = |i: usize| bytes.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |i: usize| bytes.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    // The end-of-central-directory record is in the last 64 KB + 22 bytes.
    let floor = bytes.len().saturating_sub(65_557);
    let eocd = (floor..bytes.len().saturating_sub(21))
        .rev()
        .find(|&i| bytes[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or_else(bad)?;
    let count = u16_at(eocd + 10).ok_or_else(bad)?;
    let mut at = u32_at(eocd + 16).ok_or_else(bad)?;
    let mut out = Vec::new();
    let mut total = 0usize;
    for _ in 0..count {
        if !bytes.get(at..).is_some_and(|b| b.starts_with(&[0x50, 0x4b, 0x01, 0x02])) {
            return Err(bad());
        }
        let method = u16_at(at + 10).ok_or_else(bad)?;
        let packed = u32_at(at + 20).ok_or_else(bad)?;
        let size = u32_at(at + 24).ok_or_else(bad)?;
        let (name_len, extra_len, comment_len) =
            (u16_at(at + 28).ok_or_else(bad)?, u16_at(at + 30).ok_or_else(bad)?, u16_at(at + 32).ok_or_else(bad)?);
        let local = u32_at(at + 42).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name_len).ok_or_else(bad)?).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') || !name.to_lowercase().ends_with(".json") {
            continue;
        }
        if out.len() >= MAX_THEMES {
            return Err(format!("The zip file holds more than {MAX_THEMES} theme files."));
        }
        if size > file::MAX_BYTES {
            return Err(format!("{name} is larger than {} KB.", file::MAX_BYTES / 1024));
        }
        total += size;
        if total > MAX_THEMES * file::MAX_BYTES {
            return Err(bad());
        }
        if !bytes.get(local..).is_some_and(|b| b.starts_with(&[0x50, 0x4b, 0x03, 0x04])) {
            return Err(bad());
        }
        let start = local + 30 + u16_at(local + 26).ok_or_else(bad)? + u16_at(local + 28).ok_or_else(bad)?;
        let data = bytes.get(start..start + packed).ok_or_else(bad)?;
        let content = match method {
            0 => data.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, file::MAX_BYTES).map_err(|_| bad())?,
            _ => return Err(format!("{name} is compressed in a way WAVEStorm can't read; zip it again.")),
        };
        out.push((name, content));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `f` with a fresh, unpersisted library (tests share the global state).
    fn fresh<T>(f: impl FnOnce() -> T) -> T {
        static ONE: Mutex<()> = Mutex::new(());
        let _g = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        init(false);
        let r = f();
        init(false);
        r
    }

    #[test]
    fn builtins_resolve_and_list_in_order() {
        for (id, _) in BUILTIN {
            assert!(builtin(id).is_some(), "{id}");
        }
        let ids: Vec<String> = fresh(list).into_iter().map(|l| l.id).collect();
        assert_eq!(ids, ["classic", "modern", "modern-dark", "glass"]);
        assert!(builtin("glass").unwrap().glass);
        assert!(!builtin("modern").unwrap().glass);
    }

    #[test]
    fn import_a_file_and_a_zip() {
        fresh(|| {
            let one = br##"{"format":"wavestorm-theme/1","name":"Sea Glass","extends":"glass","colors":{"canvas":"#002233"}}"##;
            assert_eq!(import("sea.json", one).unwrap(), ["sea-glass"]);
            let t = tokens("sea-glass").unwrap();
            assert!(t.glass);
            assert_eq!(t.canvas, egui::Color32::from_rgb(0, 0x22, 0x33));
            let pack = wavestorm_core::shapefile::zip_store(&[
                (
                    "pack/base.json",
                    &br##"{"format":"wavestorm-theme/1","name":"Base","colors":{"face":"#123456"}}"##[..],
                ),
                ("pack/child.json", &br#"{"format":"wavestorm-theme/1","name":"Child","extends":"base"}"#[..]),
                ("pack/README.txt", &b"hello"[..]),
            ]);
            assert_eq!(import("pack.zip", &pack).unwrap(), ["base", "child"]);
            assert_eq!(tokens("child").unwrap().face, egui::Color32::from_rgb(0x12, 0x34, 0x56));
            let names: Vec<String> = list().into_iter().map(|l| l.name).collect();
            assert_eq!(names[4..], ["Base", "Child", "Sea Glass"]);
            // A child exported alone carries its parent's values.
            let (file_name, text) = export("child").unwrap();
            assert_eq!(file_name, "child.json");
            let flat = file::parse(&text).unwrap();
            assert_eq!(flat.extends.as_deref(), Some("classic"));
            assert_eq!(flat.colors["face"], "#123456");
            remove("base");
            assert!(tokens("child").unwrap_err().contains("not installed"));
        });
    }

    #[test]
    fn import_refuses_built_in_ids_and_broken_sets() {
        fresh(|| {
            let e = import("x.json", br#"{"format":"wavestorm-theme/1","name":"Glass"}"#).unwrap_err();
            assert!(e.contains("built-in"), "{e}");
            let e = import("x.json", br#"{"format":"wavestorm-theme/1","name":"x","extends":"nope"}"#).unwrap_err();
            assert!(e.contains("not installed"), "{e}");
            assert!(import("x.zip", b"PK\x03\x04garbage").is_err());
            assert_eq!(list().len(), 4);
        });
    }

    #[test]
    fn deflated_zips_are_read() {
        let text = br##"{"format":"wavestorm-theme/1","name":"Packed","colors":{"face":"#010203"}}"##;
        let packed = miniz_oxide::deflate::compress_to_vec(text, 6);
        // A one-entry zip with method 8, built by hand.
        let name = b"packed.json";
        let crc = wavestorm_core::shapefile::crc32(text);
        let mut z = Vec::new();
        let local = |z: &mut Vec<u8>| {
            z.extend_from_slice(&[20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
            z.extend_from_slice(&crc.to_le_bytes());
            z.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            z.extend_from_slice(&(text.len() as u32).to_le_bytes());
            z.extend_from_slice(&(name.len() as u16).to_le_bytes());
            z.extend_from_slice(&[0, 0]);
        };
        z.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        local(&mut z);
        z.extend_from_slice(name);
        z.extend_from_slice(&packed);
        let dir = z.len();
        z.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0]);
        local(&mut z);
        z.extend_from_slice(&[0; 14]);
        z.extend_from_slice(name);
        let dir_len = z.len() - dir;
        z.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend_from_slice(&(dir_len as u32).to_le_bytes());
        z.extend_from_slice(&(dir as u32).to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        let files = unzip(&z).unwrap();
        assert_eq!(files, [("packed.json".to_string(), text.to_vec())]);
    }
}
