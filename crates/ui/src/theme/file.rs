//! Theme files: JSON with the format tag `wavestorm-theme/1`. A theme names the theme it
//! `extends` (Classic when it names none) and sets only what it changes; the chain is merged from
//! the root down and then resolved into [`Tokens`]. `docs/themes.md` describes the format.
//!
//! ```json
//! {"format": "wavestorm-theme/1", "name": "Night Shift", "extends": "modern-dark",
//!  "colors": {"canvas": "#101418", "arrow": "#ffcc66", "select": "@arrow"}}
//! ```
//!
//! A colour is `#rgb`, `#rrggbb` or `#rrggbbaa` (alpha not premultiplied), or `@key` for the
//! value of another key of the same theme (`@key[i]` for one colour of a list), either followed
//! by `*f` to fade it (every channel and the alpha times `f`, 0 to 1). References are resolved
//! after merging, so `"widget_fill": "@face"` follows a child theme's `face`.

use super::{COLOR_KEYS, Lighting, ShadowShape, Spacing, TextSizes, Tokens};
use egui::Color32;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The `format` tag of a theme file.
pub const FORMAT: &str = "wavestorm-theme/1";
/// Hostile-input caps: file size (pictures included), name length, inheritance depth.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_NAME: usize = 80;
const MAX_DEPTH: usize = 16;
/// The theme every chain ends at; it sets every key.
pub const ROOT: &str = "classic";

/// How a theme is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// The familiar layout: menu bar, toolbars and tool columns, flat or bevelled widgets.
    Classic,
    /// The glass layout and renderer: floating glass rails and dock, glass icons and nodes.
    Glass,
}

/// One theme file as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeFile {
    pub format: String,
    /// Lower-case letters, digits and `-`; made from the name when left out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    /// `bevel`, `radius`, `window_radius`, `menu_radius`, `window_shadow`, `popup_shadow`.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub shape: Map<String, Value>,
    /// [`Spacing`]'s fields.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub spacing: Map<String, Value>,
    /// [`TextSizes`]' fields.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub text: Map<String, Value>,
    /// [`Lighting`]'s fields.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub lighting: Map<String, Value>,
    /// Colour keys ([`COLOR_KEYS`]) to a colour, or a list of as many colours as the key takes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, Value>,
    /// Where pictures go (`decor.rs`): frames, backgrounds, ornaments, node art and icons.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub decor: Map<String, Value>,
    /// Picture names to `data:` URLs (PNG, JPEG, WebP or SVG).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub images: BTreeMap<String, String>,
}

/// The shape section, complete.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    bevel: bool,
    radius: u8,
    window_radius: u8,
    menu_radius: u8,
    window_shadow: ShadowShape,
    popup_shadow: ShadowShape,
}

impl ThemeFile {
    /// The theme this one builds on: its `extends`, or the root.
    pub fn parent(&self) -> Option<&str> {
        match self.extends.as_deref() {
            Some(p) => Some(p),
            None if self.id == ROOT => None,
            None => Some(ROOT),
        }
    }

    /// Colour keys this file sets that no version of the app knows (ignored when resolving).
    pub fn unknown_colors(&self) -> Vec<&str> {
        self.colors.keys().map(String::as_str).filter(|k| !COLOR_KEYS.iter().any(|(c, ..)| c == k)).collect()
    }
}

/// An id from a name: lower-case letters, digits and single dashes.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.trim_end_matches('-').chars().take(MAX_NAME).collect()
}

