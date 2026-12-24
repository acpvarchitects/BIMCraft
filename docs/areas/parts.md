# Parts of elements and the heritage set

Read when touching `crates/core/src/parts.rs`, `parts/solid.rs`, `parts/state.rs`, `parts/bent.rs`, `parts/drawn.rs`,
the `create_parts`, `part` and `parts` commands, how a part goes to IFC and comes back (`ifc.rs`, `import/parts.rs`), or the
desktop's parts tools (`crates/ui-egui/src/parts.rs`, `divide.rs`). Aimed at the recording and restoration of historic buildings (HBIM): a wall is its
plaster and its masonry, and each is described, dated, measured and treated on its own.

## What a part is

A part (`Element::Part(BuildingPart)`, category `part`) represents a piece of a wall, floor, roof, ceiling or component
(`parts::HOSTS`). Each part has its own ID and GUID. BIMCraft stores a **recipe** and derives the shape from the host.

The recipe identifies the `host` by GUID. Its `source` selects a layer of the host type by the layer's GUID
(`Source::Layer(guid)`) or the entire host (`Source::Whole`). A divided piece records its `parent`. A part created directly
from the host has no parent. The part can override its layer's `material`.

The IFC kind (`predefined_type`) can be insulation, precastpanel, userdefined or notdefined. A userdefined part requires
an `object_type`. **Exclude Parts** sets `excluded`, keeping the part in the project while omitting it from exports.
Each part also carries the heritage set and its project parameter values (`params`). The `part` category belongs to
`PARAMETER_CATEGORIES`. The `Source` enum can accommodate additional kinds of source.

