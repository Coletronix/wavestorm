# Themes

Every colour, corner radius, shadow and font size WAVEStorm draws with comes from a theme file.
The four built-in themes (Classic, Modern Light, Modern Dark, Iridescent Glass) are such files,
in [`crates/ui/themes/`](../crates/ui/themes/), and you can add your own: a theme is one small
JSON file you can share, or several in a `.zip`.

## Using themes

- **View > Theme** lists the themes; **Import Theme...** at the bottom adds a theme file
  (`.json`) or a zip of theme files and switches to it.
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
several, zip them (a theme in the zip may extend another in it). **Export...** writes a theme
that stands alone: a theme extending one of your own themes is exported with that theme's values
folded in.