/// A theme file's text, checked: size, format tag, name, id, and each colour's syntax and
/// length. Whether references and inheritance work out is checked by [`resolve`].
pub fn parse(text: &str) -> Result<ThemeFile, String> {
    if text.len() > MAX_BYTES {
        return Err(format!("The theme file is larger than {} KB.", MAX_BYTES / 1024));
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("This is not a theme file: {e}"))?;
    if !v.get("format").and_then(Value::as_str).is_some_and(|f| f.starts_with("wavestorm-theme/")) {
        return Err(format!("This is not a theme file (it needs \"format\": \"{FORMAT}\")."));
    }
    let mut f: ThemeFile = serde_json::from_value(v).map_err(|e| format!("Theme file: {e}"))?;
    if f.format != FORMAT {
        return Err(format!("The theme is {}, made for a newer WAVEStorm (this one reads {FORMAT}).", f.format));
    }
    f.name = f.name.trim().to_string();
    if f.name.is_empty() || f.name.chars().count() > MAX_NAME {
        return Err(format!("A theme needs a name of 1 to {MAX_NAME} characters."));
    }
    if f.id.is_empty() {
        f.id = slug(&f.name);
    }
    if f.id.is_empty() || f.id != slug(&f.id) {
        return Err(format!("Theme id \"{}\": use lower-case letters, digits and dashes (or leave the id out).", f.id));
    }
    if f.parent() == Some(f.id.as_str()) {
        return Err(format!("Theme \"{}\" extends itself.", f.id));
    }
    for (key, value) in &f.colors {
        let len = COLOR_KEYS.iter().find(|(k, ..)| k == key).map_or(1, |(_, n, _)| *n);
        let check = |v: &Value| match v.as_str() {
            Some(s) => Term::parse(s).map(|_| ()).map_err(|e| format!("colour {key}: {e}")),
            None => Err(format!("colour {key}: expected a colour string such as \"#336699\"")),
        };
        match value {
            Value::Array(items) if items.len() == len && len > 1 => items.iter().try_for_each(check)?,
            Value::Array(items) => {
                return Err(format!("colour {key}: expected {len} colour(s), found a list of {}", items.len()));
            }
            v => check(v)?,
        }
    }
    super::decor::check_images(&f)?;
    Ok(f)
}

/// One colour term: a literal or a reference, faded by a factor.
#[derive(Debug, Clone, PartialEq)]
enum Term {
    Literal(Color32, f32),
    Ref(String, Option<usize>, f32),
}

impl Term {
    fn parse(s: &str) -> Result<Term, String> {
        let s = s.trim();
        let (base, fade) = match s.split_once('*') {
            Some((b, f)) => {
                let f: f32 = f.trim().parse().map_err(|_| format!("\"{s}\": the fade after * must be a number"))?;
                if !(0.0..=1.0).contains(&f) {
                    return Err(format!("\"{s}\": the fade after * must be between 0 and 1"));
                }
                (b.trim(), f)
            }
            None => (s, 1.0),
        };
        if let Some(r) = base.strip_prefix('@') {
            let (key, index) = match r.split_once('[') {
                Some((k, i)) => {
                    let i = i.strip_suffix(']').and_then(|i| i.trim().parse::<usize>().ok());
                    (k, Some(i.ok_or_else(|| format!("\"{s}\": write an index as @key[0]"))?))
                }
                None => (r, None),
            };
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("\"{s}\" is not a key reference"));
            }
            return Ok(Term::Ref(key.to_string(), index, fade));
        }
        parse_color(base)
            .map(|c| Term::Literal(c, fade))
            .ok_or_else(|| format!("\"{s}\" is not a colour (use #rrggbb, #rrggbbaa or @key)"))
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa` (alpha not premultiplied).
pub fn parse_color(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        3 => {
            let n = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|v| v * 17);
            Some(Color32::from_rgb(n(0)?, n(1)?, n(2)?))
        }
        6 => Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}

/// `#rrggbb`, or `#rrggbbaa` when translucent.
pub fn color_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// The chain from `id` up to the root, nearest first.
pub fn chain<'a>(id: &str, lookup: &dyn Fn(&str) -> Option<&'a ThemeFile>) -> Result<Vec<&'a ThemeFile>, String> {
    let mut out: Vec<&ThemeFile> = Vec::new();
    let mut next = Some(id.to_string());
    while let Some(id) = next {
        if out.iter().any(|f| f.id == id) {
            return Err(format!("Theme \"{id}\" extends itself through its parents."));
        }
        if out.len() >= MAX_DEPTH {
            return Err(format!("Theme \"{}\" extends more than {MAX_DEPTH} themes.", out[0].id));
        }
        let f = lookup(&id).ok_or_else(|| match out.last() {
            Some(child) => format!("Theme \"{}\" extends \"{id}\", which is not installed.", child.id),
            None => format!("There is no theme \"{id}\"."),
        })?;
        next = f.parent().map(str::to_string);
        out.push(f);
    }
    Ok(out)
}

