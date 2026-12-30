# Adaptive families

An adaptive family is modelled and placed as in Revit's Generic Model Adaptive: reference points on a work plane, some made
adaptive and numbered, lines through them and forms made from the lines; an instance is placed by clicking its adaptive points
in order, and dragging one reshapes it. `Family.adaptive` (`adaptive::Definition`) is the one definition: every tool of the
modelling view, every edit in Properties and every command changes it, and the existing `family`, `component`, `modify`,
save/open and Undo paths carry it. There is no graph canvas. Its elements (nodes) have persistent family-local string IDs;
renaming one changes only its display name. A dependency never implies that one element owns another.

## For an agent picking this up

**The goal** is Revit's behaviour for adaptive components, in BIMCraft's own clean-room code: model a Generic Model Adaptive family
in a 3D view (points, adaptive numbering, lines, forms, gizmo), place instances by clicking their points, reshape them by their
grips. When in doubt about how a tool should behave, it should behave as Revit's does; the user tests it against Revit. Nothing
here is copied from Autodesk (the root rules).

**Read, in order:** this page; `crates/core/src/adaptive/mod.rs` (the definition, `Host`, `Operation`, `Placement`, the
evaluator), `adaptive/edit.rs` (every modelling edit and the pointer queries `Evaluation::pick_all` and `pick`), `adaptive/frame.rs` (frames and their
local/project conversions), `adaptive/chain.rs` (curves joined into the chains forms are made of), `adaptive/draw.rs` (the Draw
panel's shapes, made of points and curves), `adaptive/conic.rs` (circles, arcs and ellipses), `adaptive/geometry.rs` (meshes), `adaptive/spline.rs` (splines through points), `adaptive/sweep.rs`
(sweeps and the profiles loaded for them), `adaptive/blend.rs` (swept blends), `adaptive/revolve.rs` (revolves), `adaptive/divided.rs` (divided surfaces, `divide_surface` and `repeat`),
`adaptive/sample.rs` (the ready-made panels); the commands `adaptive_capture`, `adaptive_place`, `adaptive_move`,
`adaptive_evaluate` in `commands.rs`; `Model::component_axes`, `adaptive_placement`, `adaptive_points` in `model.rs`. In the
desktop: `adaptive_view.rs` (the modelling view and its tools, the Forms panel's among them), `adaptive_draw.rs` (the Draw panel's
shapes and Spline Through Points, called from the view), `adaptive_editor.rs` (Properties and the element list), `adaptive_place.rs`
(placing and grips in a plan), and `editor/document.rs`, the family document every family opens as, with its ribbon (the
Forms panel is `forms_panel`, and its Mode panel `form_tool_mode_panel`).

**How the pieces talk.** The Family Editor edits a copy of the family, as all its tabs do, and makes it the project's with the
`family` command on Load into Project; the modelling view's tools are pure edits of that copy's `Definition` (in the core, tested
there), so the window stays thin. In the project, every change is a command (`adaptive_place`, `adaptive_move`, `modify`), so
Undo, scripts and MCP get it too. An instance holds its frames in its own axes (`Component::adaptive`); captured and clicked
frames are the project's and `adaptive_place` converts them.

**Testing while working:** `cargo test -p bimcraft-core --lib adaptive` (the core's adaptive tests, about a second once built)
and `cargo test -p bimcraft-ui-egui adaptive` (the window's). The core is optimised even in a dev build, which makes each build
take minutes; `cargo --config 'profile.dev.package.bimcraft-core.opt-level=0' test …` builds it faster. The whole workspace's tests
take about 25 minutes. To look at an adaptive family's Properties in the three looks, set `BIMCRAFT_ADAPTIVE_UI_DUMP` to a folder (under
`target/`) and run `cargo test -p bimcraft-ui-egui adaptive_editor_visual_preview_in_three_looks`; to look at the ready-made
panels on curved, twisted and square masses, set `BIMCRAFT_DIVIDED_DUMP` to a folder (under `target/`) and run
`cargo test -p bimcraft-core curved_and_framed_panels`, which writes three views and the project; to try it by hand,
`cargo run -p bimcraft`.

**What Revit does**, tool by tool and with its defaults, and where we differ, is in
[adaptive-revit-parity.md](../adaptive-revit-parity.md): read it before changing a tool. **What to do next** is under Status and
next steps, below; each step is a tool of Revit's, with a core test for its edit or
command and a desktop test that drives it as a user would (`tests/adaptive_modelling.rs` shows how: `click_model` at a model
point, the view's buttons by label).

## Try it

1. File > New > Family…, any category; Manage > Adaptive Component > **Make Family Adaptive** (or **Four-Point Panel** for a
   ready-made one; the others are under [ready-made panels](#ready-made-panels)). The family opens as a document of its own,
   taking the window.
2. Create > **Point Element**: click four points on the work plane. **Line**: click them in turn and the first again, closing
   a profile. Or **Rectangle**: click two opposite corners, which makes the four points and the four lines at once.
3. **Extrusion** (the Forms panel) with the profile selected. **Modify**: select the points (Ctrl adds) in the order they should
   be numbered; on **Modify | Reference Points**, **Make Adaptive**. Drag a gizmo arrow to see the form follow. Four lines
   drawn one by one round the points are the same profile; with nothing selected, Extrusion waits for them: click each, then
   Enter.
4. For the other forms: **Line** a rail and, on a Placement Plane square to it, a closed section round its start; select both
   and **Sweep**. Or press **Sweep** with nothing selected, click the rail, Enter, click the section's lines, Enter. **Revolve**
   takes a profile and its axis selected together, or the profile picked the same way, then a click on its axis; **Swept
   Blend** a rail and two sections or more, the same.
5. **Load into Project and Close** (or **Load into Project**, which leaves the document open behind the project): the project
   comes forward at the view the family was opened from, and a family it hadn't is being placed at once, as in Revit
   (Modify | Place Component): click its adaptive points in order. Later, **Component** (CM) with the family places more.
   Select the instance and drag its numbered grips. A load refused says why over the family's view.

`samples/adaptive-panel.json` (the project's Load Family, then Edit Family; a family document's Insert > Load Family nests it, T6a) is a ready panel with four adaptive points on the family's axes (two raised), a warped
extrusion, a reference line and a point hosted on it; `bimcraft-cli run --script
samples/adaptive-panel.txt --save panel.bimc` places two instances of it, the second flexing one frame and its Thickness.

## Modelling as in Revit

An adaptive family is edited as Revit edits a family: a **family document** that takes the whole window
(`editor/document.rs`, `BimApp::family_doc`), the one every family opens as ([families](families.md)): an adaptive family's has
the modelling view and the tools below, another's a 3D preview. The window's title
and title bar name the family and its view. Its own ribbon has Revit's tabs, Create, Insert, View, Manage and Modify, and a
contextual tab for the tool in hand or what is selected, as Revit names them ("Modify | Place Reference Point", "Modify | Place
Lines", "Modify | Reference Points", "Modify | Lines", "Modify | Form", "Modify | Multi-Select"): Modify's panels with the
selection's own; it comes up when it appears or changes, and when a tool of the Forms panel is picked up or takes its rail, and
goes back to the tab it came from. Its panels lay out as Revit's, and a tool
BIMCraft does not have yet shows greyed where Revit has it ("Not in BIMCraft yet"):

- **Select** (Create, Modify, contextual): Modify, and **Filter** while two or more are selected (FE-20, as a family that isn't
  adaptive has it: [families](families.md)). It counts the modelling view's selection by Revit's categories there, each checked
  to keep, Check All and Check None, and OK keeps what is checked selected: the forms, solid or void, a surface or a solid,
  under the family's category (as the Family Category dialog names it, Generic for a generic family), the curves (lines,
  polylines, circles, arcs, ellipses, splines, Bezier curves) Reference Lines, and every point, reference, placement or shape handle, and where two
  meet, Reference Points, in that order whatever the language (`select::adaptive_groups`, `adaptive_kept`). FF, the status
  bar's funnel and Find's Filter Selection open it too, with one thing selected as well, while the Modify tool is in hand: a
  tool of the Forms panel picks curves of its own, and Filter waits for it (`FamilyEditor::filters`). Select Previous and
  Select by ID are not an adaptive family's yet.
- **Properties** (the same): the palette, **Family Category and Parameters** and **Family Types** (dialogs, as Revit's: the
  name and category; the parameters and the types).
- **Draw** (Create, and the contextual tab while drawing): Model, Reference, Plane, then the gallery: Line, Rectangle,
  Inscribed Polygon, Circle, Center-ends Arc, Ellipse, Spline Through Points and Point Element work, all but the first and the
  last as the project's Draw panel's ([the Draw panel's shapes](#the-draw-panels-shapes)); Spline, Pick Lines, Pick Faces are
  greyed, as are Reference and Plane (Spline Through Points also works on points selected, below).
- **Work Plane** (the same): **Set** picks the work plane in the view (as Placement Plane's Pick), **Show** draws it (tinted,
  with a grid); Viewer is greyed.
- **Model**, **Datum** (Create): greyed (Component, Model Text, Level, Reference Plane).
- **Forms** (Create, and the contextual tab with lines selected or one of its tools in hand), as a family that isn't adaptive
  has it, with Patch and Loft where it has Blend: Extrusion, Patch, Loft, Sweep, Revolve, Swept Blend, and **Void Forms** >
  Void Extrusion, Void Loft, Void Sweep, Void Revolve, Void Swept Blend (Patch has no void); the tool in hand is lit. Where
  Revit has one Create Form for an adaptive family, which works out the form from what is selected, a tool for each form is a
  choice of ours ([the study](../adaptive-revit-parity.md) §2.3). While one of them picks its curves, the contextual tab is
  "Modify | Lines", in front even when the tool was picked up on Create, with a **Mode** panel: Finish (as Enter; its word in
  context "mode", the end of picking, not a surface's finish) and Cancel.
- **Test Placement** (Create, BIMCraft's own): Replay Instance, Capture Placement, Apply to Instance, Place Instance.
- **Family** (Insert): Load Family, Save Family, Add to Favorites; **Import** greyed.
- **Graphics**, **Windows** (View) and **Settings** (Manage): greyed.
- **Clipboard**, **Modify**, **Measure** (Modify, contextual): Delete; **Move**, **Copy** and **Rotate**, as Revit's: two clicks in
  the view, on points exactly or on the work plane (Move and Copy from the first to the second; Rotate about the selection's
  centre, square to the work plane, from where the angle starts to where it ends, to the whole degree), then back to Modify,
  the copies selected (`Definition::move_elements`, `copy_elements`, `rotate_elements`: what is selected with what it is built
  on, a line's points, never a point's host; a point hosted on another moves within it, a copied placement point is numbered
  next. A copied line or form brings the points on it, onto its copy; what is drawn on a copied point's plane comes only when
  selected. A copy of a point on a line, a face, an edge or a vertex that isn't copied goes along it (from a vertex, along the
  edges that meet there), to the place nearest where it is put; where that is the original's own place, no copy is made.
  `copy_elements_with` takes Keep host: off, a copy
  on a point or a line that isn't copied is a reference point on the work plane given; one on a form stays on it).
  Align, Offset, the Mirrors, Trim/Extend, Split, Paste and Measure are greyed.
- **Adaptive Component** (contextual, with points selected): Make Adaptive.
- **Draw** (contextual, with two points or more selected): Spline Through Points, a spline through them in the order selected
  ([splines](#splines)).
- **Family Editor** (every tab): Load into Project, Load into Project and Close.

What they ask for is done when the frame ends (`FamilyEditor::ask`, `family_asked`). The docked Properties
palette shows what is selected with Revit's groups (Adaptive Component, Graphics, Identity Data; a type-selector box naming it),
or the family itself; the Project Browser lists the family's views as the template has them (Ref. Level's plans, `{3D}`, the four
elevations: only `{3D}` is drawn yet). The view fills the pane under its tab (whose × is **Close Family**: what was not loaded is
forgotten), with a view control bar (Zoom to Fit), the Options Bar over it (the contextual tab's name; with lines selected and no
other tool of the Forms panel in hand, or Extrusion in hand, the Depth it extrudes), Undo and Redo in the title bar (and Ctrl+Z, Ctrl+Y) stepping through the document's own history
(`Draft`: a drag, a word typed or a dialog's visit is one step; the project's history is not touched), and the status bar saying what the tool
asks for.

The modelling view (`adaptive_view.rs`) is a 3D view drawn as Revit's of a family: a grey ground lighter towards the bottom (on
the drawing's own ground: lighter in a dark interface when the canvas is kept light), Ref. Level a dash-dot outline, the
reference planes dashed green, forms light grey with their edges where their faces fold (`Mesh::folds`), points as black dots,
placement numbers in blue; and a **ViewCube** at the top right (a face clicked looks from that side, `cube_faces`; an edge or a
corner, a band 0.3 of half a face in from its rim, looks from between the faces it joins, 45° over an edge of the top and
35.26° over a corner, and the zone under the pointer is lit on every face that shows it: `Orbit::cube_zone`, `cube_look`; the house
over it is the default view; a drag on it orbits; `Orbit::cube_faces`, shared with the family's {3D}). It opens framing the family and its datums, and is orbited by Shift and the middle button (as Revit's), panned with the middle button, zoomed with the wheel toward the cursor, through the project's 3D view's navigation (`Orbit::zoom` and `Orbit::navigate`, in the view's points); a drag on
empty space draws a selection box, as Revit's: left to right it takes what lies wholly inside it (a solid outline), right to
left what it touches (dashed), Ctrl adding to the selection and Shift taking away (`Evaluation::in_box`, by the rule a
family's plans and elevations box by too, `geom::SelectBox`). It draws the family's
datums: Ref. Level and the reference planes Center (Front/Back) and Center (Left/Right), each the outline of a rectangle
round what the family takes up, named, and the family's own named reference planes the same way, dashed green; and, with Work
Plane > Show, a grid a metre apart on the work plane Point Element and Line draw on. That is Revit's
**Placement Plane**, in the Options Bar while drawing (`WorkPlane`, `Modeller::work_plane`): one of the family's planes (Ref.
Level to begin with) or one of a point's three planes, or **Pick…**, first in the list as in Revit: the next click picks the plane under
the pointer, lit as the pointer passes over it (`Evaluation::pick_plane`: a point's plane under the pointer first, the nearest the
eye, and only where there is none one of the family's, since those fill the room and one in front of a point would hide its planes;
Escape gives up). The family's planes reach 300 mm beyond what the family takes up, and at least 1.5 m from its origin. A point
drawn on one has its axes and keeps it as its Work Plane (`Host::World`'s `plane`); one drawn on a point's plane is hosted on it,
at an offset in it, and follows that point (`Definition::add_point_on`). Properties shows it under Constraints as **Work Plane**.

**Work planes are the family's planes.** An adaptive family has no datums of its own: its work planes are the family's
reference planes (`Family::planes`, [families](families.md#reference-planes)) and its reference lines' four faces, named by a
`PlaneRef` as a form's `host` is (`WorkPlane::Plane`; `WorkPlane::Point` is still a point's own three planes). Placement Plane
and Pick list them as `Planes::listed` does: the datums first, named as Revit names them (`Level : Ref. Level`, `Reference
Plane : Center (Front/Back)`, `Reference Plane : Center (Left/Right)`), then each named plane of the family's own (`Reference
Plane : name`; an unnamed one is not listed, as in Revit), then each reference line's faces (`Reference Line 1 : Horizontal`,
Vertical, Start, End). Working out where one is takes the family's planes and lines (`Planes`, `Family::plane_set`; the
Family Editor keeps them beside the definition it edits); `Planes::default()` knows the three datums. A world point's `plane`
is `{"plane": guid}` or `{"line": guid, "face": …}`; it keeps its own `frame`, so the plane only says where it was drawn. A
point from before the family had reference planes held `"datum": "level" | "front_back" | "left_right"`, which reads as Ref. Level, Center
(Front/Back) and Center (Left/Right) (`plane_or_datum`), whose frames are the ones those datums had, so nothing moves. A plane
a point is drawn on is one of the family's (`Family::check_planes` says which point names one it hasn't), can't be deleted
while the point is on it (`Family::hosted_on`), and takes the point along when the sync gives it a new GUID (`Family::rehost`).
Renaming a family parameter renames it in every formula of the definition, which is where "=" ties a value to one, and in the
forms made of a material parameter (`Definition::rename_parameter`, called by `Family::rename_parameter`).

Its tools:

- **Point Element**: a click on the work plane places a reference point on it (`Definition::add_point_on`); a click on a line
  places a point hosted on it, at the parameter clicked (`add_hosted_point`); a click within 8 px of a point snaps onto it,
  exactly where it falls on the work plane (on that point's own plane, on it at no offset), a square round it showing the snap
  while the pointer is there. Before the click the point it would make shows at the pointer, exactly where the click would
  put it (on the work plane, on the line, or on the point under the pointer), drawn as a reference point is (a hosted one
  smaller) in the accent of what isn't made yet (`Evaluation::point_on`, `point_on_curve`; `Modeller::placing`), as Revit shows
  it under the cursor [unverified].
- **Line**: clicks on points (or on the work plane, which places one) draw a chain through them; a click on the first point again
  closes it into a profile, Enter, Escape or a right click finish it open (`add_chain`). Before each click the point it would
  take shows at the pointer the same way (with Shift, held square to the point before), and the line being drawn runs to it,
  not to the pointer.
- **Rectangle** and **Inscribed Polygon**, the project's tools: two opposite corners, or the centre and a corner (with the
  Options Bar's Radius, the centre alone), make a reference point at each corner and a line from each corner to the next, one
  closed loop for the forms ([the Draw panel's shapes](#the-draw-panels-shapes)).
- **Spline Through Points** from the gallery: clicks on points (or on the work plane, which places one), as Line's; Enter,
  Escape or a right click finish the spline open through two points or more, a click on the first point again closes it
  through three or more (`add_spline`).
- **Make Adaptive** is a toggle, as Revit's: the points selected are made placement points, numbered next in the order they are
  made adaptive and oriented to their host (Revit orients a new one to the instance: [Orients to](#frame-convention)), so the
  points of a panel on a curved surface stand square to it each where it is; if all of them are adaptive already, they go back
  to reference points and the higher numbers close up (`make_adaptive`, `make_reference`).
- **Spline Through Points** on the contextual tab, with two points or more selected: a spline through them, in the order
  selected, then selected itself (`add_spline`).
- **The Forms panel's tools** take curves (lines, polylines, circles, arcs, ellipses, splines, Beziers) and join those that meet end to end into runs,
  whichever way each was drawn ([chains](#chains), `chain::groups`): four lines drawn one by one round a square are one
  closed loop, built as the closed polyline through their points, and a spline is a profile as a polyline is, closed or open.
- **Extrusion**, **Patch** and **Loft** (and Void Extrusion, Void Loft): the curves selected, in the order selected, made into
  the form at once: Extrusion extrudes each run `Depth` (the Options Bar's) along its normal (closed, a solid; open, a surface,
  which a void can't be), Patch spans each closed loop with a surface (a run that doesn't close is refused, saying where),
  Loft runs through two runs or more in the order selected, all closed or all open (`add_extrusion_in`, `add_patch_in`,
  `add_loft_in`). With no curve selected the tool waits, as the status bar says: a click on a curve picks it (again, lets it
  go; points and forms aren't picked), Enter or Finish makes the form, Escape (over the view) or Cancel puts the tool down.
- **Sweep** and **Swept Blend** (and their voids): of the curves selected, one open run is the rail, held, and the closed
  loops stay picked as the section ([sweeps](#sweeps)) or the sections ([swept blends](#swept-blends)): one loop for a sweep,
  two or more for a swept blend, make the form at once; else the tool asks for the rest, those picked. With no open run
  selected, or more than one, the tool picks in two steps: the rail's curves (any selected are picked already), Enter, then
  the section's (Swept Blend's sections'), Enter or Finish. An open section, which sweeps to a surface, is picked so: selected
  with its rail, it would be a second open run. While the rest is picked the rail is drawn dashed in the selection's colour
  and can't be picked again; Escape goes back to it, picked as it was.
- **Revolve** (and Void Revolve): a profile and its axis selected together, one run of curves and one straight line apart from
  it (a line, or an open polyline of two points), make the revolve at once about that line, as Revit's Create Form does. Two
  lone lines, either of which could be the axis, or anything else, go in two steps: the profile's curves (any selected are
  picked already), Enter, then a click on the axis, a straight line in the profile's plane, makes it, all the way round
  ([revolves](#revolves)). Finish is greyed while it waits for the axis; Escape goes back to the profile.
- Cancel puts the tool down, the rail (or the profile) it held and the curves it picked left selected, the rail first; a tool
  of the Forms panel picked up while another is in hand takes back first what that one held.
- Each is a tool in hand (`Draw::Form`: `adaptive_view::start_form`, `form_enter`, `form_escape`, `form_cancel`) that evaluates
  the family with the type's values on the project's axes, as the view shows it. The form made is selected and the tool put down, one
  step of the document's history; one that can't be made leaves everything as it was and the status bar says why, in the
  core's words: made at once, the selection as it was and the tool put down; picked, the tool still in hand to pick again. A
  rail the tool holds loses the curves Undo takes away, and with none left the tool asks for it again. The window no longer
  calls `create_form`, which stays in the core for Rune.
- **Modify** selects the highlighted candidate on a click. Ctrl or Shift toggles it in the selection. Where several elements overlap,
  Tab steps through the points and then the lines in order of distance from the pointer, followed by forms from front to back at that pixel.
  The candidate chosen with Tab stays highlighted while the same elements remain under the pointer, even if their order changes.
  With Modify, the Tab after a line lights [its chain](views-and-graphics.md#tab-and-a-lines-chain), every line joined to it end to end, before going on to what is underneath;
  a click takes the chain whole, in the order its lines were drawn, Ctrl adds it, Shift takes it away. Lines are joined where a form joins them, their ends within 0.01 mm. Shift+Tab steps back.
  Moving to a different set starts at its first candidate. Placement Plane’s Pick and the ViewCube handle their own hover.
  An already selected candidate keeps its selection colour.
  Point Element cycles through points to snap to and lines to host on. Line, Move, Copy and Rotate cycle through points and
  otherwise use the work plane. A drag of a point moves it over its height, and a point selected alone shows a gizmo:
  a drag of its red, green or blue arrow moves it along x, y or z (`move_point`; a point on a line slides along it, one hosted on
  a point changes its offset). **Delete** removes what is selected and what depends on it, as Revit does (`remove`); the key
  works over the view itself, and a window over it (Filter, another dialog, a menu) keeps it.
- **Undo** steps back through the document's edits, **Redo** forward again; Close Family forgets what was not loaded, Load into
  Project makes the family the project's.

Beside the view, Properties shows what is selected. A point first has Revit's fields (`point_properties`): under Constraints its
**Work Plane**, where it is along its line or edge (named after its measurement, as Revit names it) and how it is turned now
(Rotation X, Y, Z); then **Point** (Reference
Point, Placement Point (Adaptive) or Shape Handle Point (Adaptive): `set_point_type`), **Number** (typing one another point holds
swaps the two: `set_number`), **Show Placement Number**, **Orients to**, **Constrained** on a shape handle, then **Show
Reference Planes** and **Visible**, with Revit's defaults (`Node::look`). The view draws a placement point filled and numbered, a
shape handle a filled square, a reference point a ring, and each point's three planes (light blue outlines of squares centred on it) and three axes (short light blue arrows, the gizmo's long ones when it is selected) when Show Reference Planes
says so. A form has **Material** (Materials and Finishes), **Visible** and Solid/Void. Each number, Yes/No and material ends in
Revit's **=**, and so does each of a point's offsets and rotations in its relationship (OffsetX, OffsetY, OffsetZ, RotX, RotY,
RotZ: Revit's single Offset and Rotation Angle are OffsetZ and RotZ, so they are not shown twice): **Associate Family
Parameter** lists the family's parameters holding the same (a length for an offset, an angle for a rotation) and <None>; OK ties the row to the one chosen (its expression becomes the parameter's name, and the row
shows its value, greyed), <None> unties it keeping the value it had. **New Parameter** there asks Revit's Parameter
Properties (a name, Type or Instance; the kind is the row's) and adds it to the family at once, with the row's value
(`adaptive_editor::associate`, held open in `FamilyEditor::associating`). Then come its relationship (host) and a form's depth and void.
With several selected, as Revit's palette has them, Properties shows the first's rows, and what is changed there goes to every
one selected that has the same row (`adaptive_editor::Shared`): Point (all made placement points are numbered in the order
selected; one that cannot be, hosted on something, is told and the rest still are), the offsets and rotations, Orients to,
Constrained, where it is along its line (only on one hosted alike and measured the same way: a length is no normalized
parameter), Show Placement Number, Show Reference Planes, Visible and a form's material; an **=** ties the same row of each, and
Delete deletes them all. A row another one selected ties to a family parameter stays tied when a value is typed, and a host or
operation changed in the first's relationship is its own. A name, a number, a host and where each stands stay each one's own.
Below it, **All elements and the test placement**
lists every element with the same fields, the test placement's frames, and what the evaluation says; that is where a relationship
the tools don't make yet (a point on a form's face by index, an intersection, a Bezier, a sweep of a loaded profile, a
revolve's start and end angles) is set, and where **Loaded
profiles** lists the profiles loaded for sweeps, each with Unload, and loads a section of the steel catalogue by its name
([sweeps](#sweeps)). A family that isn't adaptive yet offers there Make this family adaptive and the
[ready-made panels](#ready-made-panels). What is under the pointer is the
core's to say. `Evaluation::pick_all` returns the points, lines and forms in Tab order, and `pick` returns its first candidate.

On the Create tab's Test Placement panel, with adaptive instances selected in the project, **Capture Placement** takes their
points as the test placement (see Context capture). Selecting an adaptive instance and choosing Edit Family opens it with that
instance remembered; **Replay Instance** takes its placement as the project evaluates it, with a frame for every placement point
(`Model::adaptive_placement`: its own frames, or, for an instance placed without frames of its own, the project's test placement
of the family; and the family's frame of each point they leave out; numbered as the document numbers its points), and its type
and instance parameters. While it replays, a point or shape handle dragged, moved or rotated in the modelling view is held in
the test placement first (`Definition::hold_in_placement`), so it moves the instance's frame and never the family's own; a copy
stands where it is seen, the family's frame of it taken back through the instance's axes; a point moved off a divided
surface's node lets go of it, as `adaptive_move` has it, and a point renumbered takes its frame and node along. The replay is
a step of the document's history: undone, the document no longer replays. **Apply to Instance** gives it the frames edited (`modify`, in its own axes, as they are; the document's other
edits load with the test placement the family has in the project, renumbered as the document numbers its points, and nothing
loads when there are none; once the instance is gone, the replay is dropped and the document keeps the family's test
placement), **Place Instance** places another on them (`adaptive_place`, the frames
taken as the project's, each adaptive point without a test frame of its own getting the definition's: `Definition::completed`).
While it replays an instance, the document evaluates the test placement on the project's axes as that instance has them in its
own (`FamilyEditor::project`, from `Model::component_project` when Replay Instance is pressed): its modelling view, Properties,
the contextual tab and Move, Copy and Rotate see the instance as the project evaluates it (`Model::component_adaptive_evaluation`),
a point on the project's axes included. Its plan and elevation views still draw the test placement on the family's own axes, as
a copy standing unturned in a scratch project, and Place Instance places its copy unturned: for a family with a point on the
project's axes, that copy is built on the project's axes as they are, not as the replayed instance has them. Without a replay, and once Capture Placement ends one, the document takes the
family's own axes. An instance placed with frames of its own keeps them, by number, whatever the family's test placement
becomes, as Revit's reload does: when a family loaded numbers its points otherwise (Number, Make Adaptive, a point deleted), each
frame places the point that has its number now, which may change the instance's shape. Within the family's document, the test
placement goes with its points (`set_number`, `unnumber`, `Definition::renumbered`); one
placed without stands on that test placement, and moves with it when Load into Project or Place Instance loads the document's.
Saving a family keeps its test placement and never changes an instance's.

## Placing and reshaping instances

In a plan, Component with an adaptive family places it as Revit does (`adaptive_place.rs`): each click is the next adaptive point,
on the level or, within 10 px, exactly on another adaptive instance's point; the last click places the instance
(`adaptive_place`), Escape forgets the points clicked and keeps the tool. An adaptive instance selected alone shows a grip on each
adaptive point, numbered; a drag moves that point over the plan at its height (`adaptive_move`, one undo step), and the form
follows.

Before each click the next point shows where the click would put it, numbered as the points clicked are, and the instance
shows stretched to the pointer, every point not clicked yet standing at it (before the first click all of them, so a one-point
family stands there whole), as Revit's preview follows the cursor [unverified]. The core builds it as `adaptive_place` would
(`place_preview::adaptive`): a plan sketches it as it draws a component (`render::sketch_with`), the 3D view draws it see-through,
under the points clicked (`place_preview::Shape::ghost`). The point shown is the click's own choice, worked out by the same calls:
in a plan another instance's point within reach (`BimApp::adaptive_near_in`), marked as a plan marks an endpoint snap and named,
else the plan's snap at the level's height, shown as every placing tool shows it (`found`: its marker, guides and dwell); in the
3D view the node, another instance's point (no point on the face is drawn beside it then), the face. What the window keeps
between frames (`crates/ui-egui/src/place_preview.rs`): every adaptive instance's points, which a click snaps to, worked out once
for each model (an edit or an undo makes another; those of a few models at once, as each view may draw its own); the instance's solids, built again only when its points, family, type or
parameters change (`place_preview::Shape`, keyed as `Model::shape_key` keys a component's geometry); a plan's sketch of them,
drawn again when the view pans or zooms, from the solids kept. The points clicked are the
family's they were clicked for (`BimApp::check_adaptive_clicks`, once a frame): another family chosen, the family gone with an
undo, or loaded again with another count of points starts them again, as Escape does, and
takes away the note asking for the next, as another tool does; another type of the same family keeps them, and so does a rename, in the Project Browser
or in the family's document loaded into the project (`BimApp::exec` holds the type in hand by its GUID). A point clicked on a node whose divided surface is then gone stays where it was clicked. Points that
coincide are normal: a shape they squash (the four-point panel's profile, a side of no length while its third and fourth points
are both at the pointer) draws nothing until they part, and the points show alone.

## Divided surfaces

A divided surface (`dividedsurface`, `adaptive/divided.rs`) is Revit's Divide Surface on a side face of a mass: a grid of lines
whose crossings, its nodes, adaptive points stand on. `divide_surface {mass, faces?, as_one?, u?, v?, nodes?}`
divides the faces listed, numbered as `wall_by_face` numbers them, or all of them, one surface each, or with `as_one: true` one
surface across them all (a run of faces, below); it refuses a face divided already, which `modify` changes instead. The u lines are spaced along the face from its first corner and run up it; the v lines
are spaced up it from its base and run across it. Each way is `{"number": n}`, n equal divisions (1 to 200, 10 by default), or
`{"distance": mm}`, lines that far apart across the face's middle, the remainder split between its two ends. It is kept as
`{layout, number, distance}`, so `modify` changes one key at a time (`{"u": {"layout": "distance"}}` spaces it by the distance
it holds, 1000 mm unless given). `nodes: true` shows its nodes. A twisted face is ruled straight between its base and top
edges. The 3D view draws the lines, picked as the surface; `elements` lists its `grid`, `faces` (each face's four corners, in
order), `span`, `u_lines`, `v_lines`, `mass_id` and `hosting` (the components on it).

n by m divisions have (n+1)·(m+1) nodes, borders included; node (u, v), counted from 0, is where u line u crosses v line v,
(0, 0) at the face's first corner at its base. A point on a node stands there, its Z square to the face and out of the mass and
its X along it, so a panel modelled lying flat stands on the face. `adaptive_place` puts points on nodes by number, with no
frame: `"hosts": {"1": {"on": "node", "surface": id, "u": 0, "v": 0}, …}`; a node the grid hasn't is refused.

**A run of faces.** With `as_one: true` the faces listed must follow one another round the mass, the way its footprint runs
(`[2, 3, 4]`; all of them, the whole way round), or the command is refused. The surface is kept as its first `face` and the
`span` of faces it runs across (1, the face alone, is not written); `modify` changes `span`, and two surfaces on one mass may
not share a face. A surface given a face its mass hasn't, or a `span` of 0 or of more faces than its mass has, is refused with
its own error: when `divided::check` counts the surfaces on a face it leaves such a surface out, so the one beside it is never
said to be divided already. Its u lines are laid out along the run as along one face as wide as its faces together, measured across their
middles, and each node stands on the face its place falls on; its v lines run across each face in turn. Divided the whole way
round, its first u line and its last are on the same edge. A mass whose footprint follows a curve with many corners so has a
curved surface to divide, as a smooth face of a Revit mass has. A node on the edge between two faces that turn 45° or less (a
footprint of eight corners or more) stands square to both on average, at the run's two ends too, with the mass's faces beside
it; at a sharper corner, a box's, a node stands square to its own face. A panel of three nodes along such a surface bends through
them ([ready-made panels](#ready-made-panels)). Mirrored, a run begins at what was its last face.

**Following.** After every command (`divided::keep`, after the groups are placed again) a point is put back on its node, wherever
the mass, its levels or the grid moved it; a panel moved on its own goes back too, and so does one whose own level moved. A point lets go of its node, where it stands, when the node goes (fewer
lines), when it is dragged (`adaptive_move`) or when the surface is deleted; the panel stays. Deleting the mass deletes its
surfaces, and a copy of the mass (`copy`, `rotate` or `mirror` with `copy`, or pasted) takes them, each on the same face of the
copy (a mirrored copy's has another number); a surface alone is not copied, and a face is divided once, however a second would
come (`modify` of its `face` or `mass` too). A copy of a panel stands on no node, and a pasted panel keeps its nodes only with
their surface, pasted with its mass, so a mass and its panels pasted together stand as they did, and a panel pasted with its
surface but not the mass lets go of the nodes where it is pasted. Groups refuse divided surfaces, and links don't
draw them.

**Repeat** (`repeat {id, step?}`) is how a panel is propagated across a face: place the first with all its points on one
surface's nodes, then repeat it. It copies the panel at every shift of `step` nodes, `[along, up]` (by default its span each
way, at least 1), that keeps all its points on the grid, both ways from the first, skipping places where a component of the
same family and type stands on those nodes already, so repeating again only fills gaps. It is one undo step, refuses to make
more than 4096, and returns `ids`, `skipped` and `step`. Unlike Revit's Repeat, which makes one element, each copy is a
component of its own, following its own nodes.

In one script with the family line of `samples/adaptive-panel.txt` (`Adaptive panel`), these lines cover a mass's south face
with 54 panels a metre square, 60 mm thick out of it, then stretch them to 2 m high:

```text
@tower = mass {"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}
@south = divide_surface {"mass": "@tower", "faces": [0], "u": {"number": 6}, "v": {"number": 9}}
@panel = adaptive_place {"family": "Adaptive panel", "placements": [{"adaptive": {"hosts": {"1": {"on": "node", "surface": "@south.ids.0", "u": 0, "v": 0}, "2": {"on": "node", "surface": "@south.ids.0", "u": 1, "v": 0}, "3": {"on": "node", "surface": "@south.ids.0", "u": 1, "v": 1}, "4": {"on": "node", "surface": "@south.ids.0", "u": 0, "v": 1}}}}]}
repeat {"id": "@panel.ids.0"}
modify {"id": "@tower", "height": 18000}
```

**Not yet.** Only masses' side faces are divided, one or a run of them: no tops or bottoms, family forms or paths, a curved
surface only as a run of flat faces (no revolved or smooth lofted mass), no surface patterns or tiles, no grid rotated,
justified, offset or laid out by levels or reference planes, and a point stands only on a node, not on the lines between. Faces and nodes are held by number: changing the divisions moves a point to the node of
the same numbers (past the grid's end, it lets go), and mirroring a mass in place renumbers its surfaces' faces while the points
keep their nodes' numbers, now counted from the face's other end, so a panel mirrored with its mass lands across the face's
middle from its mirror image. All of it is still to try against Revit by hand.

**In the window** (`crates/ui-egui/src/divided.rs`). Massing > Divide > Divide Surface divides each side face of the masses selected
that no surface divides yet (a run's faces are divided), ten by ten. Faces in a row that turn gently from one to the next (45
degrees or less each, two faces or more: the facets of a curved side) are divided as one surface across the run
(`divided::smooth_runs`), as Revit divides a curved face whole; a box's faces, which turn square, one each. However many
surfaces one click makes, they are one undo step, all or nothing (`BimApp::run_all`). A surface is picked by its lines
(`view3d/divided_picking.rs`): in the 3D view within a pick's reach of one, over its own mass's face that it divides and nothing
else, and only within a quarter of the way across the cell, so the middle of every cell stays the mass's however small the cells
are on screen, and what stands flush on the face, a panel or a wall, keeps its pick. In a section, which leaves masses out, a line
within reach is picked where the picture shows nothing. Over a cell, `Tab` offers the surface right after its mass. Properties
gives its U Grid and V Grid (Layout, Number, Distance), Faces Spanned (`span`) and Nodes, and Modify > Surface Representation >
Nodes shows its nodes as dots or hides them. With nodes shown, an adaptive component placed in the 3D view (Component, an adaptive family) puts each point on the
node clicked, the one under the pointer ringed, and before the click the next point shows on it, numbered, the instance
stretched to it see-through; only the nodes of faces toward the camera, of surfaces the view shows and inside
its section box, are shown and taken, and a node the picture shows something more than 50 mm in front of is not taken, unless
that is an adaptive component (a panel already on the nodes) or the node's own face as the 3D view draws it
(`divided::shows_own_face`). A twisted face is drawn in flat strips (`massing::side`) that stand off the ruled surface its nodes
are on, outside it where the top turns clockwise and inside where it turns the other way (some 70 mm on a 6 by 4 m mass 9 m
tall whose top turns 45°), and a pick puts the point a pixel shows on the plane of the triangle at the pixel's middle; so the
face's own point is where the line of sight through the node meets the plane of one of its triangles within a pixel of the
node, in the strip it crosses or one either side. In perspective, close to a big mass, one end of a face, and so a corner of
each of its strips, may be behind the eye: such a triangle is cut where it passes behind the eye (`view3d::NEAR` in front of
it), as the view cuts it to draw and pick it, and what is left of it is what must come within a pixel. Another element, another
face of the mass, or a part of the face further off that leans out over the node still hides it. A click away
from a node puts the point on another instance's point, a face or the work plane. With a panel whose points are all on
nodes selected, Modify > Divided Surface > Repeat fills its grid.

## Ready-made panels

`adaptive/sample.rs` holds panels made as one makes them in Revit, each lying flat in its family. The window offers them on a
family document's Manage tab, in the Adaptive Component panel beside Make Family Adaptive and Four-Point Panel, while the family
isn't adaptive yet: Six-Point Panel, Nine-Point Panel, Framed Panel (Lofts) and Framed Panel (Sweep). Their
points go on a divided surface's nodes and follow them, and Repeat fills a surface with them.

- **Six-point panel** (`six_point_panel`), two cells along and one up, 2400 by 1200 mm: points 1, 2, 3 along its base and 4, 5, 6
  back along its top, a spline through each row (p1–p2–p3, p6–p5–p4) and the surface lofted between them. Placed on nodes
  (u, v), (u+1, v), (u+2, v), (u+2, v+1), (u+1, v+1), (u, v+1) of a curved surface, each row bends through its three nodes.
  Repeat steps it two along and one up.
- **Nine-point panel** (`nine_point_panel`), two cells each way, 2400 mm square: points 1 to 8 round its border from a corner (1, 2, 3
  along its base, 4 halfway up the far side, 5, 6, 7 back along its top, 8 halfway down the near side) and 9 in its middle; a
  spline through each of its three rows (p1–p2–p3, p8–p9–p4, p7–p6–p5) and the surface lofted through them, smooth both ways.
  On nodes (u, v), (u+1, v), (u+2, v), (u+2, v+1), (u+2, v+2), (u+1, v+2), (u, v+2), (u, v+1), (u+1, v+1) it bends through all
  nine. Repeat steps it two each way.
- **A framed panel of lofts** (`frame_panel_loft`), four points, 1200 by 900 mm, with a frame 60 mm wide and 100 mm deep made of
  points offset from the placement points. At each corner a section of the frame is a closed polyline round four points: its
  outer edge at the corner and its inner edge 60 mm in each way, on the corner's diagonal, each 50 mm above and below the panel,
  square to the surface under the corner. Each member is lofted between its two corners' sections, so the members meet mitred. The
  glass, 24 mm thick and 50 mm in, is lofted between a polyline round four points above the panel and one round four below.
- **A framed panel with a swept frame** (`frame_panel_sweep`), the same four points: the frame is the loaded profile
  `Frame 60x100` (`frame_profile`: 60 mm in from the path, 100 mm deep about it) swept round the closed polyline through the
  placement points, mitred at the corners ([sweeps](#sweeps)); the glass is a polyline round four points 50 mm inside, extruded
  24 mm through the frame's middle.

The six- and nine-point panels' points orient to their host; the framed panels' to Host (z) then Instance (xy), so each corner
stands square to the surface under it while the frame's X runs along the panel ([Orients to](#frame-convention)). The
four-point panel's orient to the instance. `adaptive/curved_tests.rs` places them on a twelve-sided tower (one surface the whole
way round), a twisted tower and a box, and repeats them; `adaptive/frame_tests.rs` checks the frames.

## Status and next steps

Done: the definition and its evaluator (frames, hosts, curves, forms, diagnostics), persistence (file format 18, with the Family Editor's), the commands
(`adaptive_capture`, `adaptive_place`, `adaptive_move`, `adaptive_evaluate`), the modelling view with Point, Line, Make Adaptive,
Create Form, the gizmo, Delete and Undo, Properties, and placing and reshaping instances in a plan. Of the parity study's step 1:
point types with shape handles, Revit's numbering, Orients to as measured in Revit, the six measurement types, and the show
options. Each is covered by tests in `adaptive/tests.rs`, `adaptive/edit_tests.rs`, `adaptive/revit_tests.rs` (Revit's rules)
and the desktop's `tests/adaptive_modelling.rs`. Done since: warped four-point panels as smooth surfaces and extrusions that
keep their side of the points' loop (`adaptive/smooth_tests.rs`), and, of step 6, divided surfaces on the side faces of
masses, points on their nodes and Repeat (`adaptive/divided_tests.rs`). Then, on 2026-12-13: splines through points
(`adaptive/spline_tests.rs`), smooth lofts and surfaces of more than four points, sweeps of loaded profiles
(`adaptive/frame_tests.rs`), divided surfaces across a run of faces, curved ones included, and the six-point, nine-point and
framed panels (`adaptive/curved_tests.rs`), new adaptive points oriented to their host, and three Orients to options of our own
(`adaptive/orients_tests.rs`). Then, on 2026-12-22: forms of curves joined where they meet end to end ([chains](#chains),
`adaptive/chain_tests.rs`), sweeps of a section drawn in the family (`adaptive/section_tests.rs`), revolves
(`adaptive/revolve_tests.rs`), swept blends ([swept blends](#swept-blends), `adaptive/blend_tests.rs`), and, by choice, the
Forms panel in place of Create Form: Extrusion, Patch, Loft, Sweep, Revolve, Swept Blend and their voids, of curves selected
or picked (`tests/adaptive_modelling.rs`). These forms are still to try by hand in the window. Then, on 2026-12-24: the Draw
panel's Rectangle, Inscribed Polygon and Spline Through Points, the project's tools making points and lines ([the Draw panel's
shapes](#the-draw-panels-shapes), `adaptive/draw_tests.rs`, `tests/adaptive_draw.rs`), also to try by hand. Then, on 2026-12-30: Circle, Center-ends Arc and Ellipse ([these](#circles-arcs-and-ellipses), `adaptive/conic_tests.rs`), also to try by hand.

Next: the order of work in [adaptive-revit-parity.md](../adaptive-revit-parity.md), the study of how Revit does it (with its
defaults, observed in Revit 2025) and where each tool here differs. What is left of step 1: Mirrored and Flipped, and dragging shape handles in a project;
then the family editor's space; of the forms (step 3), the extrusion's height dragged and Modify | Form; the 3D control, placing
in the project, and the rest of step 6: divided paths, and what [divided surfaces](#divided-surfaces) don't do yet. Gaps of the
forms: Patch and Loft show Filled Region's and Blend's icons, having none of their own; a swept blend's sections are closed
loops only.

## Frame convention

A Frame stores origin and unit right-handed X/Y/Z axes. Coordinates are millimetres, angles degrees, column-vector convention. OffsetX/Y/Z translate along the unrotated host axes. Rotation then occurs about the translated origin, with intrinsic local X, then moved local Y, then moved local Z: `Fchild = Fhost * T(offset) * Rx * Ry * Rz`. The origin is the pivot; rotation does not rotate the offset around the host origin. World, complete-frame, XY/XZ/YZ-plane, adaptive-point, curve and native mesh-subelement hosts are explicit alternatives. XZ uses (X,Z,-Y); YZ uses (Y,Z,X).

**Orients to** (`OrientsTo`, `oriented`) sets an adaptive point's axes once placed, as measured in Revit 2025
([the study](../adaptive-revit-parity.md) §1.4). A placement frame is where the point was placed and its host's axes there (a click
on the level gives the project's). The instance's own axes (`Evaluation::instance`) are the rigid motion that best takes the
family's placement points onto the placed ones (`frame::best_fit`, Horn's quaternion method; one point only moves, points in a line
turn the shortest way), so they flip when the points are placed in the other order. Instance (xyz), Revit's default for a new
point, takes the point's family axes through the instance's; Instance (z) then Host (xy) takes Z so and X from the host; Host
(xyz) takes the host's; Host and Loop System (xyz) the host's, flipped (Z reversed, X and Y swapped) when the placed points wind
against the family's (`frame::newell`); Global (xyz) the project's; Global (z) then Host (xy) Z up and X from the host. The
project's axes are the project's on a turned instance too: its placement is held in its own axes, and its evaluation carries
the project's turned back into them (`Evaluation::project`, `Definition::evaluate_in`, `Model::component_project`). The project
is the one the instance was placed in. A link turns the copies it brings in by its own angle and each remembers that turn
(`Component::project_turn`, set by `link::bring` and never written to a file), so the project's axes are turned back into a
copy by its own turn alone: a linked copy keeps its own project's axes, turned with the link, and is drawn as its own file
draws it, turned and moved. On a mirrored instance every point's frame is drawn mirrored: X and Z as Orients to gives them, Y
the other way. A point on a face keeps the face's X and Z, its Y reversed; a point on the project's axes takes the project's X
and Z, its Y to the south. This is our rule, to be tried against Revit. What is drawn of an instance is built on the same axes
(`Family::pieces_at` takes them with its placement), so plans, sections, the 3D view, IFC and its box put a form through such a
point where `adaptive_evaluate` reports it. Such a form turns in the instance's own axes as the instance turns, so copies of a
family with a Global (xyz) or Host (z) then Global (xy) point share a shape only at one angle (`Model::shape_key` holds the
instance's own turn for them, its angle less a link's, `Definition::reads_global_xy`); copies of any other family turned apart
still share one. A plan finds the heights of each copy of an adaptive family from its own build, never another copy's, whether
it has frames of its own or stands on the family's test placement (`Components::heights_of`). The family document replays an
instance on the same axes (Replay Instance, under [modelling as in Revit](#modelling-as-in-revit)).

Three more are ours, not Revit's, for a panel whose points stand square to the surface under each yet turn together: **Host
(z) then Instance (xy)** (`host_z_then_instance`) takes Z from the host and X from the instance, laid on the host's XY (its Y
where its X stands square to the host); **Host (z) then Global (xy)** (`host_z_then_global`) takes Z from the host and X the
project's east, laid on it (north where east stands square to it); **Host (z), Y up its slope** (`host_z_then_up`) takes Z from the host and Y
straight up laid on its XY, so X is level, as a facade panel's along the facade; on a level host it takes the host's axes.
Properties lists Revit's six in Revit's order, then these three. A new adaptive point here orients to its host, Host (xyz),
where Revit orients a new one to the instance: the points of a panel on a curved surface then stand square to it each where it is
(`make_adaptive`; a shape handle made a placement point keeps its own). The Four-Point Panel's points keep Instance (xyz). A file
from before Orients to reads its points as Host (xyz), which is what they did. A **shape handle** (`Host::Handle`) has no number
and is not clicked: it is where the family has it carried by the instance's axes, or where the instance's `Placement::handles`
puts it (by the point's id), and its `Constrained` is kept for dragging it.

A definition supplies default frames for numbered adaptive points and a separate editable preview placement. A Component can override any numbered frame in its own coordinates; missing overrides use definition defaults. The component's normal level/offset/angle/mirror transform is applied once after evaluation (`Model::component_axes`; `Frame::from_local` and `Frame::into_local` go between the two). Context snapshots are in world coordinates: `adaptive_place` converts them into each instance's own axes, so the instance builds on the captured points whatever its `at`, angle, offset or level; `component` and `modify` take frames already in the instance's axes.

## Reference curves and orientation

Line, ordered open/closed Polyline and Spline ([splines](#splines)), cubic Bezier, and circles, arcs and ellipses ([these](#circles-arcs-and-ellipses)) refer to actual point IDs, including references across branches. The measurement types are Revit's: NonNormalizedCurveParameter (mm along a straight line, mm of the straight distances between its points along a spline, 0 to the number of segments along a polyline, 0..1 on a Bezier), NormalizedCurveParameter (that as a fraction, uniform by segment for polylines), SegmentLength (mm along the line), NormalizedSegmentLength (the arc length fraction), ChordLength (mm in a straight line from the end measured from: the first place that far), and Angle (degrees from the start of a circle or an arc, refused on any other line); files read the old names `parameter`, `normalized_length` and `distance` as these. From-end reverses measurement without reversing the curve tangent. Polyline arc lengths are exact. Bezier arc length uses a deterministic 256-interval chord table; it is an approximation, not a promised absolute tolerance. Bezier preview uses 64 intervals.

Curve-hosted points choose their orientation explicitly:

- InterpolateNormals: spherical interpolation of endpoint Z normals; X is the interpolated endpoint X hint projected perpendicular to Z, Y = Z cross X. This interpolates normals, not complete frames.
- ProjectInterpolatedNormals (default): X = forward unit curve tangent, Z = interpolated endpoint normal projected perpendicular to X and normalized, Y = Z cross X.
- WorldVertical: Z = world Z; X = tangent projected into the horizontal plane, Y = Z cross X.
- ProjectWorldZ: X = forward tangent; Z = world Z projected perpendicular to X, Y = Z cross X.

Antipodal normals follow a deterministic great circle. A degenerate projected direction uses the world axis least parallel to the surviving axis (ties X then Y then Z). Additional RotX/Y/Z apply after the base orientation. Polyline joints use the following segment's tangent (the final endpoint uses the last segment); this is a deliberate corner discontinuity, not smooth interpolation.

## Splines

A spline (`Operation::Spline {points, closed}`, `adaptive/spline.rs`) is Revit's Spline Through Points: a smooth curve through
2 to 256 of the family's points in turn, open or, with three or more, closed back to the first. It is the cubic spline whose
parameter runs from point to point by the straight distance between them; its direction and its bend go on through each point,
and an open one's first two spans are one cubic, as its last two are ("not-a-knot" ends). So a spline through three points is a
parabola and one through two the straight line between them. This is Revit's curve: made through three to six points at uneven
distances in Revit 2024, its curves by points have the same directions at every point to 1e-8 (the numbers are in
`spline_tests.rs`). How Revit closes one is not measured; ours bends on through its first point as through the others. Until
2026-12-30, in test builds only, every span counted as long as the next, which put a curve through uneven points up to some 200 mm in 17 m off Revit's; a point placed on one by its parameter then stands elsewhere now.
It is drawn and built with 8 straight pieces a span (`SPLINE_STEPS`), fewer on a long one
(`spline::steps`, below). A zero-length span, or a closed spline that repeats its first point, is refused.

A point is hosted on a spline as on any line (`add_hosted_point`): its normalized parameter is the fraction of the
distances from point to point, and its own (Non-Normalized) those distances in mm, both as Revit's; its lengths are measured along 32 pieces a span; its tangent turns smoothly through the points. It is
drawn and built from 8 pieces a span (`SPLINE_STEPS`), fewer on a long one, so no spline is drawn with more than 256 points,
an open one's last point counted (`spline::steps`, `MAX_SAMPLES`): a closed spline of 256 points capped by Patch or Extrude is a
loop of 256 points, not 2048, and an open one through 33 points is cut into 7 pieces a span, 225 points. The Forms panel's
tools take splines as profiles, and a loft through three profiles or more, of whatever lines, runs smoothly from one to the next ([geometry](#geometry-and-topology));
a sweep may run along one ([sweeps](#sweeps)). In JSON a spline is `{"kind": "spline", "points": ["p1", "p2", "p3"], "closed":
false}`; `Definition::add_spline` makes one, named Spline or Closed spline, as Spline Through Points does in the window.

## Circles, arcs and ellipses

These are single curves (`adaptive/conic.rs`), drawn by Circle, Center-ends Arc and Ellipse.

- **A circle** (`{"kind": "circle", "centre": "p1", "plane": "xy", "radius": 100}`) stands about a point, in one of that point's
  three planes, and moves and turns with it. Its radius is a number or a formula, so Properties ties it to a family parameter.
- **An ellipse** (`{"kind": "ellipse", "centre": "p1", "plane": "xy", "radii": [200, 100], "rotation": 0}`) is the same with two
  radii and the angle, in degrees, its first axis is turned from the plane's X.
- **An arc** (`{"kind": "arc", "start": "p1", "through": "p2", "end": "p3"}`) runs from one point through another to a third.
  Its ends are always its points, so lines drawn from them stay joined to it whatever moves; it has no centre or radius of its
  own to type. Three points in a line, or two in one place, give a diagnostic and no arc.

Rotate turns them with what they stand on. A point rotated keeps its own axes, so an ellipse lying square to the axis turned about
turns its angle instead (tied to a formula, it refuses), and a circle or an ellipse standing any other way turns its point's
axes. One whose centre is on a line or a form that is rotated turns with that, once. Where the axes to turn belong to something
that isn't selected, Rotate says so and changes nothing.

A radius of 0.01 mm or less, or past 1e9 mm, gives a diagnostic too. A whole turn is drawn and built with 64 straight pieces, and
an arc with the first of 4, 8, 16, 32 or 64 that turns no more a piece (`Conic::steps`), so arcs of different lengths fall
together in a loft. Every tool of the Forms panel takes them. A
revolve's axis is still a straight line.

A circle or an ellipse has no corner to begin at, so a loft begins it, and runs it round, where it lies nearest the profile
beside it (`geometry::begun_together`): turning one, or drawing it on the other side of its plane, doesn't twist the form. A form
past the geometry budget is built coarser before it is refused: a smooth loft with fewer rows between its profiles, a sweep or a
swept blend with 32, then 16, pieces a turn (`within_budget`).

A point hosted on one stands on the true curve, not on a chord. Its parameter not normalized is in radians, and Angle, in
degrees from the start, works on a circle and an arc. Lengths round a circle or an arc are exact; an ellipse's are measured
along 2048 pieces.

They are in FORMAT 21: an older reader of 21 refuses a family that holds one.

## The Draw panel's shapes

Rectangle, Inscribed Polygon, Circle, Center-ends Arc, Ellipse and Spline Through Points in the Draw gallery are the project's tools: the same buttons, icons,
tips, prompts and Options Bar fields (`crate::draw` in the window), and the same geometry, worked out in the work plane's axes by
the core's `draw::make` (and through it `curves::polygon`). Only what a click makes differs: in an adaptive family a corner is a
reference point and a side a line between two of them, and a circle, an arc or an ellipse is one curve on points
(`adaptive/draw.rs`: `Definition::add_rectangle`, `add_polygon`, `add_circle`, `add_arc`, `add_ellipse`; the window's half is `adaptive_draw.rs`, which the modelling view calls for these tools' clicks, keys, prompts and preview).

- **Clicks** (`Click`) are points of the family or places. A point clicked that lies on the work plane is the corner there; a
  point off the plane, or a place, gives a new corner where it falls square onto the plane, as Point Element places one. A
  polygon's centre is no element.
- **Corners.** Each new corner is made as Point Element makes one (`add_point_on`): on Ref. Level or another of the family's
  planes, a free reference point in the plane's axes; on a point's plane, a point hosted on that plane at an offset in it, so
  the whole shape follows the point when it moves or turns. A rectangle's sides run along the work plane's axes; a polygon's
  first corner is at the second click or, with Radius, that far along the plane's X from the centre.
- **Lines.** A line (`Operation::Line`) from each corner to the next, the last back to the first, sharing the corners:
  [chains](#chains) take them as one closed loop, so Extrusion, Patch and the other forms make one form of them. The lines are
  selected and the tool stays in hand.
- **Circle and Ellipse** make a point at the centre and the curve about it. A point clicked for the centre is the centre itself
  when one of its planes lies in the work plane, and the curve is drawn in that plane; else a new centre is made there on the
  work plane. The clicks after the centre only give the radii: no point is made there.
- **Center-ends Arc** makes a point at the start, one half way along and one at the end, the shorter way round from the start; the
  centre clicked is no element. A start or an end clicked on a point of the work plane takes that point, the end only if it
  lies on the arc.
- **All or nothing.** Every corner is worked out and checked before anything is added. A side of 1 mm or less, a click or a
  corner out of range (past 1e9 mm, or not a number), the wrong number of clicks, a point or a work plane that isn't there, or
  more than the family's 1024 elements (`MAX_NODES`) change nothing; the status bar says why, in the core's words, and the last
  click is taken back, as the project's Draw panel does. A shape is one step of the document's history: one Undo takes it all
  back.
- **Options Bar.** Inscribed Polygon's Sides and Radius are the project's fields, read as the project reads them: Sides a whole
  number from 3 to 360, fewer taken as 3 and more as 360 (2 draws a triangle); Radius, ticked, a length in the project's units,
  and the polygon drawn from its centre alone (ticked after the centre is clicked, it lets that click go and asks for the centre
  again). Circle has the same Radius. What can't be read shows in the error colour, and a click says so and makes
  nothing. What is typed is kept while the window is open.
- **Make Adaptive** takes the corners of a shape drawn on Ref. Level, where they are, numbered in the order made adaptive. The
  corners of a shape drawn on a point's plane are hosted on it and stay so: Make Adaptive refuses them with its message for a
  hosted point (only a point on the work plane can be made adaptive).
- **Preview.** While a shape is drawn the view shows what the next click makes, from the same geometry (`shape_outline`): the
  shape with the pointer as its next click or, while that makes nothing, the lines from click to click and on to
  the pointer; nothing while the Options Bar can't be read. Spline Through Points shows the spline through the points clicked and
  on through the pointer, closed while the pointer is on its first point. Shift keeps its next point square to the last, as
  Line's.
- **Escape and the right click.** Every shape but Spline Through Points: either lets go of the clicks made, and Escape with none puts
  the tool down. Spline Through Points, as Line's chain: Enter, Escape or a right click finish the spline open through two
  points or more, and Escape with fewer puts the tool down; it asks with Line's prompts, since Escape finishes rather than
  cancels here. A spline takes at most 256 points. Escape and Delete typed in a field of the Options Bar stay the field's, and
  Escape while a work plane is being picked gives up the pick only, whatever the tool.

## Chains

A form is made of a chain of curves (`Chain`, `adaptive/chain.rs`): one curve's id, or the ids of several lines, polylines,
arcs, splines and Beziers that meet end to end, so four lines drawn round a rectangle are one closed profile, as Revit's Create Form
takes them. In JSON a chain of one curve is its id, as before chains (`"chain": "outline"`), and of several a list
(`"chain": ["l1", "l2", "l3", "l4"]`); either reads, and one id is written as a string. Extrude's and Patch's `chain`, each of
Loft's `profiles`, Sweep's `path` and its `section` ([sweeps](#sweeps)), Swept Blend's `path` and each of its `sections`
([swept blends](#swept-blends)) and Revolve's `profile` ([revolves](#revolves)) is a chain. A chain of one curve is that curve as it is, so forms from before chains
build exactly the meshes they did (`chain_tests::forms_of_one_curve_each_build_the_meshes_they_built_before`).

The curves are joined where the family is evaluated (`chain::join`), since their ends move with its parameters and placement.
Two ends meet when they are within `JOIN_TOL`, 0.01 mm (a point two curves share is exactly there); a curve closed already
stands alone. Three ends or more at one place are a branch, refused naming the curves and where. The chain is walked from the
first curve given, the way it was drawn round a loop; an open run runs the way its first curve given was drawn, so open
profiles drawn alike loft without a twist whatever order their curves are picked in; each curve
drawn the other way is turned round, and the joints are kept once. The result is a polyline through the curves' points (a
spline's or a Bezier's as they are drawn, each with the up a sweep reads), so a loop of four lines behaves exactly as a closed
polyline through the same four points: the same mesh, the same warped surface and the same corners for a loft. Curves that
don't join into one run are refused, saying where they come nearest ("a gap of 3.2 mm at (x, y, z)").

`chain::groups` splits a selection into the runs that meet, in the order of each run's first curve given, each closed or open
and, open, where its two free ends are apart. The modelling edits make forms of them, each evaluated as it is made and taken
back with the evaluation's error when it fails: `Definition::add_extrusion(curves, depth, void)` one extrusion a run ("Extrusion",
"Void extrusion"; closed a solid, open a surface, and a void needs closed curves), `add_patch(curves)` one patch a closed run
("Patch"; an open one is refused with its gap), `add_loft(curves, void)` a loft through two runs or more, all closed or all
open ("Loft", "Void loft"). `create_form` is built on them. Each evaluates with no parameter values; its `_in` twin
(`add_extrusion_in(values, project, …)`, `add_patch_in`, `add_loft_in`, `add_sweep_section_in`, `add_revolve_in`,
`add_swept_blend_in`, `create_form_in`) evaluates with the type's values and the project's axes, as the modelling view does, so curves through points
a parameter places can be made into forms.

An open chain extruded is a surface: a side of two triangles a segment, no caps. Given no direction it goes square to the plane
the chain bends in (turned by its points' winding as a closed one is), and a straight one along its first point's Z laid square
to it, up from a level work plane.

## Geometry and topology

Each chain is joined into one curve before a form is built of it ([chains](#chains)), so a loop of four lines is built here as
the closed polyline through their points. Patch triangulates a closed simple chain. Extrude translates the original 3D boundary and its cap: it does **not** flatten a warped boundary. A four-point chain whose corners lie more than 0.01 mm off the plane that best fits them (`WARP_TOL`), and that is convex seen square to that plane, is a warped panel: Patch, and each cap of Extrude, is the surface its corners span straight both ways (a bilinear patch, a hyperbolic paraboloid), cut into 8 by 8 cells (`WARP_STEPS`), so a twisted panel shows no crease along a diagonal. Its corners stay the placed points, its first vertices in their order, and Extrude's sides follow its edges. Any other chain, a flat or barely warped four-point one too, keeps the triangles it had. Default extrusion direction is the smallest-eigenvalue covariance normal of the boundary, with deterministic positive Z/Y/X sign, turned to the side of the profile's loop that the family's own points give it (`geometry::sense`, `Evaluation::senses`): if the family's extrusion goes the way its points wind (to the side from which they run counter-clockwise), a placed one goes the way the placed points wind, and if not, against it. So the sample panel, whose points run counter-clockwise seen from above and which thickens upward, thickens out of a mass when its points are clicked counter-clockwise seen from outside, on any face, and into it when they are clicked the other way round. An instance saved before this rule keeps its points, and may now extrude to the other side of them. Callers can supply an explicit direction, which is kept. Clockwise and counterclockwise rings produce consistent directed edges.

A closed polyline of more than four points that doesn't lie in one plane, and has four corners that stand out (each turning at least 20 degrees and twice as much as any other point) whose opposite sides have as many points, as the border of a six- or a nine-point panel has, is the curved surface its four sides span (a Coons patch, each segment cut into 8, fewer on a loop of more than 8 points so the rim has about 64: `warped_loop`, `coons`), for Patch and for each cap of Extrude; a loop without such corners keeps its flat triangulation, and so does one whose surface would pass the per-mesh budget (for Extrude, half of it, since it has two caps).

Loft connects an ordered series of 2 to 64 open or closed profiles (`MAX_LOFT_PROFILES`: Loft refuses more, and
the evaluation fails such a form before joining any, so a file an older version saved with one still reads); all must agree on closure. Every profile is sampled at the union of their parameters (a polyline's corners, a spline's 8 pieces a span or fewer, a Bezier's 64), so unequal profile corners are kept; correspondence is parameter-based, not geometric matching. The union holds at most 256 parameters (`MAX_SAMPLES`): two splines through the same number of points always fit, but splines through different numbers can pass it together (through 18 and 17 points, 257), and such a loft is refused. How many samples there are goes by the profiles' numbers of points alone, so it doesn't change as a family flexes; a spline's then move to where its spans fall (on the mean of them where every profile is one), and the nearest sample goes onto each of its points, so the loft runs through it (`geometry::moved`). Points of two splines closer together than the samples share one, and beside a circle, an arc, an ellipse or a Bezier, whose samples stay, a spline's point may fall between two. Through three profiles or more, of straight lines too, the rows run along the spline through the profiles, as Revit's do: three squares make a form that bulges past the widest, and a middle one much narrower than its neighbours makes one that passes through itself, as in Revit. A loft through three or more straight profiles saved before 2026-12-30 has more faces when it is opened, so a point hosted on one of them must be hosted again. Those splines are all spaced alike, by the mean distance between the profiles' points at the same place (`geometry::apart`: Revit 2024's rule, measured on lines, squares and splines), and end as the parabolas through the first three profiles and the last three do, where a Spline Through Points ends otherwise. Between two profiles they run straight. Where a cell between two profiles is twisted (its middle more than `WARP_TOL` off the diagonal its two triangles fold along) or a closed loft's end loop isn't flat, the loft is cut finer, 8 pieces each way (`WARP_STEPS`): a loft between two straight lines of a warped cell is then the curved surface a four-point panel spans, with no crease, and a closed loft's ends are the surfaces their four corners span (`loop_corners`, `coons`). A loft that can't be built so (an end loop without four corners) is built as before, ruled, its ends flat. A flat loft between two straight lines stays two triangles, and a closed loft is capped either way.

The actual kernel is BIMCraft's polygonal triangulation and BSP subtraction, not analytic B-rep. A closed profile must be simple and have nonzero area in its best-fit projection; folds or crossings in that projection are rejected with a diagnostic. Warped boundaries passing that check are supported. Closed meshes validate nonzero volume and two opposite directed uses per edge. Arbitrary global 3D self-intersection of a loft, a sweep, a swept blend or a revolve is not certified; split complicated profiles into simpler explicit forms and inspect them. There are no analytic NURBS faces here.

A host reference is owner node ID + mesh connectivity token + native triangle/edge/vertex index. The token survives coordinate flex and rejects connectivity changes. A four-point profile flexed from flat to warped, or back, changes connectivity (its two triangles become the 8 by 8 cells), so a host on its mesh is rejected there. A revolve's connectivity may change too when a parameter changes its turn or how far its profile reaches from the axis, since its steps follow them ([revolves](#revolves)), and a swept blend's when a parameter moves a section past a station of the rail, onto one or off it, or reshapes them so that their seams and corners fall on other points of its rings or its caps are cut otherwise ([swept blends](#swept-blends)). A point hosted on such a form then says `topology changed; select its subelement again`. Face coordinates are barycentric on a triangle; edges include triangulation diagonals, in sorted vertex-pair order. Vertex and edge normals average incident triangle area normals. Their auxiliary triangles never become independent model elements. Topology tokens and counts are shown under Evaluation and host references; `adaptive_evaluate` returns full indexed meshes. Hidden forms retain geometry for hosts. Appearance affects rendering; voids require closed solids and use the native CSG kernel. A failed cut is diagnosed and preceding geometry is retained atomically. As in traditional families, plan outlines retain their uncut footprint after CSG.

Direction Intersection takes two explicit frame axes, tests a unique intersection and optionally forward rays, and reports parallel or skew directions. It never infers relationships from proximity.

## Sweeps

A sweep (`Operation::Sweep {path, profile}`, `adaptive/sweep.rs`) is Revit's Sweep with a loaded profile: a profile carried
along a path, square to it. The path is a line, a polyline, a Bezier or a spline of the family; the profile is one loaded into
the family, by its name. The profile's x runs across the path, to the path's left seen from the side its up points to (so into
a loop that runs counter-clockwise seen from there), and its y up it. The path's up is the Z of the points it runs through, so a frame swept round a panel whose
points stand on a divided surface's nodes, oriented to their host, stands square to the surface under each. A polyline's points
are where the profile stands; along a spline or a Bezier, its samples, the up turned from one point's Z to the next's. The up
doesn't turn the profile over along a piece of the path (`sweep::ups`): a point's Z, laid square to the path, is turned over
where it faces away from the up carried from the point before. An up is carried as the piece between two points sees its ends:
by the least turn from the way the path runs at the one to the way the piece runs, then by the least turn on to the way it runs
at the other. Seen along the piece, each of its two end sections, mitred or not, is the profile turned to the up carried so to
the piece's way, so the turn from the up carried into a point to the point's own is the twist that piece of the solid has, where
the path leaves a plane as where it stays in one. Round a closed path the ups may have to turn the profile over once: carried
from the first point that gives an up round to it again, the up may come back facing away from that point's own, and turning Zs
over only moves that turn-over from one stretch of the path to another, a stretch running from one point that gives an up to the
next. Left on the stretch back into the first, that stretch's turn is shared between its pieces by their length, as a twist is
(below); moved onto another, every up from its end round to the first point turned over, that stretch turns a half turn less its
own turn instead, shared the same way, and the stretch back into the first less than a quarter turn. It goes where the longest
piece of the stretch that takes it twists least, which is also where the worst piece round the loop twists least: a closed path
that comes back up a post in five pieces, its points upright, leaves a turn-over of 153 degrees on the post, 31 degrees a piece,
rather than twisting one piece elsewhere 119. Where a point's Z runs with the path (within about six degrees, `SQUARE_ENOUGH`),
as up a post whose points stand upright, the up is carried, then turned about the path toward the next point that gives one, by
what the carried up is off there times the share of the way the profile has come: the twist between two points that give an up
is spread along the path, each piece twisting its share of it by its length, and round a closed path whose points give none, so
is the turn the up comes back with. Before an open path's first point that gives one and after its last, the up is only carried.
At a turn the profile stands halfway round it, stretched across it so the two pieces meet as a mitre; a turn sharper than about
157 degrees is refused. An open path's ends are capped; a profile with holes needs a closed path, for now. A sweep that would
pass the per-mesh budget (4096 vertices) is refused before it is built.

**Loaded profiles** (`Definition::profiles`, `LoadedProfile`), as Revit loads a profile family into a family: at most 32 in a
family, each a name, 1 to 128 characters and unique in the family, and its loops in its own plane, in mm: its outline, then any
holes. A profile has 1 to 16 loops of 3 to 256 points, 512 in all, each point within 1,000,000 mm, each loop enclosing an area,
no two loops crossing or touching, and every loop but its outline (the loop of the most area) a hole inside it and inside no
other hole: a loop beside the outline, or an island in a hole, would be swept inside out. A command gives one as `{"name", "rings": [[[x, y], …], …]}`, or as `{"name", "section": "IPE 100"}`,
a section of the steel catalogue (IPE, HEA, HEB: `section_profile`), whose outline it takes, its middle at the origin; a file
holds the outline either way, as a family holds a copy of a profile loaded into it. The edits are `load_profile` (one of the
same name is replaced, as reloading one does), `unload_profile` (refused while a sweep carries it) and
`add_sweep(path, profile, void)`. `Definition::check` refuses a sweep whose profile isn't loaded, saying to load it first. In
the window, All elements and the test placement makes a sweep (Add sweep) and lists the profiles under Loaded profiles; a typed
outline comes in with the family's JSON (`family`'s `adaptive`).

**A section drawn in the family** (`Operation::Sweep {path, section}`), as Revit's Sweep with a sketched profile, the rail and
the section picked apart: `section` is a chain of curves ([chains](#chains)) drawn square to the rail, used in place of a loaded
profile; a sweep has `profile` or `section`, one of the two (`Definition::check` says which is wrong, and refuses a curve that is
both rail and section). In JSON `{"kind": "sweep", "path": "rail", "section": ["l1", "l2", "l3", "l4"]}`; a sweep of a loaded
profile is written as before, with no `section`, and one of a section with no `profile`. Where the family is evaluated the section
is joined and sampled (`Curve::samples`), then read as a profile (`sweep::section`): the piece of the rail nearest the section's
middle is found (near a turn of the rail, of the pieces that pass within the section's own reach of its middle, nearest first, the first the
section is square to: a border drawn inside a corner, its middle on the other leg, is read on the leg it is square to), and the station at its
nearer end gives the axes, the station's up carried onto the way the piece runs (`carry`),
the axes the sweep stands its profile in there (`sweep::axes`, the ones `sweep` places its rings with). Each point's x is across
the rail and its y up it, measured from that station, so a section drawn anywhere along a straight piece reads the same. Its
points may spread along the rail by at most 5% of its size across it (`SQUARE_TOL`, about three degrees), else it is refused as
not square to the rail; the tolerance leaves room for a spline rail, whose first piece runs a degree or two off its tangent. A
closed section keeps a loaded profile's rules (3 to 256 points, an area, not crossing itself) and sweeps to a solid as a loaded
profile does; an open one, of 2 to 256 points that don't cross, sweeps to a surface, two triangles between each two of its
points from station to station and no caps (`sweep::sweep_open`), and can't be a void. A section is never resampled: one drawn
with more than 256 points is refused, saying so. The edit is `Definition::add_sweep_section(rail, section, void)` ("Sweep",
"Void sweep"), evaluated as it is made and taken back with the evaluation's error; tests in `adaptive/section_tests.rs`. In the
window it is the Forms panel's Sweep, the rail and the section selected together or picked one after the other
([modelling](#modelling-as-in-revit)). A swept blend reads each of its sections the same way (`sweep::section_of`, which names
the section in its messages and gives where it was read, a `Reading`: the axes it is read in, at the nearer end of the piece
of the rail it is square to, that piece and its foot on it, the point of the piece nearest its middle;
`sweep::section_on` reads one on a piece given, as an end section at a turn of the rail is: [swept blends](#swept-blends)).

## Swept blends

A swept blend (`Operation::SweptBlend {path, sections}`, `adaptive/blend.rs`) is Revit's Swept Blend: two or more closed
chains of curves (`sections`, [chains](#chains)) drawn in the family square to one open chain (`path`, the rail), the form
blending from each section into the next along it. In JSON `{"kind": "swept_blend", "path": "rail", "sections": [["a1", "a2",
"a3", "a4"], ["b1", "b2", "b3", "b4"]]}`. Each section is read as a sweep reads one drawn in the family ([sweeps](#sweeps),
`sweep::section_of`): in 2D, in the axes the sweep stands its profile in at the nearer end of the piece of the rail it stands
on, square to that piece within `SQUARE_TOL`. It stands where it is drawn, at its foot, the point of the piece nearest its
middle: at a station of the rail when its foot is within `JOIN_TOL` of one, else between two, the rail cut there, so a straight
rail of two points takes a section in its middle as it is drawn (its points [across, up] are the same measured from the
station or from its foot, both on the piece). The sections are taken in the order of their feet along the rail, whatever order
they are listed in, and the form runs from the first to the last: any rail beyond them isn't swept. Two sections at one point
of the rail are refused, saying to draw them apart along it; so is a section beyond the end of the piece it is square to (all
of it more than `JOIN_TOL` past it), saying how far, rather than moved onto the rail. An end section at a turn of the rail
is read square to the piece the blend runs along, the first's the piece after the turn and the last's the one before; drawn
square to the other, it is refused, saying where the turn is. A rail that can't be swept along (turning back on itself or
too sharply to be mitred) is named as the swept blend's, with the point where it does.

Each section is laid counter-clockwise and resampled by its length to as many points as the others, from its seam (where the
ray along its x from the middle of its area last leaves it; where the ray leaves no side, as a C opening along it, the first
corner counter-clockwise from the ray seen from the middle, so a section that is its own mirror image across the ray starts at
the same one of its two tips wherever it was drawn from), each corner kept as one of its points. When every section's seam
and corners are as many points as the others', they share where those fall, so corners blend into corners and a rectangle into
a rectangle has flat sides; otherwise, as a square into an octagon, the sides between corners are ruled and may twist. A ring
has twice as many points as the most corners a section has (its seam counted), at least 16, in eights, fewer only where the
rail's stations would pass the geometry budget (refused where even that is too few for the corners). Between two sections each station's ring is blended point by point
by the distance along the rail and stood as a sweep stands its profile, mitred where the rail turns; a section at a station
between the ends stands as a sweep stands its profile there, one between two stations where it was read, at its foot; the end
sections stand where they were read and are capped, so a swept blend is always a solid (`void`, a void).

A swept blend has 2 to 16 sections (`blend::MAX_SECTIONS`), checked when it is made and when it is built, as a loft's
profiles are: `Definition::check` refuses fewer than two, a curve that is both rail and section, or one in two sections, and a
file holding more than 16 still reads, the form showing the error. A closed rail, an open section, or one not square to the
rail is refused where the family is evaluated, saying which. The edit is `Definition::add_swept_blend(rail, sections, void)`
("Swept blend", "Void swept blend"; `add_swept_blend_in` with the type's values), the sections split into the runs that meet
(`chain::groups`), evaluated as it is made and taken back with the evaluation's error; a copy runs along the copied curves.
In the window it is the Forms panel's Swept Blend ([modelling](#modelling-as-in-revit)). Tests in `adaptive/blend_tests.rs`.

## Revolves

A revolve (`Operation::Revolve {profile, axis, start, end}`, `adaptive/revolve.rs`) is Revit's Revolve: a chain of curves
(`profile`, [chains](#chains)) turned about a straight line of the family (`axis`: a line, or an open polyline of two points;
not a spline or a Bezier) from `start` to `end` degrees, right-handed about the axis run from its first point to its second,
0 where the profile is drawn. Both are expressions a family parameter can drive (`Definition::exprs`); given none, 0 and 360.
In JSON `{"kind": "revolve", "profile": ["l1", "l2", "l3", "l4"], "axis": "axis", "start": 0, "end": 360}`. The turn is more
than 0 and at most 360 degrees, each angle finite and within a million.

The profile is drawn in one plane with the axis and on one side of it, touching it at most: each within 0.01 mm
(`JOIN_TOL`); one crossing the axis, off its plane, lying along it or crossing itself is refused, saying so. Each point goes
round in steps, eight a quarter turn at least and more for a big profile (a chord comes at most 0.5 mm inside the circle the
farthest point turns round, one step a degree at most), as many as the budget (4096 vertices, 20000 triangles) allows; a
profile too big for eight a quarter turn is refused. A point on the axis is one vertex, the triangles fanning round it, and a
segment along the axis turns into nothing. A closed profile makes a solid: all the way round, the last step closes on the
first ring; part of the way, flat caps close both ends. An open one makes a surface, or a solid when both its ends lie on the
axis and it turns all the way round (a vase's half-section). A void needs a closed solid. `Definition::check` refuses a curve
that is both profile and axis. The edit is `Definition::add_revolve(profile, axis, void)` ("Revolve", "Void revolve"), all the
way round, evaluated as it is made and taken back with the evaluation's error; tests in `adaptive/revolve_tests.rs`. In the
window it is the Forms panel's Revolve ([modelling](#modelling-as-in-revit)); `start` and `end` are typed in All elements and
the test placement.

## Context capture and propagation

`adaptive_capture {sources:[{id,host:{type:"frame",point:"p1"}}, ...]}` captures ordered full project frames from existing adaptive components. IDs or GUIDs are accepted. Face/edge/vertex host structures can be supplied instead, with owner form and current topology token. Output is a Placement with world frames, context text, and source component GUID + exact host per placement number. These source references are provenance of a snapshot, not live constraints: deleting or moving a source does not silently change an existing instance. Capture again to refresh intentionally. Capture supports adaptive component geometry; picking arbitrary wall/roof surfaces directly in the viewport is not yet exposed.

Use captured output as `family {name,adaptive:{nodes,preview:placement}}` for authoring in that context, and `adaptive_place {family,type?,placements:[{adaptive:placement,at?,level?,angle?,offset?,params?}, ...]}` to place on the same hosts: up to 1000 panels in one atomic Undo step, each held in its own axes (`at` defaults to the first frame's point), providing a route for a caller to generate a grid of host snapshots. Face and edge hosts read their barycentric coordinates and parameter with the source instance's resolved parameters. Automatic grid discovery is not implemented, and the one live project host is a divided surface's node: to propagate a panel across a face of a mass, divide the face, place the panel on its nodes and `repeat` it ([divided surfaces](#divided-surfaces)).

An adaptive component (frames of its own, or its family's test placement) is placed by its points and has no work plane but its level: `Model::check` refuses a `host` on one (a project's reference plane, [families](families.md)), so `component` and `edit_work_plane` can't put one on a plane, and `Model::component_placement` and `settle_hosts` leave it upright where its points put it (`adaptive/host_tests.rs`).

## Diagnostics, limits and persistence

`adaptive_evaluate {id}` returns the containing family, definition, exact placement, raw instance parameter overrides, selected type and evaluation with fully resolved parameters. `Evaluation::replay` uses the saved resolved parameters and frames for standalone reproduction. The ordered results and diagnostics identify node, error code, dependency path and cause; valid independent and upstream results survive missing dependencies, cycles and geometric failures. Structural invalidity is previewable while editing, but a committed definition must have unique IDs/numbers, existing dependencies and no cycles. Failed geometric instance placements remain saveable and reopenable.

Limits: 1024 nodes, dependency depth 128, polyline and spline up to 256 points, a chain of 1 to 1024 curves, each named once, built with at most 1024 points (`MAX_CHAIN_POINTS`), 64 loft sections, 16 swept blend sections, a sweep's drawn section of up to 256 points, 32 loaded profiles of 16 loops of 256 points and 512 in all, 256 correspondence samples, per-mesh 4096 vertices/20000 triangles and per-evaluation 400000 triangles. Frames must be finite, orthonormal and within the coordinate budget.

Projects have held adaptive definitions since file format 18, the Family Editor's: a build that reads only up to 17 refuses such a file as newer rather than dropping them, and a file of 17 or before reads with none. The forms' newer shapes came within format 21 and need no step for an older file, but a build from before them doesn't know them: a chain of several curves, written as a list (`"chain": ["l1", "l2", "l3", "l4"]`, [chains](#chains)), a sweep's `section`, a revolve and a swept blend (`"kind": "revolve"`, `"swept_blend"`). Such a build refuses a project or a family file holding one with a serde error (a list where it reads one id, an unknown variant or field), not "saved by a newer BIMCraft". A form of one curve is written as it always was, so a family with none of them still opens there, though an extrusion of an open curve, a surface here, is an error there.

The initial scope deliberately has no graph editor, nested adaptive families, live cross-instance constraints or analytic host surfaces. Future editing must continue using this canonical definition rather than adding a disconnected geometry recipe.