Everything else is **worked out from the host as it stands, each time it is asked for** (`parts/state.rs`), so nothing goes
stale: move the wall, stretch it, put a window in it, change its type's layer thicknesses, and its parts are what they are of
it now. `Model::part_solid(&BuildingPart) -> Result<Vec<[P3; 3]>, String>` is the solid: a closed surface of triangles in
**model coordinates** (mm, x east, y north, z up; not the host's axes), each counter-clockwise seen from outside, so its normal
points out. A wall's part is its layer between the layer's two faces (cut as the 3D view cuts a wall into layers: by the
distance from the location line, the outermost and innermost layers taking what lies past them at the ends), with the ends the
wall's joins give it, its top and base where what it is attached to puts them, and its doors and windows cut through. A
floor's, a roof's or a ceiling's is its layer between two planes, from the top down, less its openings and the shafts through
it; over a variable layer those above follow a shaped top and those below stay level. A component's is its family's forms.
The host's prisms (`walls::prisms`, `floor_prisms`, `roof_prisms`) are welded into one surface by `solid::mesh`: no face lies
inside it and every edge of a triangle is another's the other way round (`solid::closed`), which is what `csg::subtract` takes
and IFC calls a closed face set. `Model::part_prisms` gives the prisms themselves, for what would rather cut in plan. A
wall's opening whose family has void forms of its own, and a component on its face that has them, leave no rectangle in the
prisms: the voids are cut from the solid in their shape (`parts/bent.rs`, `walls::host_voids_in`), as the 3D view and IFC cut
the wall, or the opening's rectangle where that fails, and such a wall's parts are triangles, no prisms (`part_is_mesh`). The
wall's own schedule takes these voids off its volume only where its face is surveyed.

`Model::part_quantities` reads the **net volume** and the **net area** off that solid, so openings, shafts, joins and, later,
divisions, gaps and offsets are in them with no code of their own. The volume is the solid's (`solid::volume`). The area is
that of the solid's faces that lie in the plane of the layer's own face and look the way it does (`solid::facing`,
`Model::part_facing`): for a wall's part the face on its own side of the wall (its elevation, less doors and windows): a layer past the last
structure layer, the interior plaster, on the wall's interior face, any other on its exterior face (the structure, as all of a
wall is, on its exterior one; a type with no structure layer has its thickest stand for it; `parts/state.rs`'s `interior`), for
a floor's, a roof's or a ceiling's part its top (less openings and shafts; a sloped one's along its slope), but for a
ceiling's layer under its structure, its plaster, the underside, the face it shows. A component's part
has a volume and no area. `part_layer`, `part_material` (its own, else its layer's, else its host's structure's),
`part_thickness`, `parts_of`, `part_divisions` and `part_state` (all of it at once) give the rest. A material may say how heavy
it is and how it carries and holds heat (`Material::density`, kg/m³, `conductivity`, W/(m·K), `specific_heat`, J/(kg·K); the
`material` command, null clears a value, and zero also clears density): a part made of it then shows them, its
`mass_kg` (density by its net volume) and, one layer of one material, its `thermal_resistance` (its thickness in metres over
the conductivity, m²·K/W).

## Conflicts

When the recipe no longer applies, the part is **in conflict**: it stays in the model, `Model::check` passes, and
`Model::part_conflict` (and `conflict` in every listing) says why and what to do. The cases: the host's type has no layer of
that GUID (the type was swapped, or lost the layer; a type's layers keep their GUIDs by place when its list is given again);
the layer has no thickness; the host has no layers at all; the part it was divided from is in conflict; or it is all of an
element that has parts of its layers too, which would be counted twice. A part in conflict has no solid, measures nothing and
is not exported. `part {id, layer: n}` says which layer of the host's type it is now, which keeps what was said of it.
`Model::check` asks only what never depends on the host's state: a host of a kind that has parts, a parent that is another part
of the same host and none of its own divisions, a layer named by a real GUID, a material of the library, an `object_type` for a
user-defined part, a severity of 1 to 5, text within `MAX_TEXT`, and no second part of the same thing.

Deleting a host also deletes its parts and their divisions. Copying a host copies the parts, their divisions and their
values. A part moves with its host. It inherits the host's phase and design option unless it has its own assignments
(`phasing::value`). `Session::stamp` leaves both unset on new parts.

A survey shape on a wall can change its faces or the end of a wall that meets it. The parts follow it (`parts/bent.rs`):
the whole wall's solid is bent as the wall's own is (`walls::shape::Shaper`), laid out flat, cut at the boundaries between
the layers and bent again, so the variable layer takes the change, the others keep their thickness, and the layers hold
between them what the wall holds. A net area is measured on the shaped face, along its slopes and facets: a triangle counts
where it looks as the bent face does at that point (`Shaper::looks`), or as the flat one did, so a cut parallel to either
shows a face of its own and one a few degrees off adds nothing (`solid::facing_bent`). Divisions cut the bent solid, and
plans, sections, the 3D view, schedules and IFC read it. A wall's layers are worked out once and kept until the model
changes. Three limits: a part of a smoothed survey can have more triangles than a division takes
(`csg::MAX_TRIANGLES`), and is then measured and drawn but not divided; a part of a wall that has a shaped face, or ends
on one, and also joins a leaning wall is in conflict; and at a corner of layered walls, a face moved in past its outer
layers makes the wall's own outline cross itself, so the parts there don't add up to it.

## Commands

**Create Parts** (`create_parts {ids}`) creates one part per layer with positive thickness. For a component or a host
whose type has no layers, it creates one part for the whole host. A thermal layer's part starts as INSULATION.
The command creates only missing parts and refuses the request if every selected host already has all its parts.

Use `part {id | ids, …}` to set `material`, `predefined_type`, `object_type`, `excluded`, the heritage set (case-insensitive
keys) and `layer`. Use `parts {host?, ids?, conflicts?}` to list stored values and current properties. The commands
`modify` and `elements` work on parts as they do on other elements.

## Divide Parts

**Divide Parts** (`divide_parts {id | ids, cuts, offsets?}`) uses the geometry engine in `divide.rs`
([parts-geometry](parts-geometry.md)). It accepts a `Recipe`'s serialized `cuts` and `offsets` in model millimetres,
divides the solid with `divide::divide` (a cut that misses leaves the entire selection unchanged),
and keeps the recipe on the part (`BuildingPart::division`) in its host's own coordinates (`Model::element_frame`: a wall's
start and the way it runs, a slab's first corner and side, a component's place and angle, at its level's elevation;
`HostFrame::local_recipe` and `model_recipe`). Each piece is a part of its own with the same host and source, its
`parent` the divided part and `piece` its `PieceKey`; it starts with the divided part's material, kind, heritage values and
parameters. Its solid is worked out when asked for (`Model::part_division`, then the piece by its key, brought back to the
model), so the pieces follow the host as the part does; a cut that no longer meets the solid is left out
(`divide::regenerate`), listed on the divided part as `division_conflicts`, and a piece it no longer makes is in conflict.
Divided again, a part keeps the pieces whose keys the new recipe still makes (ids and values) and the others are deleted,
with what was divided from them. The old keys are first read in the new recipe's numbering (`Recipe::places_in`,
`PieceKey::renumbered`): a cut the same as one before (the same plane, or the same points in the same frame, whatever its
gap or depth) is identified wherever it occurs in the recipe. Pieces uniquely matched through surviving cuts keep their
ids, GUIDs and survey values. Replacing a contour elsewhere creates fresh pieces with new ids and no recorded decay.
For example, crust recorded on a patch of plaster stays with the surveyed area. Removing that contour and drawing
another retires the old survey. A separate unchanged contour keeps its survey. `cuts: []` makes the part whole. A level a
part's cut divides by can't be deleted while that part stays: `delete` names the level and the part.
A part divided by hand (`parent` without `piece`) is refused,
since its pieces would be counted with the division's. The divided part is the sum of its pieces, as HP-1 already counted
it: listings and schedules count the pieces.