/// `child` over `parent`, objects merged key by key.
fn deep_merge(parent: &mut Map<String, Value>, child: &Map<String, Value>) {
    for (k, v) in child {
        match (parent.get_mut(k), v) {
            (Some(Value::Object(p)), Value::Object(c)) => deep_merge(p, c),
            _ => {
                parent.insert(k.clone(), v.clone());
            }
        }
    }
}

/// The chain (nearest first) merged into one file: the nearest theme's identity, every value the
/// nearest theme that sets it gives.
pub fn merge(chain: &[&ThemeFile]) -> ThemeFile {
    let mut merged = chain[0].clone();
    merged.colors.clear();
    merged.shape.clear();
    merged.spacing.clear();
    merged.text.clear();
    merged.lighting.clear();
    merged.decor.clear();
    merged.images.clear();
    for f in chain.iter().rev() {
        deep_merge(&mut merged.decor, &f.decor);
        merged.images.extend(f.images.iter().map(|(k, v)| (k.clone(), v.clone())));
        merged.dark = f.dark.or(merged.dark);
        merged.style = f.style.or(merged.style);
        deep_merge(&mut merged.shape, &f.shape);
        deep_merge(&mut merged.spacing, &f.spacing);
        deep_merge(&mut merged.text, &f.text);
        deep_merge(&mut merged.lighting, &f.lighting);
        for (k, v) in &f.colors {
            merged.colors.insert(k.clone(), v.clone());
        }
    }
    merged
}

/// Tokens of a merged (complete) theme.
pub fn tokens(f: &ThemeFile) -> Result<Tokens, String> {
    let section = |name: &str, m: &Map<String, Value>| -> Result<Value, String> {
        if m.is_empty() { Err(format!("the theme sets no {name}")) } else { Ok(Value::Object(m.clone())) }
    };
    let shape: Shape = serde_json::from_value(section("shape", &f.shape)?).map_err(|e| format!("shape: {e}"))?;
    let spacing: Spacing =
        serde_json::from_value(section("spacing", &f.spacing)?).map_err(|e| format!("spacing: {e}"))?;
    let text_size: TextSizes = serde_json::from_value(section("text", &f.text)?).map_err(|e| format!("text: {e}"))?;
    let lighting: Lighting =
        serde_json::from_value(section("lighting", &f.lighting)?).map_err(|e| format!("lighting: {e}"))?;
    if !(0.0..=4.0).contains(&lighting.shade) || !(0.0..=4.0).contains(&lighting.sheen) {
        return Err("lighting: shade and sheen go from 0 to 4".into());
    }
    let mut t = Tokens {
        dark_mode: f.dark.ok_or("the theme does not say whether it is dark")?,
        glass: f.style.ok_or("the theme has no style")? == Style::Glass,
        bevel: shape.bevel,
        radius: shape.radius,
        window_radius: shape.window_radius,
        menu_radius: shape.menu_radius,
        window_shadow: shape.window_shadow,
        popup_shadow: shape.popup_shadow,
        spacing,
        text_size,
        lighting,
        ..Tokens::default()
    };
    let mut done: BTreeMap<&str, Vec<Color32>> = BTreeMap::new();
    for (key, ..) in COLOR_KEYS {
        let colors = resolve_key(f, key, &mut done, &mut BTreeSet::new())?;
        if let Some(slots) = t.colors_mut(key) {
            slots.copy_from_slice(&colors);
        }
    }
    Ok(t)
}

/// The colours of `key`, resolving references (`visiting` catches loops).
fn resolve_key<'a>(
    f: &'a ThemeFile,
    key: &str,
    done: &mut BTreeMap<&'a str, Vec<Color32>>,
    visiting: &mut BTreeSet<String>,
) -> Result<Vec<Color32>, String> {
    if let Some(c) = done.get(key) {
        return Ok(c.clone());
    }
    let (stored_key, value) = f.colors.get_key_value(key).ok_or_else(|| format!("no colour for {key}"))?;
    let len = COLOR_KEYS
        .iter()
        .find(|(k, ..)| *k == key)
        .map(|(_, n, _)| *n)
        .ok_or_else(|| format!("{key} is not a colour key"))?;
    if !visiting.insert(key.to_string()) {
        return Err(format!("colour {key} refers to itself"));
    }
    let colors = resolve_value(f, key, value, len, done, visiting)?;
    visiting.remove(key);
    done.insert(stored_key.as_str(), colors.clone());
    Ok(colors)
}

