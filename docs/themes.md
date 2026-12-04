# Themes

Every colour, corner radius, shadow and font size WAVEStorm draws with comes from a theme file.
The four built-in themes (Classic, Modern Light, Modern Dark, Iridescent Glass) are such files,
in [`crates/ui/themes/`](../crates/ui/themes/), and you can add your own: a theme is one small
JSON file you can share, or several in a `.zip`. A theme can also bring pictures: frames,
backgrounds, ornaments, node art and icons ([Pictures](#pictures)).

## Using themes

- **View > Theme** lists the themes; **Import Theme...** at the bottom adds a theme file
  (`.json`) or a zip of theme files (and their pictures) and switches to it.
- **Settings > General > Appearance** lists them too, with **Import Theme...**, **Export...**
  (saves the selected theme as a file: a built-in one is a good starting point for your own),
  and **Remove** for themes you added.
- On the desktop your themes are the `.json` files in the `themes` folder of WAVEStorm's
  configuration folder (`~/.config/wavestorm/themes` on Linux and macOS,
  `%APPDATA%\wavestorm\themes` on Windows). **Open Folder** opens it; you can drop theme files in
  there or edit them, then press **Reload**. In the browser, imported themes are kept in the
  browser's storage.

A theme that can't be used (for example because the theme it extends was removed) gives way to
Classic, and the status line says why.

## Making your own theme, step by step

1. **Start from a theme you like.** Make a new text file, `my-theme.json`, that names it in
   `extends` (`classic`, `modern`, `modern-dark` or `glass`) and changes one colour:

   ```json
   {
     "format": "wavestorm-theme/1",
     "name": "My Theme",
     "extends": "modern",
     "colors": { "canvas": "#f6efe1" }
   }
   ```

   Everything you leave out comes from the theme you extend. To see every key with its value,
   pick that theme in **Settings > General > Appearance** and press **Export...**.

2. **Install it.** **View > Theme > Import Theme...** and pick the file; WAVEStorm switches to
   it. Importing a file with the same name again replaces it, so you can edit and re-import as
   often as you like. On the desktop you can instead save the file straight into the themes
   folder (**Settings > General > Appearance > Open Folder**) and press **Reload** after each
   edit.

3. **Change colours.** The [colour keys](#colour-keys) below say what each one paints; start with
   `face` (window and panel background), `text`, `canvas` (diagram background), `select` and
   `arrow`. For a dark theme, extend `modern-dark` (or set `"dark": true`). Shapes, spacing and
   font sizes are in [Writing a theme](#writing-a-theme).

4. **Add pictures (optional).** Put the theme file and its pictures in a folder, name the
   pictures in a `decor` section ([Pictures](#pictures)), then zip the folder's contents
   (Windows: select them, right-click > Send to > Compressed folder; macOS: right-click >
   Compress; Linux: `zip -r my-theme.zip .` inside the folder) and import the zip. SVG pictures
   stay sharp at any size; draw them with shapes and paths (text in an SVG is not drawn).

5. **Check it.** Open a report, an edit window and a chart, and try a selected node and one with
   an error (a red outline): text must stay readable on every background. In the glass style,
   `lighting` sets how strong shadows and sheens are.

6. **Share it.** **Export...** writes your theme as one file (pictures included) to send to
   anyone; they import it the same way.

A complete example with pictures is in
[`docs/theme-example/tide-pool/`](theme-example/tide-pool/): sand and sea-glass colours on
Modern Light, rope-trimmed windows, a wave pattern on the diagram, a shell in its corner, water
inside the pond symbols and a lifebuoy Help icon. Zip the contents of that folder and import it
to try it.

![The Tide Pool example theme](screenshots/theme-example.png)

Developers can preview a theme without opening the app:
`cargo run -p wavestorm-ui --example snapshot -- --theme my-theme.zip --out preview.png --do "report:1P"`.

## Writing a theme

A theme names the theme it builds on and sets only what it changes:

```json
{
  "format": "wavestorm-theme/1",
  "name": "Night Shift",
  "extends": "modern-dark",
  "description": "Modern Dark with warm routing arrows.",
  "author": "Your Name",
  "colors": {
    "canvas": "#101418",
    "arrow": "#ffcc66",
    "select": "@arrow",
    "grid": "@canvas*0.8"
  }
}
```

| Field | Meaning |
|---|---|
| `format` | Always `"wavestorm-theme/1"`. |
| `name` | Shown in menus, 1 to 80 characters. |
| `id` | Optional: lower-case letters, digits and `-`. Made from the name when left out (`"Night Shift"` → `night-shift`). Importing a theme with the id of one you already have replaces it; the built-in ids (`classic`, `modern`, `modern-dark`, `glass`) can't be used. |
| `extends` | The id of the theme this one builds on: a built-in theme or one of yours. Left out, a theme extends `classic`. |
| `description`, `author` | Optional; the description is the tip in the theme menus. |
| `dark` | `true` for light ink on dark faces: egui's dark widgets, and dark glyph inks (the delete cross, arrows, IDF bars and others marked below) lifted toward white until they read. The logo is lightened too. |
| `style` | `"classic"` (menu bar, toolbars, tool columns) or `"glass"` (the Iridescent Glass layout, with glass surfaces, icons and nodes). The style is how things are drawn; the colours still come from the theme. |
| `shape` | `bevel` (Windows-classic 3-D bevels), `radius` (widget corners), `window_radius`, `menu_radius`, and `window_shadow` / `popup_shadow` as `{"offset": [x, y], "blur": n, "spread": n}`. |
| `spacing` | `item` (`[x, y]` gap between widgets), `button_padding` (`[x, y]`), `interact_height`, `menu_margin`, `window_margin`, `floating_scrollbars`. |
| `text` | Font sizes in points: `body`, `button`, `small`, `monospace`, `heading`. |
| `lighting` | `shade` and `sheen`, 0 to 4 (1 is the built-in look, 0 turns it off): the strength of shadows and shaded sides, and of sheens, glints and lit edges, on glass surfaces, gems, tubes and 3-D charts. Their colours are `shade_color` and `sheen_color`. A light glass theme reads better with a weaker, tinted shade. |
| `colors` | Colour keys (below) to colours. |

Sections merge key by key down the chain, so `"shape": {"window_shadow": {"blur": 12}}` changes
only the blur. Classic sets everything, so a theme only lists what it changes.

### Colours

- `#rrggbb`, `#rgb`, or `#rrggbbaa` with an alpha (`00` transparent to `ff` opaque).
- `@key` is the value of another key of the same theme, after inheritance: Classic's
  `"widget_fill": "@face"` makes a child theme's controls follow its own `face`. For a key that
  takes a list, `@key[0]` is its first colour.
- Either may end in `*f` to fade it, `f` from 0 to 1 (`"@shadow*0.6"`).
- Keys marked *list of n* take a list of exactly n colours.

Unknown colour keys are ignored (so a theme written for a newer WAVEStorm still loads); other
mistakes are reported when you import the file, naming the key.

To see every value of a built-in theme, export it, or read the files in
[`crates/ui/themes/`](../crates/ui/themes/): `classic.json` lists every key.

## Pictures

A theme can decorate with pictures: bead or rhinestone frames around windows and buttons, a
quilted background, ornaments pinned to corners, art inside the node symbols and its own toolbar
icons. The built-in themes have none.

The easy way to make one is a zip: the theme file plus its pictures (PNG, JPEG, WebP or SVG),
named in the theme's `decor` by their path in the zip, relative to the theme file:

```text
bedazzled.zip
  bedazzled.json
  pictures/rhinestones.svg
  pictures/quilt.svg
  pictures/heart.svg
  pictures/gem-pink.svg
```

```json
{
  "format": "wavestorm-theme/1",
  "name": "Bedazzled",
  "extends": "glass",
  "decor": {
    "window": { "image": "pictures/rhinestones.svg", "slice": 16, "width": 14, "outset": 6 },
    "backdrop": { "image": "pictures/quilt.svg", "scale": 1.5 },
    "canvas": { "image": "pictures/quilt.svg", "scale": 1.5, "opacity": 0.3 },
    "ornaments": [
      { "image": "pictures/heart.svg", "on": "window", "at": "top-left", "size": 30, "offset": [3, 3] }
    ],
    "nodes": { "subcat": { "image": "pictures/gem-pink.svg" } },
    "icons": { "help": "pictures/heart.svg" }
  }
}
```

Importing the zip puts the pictures into the theme file itself (an `images` section of
`data:` URLs, after the colours), so the installed theme, and what **Export...** writes, is one
file that stands alone. You can also write `images` yourself:
`"images": {"heart": "data:image/svg+xml;base64,..."}`, and refer to `"heart"`.

| `decor` key | What it draws |
|---|---|
| `window` | A frame around every window, over its edge. |
| `panel` | A frame around panels: the glass rails and tool dock, and the start page's card. |
| `button` | A frame around push buttons (OK, Cancel, ...). |
| `key` | A frame around toolbar buttons. |
| `backdrop` | A picture behind everything (glass style: where the aurora is). |
| `canvas` | A picture behind the routing diagram, at most 50% opaque. |
| `chart` | A picture behind charts, at most 35% opaque. |
| `ornaments` | A list of pictures pinned to every window, panel or the canvas. |
| `nodes` | Art inside node symbols, by kind: `subcat`, `reach`, `pond`, `catch_basin`, `link`. |
| `icons` | Pictures replacing toolbar icons, by name (below). |

A **frame** (`window`, `panel`, `button`, `key`) is one picture cut into nine pieces, like a
CSS border image: `slice` says where to cut, in the picture's pixels (SVG units) from its left,
top, right and bottom edges (one number for all four, or `[l, t, r, b]`). The corners are drawn
as they are, the edges repeat their piece along the sides (whole copies, so beads stay round),
and the middle is left out unless `"center": true`. `width` is how wide the frame is drawn in
points (the slice, when left out), `outset` how far outside the rectangle it sits (negative:
inside), and `opacity` 0 to 1.

A **background** (`backdrop`, `canvas`, `chart`) has `mode`: `"tile"` (the default: repeated,
`scale` times its own size), `"stretch"` or `"cover"` (filled in proportion, the overflow cut
off), and `opacity`.

An **ornament** has `on` (`"window"`, `"panel"` or `"canvas"`), `at` (`top-left`, `top`,
`top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right`; the picture is
centred there), `size` in points (a width, or `[w, h]`), `offset` (`[x, y]`) and `opacity`.

**Node art** is cut to the node's own outline, so a subcatchment is still a hexagon and a pond a
triangle: only what is inside changes, and the number is drawn over it. `opacity` is optional.
In the glass style the art sits on the gem's top face, under its sheen.

**Icon names:** `zoom-in`, `zoom-out`, `zoom-fit`, `zoom-selected`, `find`, `delete`, `edit`,
`report`, `compare`, `project-report`, `print`, `print-diagram`, `calculator`, `units`,
`land-use`, `diagram-settings`, `general`, `idf`, `notes`, `help`, `messages`, `underlay`,
`calibrate`, `trace`, `pond`, `measure`, `tc-path`, `sub-area`, `place-underlay`, `pointer`,
`undo`, `redo`, `open`, `save`, `new`. An icon the theme doesn't give stays as drawn.

A child theme inherits its parent's decor; set an entry to `null` to remove it
(`"decor": {"canvas": null}`).

**Limits.** Pictures are checked before they are used: at most 64 in a theme, 1 MB each, 2048
pixels (SVG units) on a side and 4 million pixels; a theme file is at most 16 MB and a zip may
unpack to 32 MB. SVG pictures are drawn without text (turn text into paths) and never load
anything they link to: files, web addresses and pictures embedded inside them are left out. A
picture that can't be read stops the import with a message naming it.

## Colour keys

### Windows and controls

| Key | Colours |
|---|---|
| `face` | Dialog and chrome faces. |
| `light` | Bevel highlight; hovered controls on flat themes. |
| `shadow` | Bevel shadow; borders on flat themes. |
| `dark` | Bevel dark shadow. |
| `field` | Text fields and list backgrounds. |
| `text` | Text. |
| `text_dim` | Secondary text. |
| `text_disabled` | Text of controls that can't be used. |
| `select` | Selection: menu highlight, selected rows. |
| `select_text` | Text on the selection. |
| `caption` | Window caption gradient start (bevelled themes). |
| `caption_end` | Window caption gradient end. |
| `caption_text` | Window caption text. |
| `caption_drop` | The water drop on window captions (classic style). |
| `close_hover` | A hovered close box (flat themes). |
| `note`, `hint`, `warning`, `error` | Message severities (Messages window, warnings in dialogs). |
| `widget_static_fill`, `widget_static_line` | Fill and border of things that can't be clicked (labels, frames). |
| `widget_fill`, `widget_line` | Idle controls. |
| `widget_hover_fill`, `widget_hover_line` | Hovered controls. |
| `widget_press_fill`, `widget_press_weak_fill`, `widget_press_line` | Pressed controls (`weak` is the button face). |
| `widget_open_fill`, `widget_open_line` | Open menus and combo boxes. |
| `selection`, `selection_line` | Selected text and selectable rows. |
| `hyperlink` | Links. |
| `window_line` | Window border. |
| `window_shadow_color`, `popup_shadow_color` | Shadows under windows and popups. |

### Diagram

| Key | Colours |
|---|---|
| `canvas` | The diagram background. |
| `grid` | The diagram grid. |
| `arrow`, `arrow_secondary`, `arrow_tertiary` | Primary, secondary and tertiary routing arrows. |
| `subcat` | *list of 2*: subcatchment symbol fill and outline. The outline also draws sheet flow and subcatchment outlines. |
| `reach` | *list of 2*: reach symbol fill and outline (also shallow concentrated flow). |
| `pond` | *list of 2*: pond symbol fill and outline (also channel flow and pond footprints). |
| `catch_basin` | *list of 2*: catch basin symbol fill and outline. |
| `link` | *list of 2*: link symbol fill and outline. |
| `node_text` | Lettering on node symbols. |
| `label_text` | Node names under the symbols. |
| `problem` | The ring around a node with a calculation problem (classic style). |
| `measure_line` | Lines drawn while calibrating, georeferencing or measuring. |
| `aoi` | The soil survey's area of interest. |
| `subarea` | *list of 8*: drawn sub-areas, by Area row (lifted on dark themes). |
| `soil_label` | Soil map unit labels. |
| `cn_label` | Curve-number labels in drawn areas. |
| `label_halo` | The halo behind diagram labels (curve numbers, Tc path letters). |
| `flow_pipe`, `flow_lake` | Tc path legs of pipe and lake flow (lifted on dark themes). |
| `rubber_band` | The rectangle of a drag selection. |

### Reports and sketches

| Key | Colours |
|---|---|
| `chart_bg` | Chart background. |
| `chart_plot` | Chart plot area. |
| `chart_grid` | Chart grid lines. |
| `chart_title` | Chart titles. |
| `series` | *list of 6*: hydrographs in order (inflow, outflow, primary, secondary, tertiary, discarded); curve reports cycle through them. |
| `runoff` | A subcatchment's runoff hydrograph. |
| `storm_curve` | The storm distribution preview. |
| `chart_mark`, `chart_mark_text` | Marker lines on charts (limits, maximum elevations) and their labels. |
| `peak_tag`, `peak_tag_text` | Peak labels on charts. |
| `legend`, `legend_text`, `legend_line` | Chart legend box fill, text and border. On dark themes the swatches are edged in their own colour. |
| `profile_water`, `profile_flow_path`, `profile_device` | The pond profile sketch: water, flow path and outlet devices (the last two lifted on dark themes). |
| `section_water` | Water in the reach report's cross-section. |
| `channel_water` | Water in the reach editor's cross-section. |
| `outlet_water`, `outlet_fill`, `outlet_plate` | The outlet editor's sketch: the opening, the filled part of a culvert, the plate around orifices. |
| `chamber_ink`, `chamber_water` | Chamber Wizard layout lines (lifted on dark themes) and water. |

### Toolbar icons (classic style)

Inks marked *lifted* are mixed toward white on dark themes until they read.

| Key | Colours |
|---|---|
| `icon_lens` | The zoom lens. |
| `icon_paper_ink` | Dark ink on light parts: lens signs, page letters, ruler ticks, the clock outline, the pointer outline. |
| `icon_paper` | Paper and pages, the clock face, the disk label. |
| `icon_paper_rule` | Ruled lines on pages. |
| `icon_zoom`, `icon_zoom_fill` | Zoom-to-fit frame and arrows, and its fill. |
| `icon_find_lens` | Find's binocular lenses. |
| `icon_delete` | The delete cross (lifted). |
| `icon_pencil` | Edit's pencil. |
| `icon_chart_paper`, `icon_chart_line`, `icon_chart_line2` | Report and Compare icons: paper and the two curves. |
| `icon_bullet` | Bullets on the Project Report icon. |
| `icon_printer`, `icon_print_dot` | The printer body, and the dot on Print Diagram. |
| `icon_calculator`, `icon_calc_display`, `icon_calc_key` | Calculator body (lifted), display and keys. |
| `icon_tree`, `icon_grass` | Land use: tree (lifted) and grass. |
| `icon_general` | General's sliders (lifted). |
| `icon_idf` | *list of 3*: the IDF bars (lifted). |
| `icon_help`, `icon_help_mark` | Help: box and question mark. |
| `icon_messages`, `icon_messages_mark` | Messages: box and exclamation mark. |
| `icon_map`, `icon_map_line` | Background pictures: land and contour. |
| `icon_ground` | The pond icon's ground line (lifted). |
| `icon_ruler` | Measure's ruler. |
| `icon_arrow` | Undo, redo, place-background arrows and the Tc path (lifted). |
| `icon_clock_hands` | The Tc clock's hands. |
| `icon_subarea`, `icon_subarea_line` | The sub-area icon's inner shape. |
| `icon_pointer` | The select pointer. |
| `icon_folder`, `icon_folder_front` | Open: folder back and front. |
| `icon_disk`, `icon_disk_shutter` | Save: disk (lifted) and shutter. |

### Glass style

Used when `"style": "glass"`. Its lighting comes from `shade_color`, `sheen_color` and the
`lighting` section; the 3-D hydrograph charts use them in every style.

| Key | Colours |
|---|---|
| `glass_iris` | *list of 5*: the iridescent gradient (cyan, blue, violet, rose, amber) of rims, icons, glows and beads; the backdrop's glows. |
| `glass_backdrop` | The backdrop behind the rails and canvas. |
| `glass_canvas_tint` | The colour the canvas fades from at its top. |
| `glass_slab_side`, `glass_slab_side_selected` | The visible thickness of glass slabs, idle and selected. |
| `glass_lip` | The thickness under glass windows. |
| `glass_disabled` | The veil over disabled tool buttons. |
| `glass_caption_hover` | A hovered caption box other than close. |
| `glass_icon_under` | The underside of glass icon bodies. |
| `glass_icon_base` | *list of 2*: the opaque base of glass icon bodies, top and bottom. |
| `glass_icon_amber` | The shape inside the sub-area icon. |
| `shade_color` | Shadows and shading (black in the built-in themes); strength `lighting.shade`. |
| `sheen_color` | Sheens, glints and lit edges (white in the built-in themes); strength `lighting.sheen`. |

## Sharing

A theme is its `.json` file: send it, attach it to an issue, or put it in a repository. To share
several, zip them (a theme in the zip may extend another in it), with any pictures they use. **Export...** writes a theme
that stands alone: a theme extending one of your own themes is exported with that theme's values
folded in.