What is approximate: each piece works its parent's division out again, so a part of n pieces is divided n times when all
are drawn or listed; a mirrored component's frame doesn't mirror, so a division of one follows it turned, not mirrored.

Select a survey area to [measure its overlap with exposed Parts](hbim.md#survey-quantities-by-part).
`survey_parts` reads the current pieces. **Cut Part** (`cut_survey_part`) takes the survey outline as a closed
sketch on one undivided Part. It leaves the survey record on its host. Both work on the battered and surveyed sides of
a straight wall: without a depth the cut is level and square to the wall, with one it is square to the slope
([the rules](hbim.md#separate-a-piece-along-the-survey-outline)).

## The heritage set

Five values every part may have (`Heritage`), shown everywhere under `Heritage::NAMES`: `SU_Code` (the stratigraphic unit's
code), `Historical_Period` (in the project's own names), `Decay_Pathology` (`Decay`: one of a list of the words conservation
uses for forms of decay, or `Custom(text)`; the words only, never a standard's definitions), `Decay_Severity` (1 to 5) and
`Intervention_Type`. Anything else is a project parameter for parts.

## Read by name

`schedule::fields(m, "part")` lists a part's fields and `schedule::field_text`, `picks` and `check_rules` read them from
`parts::json` (what `elements` shows): `Id`, `Host`, `Host Category`, `Host Type`, `Level`, `Layer`, `Function`, `Material`,
`Thickness`, `Net Area`, `Net Volume`, `Density`, `Mass`, `Thermal Conductivity`, `Thermal Resistance`, `Specific Heat`,
`Predefined Type`, `Object Type`, `Excluded`, the five heritage names, `Conflict`,
`Count`, the phases and the design option. A value nobody gave is no value, never 0 (`From::Held`). A part that parts were
divided from lists them (`divisions`) and no area or volume: they hold them.

## Schedules

Parts are a category schedules are of (`schedule {category: "parts"}`), and a schedule of them grouped by `Intervention_Type`
or `Decay_Pathology`, with its net areas, net volumes and counts totalled, is the restoration's bill of quantities:
`schedule {starter: "restoration-quantities"}` makes it in one go, and `path` writes it as CSV or a workbook. Excluded parts
are left out; parts in conflict are listed with no area or volume, and named in the table's `notes`. The detail is in
[schedules](schedules.md#restoration-quantities-for-parts).

## IFC

**Out** (`ifc.rs`). Each part an export writes (`parts::exported`: not excluded, not in conflict, and not divided from one it
leaves out) is an `IfcBuildingElementPart`: its GUID its GlobalId, its id its tag, placed where its host is, its body a closed
face set in its host's own axes, shaded in and associated with what it is made of (named by that, else by its host's type),
its `PredefinedType` and `ObjectType` its own (IFC2x3 has no kind of part). `BIMCraft_PartQuantities` holds its `Width`,
`NetArea` and `NetVolume`, since IFC4 has no quantity set for a part; `BIMCraft_Heritage` the heritage values said. Host to
parts and part to pieces are `IfcRelAggregates`, as a host's bars are. What is the sum of parts (a host with any written, a
divided part) has no `Body` of its own (a wall keeps its `Axis`), so nothing is drawn or measured twice, and its base quantities
say its lengths only, no area or volume (the maintainers' conditions on #440). A divided part says how in
`BIMCraft_PartDivision` (`Division`: its recipe as JSON, in millimetres in its own placement's axes), which only BIMCraft reads.
A material's weight and heat go out as `Pset_MaterialCommon` and `Pset_MaterialThermal` (IFC2x3: `IfcGeneralMaterialProperties`
and `IfcThermalMaterialProperties`), in the derived units the project names once a material says any. `ci/ifc-coverage.txt`
has parts, a division and a material's values, for IfcOpenShell in all three schemas.

**Back** (`import.rs`, `import/parts.rs`). When an IFC product has no body of its own and aggregates
`IfcBuildingElementPart` objects, the importer uses their bodies to measure the host (`Reader::items`). This applies to
walls, slabs, roofs, coverings and components. The layer set supplies the thickness even if a part is missing. Once
everything is in, the element is taken apart again as `create_parts` would, and each part of the file is made the part whose
box holds the middle of its own, the nearest first; only where the file has one, so a part an export left out stays out. Each
takes the file's GlobalId, kind, object type, material (where it isn't its layer's), heritage set, project parameters and
phase. A part whose division BIMCraft reads is divided so again, its pieces matched in their turn; a division the file doesn't
say (another program's) or that can't be read leaves the part whole and lists its pieces in `skipped`, as a part where no part
of its element is. A part names its layer by the layer's GUID, which the import gives anew at the end (`relayer`). Materials
take their weight and heat back. `ifc_parts_tests.rs` exports, imports and compares a wall with a window and a door, a floor,
a roof, a ceiling, a component, a divided part, and IFC2x3.

**Not yet**: an excluded part isn't in the file, so it doesn't come back, nor that it was excluded; a floor whose top layer's
part was excluded comes back that much lower (its top is its parts'), and a roof or a ceiling the same at the face it is read
by; a part divided by hand (`parent` without `piece`) comes back whole.

## The file

The combined Heritage fork saves projects as **10001**. It reads projects from both earlier branches in formats 21
and 22, including their parts, survey areas and divisions. Project parameters for parts use the `part` category.
Save a copy before upgrading if you need to work in the older editors.

Format 10001 belongs only to this fork. An editor limited to 22 refuses the new file before it can drop fields.
The fork also refuses formats between 22 and 10001. Those numbers belong to independent upstream changes.
Projects from before 21 still use the existing migrations. Early Heritage builds used a top-level `parts` key in
format 18. This reader skips that key and reports it in `left_out`.

Use the combined editor to open older Heritage projects. Other editors that write 22 can refuse Part elements or
survey areas, omit Parts Visibility, wall shapes and thermal values on save, or restore a cleared default density.

## In views

**Parts Visibility** in the view's Properties controls whether the view shows the original element, its parts or both.
The default is Show Original. The equivalent command is `graphics {view, parts_visibility: original | parts | both}`.
See [views and graphics](views-and-graphics.md#parts-in-views) for how plans, sections, elevations and 3D views draw
and pick parts.

Below Parts Visibility, **Color Parts By** sets the view's `theme`. Choose none, a field from the heritage set, Material
or a project parameter for parts. When the view colours its parts, **Parts Legend** (`theme.legend`) becomes available.
A template that controls Parts Visibility controls both settings and disables them in the view's Properties.

## In the desktop

`crates/ui-egui/src/parts.rs`, each action a command, tested in `tests/parts.rs` (`BIMCRAFT_PARTS_DUMP=<folder>` writes
screenshots of them in both profiles, light and dark):
- **Create Parts** runs `create_parts` on the selected walls, floors, roofs, ceilings or components from the Create panel
  of the Modify tab. It switches the view to Show Parts unless the view already shows parts or a template controls
  Parts Visibility. Creation and the view change share one undo step. The new parts become the selection.
- **Exclude Parts** and **Restore Parts**, the Part panel while parts are selected: `part {ids, excluded}`, each greyed out
  while none of the selection is in or out.
- **A part's Properties**: Identity Data (Original Category and Original Type, its Layer and what that does, Material, its own
  or By Original, which is its layer's; Kind, IFC's kind; Object Type; Excluded), Dimensions (Thickness, Area, Volume, as
  `parts` works them out; a divided part's are its pieces') and Heritage (the set by its names: a decay of the list's words,
  or Other Decay for one in the project's own; Decay_Severity 1 to 5). Of several parts, what they share is shown and a value
  set goes to all of them, through `part`; what the core refuses is said in the status bar and changes nothing.
- **The Materials window** says a material's Density (kg/m³), Thermal Conductivity (W/(m·K)) and Specific Heat (J/(kg·K)),
  each blank for not said (`material {density, conductivity, specific_heat}`).
- **Divide Parts** and **Edit Division**, the Part panel (`crates/ui-egui/src/divide.rs`, tested in `tests/divide.rs`):
  - Divide Parts, while the parts selected are neither divided nor pieces, opens the 3D view and waits for a click on a face
    of them (`Scene::face_at`). Where the view shows the original, a face of the host is taken only where one of the parts has
    a face in its plane, so a depth is measured from the part's face. Esc gives up.
  - The view turns square to the face, parallel and fitted to the parts, and the sketch begins on it (`Of::Divide`): its
    points are in the face's own axes (`sketch3d::Surface::Face`, x level, y up the face), drawn with the Draw panel's shapes,
    snapped to the sketch's own ends. The Options Bar has Gap, the joint's width, From, how far in from the face an
    outline starts (blank: at it), and Depth, how far it cuts from there (blank: through). An outline from the face is a
    `Cut::Sketch`; one that starts in is a `Cut::Profile` on the face's plane between those two depths, a hollow or a
    lacuna that doesn't reach the face. Edit Division takes either up again with its From and Depth.
  - Finish chains the lines end to end (`parts::drawn::redivided`): a chain that closes, or a closed shape, is an outline,
    one that doesn't a line across; curves go as their points. Each part gets `divide_parts` with its cuts, one undo step that
    also shows parts in the 3D view; the pieces are then selected. What the core refuses is said, the sketch kept. Lines that
    branch are refused before that. Cancel leaves the parts as they were, the selection back.
  - Edit Division, while a divided part or pieces of one part are selected, takes up the division's sketch on the face its
    first line was drawn on (`parts::drawn::sketched`), with its Gap and Depth. A line left as it was keeps its cut's place
    in the division, so its pieces keep their ids and values, even when a line before it was taken out; new lines go
    last. Replacing a contour elsewhere starts a new piece with a fresh id and no recorded decay.
    Cuts drawn elsewhere, planes and profiles, and offsets stay as they are, the pieces they name and the faces they
    move in numbered again as the division now is (a face moved in on a piece of a cut taken out goes with it).
  - While Divide Parts waits for the face, the Options Bar offers Level, Grid and Reference Plane, each a list to check;
    with one checked, Finish Edit Mode divides without a sketch. A level cuts as `Cut::Level`, which follows the level and
    keeps it from being deleted. A grid cuts as an upright `Cut::Plane` through its line and a reference plane as a
    `Cut::Plane` square to its own normal, both where they stand at Finish: moving them later leaves the cut where it was.
    One already in the division isn't added twice; each takes the Gap.

## Next

A profile sketched on a work plane other than the part's face, sketching a division in an
elevation, snapping to the part's edges while sketching, tags of parts, the theme's own
colours chosen in the desktop, its key placed clear of the window's view tabs, and a slab whose outer layer's part is excluded
read back where it was.