fn resolve_value<'a>(
    f: &'a ThemeFile,
    key: &str,
    value: &Value,
    len: usize,
    done: &mut BTreeMap<&'a str, Vec<Color32>>,
    visiting: &mut BTreeSet<String>,
) -> Result<Vec<Color32>, String> {
    let mut one = |s: &str, whole: bool| -> Result<Vec<Color32>, String> {
        let fade = |c: Color32, k: f32| if k == 1.0 { c } else { c.gamma_multiply(k) };
        match Term::parse(s).map_err(|e| format!("colour {key}: {e}"))? {
            Term::Literal(c, k) => Ok(vec![fade(c, k)]),
            Term::Ref(r, index, k) => {
                if !COLOR_KEYS.iter().any(|(c, ..)| *c == r) {
                    return Err(format!("colour {key} refers to {r}, which is not a colour key"));
                }
                let target = resolve_key(f, &r, done, visiting)?;
                let picked = match index {
                    Some(i) => vec![*target.get(i).ok_or_else(|| format!("colour {key}: {r} has no colour [{i}]"))?],
                    None if target.len() == 1 || whole => target,
                    None => return Err(format!("colour {key}: {r} is a list; pick one colour with @{r}[0]")),
                };
                Ok(picked.into_iter().map(|c| fade(c, k)).collect())
            }
        }
    };
    let colors = match value {
        Value::Array(items) => {
            let mut v = Vec::new();
            for item in items {
                v.extend(one(item.as_str().ok_or_else(|| format!("colour {key}: expected colour strings"))?, false)?);
            }
            v
        }
        Value::String(s) => one(s, len > 1)?,
        _ => return Err(format!("colour {key}: expected a colour string")),
    };
    if colors.len() != len {
        return Err(format!("colour {key}: expected {len} colour(s), found {}", colors.len()));
    }
    Ok(colors)
}

/// The tokens of theme `id`, its parents found by `lookup`.
pub fn resolve<'a>(id: &str, lookup: &dyn Fn(&str) -> Option<&'a ThemeFile>) -> Result<Tokens, String> {
    let chain = chain(id, lookup)?;
    tokens(&merge(&chain)).map_err(|e| format!("Theme \"{}\": {e}", chain[0].name))
}

