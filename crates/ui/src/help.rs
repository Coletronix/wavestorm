//! Built-in help: short topics on using the program and on the methods it implements.

use crate::theme::Tokens;
use crate::widgets;
use egui::{RichText, vec2};

pub struct Topic {
    pub id: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

pub const TOPICS: &[Topic] = &[
    Topic {
        id: "start",
        title: "Getting started",
        body: "A project is a routing diagram of nodes. Drag a Subcat, Reach, Pond or Link from the palette on the left onto the diagram, \
then double-click it (or right-click > Edit) to describe it.\n\n\
Each node's primary outflow is the arrow leaving it. Drag the arrowhead onto another node to route the flow there; drop it on empty space to remove it. \
Ponds and links also have secondary (dashed red) and tertiary (dashed green) outflows: select the node to see their handles.\n\n\
Results are recalculated after every change. Double-click a described node to open its report; reports stay open and update live.\n\n\
Choose the rainfall event in the toolbar. Set the storm, depths, time span and methods under Settings > Calculation.",
    },
    Topic {
        id: "mouse",
        title: "Mouse and keyboard",
        body: "Wheel: zoom about the pointer.  Middle-drag or Space+drag: pan.  Shift+wheel: pan sideways.\n\
Click: select a node.  Ctrl/Shift+click: add to the selection.  Drag on empty space: select with a rectangle.\n\
Drag a node: move the selection.  Ctrl+drag: clone the selection.\n\
Drag an arrowhead: reroute.  Double-click: report.  Right-click: node menu, or on empty space paste, create a node there, select or zoom.\n\
Delete: delete the selection.  Ctrl+C / Ctrl+X / Ctrl+V: copy, cut, paste nodes (pasted at the pointer when it is on the diagram; a copy takes the data, not the drawn outline or Tc path).  Ctrl+Z / Ctrl+Y: undo, redo.\n\
Ctrl+S: save.  Ctrl+O: open.  Ctrl+N: new project.  Esc: cancel a drawing tool.\n\n\
In charts, drag down-right to zoom into a region and drag up-left to restore the full view.",
    },
    Topic {
        id: "runoff",
        title: "Runoff: SCS (TR-20) unit hydrograph",
        body: "Runoff depth follows the SCS runoff equation  Q = (P - Ia)^2 / (P - Ia + S),  S = 1000/CN - 10,  Ia = (Ia/S) x S  (Ia/S = 0.2 by default).\n\n\
The runoff hydrograph is built by convolving each increment of rainfall excess with the NRCS curvilinear dimensionless unit hydrograph (NEH Part 630, Table 16-1, peak rate factor 484, or a gamma unit hydrograph for another peak factor). \
The unit duration is 0.133 Tc, so the time to peak is Tp = 0.0665 Tc + 0.6 Tc. The convolution runs on an internal step no longer than the unit duration and is sampled at the calculation step; runoff volume is conserved exactly. \
The response is delayed by 0.09 Tc, calibrated so peak times agree with published results.\n\n\
Reported peaks are interpolated with a parabola through the three highest values, as TR-20 does. \
The time span must cover the whole storm for the volume to equal the runoff equation's depth.",
    },
    Topic {
        id: "resize",
        title: "Automatic pipe and culvert sizing",
        body: "Mark a round pipe reach (reach editor) or a round culvert outlet (outlet editor) with \"Size automatically\". \
Every calculation then sets its diameter to the smallest size in the list on Settings > Calculation > Resize that meets the criterion for the current event, and writes it into the project (Undo restores the previous size).\n\n\
Pipe reach: the peak flow depth may not exceed 98% of the diameter, so the pipe is sized for pipe-full Manning flow. A reach assumes normal flow and ignores inlet control and tailwater; where those matter, model a pond with a culvert outlet instead.\n\
Culvert: the pond's peak water level may not exceed the culvert crown (the outlet crown when the barrel slopes backwards). Several marked culverts in one pond get the same size.\n\n\
With the Flood elevation criterion a reach's flood depth or a pond's flood elevation is the limit instead, where one is defined. \
Nodes are sized in flow order, so each size accounts for the sizes chosen upstream. Message 59 reports each change; if even the largest size fails, it is used and the message is a warning. \
Clear \"Allow sizes smaller\" to only ever increase the sizes entered.",
    },
    Topic {
        id: "cn",
        title: "Curve numbers",
        body: "Each sub-area has an area, a curve number and a description. Use Lookup CN to choose a cover and hydrologic soil group from TR-55 Table 2-2.\n\n\
The composite CN is the area-weighted average, rounded to a whole number unless that is turned off (Settings > Calculation > Advanced). \
Other options compute pervious and impervious runoff separately, or runoff for every CN separately (weighted Q).\n\n\
Areas with CN 98 or more are reported as impervious. Pre-weighted urban covers such as \"1/4 acre lots, 38% imp\" are split into their impervious and pervious parts. \
If the total impervious fraction is under 30% and some impervious covers are marked \"Unconnected\", the TR-55 Figure 2-4 reduction is applied: CNc = CNp + Pimp (98 - CNp)(1 - 0.5R).\n\n\
The antecedent moisture condition (AMC) for each event converts CNs to dry (I) or wet (III) conditions.",
    },
    Topic {
        id: "tc",
        title: "Time of concentration",
        body: "Tc is the sum of the travel times of the flow segments on the Tc tab, each rounded to 0.1 minute.\n\n\
Sheet flow (TR-55):  Tt = 0.007 (nL)^0.8 / (P2^0.5 s^0.4)  hours, L up to 300 ft; McCuen-Spiess limits L to 100 s^0.5 / n.\n\
Shallow concentrated flow:  V = Kv s^0.5  (Kv 20.33 paved, 16.13 unpaved, and the NEH upland values).\n\
Channel or pipe:  Manning's equation at bank-full depth; capacity is reported.\n\
Lag (CN) method:  Tc = L^0.8 (S+1)^0.7 / (1140 Y^0.5)  hours, Y in percent.\n\
Kirpich:  Tc = 0.0078 L^0.77 s^-0.385  minutes times an adjustment factor.\n\
Kerby:  Tc = 1.44 (L N)^0.467 s^-0.235  minutes.\n\
Lake or reservoir:  wave celerity V = (g D)^0.5.\n\
A minimum Tc can be set on the Advanced settings tab.\n\n\
Drawing the flow path: select a subcatchment and use the Tc Flow Path tool (beside Measure, \
or Draw Flow Path on Diagram on the Tc tab, or the node's right-click menu). Click along the \
longest flow path from the hydraulically most distant point to the outlet; every clicked point \
can start a new segment. Double-click or press Enter to finish (Backspace removes the last \
point, Esc cancels); while drawing every point is lettered. Then set each leg's flow type \
and, where it changes, its slope (blank keeps the slope of the leg above). A new segment starts \
wherever the flow type or the slope changes; only segment ends are lettered on the diagram \
(A, B, C…, and the segments are described \"A to B\"), and each leg is coloured by its flow \
type (sheet green, shallow orange, channel blue, pipe violet, lake teal). Sheet flow beyond \
the limit (100 ft by default; TR-55 allows 300 ft) continues as shallow concentrated flow. \
Lengths are measured with the background's calibrated scale; surface (and slope where no leg \
gives one) is copied from an existing segment of the same type when there is one. The path is \
kept with the subcatchment and shown while it is selected; deleting its last segment removes \
it.",
    },
    Topic {
        id: "rainfall",
        title: "Rainfall events and storms",
        body: "Each event names a storm distribution and a total depth, with an antecedent moisture condition and an optional number of back-to-back storms.\n\n\
The NRCS Type I, IA, II and III 24-hour distributions use the published 0.1-hour tables, smoothed with a monotone cubic so short Tc values see realistic intensities; \"Tabular\" versions are unsmoothed for direct TR-20 comparisons. \
6- and 12-hour Type II and III storms are the central part of the 24-hour storms.\n\n\
Duration mode Rescale stretches a storm to a new duration; Trim keeps its central part (recommended for the NRCS types).\n\
More Storms creates custom distributions from mass-curve, intensity or incremental data, or from IDF coefficients (Chicago storm).\n\n\
Rainfall Event Lookup (Settings menu, or Lookup on the Rainfall tab) creates events from a NOAA Atlas 14 precipitation-frequency table: \
download the point estimates (precipitation depth, CSV) for the site from NOAA's Precipitation Frequency Data Server, load the file, \
pick the duration row and the recurrence intervals, then Replace or Add events.",
    },
    Topic {
        id: "reach",
        title: "Reach routing",
        body: "A reach routes a hydrograph through an open channel or pipe under normal-flow conditions.\n\n\
Stor-Ind: level-pool routing with storage = flow area x length and outflow = Manning discharge.\n\
Stor-Ind+Trans: the same, with the outflow translated by the travel time at the peak velocity (length / Vmax).\n\
Muskingum-Cunge: celerity and attenuation parameters from the peak inflow.\n\n\
Inflow above the Manning capacity is reported (hint 55). A full pipe detains the excess at its inlet (warning 76); use a pond with a culvert outlet to model inlet losses and pressure flow.",
    },
    Topic {
        id: "pond",
        title: "Ponds, storage and outlets",
        body: "A pond routes its inflow with the storage-indication (modified Puls) method. Storage can combine prismatoids, cones and cylinders, pipes, arch chambers and custom stage data, with void ratios, multipliers and embedding (a chamber inside a stone bed).\n\n\
Outlet devices: culvert (barrel or inlet control, the lesser of the two), orifice/grate, sharp- and broad-crested weirs (Brater & King coefficients), vee/trapezoidal and custom weirs, exfiltration, rating tables, constant-flow skimmers, pumps, siphons, delayed gates, dam breach and channel outlets.\n\n\
Route a device to another device to build a riser: the downstream device passes no more than its own capacity. Route devices to Secondary or Tertiary to split flows, and exfiltration to Discarded.\n\n\
Tailwater can be free, fixed, a fixed difference below the headwater, or dynamic (Dyn-Stor-Ind routing takes it from the downstream node).\n\
Detention times are reported by the center-of-mass and plug-flow methods. The Sizing tab estimates the storage needed for any allowed discharge.",
    },
    Topic {
        id: "link",
        title: "Links",
        body: "A link sums its inflows and can add a manually entered hydrograph or one imported from a CSV file (first column time, then one column per hydrograph or event).\n\n\
The Advanced tab adjusts the primary outflow: threshold (only flow above it), limit, multiplier, time lag, start and end times and a volume slice. The remainder is the secondary outflow. \
The Elevation tab defines a fixed, tabular or tidal water level that upstream ponds see as tailwater with dynamic routing.",
    },
    Topic {
        id: "site",
        title: "Site location and soils",
        body: "A background can be placed in the real world, so the soil survey can be read for the site.\n\n\
Aerial Photo (Diagram > Background): type an address, or paste the site's latitude and longitude in decimal degrees (\"42.0312, -93.6178\", as \
web maps copy them), press Find, choose the map and its width and height, then Download Background. The maps (United States only):\n\
- Recent aerial imagery (Esri World Imagery): in most places captured within the last year or two, 0.3 to 0.5 m per pixel. It is not public \
domain: keep the credit with printed copies and check Esri's terms of use for your work.\n\
- Aerial imagery (USDA NAIP, from USGS The National Map, public domain): flown every two or three years, about 2 ft per pixel.\n\
- Lidar shaded relief and contours: drawn by WAVEStorm from USGS 3D Elevation Program (3DEP) bare-earth elevations (public domain; 1 m lidar \
where it has been flown, which is most of the country), with contours at an interval suited to the ground and heavier index contours.\n\
- Roads and names over coarse imagery, and the US Topo map (USGS The National Map).\n\
The image arrives placed and to scale, so no calibration is needed. After an aerial image the window and status line say when and by whom it \
was captured. Over an earlier north-up georeferenced background it lines up with the old one; otherwise it fills the view, or keeps the \
diagram's calibrated scale. Address lookup uses OpenStreetMap Nominatim.\n\n\
Ground elevations: with Also get lidar ground elevations checked (or with the lidar relief, or Elevations Only to keep your own georeferenced \
background), the 3DEP bare-earth elevations of the area are kept in the project (feet, NAVD 88; 1 m cells, coarser for areas over about \
4,900 ft). A Tc flow path drawn afterwards takes its slopes from the ground: consecutive legs of one flow type make a segment, whose slope is \
its fall over its length. The Tc Flow Path window shows the ground elevation at each leg's ends; change the flow types and press Slopes from \
Ground to recompute. Where the ground is flat or rises along a segment its slope is set to 0.0005 and flagged; check it. Lidar is bare earth: \
it does not see pipes or culverts under roads, so check slopes across them.\n\n\
Georeference (Diagram > Background): for your own site plan or PDF, click two points whose latitude and longitude you know (property corners, \
road intersections, monuments; far apart is best) and enter them. This sets the background's position, its rotation from north, and its scale \
(replacing a calibration; the dialog shows how much the scale changes, as a check).\n\n\
Soils (Diagram menu): set the area of interest (AOI) by drawing it, or with Around Subcatchments (all subcatchment outlines with a margin), \
then Get Soils. WAVEStorm sends the AOI to NRCS Soil Data Access, the service behind Web Soil Survey, and keeps the soil map units clipped to \
it in the project, with each unit's hydrologic soil group (the dominant-condition rating Web Soil Survey shows). The map units are drawn on the \
diagram coloured by group (A green to D red). Dual groups (A/D, B/D, C/D) count as D unless Site is drained is checked, when the first letter \
applies. Export AOI saves the area as a zipped shapefile for Web Soil Survey's Import AOI, to check the soils there.\n\n\
Apply to Subcatchments splits the Area rows of every subcatchment that has an outline by soil group, with the TR-55 curve number of the row's \
cover for each group. A drawn sub-area uses the soils under its own drawing; the remainder uses the outline less the drawn sub-areas; in a \
subcatchment without drawn sub-areas the typed covers are assumed spread evenly over its outline. Groups covering under 1 % of a row are left \
out, ground the soil map does not cover is shared among the groups found (the result says how much), and a cover with the same curve number on \
every group (pavement, roofs) stays one row on the main group. Rows whose description is not a TR-55 cover are kept as typed. Applying again \
merges the split rows first, so it can be repeated after redrawing or changing the drained setting.\n\n\
Drawing sub-areas along soil lines: while the soils are shown, the points of a sub-area being drawn snap to soil boundaries (their corners \
within 8 pixels, their edges within 6), and two points on the same boundary are joined along it, the shorter way round, so a sub-area can \
follow a soil line with two clicks. The line to the pointer shows the boundary it will follow; Backspace removes points. Press S while drawing, \
or use the box in the Soils window, to turn this on or off.\n\n\
Print > Hydrologic soil group report adds a soil map page and tables of the map units and of each subcatchment's area by group.",
    },
    Topic {
        id: "background",
        title: "Background images and drawing on the diagram",
        body: "Diagram > Background > Load Image or PDF places a site plan, aerial photo or PDF sheet behind the diagram, sized to the part of the diagram in view. \
It starts in Place Background mode: drag the image to move it, drag a corner to resize it, press Enter when done. \
Move / Resize Background (Diagram > Background, the dock, or Background Settings) returns to that mode later. Everything drawn on the diagram moves and \
scales with the background so it stays on it, and the calibration follows the size, so measured areas and lengths do not change. \
Background Settings > Lock position and size prevents moving it by accident.\n\n\
Calibrate the scale: choose Calibrate Scale (ruler button), click two points a known distance apart (a scale bar or dimensioned line) and enter the real distance. \
Drawn areas and Tc lengths are re-measured at the new scale.\n\n\
Trace a subcatchment: choose Trace Subcatchment, click the corners of the drainage area and click the first point again (or double-click, or press Enter). \
A subcatchment is created at the centre of the outline with the measured area; edit it to set ground covers and Tc. Corners snap to the corners of other \
outlines, so neighbouring subcatchments can share boundaries. An existing subcatchment can be given an outline, or a new one, with Draw / Redraw Outline \
(right-click menu or the Area tab).\n\n\
Pond estimator: choose Pond Estimator (Diagram menu or the pond-section button) and click the corners of the top of the pond, then close the outline. \
Enter the elevation of its top, its approximate depth below that, and the side slope (horizontal to 1 vertical; 0 for vertical walls). When the project has \
lidar elevations under the outline (Background > Aerial Photo, lidar relief), the top starts at the lowest ground along the outline, where the pond would spill, \
and the dialog shows the range of ground along it (Use Lowest restores that top). The dialog \
shows the bottom elevation (top less depth), the bottom area and the storage, and how deep the pond could be before its sloping sides meet. OK creates a pond at the centre of the outline whose storage is \
\"Pond estimate\": surface areas of the outline offset inward along the side slope, about every half foot from the bottom to the top, stored by the \
prismatic (average-end-area) formula. The offset is exact for convex outlines and an estimate for others. The pond's edit dialog opens on its Storage \
tab; add its outlets next. Its footprint stays on the diagram; editing its points, or recalibrating the background, re-estimates that storage.\n\n\
Sub-areas: select a subcatchment that has an outline and choose Draw Sub-Area (dock, right-click menu or the Area tab), then click the corners of an area \
of different cover (roofs, pavement, a pond…). Points are kept inside the outline and snap to nearby corners and edges; a sub-area may not overlap another. \
Its area is measured, the Area tab opens with it selected to pick its cover, and the row that was there becomes the remainder: the outline's area less the \
drawn sub-areas, so the rows always add up to the outline. Each drawn sub-area has its own colour on the diagram and on the Area tab; their areas (and \
the remainder's) cannot be typed. Subcatchments without drawn sub-areas work as before.\n\n\
Editing drawings: select the subcatchment. Its outline, sub-areas and Tc path show their points: drag a point to move it, drag the small dot in the middle \
of an edge to add a point there, right-click a point to delete it. Areas, the remainder and the Tc segment lengths (keeping their types, slopes and \
surfaces) update when you let go. An edit that would leave a sub-area outside the outline or overlapping another is undone. Moving the subcatchment's \
symbol moves its drawings with it.\n\n\
Measure Length reports the length of a clicked path.",
    },
    Topic {
        id: "messages",
        title: "Calculation messages",
        body: "Notes describe the calculation. Hints point out conditions worth checking. Warnings indicate results that may not be reliable. Errors stop the calculation.\n\n\
Common messages:\n\
[37] Longer time span advised\n\
[40] Node not described\n\
[43] Pond has no inflow\n\
[45] No runoff\n\
[47] Subcatchment peak exceeds a Tc segment's capacity\n\
[49] Tc less than 2 dt\n\
[55] Reach inflow above Manning capacity\n\
[73] Peak may fall outside the time span\n\
[76] Pipe reach detained water\n\
[82] Early inflow needs an earlier time span\n\
[92] Outlet device above the storage\n\
[93] Storage range exceeded (add a higher stage)\n\
[520] Routing loop\n\
[595] Rainfall not found (import its .hcr file or choose the rainfall library folder in Settings > General)\n\
[700] Exfiltration over the wetted area on storage without sides (stage-area data) passes no flow\n\n\
Click a message to select its node; double-click to open its report.",
    },
    Topic {
        id: "tr20",
        title: "Importing TR-20 input files",
        body: "Project > Import > TR-20 Input File creates a new project from a legacy NRCS TR-20 input deck. The original file is not changed.\n\n\
RUNOFF statements become subcatchments (area in square miles, CN and Tc in hours as given), REACH statements become reaches with the XSECTN rating table, \
RESVOR statements become ponds whose storage and outlet come from the STRUCT table, and ADDHYD statements become links that sum their inflows. \
SAVMOV moves hydrographs between locations; the routing diagram is drawn from the order of the statements.\n\n\
Each COMPUT statement becomes a rainfall event (depth, duration, antecedent runoff condition). RAINFL tables become custom storms and a DIMHYD table becomes the project's unit hydrograph. \
INCREM sets the time step. Composite CNs are not rounded, as in TR-20.\n\n\
Anything that cannot be converted (DIVERT, READHD, BASFLO, INSERT/ALTER/DELETE) or that should be checked is listed in Project Notes, which open after the import. \
Results differ somewhat from TR-20 because reaches are routed by this program's own methods rather than Att-Kin.",
    },
    Topic {
        id: "print",
        title: "Printing and exporting",
        body: "Print > Report (PDF) writes a report with the routing diagram, node listing, area and soil listing, node summaries, hydrograph graphs and optional tabular hydrographs. \
In the browser the PDF downloads; on the desktop you choose where to save it.\n\n\
Project > Export writes the node listing as text or every hydrograph as CSV. Report windows can copy their summary to the clipboard.",
    },
    Topic {
        id: "themes",
        title: "Themes",
        body: "View > Theme switches between the built-in themes and any you have added. Import Theme... adds a theme file (.json) or a zip of themes and their pictures.\n\n\
To make your own: write a small JSON file that names a theme to build on and the colours you want to change, for example\n\
{\"format\": \"wavestorm-theme/1\", \"name\": \"My Theme\", \"extends\": \"modern\", \"colors\": {\"canvas\": \"#f6efe1\"}}\n\
then import it. Importing it again after an edit replaces it. Settings > General > Appearance > Export... saves any theme as a file to start from or to share.\n\n\
A theme can also bring pictures in a zip: bead frames around windows and buttons, a background pattern, ornaments, art inside the node symbols and its own toolbar icons. \
The node symbols keep their shapes, and pictures behind the diagram and charts are kept faint so results stay readable.\n\n\
The full guide, every colour key and an example theme with pictures are in docs/themes.md in the WAVEStorm source (on GitHub).",
    },
];

pub struct HelpState {
    pub topic: usize,
}

impl HelpState {
    pub fn topic(id: &str) -> Self {
        HelpState { topic: TOPICS.iter().position(|t| t.id == id).unwrap_or(0) }
    }
}

pub fn show(ctx: &egui::Context, st: &mut HelpState) -> bool {
    let mut open = true;
    crate::frame::Win::new("WAVEStorm Help").open(&mut open).resizable(true).default_size(vec2(720.0, 460.0)).show(
        ctx,
        |ui| {
            let t = Tokens::get(ui.ctx());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    for (i, topic) in TOPICS.iter().enumerate() {
                        if ui.selectable_label(st.topic == i, topic.title).clicked() {
                            st.topic = i;
                        }
                    }
                });
                let (rect, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), ui.available_height().max(300.0)),
                    egui::Sense::hover(),
                );
                widgets::sunken(ui.painter(), rect, t.field, &t);
                let mut child = ui.new_child(
                    egui::UiBuilder::new().max_rect(rect.shrink(10.0)).layout(egui::Layout::top_down(egui::Align::Min)),
                );
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
                    if let Some(topic) = TOPICS.get(st.topic) {
                        ui.label(RichText::new(topic.title).size(17.0).strong());
                        ui.add_space(6.0);
                        for para in topic.body.split("\n\n") {
                            ui.add(egui::Label::new(para).wrap());
                            ui.add_space(6.0);
                        }
                    }
                });
            });
        },
    );
    open
}