/// A theme file as text: the fixed fields first, colours in [`COLOR_KEYS`] order (unknown keys
/// last), one per line, then the pictures, one per line.
pub fn to_text(f: &ThemeFile) -> String {
    let mut head = f.clone();
    head.colors.clear();
    head.images.clear();
    let mut text = serde_json::to_string_pretty(&head).unwrap_or_default();
    let line = |k: &str, v: String| format!("    {}: {v}", Value::from(k));
    let known = COLOR_KEYS.iter().map(|(k, ..)| *k).filter(|k| f.colors.contains_key(*k));
    let colors: Vec<String> = known
        .chain(f.unknown_colors())
        .map(|k| line(k, serde_json::to_string(&f.colors[k]).unwrap_or_default()))
        .collect();
    let images: Vec<String> = f.images.iter().map(|(k, v)| line(k, Value::from(v.as_str()).to_string())).collect();
    for (name, lines) in [("colors", colors), ("images", images)] {
        if lines.is_empty() {
            continue;
        }
        text.truncate(text.trim_end().trim_end_matches('}').trim_end().len());
        text.push_str(&format!(",\n  \"{name}\": {{\n"));
        text.push_str(&lines.join(",\n"));
        text.push_str("\n  }\n}");
    }
    text + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(files: &'a [ThemeFile]) -> impl Fn(&str) -> Option<&'a ThemeFile> + 'a {
        move |id| files.iter().find(|f| f.id == id)
    }

    fn with_root(extra: &[&str]) -> Vec<ThemeFile> {
        let mut v = vec![parse(include_str!("../../themes/classic.json")).unwrap()];
        v.extend(extra.iter().map(|t| parse(t).unwrap()));
        v
    }

    #[test]
    fn colours_parse() {
        assert_eq!(parse_color("#ff8000"), Some(Color32::from_rgb(255, 128, 0)));
        assert_eq!(parse_color("#f80"), Some(Color32::from_rgb(255, 136, 0)));
        assert_eq!(parse_color("#ffffff1f"), Some(Color32::from_white_alpha(31)));
        for bad in ["ff8000", "#ff80", "#gg0000", "#ff800012ab", ""] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
        assert_eq!(color_hex(Color32::from_rgb(1, 2, 255)), "#0102ff");
    }

    #[test]
    fn a_small_theme_inherits_the_rest() {
        let files = with_root(&[
            r##"{"format":"wavestorm-theme/1","name":"Night Shift","colors":{"face":"#202020","select":"@arrow","grid":"@face*0.5"}}"##,
        ]);
        let t = resolve("night-shift", &lookup(&files)).unwrap();
        let root = resolve("classic", &lookup(&files)).unwrap();
        assert_eq!(t.face, Color32::from_rgb(32, 32, 32));
        assert_eq!(t.select, root.arrow);
        assert_eq!(t.grid, Color32::from_rgb(32, 32, 32).gamma_multiply(0.5));
        // References follow the child: the root's widget fill is `@face`.
        assert_eq!(t.widget_fill, t.face);
        assert_eq!(t.text, root.text);
    }

    #[test]
    fn mistakes_are_reported() {
        let cases = [
            (r#"{"format":"wavestorm-theme/2","name":"x"}"#, "newer"),
            (r#"{"format":"other","name":"x"}"#, "not a theme"),
            (r#"{"format":"wavestorm-theme/1","name":" "}"#, "name"),
            (r#"{"format":"wavestorm-theme/1","name":"x","id":"Bad Id"}"#, "id"),
            (r#"{"format":"wavestorm-theme/1","name":"x","colors":{"face":"red"}}"#, "not a colour"),
            (r##"{"format":"wavestorm-theme/1","name":"x","colors":{"subcat":["#000"]}}"##, "2 colour"),
            (r#"{"format":"wavestorm-theme/1","name":"x","colors":{"face":"@text*2"}}"#, "between 0 and 1"),
            (r#"{"format":"wavestorm-theme/1","name":"x","colour":{}}"#, "unknown field"),
        ];
        for (text, want) in cases {
            let e = parse(text).unwrap_err();
            assert!(e.contains(want), "{text}: {e}");
        }
        let files = with_root(&[
            r#"{"format":"wavestorm-theme/1","name":"loop","colors":{"face":"@light","light":"@face"}}"#,
            r#"{"format":"wavestorm-theme/1","name":"unknown ref","colors":{"face":"@nothing"}}"#,
            r#"{"format":"wavestorm-theme/1","name":"orphan","extends":"missing"}"#,
            r#"{"format":"wavestorm-theme/1","name":"a","extends":"b"}"#,
            r#"{"format":"wavestorm-theme/1","name":"b","extends":"a"}"#,
            r#"{"format":"wavestorm-theme/1","name":"list","colors":{"face":"@subcat"}}"#,
            r#"{"format":"wavestorm-theme/1","name":"bad shape","shape":{"bevel":"yes"}}"#,
        ]);
        for (id, want) in [
            ("loop", "refers to itself"),
            ("unknown-ref", "not a colour key"),
            ("orphan", "not installed"),
            ("a", "extends itself"),
            ("list", "is a list"),
            ("bad-shape", "shape"),
        ] {
            let e = resolve(id, &lookup(&files)).unwrap_err();
            assert!(e.contains(want), "{id}: {e}");
        }
    }

    #[test]
    fn unknown_colours_are_ignored() {
        let files = with_root(&[r##"{"format":"wavestorm-theme/1","name":"future","colors":{"hologram":"#123456"}}"##]);
        assert_eq!(files[1].unknown_colors(), ["hologram"]);
        assert!(resolve("future", &lookup(&files)).is_ok());
    }

    #[test]
    fn text_round_trips() {
        let files = with_root(&[]);
        let again = parse(&to_text(&files[0])).unwrap();
        assert_eq!(again, files[0]);
    }
}
