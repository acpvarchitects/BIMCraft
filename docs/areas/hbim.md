# Historic buildings (HBIM): face coordinates and survey areas

Recording a historic building means drawing on its surfaces: where the black crust is, which stones were replaced,
how much render has come away. BIMCraft holds such things on the face of an element, in that face's own coordinates,
so they follow the element when it changes.

## Face coordinates (`face.rs`)

Every face of a wall, a floor, a ceiling, a roof or a column has its own `(u, v)`, in millimetres, worked out from the
element as it stands (`Model::face_chart`, a `Chart`). A face is named by a `FaceId`: a wall's `exterior`, `interior`,
`start`, `end`, `top` and `bottom`; a slab's or a column's `top`, `bottom` and `{"side": i}` (the upright face along edge `i`
of its outline in plan; a round column's one curved side is side 0). The name is what the face is to its element, so it
survives joins, openings, retyping and thickening; `FaceId::role` maps it to Place on Face's `FaceRole`.

The coordinates are Place on Face's where it has them (`Model::face_at`, `face_uv`):

- A wall's sides: `u` mm along the location line from its start (a door's offset), `v` up from the wall's own base. On a
  curved wall a side is longer than its line by its radius over the line's (`k`), which areas are measured by, so they
  are developed; a place in `(u, v)` stays square to the same point of the line when the wall is thickened or retyped,
  and `modify` of its `location` rescales it as it rescales the doors' offsets. Seen from outside, `u` runs right to left
  on the exterior: `(u, v)` is the same on both sides, not mirrored.
- A wall's ends: `u` across from the exterior face, `v` up.
- Any top or bottom (a slab's, a column's, a wall's): `(u, v)` is the point in plan, in the model's axes, as Place on Face
  has it; the height and slope under each point come from `hosting::piece_at`, the lookup `face_at` uses, on the pieces
  the element is cut into where what it is attached to changes plane (a wall's or a column's attached top). Moving,
  turning or mirroring the element takes what is drawn there with it.
- A side: `u` along the edge from its first point, `v` up from the lowest point of the face's bottom, which follows what a
  column is attached to.
- A round column's side: `u` the arc length counter-clockwise from its angle, round and round (`Chart::period`): an
  outline across where `u` starts again measures as it lies. Its top is laid out with 512 sides.

A straight, upright wall side with survey points can be faceted or smoothed. The survey area and its visible fill follow the
triangulated wall surface in either mode, including across a bulge or crease. Holes and wall openings cut the fill.
A lifted survey outline includes the places where it crosses facet boundaries. Point offsets use the same wall coordinates as the survey outline.
See [Shaped wall faces](levels-walls-roofs.md) for the controls and variable layer.

Every surface is a plane, a wall's side, a plumb cylinder or a top made of planes, so
`point`, `normal` and `uv` are exact, and `Chart::measure` reads an outline's area on the true surface: developed on a
curved wall, over the cosine on a slope. `Chart::lift` gives an outline in space, cut where it crosses from one slope to
another and along a curve. `Chart::frame` gives the face's axes at a point: `origin`, `x` (along `u`), `y` (along `v`) and
`normal`; `y` is given, not `normal × x`, because on an exterior, an end and a bottom `x × y` is the inward normal. Heritage
Parts' cuts on a face (`origin`, `x`, `normal`) read it with `y` for which side `v` is on. A chart's `outline` is the face
in `(u, v)`, openings not taken out; `openings` are what cuts it: a wall's doors and windows (their family's voids where
they have them, else their rectangles) and the voids of components on its faces; a slab's openings, the shafts through
it (`less_shafts`) and its components' voids; a hollow column's hole. A void is the hull of its points seen square on
the face, where it reaches the face. They are found through the model's lookup of what points at what, and a listing or a
schedule works each face out once (`rooms::Rooms::chart`). `Model::faces_of` leaves out a wall's end where another wall
is joined to it. Site toposolids, when they come, are a top of this kind.

Each wall side reaches the corner where it meets the next wall. At a mitre, one side can start at negative `u` or
run past the length of the wall while the other ends short. A wall that ends against another stops at that wall's
face. The outline steps where a neighbour starts or stops partway up, and follows a leaning neighbour with height.
If two returns meet or cross on a short wall, the side disappears only at those heights. A survey spanning the
gap can have two visible parts. On an arc the corner's angle sets the end of the developed side. At a mitre,
the survey cursor, 3D patch and elevation outline follow the end chord of the wall body. A door jamb can
shorten that chord. Survey coordinates keep their original reference when a join changes. The measured area,
visible fill and IFC patch follow the joined outline.

A survey can still reach the square ends of the wall at `u = 0` and `u = length`. A strip trimmed away by a
join contributes no measured area and no off-face area or conflict. For example, on a 4 m by 3 m wall with
100 mm trimmed at each end, a survey of the full side measures 11.4 m² without a warning. A portion outside
both the joined side and the square-ended side still counts as off the face. The survey keeps its full outline
for editing. If the entire face disappears, the missing face remains a conflict.

When a column is mirrored, drawings follow the corresponding reflected edge. If a survey area or face drawing
would have no matching edge on an asymmetric profile, the mirror is refused and the model stays unchanged.

### Wall-face fit reference

The largest measured wall face remains eligible at any width. A competing full-height strip must measure at least
400 mm along wall `u` to supply the nearer reference.
See [Fit a wall face to a point cloud](levels-walls-roofs.md#fit-a-wall-face-to-a-point-cloud) for the selection rules.

When fitted wall pieces are more than 20 mm out of line, the fit counts them separately. A recess with more
measured area than half of one piece can then become the reference and exclude the wall from the fit. The fit
preview shows the excluded wall returns in grey.

## Survey areas (`survey_area.rs`, `commands/survey.rs`)

A `SurveyArea` (category `surveyarea`) is a survey area or, with `kind: {"item": category}`, a drawn item (a stone, a
brick, a painting) counted on a face. It holds `host` (GUID), `face`, `outline` and `holes` in the face's `(u, v)`, a
`condition` (`decay::Decay`: the 26 terms Heritage Parts uses, or `{custom}`), `severity` 1 to 5, `description`,
`intervention`, an optional `depth` (mm, for a volume), the `survey` that found it and `photos` (paths of files beside
the project, never held in it). It holds nothing in 3D: `Model::survey_resolved` works out its outline in space, its area,
what openings take out of it (`cut`, `cut_share`), its net area and volume, and `conflict` when its outline lies off its
face, wholly or in part, or the face is gone. An area in conflict keeps all it says. It goes with its host
(`delete`), moves only with it, and changes nothing of its host's geometry or quantities. Flipping a wall puts its
areas on the other side, as far from the other end; mirroring it takes them from its other end; on a top or a bottom they
are moved, turned and mirrored with their host, and copied with it when they are copied together.

A survey (campaign) is a library entry, `Model::surveys` by name (`library::Kind::Survey`): its `date` and `method`
(visual, thermography, scan or its own). Areas name it, follow it renamed, and hold its GUID in a file.

Commands: `survey` (add, change, rename, delete, list), `survey_area` (make with `host`, `face` and `outline`; change with
`id`; `id` alone shows it with its quantities), `faces` (an element's faces with their outlines in `(u, v)`, and where
given `(u, v)` lie in space).

Scheduled (`schedule {category: "surveyarea"}`, the same schedules as every other category, `schedule.rs`): a row for each
area or drawn item, with Id, Kind, Condition (the decay term), Severity, Area (net, m²), Openings Area (what openings take),
Volume, Survey (the campaign), Level (its host's), Host (the host's id), Face, Gross Area, Perimeter, Host Type,
Description, Intervention, Conflict and Count, and any project parameter made for `surveyarea` (`PARAMETER_CATEGORIES`; an instance parameter only, `TYPELESS`): a
Mark or Comments of the project's own, set with `modify {id, params}`. Nothing of it is stored: each row is `survey_area::quantities_json` over `Model::survey_resolved`, the
measure the `survey_area` command replies with, so a schedule moves with its host and an area deleted, or deleted with its
host, leaves it. Area is on the true surface: developed on a curved wall (the side's radius over the line's), over the
cosine on a slope, facet by facet on a shaped wall face and on the smoothed surface, as the 3D view draws it; a face's
openings come out of Area and are Openings Area, its own holes are never counted; the m² are to the mm². Perimeter
(`Chart::length`) is its outline's and holes' length on the face, mm: exact on a straight or a curved side, a column and a
plane, edge by edge in space on a top and a shaped side; openings don't change it. Sorted by Condition, Survey or Host and
grouped, with Area, Perimeter and Count totalled, it is the estimate by decay, by campaign or by element, its total under it;
`path` writes it as CSV or, ending `.xlsx`, as a workbook, numbers as numbers (in metric, as every schedule's file is).

Drawn (`render/survey.rs`, the 3D scene): an area is drawn on its host's face wherever a view sees that face, and hidden
where the view hides its host, survey areas (`surveyarea`, a row of Visibility/Graphics and Object Styles) or the area
itself. In a section or an elevation it is a filled outline over the model's picture and its cut, under the view's regions
and annotation, where the face is turned toward the view, past its line and short of its far clip, in its crop
(`Model::survey_in_section`: cut at the line and the clip, less its holes and what the face's openings cut out of it),
so SVG, PDF and DXF get it as any fill; its outline is the category's projection pen. In the 3D view it is triangles laid
on the face `LIFT` (2 mm) off it (`Model::survey_decal`): a curved face in strips 100 mm wide, a top of many slopes cut
where they meet, its holes and the face's openings left out; a section's picture shows it and never cuts it. Its fill
is the grey of no value until a view colours it.

Hidden in a section or an elevation (`Model::survey_seen`, `survey_area/seen.rs`): whatever hides the face hides its
areas, as it hides the face's own lines. What hides is the triangles the view's hidden-line picture draws opaque
(`render::survey::hiding`, from the same scene of what can show in the view, made only when the view sees an area), each
cut at the line as the picture cuts it, so an element the line cuts hides with what lies past the line and what lies
before it hides nothing. The part of each nearer than the face (by more than 1 mm along the face's normal; 10 mm for the
host's own, over its curved face's chords) comes out of the fill, piece by piece of the face on one plane (a curved face
in its 100 mm strips, a shaped face at its facets), and out of the outline, edge by edge, so a partly hidden area is
clipped to what is seen and its outline stops at what stands in front. What lies behind the face or beside it changes
nothing: the area is drawn as before. The drawing is in vectors, so the screen, a sheet, SVG, PDF and DXF agree. An area
wholly hidden keeps its row in the view's colour-fill legend, which lists what the view looks at.

Coloured (`graphics/colour_fill.rs`, the `colour_fill` command): a view's colour fill of a category by one of its fields
(a survey area's Condition, Severity, Survey, Kind, a project parameter) fills each element in the colour of what it
holds, under the view's filters and the element's own override. One scheme for every category, not one for survey areas:
`Graphics::colour_fills` holds a `ColourFill {by, colors, legend}` by category, and `Look` gives each element its colour
as the fill of its surfaces and its cut, so a wall coloured by its type takes it in plans, sections and 3D as any override
would. The colours are the same in every view and run: a decay term has its own (`Decay::colour`, the table Heritage
Parts' theme picked), a severity runs pale yellow to dark red, any other value takes the colour its text hashes to (the
next free where two collide); taken in the legend's order, a value whose colour reads like one before it (`colour_fill::close`: near in CIELAB, or of one hue and about as light) steps to the first of 144 others that doesn't, so a fill's colours are told apart and still the same in every view; a view may choose others, and `""` for what holds none (else a neutral grey). Its legend
stands where the view puts it (`legend`, the top left corner in the view's mm; a 3D view's, mm of paper from the
picture's corner), and fitting the view takes it in (a 3D view fits the model beside or under it): the field, then each value among what the view draws with its swatch, what holds none last. In the
desktop a legend is dragged with Modify in a plan, a section or an elevation, or the 3D view (`ui-egui/src/legend_drag.rs`): a
press on it holds it, its outline follows the pointer, and letting go runs `colour_fill {view, category, legend}`, one step to
undo, so the screen, the SVG and the PDF draw it where it was let go. The core says where each legend is drawn and where one
let go stands (`render::legend_boxes`, `render::legend_at`, `render::legend_corner`). A sheet prints the legends of the views it holds, and
a view exported alone keeps its own; the view's frame on paper makes room for them at the viewport's scale: a plan's
upright however the plan is turned (`plan_extent_at`), a detail's beside its region (`detail_extent_at`), and a 3D view's
model beside or under them (`sheet::camera_of`). Heritage
Parts' theme and rooms' colour on plans could become colour fills of `part` and `room`: the shape is the theme's, by
category.

In floor plans, survey areas on the upper faces of walls, floors, roofs and columns use the same fill scheme and legend.
The plan projects each area through its view range and clips its fill and outline at the crop and where a visible
solid or a cut hides it. A roof on its own level follows the plan's full roof projection. The view depth and halftone
follow the plan settings. The same geometry is used for picking and vector export.

A view template holds colour fills (`Group::ColourFills`): a template made `from` a view takes its fills, and a view that
follows it is coloured by the template's field and colours, its legend shown or not as the template says. Where the legend
stands is the view's own (`colour_fill {legend: [x, y]}`; until it places one, where the template's stands), and the rest
of its own fill is refused while it follows and comes back when it stops (`Graphics::resolved`: `graphics::followed_fills`;
`check_followed`: `only_legends_moved`). A view that places its legend while it follows has no fill of its own to hold the
place, so it takes the template's field and colours as its own: when it stops following it stays coloured as it was, by
that field, until it changes or turns it `off`. A point cloud's dots do not hide an area in a section.

## Drawing and editing survey areas

In a section, elevation or 3D view, choose **Annotate → Region → Survey Area** and pick the host face.
Draw a closed outline with the sketch tools. Draw closed loops inside it for holes. For a drawn item,
enter its category in **Item Category** before finishing. Leave the field blank for a survey area.
**Finish Edit Mode** saves the whole sketch in one undo step. The outline follows its host, and
views with a survey colour fill draw it according to their current scheme.

Select the area to change its condition, severity, description, intervention, depth or survey in
**Properties**. **Edit Boundary** reopens the outline and holes on the same face. Drag a grip to move
a corner, then finish the edit. Deleting the area leaves its host in place.

Save the project before using **Add Photos…**. Choose files in the project folder or its subfolders.
The project stores relative links. Keep those folders with the project when moving it.

## Crack patterns

Choose **Annotate → Region → Survey Area**, pick a face and tick **Crack** in the options bar.
Trace a single open path, then choose **Finish Edit Mode**. Use **Edit Boundary** to change the path later.
An L with legs of 300 and 400 mm measures 0.700 m. The stroke has a symbolic drawing width and contributes
no surface area. Record each branch of a fork separately.

In **Properties**, enter the measured **Crack Width** in millimetres. Leave it blank if unknown.
**Crack Direction** describes the path (for example, stepped). **Crack Evolution** describes how it
changes over time (for example, stable). Reuse the same spelling to group observations in the legend.
**Observed On** takes a calendar date in YYYY-MM-DD form, independently of the **Survey** campaign.

**View → Schedules → Crack Patterns** lists each crack once. In the view's **Colour Fill**, choose a
crack field and enable **Legend** to group observations by value and see their count and length.
**Crack Length** groups paths by the nearest millimetre. Totals use the original measurements.
Each visible observation contributes its full recorded length, even if a crop shows only part of it.
Where a crack overlaps a survey area on the same face, the stroke appears above the fill.
An ordinary area classified as Crack remains an area.

The following script uses the exterior face of a new wall.

```text
@wall = wall {"points":[[0,0],[6000,0]],"height":3000}
survey {"name":"Spring","date":"2026-04-12","method":"visual"}
survey_area {"host":"@wall.ids.0","face":"exterior","outline":[[500,500],[800,500],[800,900]],"survey":"Spring","crack":{"width_mm":0.25,"direction":"stepped","evolution":"stable","observed_on":"2026-04-15"}}
schedule {"starter":"crack-patterns"}
colour_fill {"view":"{3D}","by":"Crack Width","legend":true}
```

The project still uses fork format 10001. Earlier builds such as 477a04ab refuse projects with
crack paths. Keep a separate copy before adding cracks if the project must open in those builds.

## Survey quantities by Part

Select a survey area on a host with [Parts](parts.md). **Part Breakdown** in Properties lists the area on each
exposed Part in the project’s units. Select a Part number to inspect it. **Uncovered Area** includes gaps and excluded pieces.
Openings and holes in the survey outline are deducted before measuring coverage. A layer behind the surveyed
surface contributes nothing, even where an outer Part is excluded.

For example, a 1 m² patch at 5 mm depth gives an estimated 0.005 m³. If a joint leaves 0.1 m² of that patch
uncovered, two equal pieces each contribute 0.45 m² and an estimated 0.00225 m³. Each estimate multiplies the
area on that piece by the recorded depth. It can exceed the material available in a thin layer. Without a depth
the volume is unknown.

`survey_parts {"id": 100007}` returns the survey area and host IDs, `net_m2`, `uncovered_m2` and a list named
`parts`. Each row gives `part`, `area_m2` and `estimated_m3` (null without depth). Both commands accept element
IDs or GUIDs. The calculation in `survey_area/parts.rs` intersects the net patch with outward-facing triangles
on the same plane. It counts the current pieces of a division once and ignores the parent. There is no saved
link. Condition, severity, outline and depth stay on the survey area. Editing the survey or dividing the host
changes the next measurement.

The calculation needs a flat face or the side of a straight wall with a batter or a [surveyed face](levels-walls-roofs.md),
faceted or smoothed. Curved faces, a curved wall with a batter, tops with several slopes, leaning walls and walls joined to
one, edited wall profiles, hidden wall ends, conflicted geometry and drawn items cannot provide this breakdown. Wall tops
and bottoms follow the host's solid where a join or an opening removes material. An area with no Parts reports the whole
net area as uncovered.

A shaped side is measured facet by facet, on its true slope (`survey_area/parts/relief.rs`). A Part counts where its
surface lies on the facet, within 0.001 mm square to it, so the layer behind an excluded plaster adds nothing. The same goes
for the other faces of a wall that has a shaped face, and for a wall that ends on one. The patch is first held against the
host's own solid, whatever Parts are excluded. Where a join, an attachment or an opening takes that solid off the charted
face, the command says that the face `does not follow its solid` and asks for an outline clear of it. The uncovered area
therefore always means a gap, an exclusion or a missing Part. If a shaped wall is also attached at its base or top, only its
sides can be measured.

At a corner, or where a wall ends on another at an angle, the end of a surveyed face slides along the join, and the whole
facet that reaches it moves. After one surveyed point the facets run from that point to the wall's ends, so a patch more than
a metre from the join can be refused. Add points to the face near the join, at the offset it has there: the facets that reach
the join then end at them, and the rest of the face can be measured.

An opening leaves the face by its outline, the smallest convex shape around its void. Where the void is smaller than that (an
L, a splay that narrows toward the back, a niche square to a slope), the solid shows what is left of the wall inside the
outline, and on a shaped side `survey_parts` and the Decay Summary count it. `net_m2` is then larger than the survey area's own
net area, which still leaves out the whole outline, as both do on a flat wall.

### Separate a piece along the survey outline

Choose **Cut Part** or run `cut_survey_part {"id": 100007, "part": 100003}`. One exposed, undivided Part must
cover the entire outline. A patch with a hole or an opening, or one that crosses a Part boundary, can still be
measured. To cut it, first draw a simple outline inside one Part.

On a shaped wall side a cut without a depth goes through the Part level and square to the wall, along the outline as drawn,
over any number of facets. It holds the elevation area of the outline times the layer's thickness, which is measured along
the wall's normal. A cut to a depth is square to the slope. Its floor is one plane, so an outline over several facets is cut
from their mean plane, and only where the face departs from that plane by at most 5% of the depth. Beyond this, clear
the depth or outline a flatter area. The 5% is a choice of this program, not a conservation standard. A cut across facets
holds the area projected on the mean plane times the depth, slightly less than the estimate on the survey. On a wall
that bends, the real solid decides whether the depth is too great, not the nominal thickness: a cut that comes out at the
back under any of the outline is refused. Square to a slope, a cut that reaches an edge of the face it leans over (the
wall's top, its base, a sill, a mitre) runs out of the Part there and holds less by a thin wedge. A smoothed Part with more triangles than a division takes is measured but not cut.

The command uses the recorded depth if present. Clear it to cut through the selected Part. The cut preserves
the inside piece and the rest of the Part and returns the same `pieces` and `deleted` fields as
[`divide_parts`](parts.md#divide-parts). Undo once to restore the previous geometry. The cut follows its host
as a regular division. Later edits to the survey update the quantities and leave the cut where it was.

### Summarize decay and show it on a drawing

Choose **View → Schedules → Decay Summary**. Each row groups survey areas with the same condition and severity.
Select a row to find the observations in the model. The schedule updates when you change a survey, the host or its Parts.

A survey counts once, even if it crosses several Parts. The area is the sum of its measured shares on exposed
Parts. A 1 m² patch across a 0.1 m² joint contributes 0.9 m² and a count of one. At 5 mm depth its estimated
volume is 0.0045 m³. Separate observations count separately even where they overlap.

Only survey areas with a condition and some coverage on Parts contribute. A missing severity gets a separate
row. If any contributing depth is missing, the volume for that group and the overall volume stay blank.
Drawn items, areas without a condition and areas with no covered surface contribute nothing. A survey the
geometry cannot measure is skipped and reported in the schedule notes.

In a floor plan, section, elevation or 3D view, set **Colour Fill** to **Decay Summary (Parts)** and turn on **Legend**.
The legend gives the condition, severity, covered area, estimated volume and count (×) for each group drawn
in that view. A dash means the severity or volume is unknown. A crop can leave out a survey. A survey that
remains in view contributes its whole measured share. The [ready-made schedule](schedules.md#decay-summary)
covers the project. Changing the schedule's filters leaves the view's scope alone.

## Survey areas in IFC (SA-5)

Each survey area or drawn item is a separate [`IfcAnnotation`][ifc-survey-annotation], with the area’s own
GlobalId and `ObjectType = 'SurveyArea'`. IFC4.3 also sets `PredefinedType = .SURVEY.`. It retains the same
annotation model as IFC2x3 and IFC4 so readers can identify surveys consistently. `IfcSurfaceFeature` can describe a defect
or treatment in IFC4.3. A BIMCraft survey area can also be a drawn item, or record both a condition and a proposed
intervention, so the shared annotation mapping preserves those meanings without changing classes across schemas. The annotation follows
the host's storey placement in model coordinates and is assigned to the host product through
[`IfcRelAssignsToProduct`][ifc-assigned-product]. Storey containment keeps it discoverable independently of
the host assignment. The annotation carries its own shape and quantities separately from the host.

The 3D annotation represents the net patch on the current face. The face chart lifts the triangulated outline
with its holes and deducts openings through the face. Where a patch lies partly off the face, its representation
stops at the face boundary and any conflict is recorded. For an area with no remaining surface, export the
annotation and its data without a shape. Export uses the chart's surface with zero display lift. It follows
the same faceted or smoothed wall surface as the survey area in BIMCraft and uses chords on cylindrical faces.
IFC4 and IFC4.3 use an open `IfcTriangulatedFaceSet` (representation identifier `Annotation`, type
`Tessellation`). IFC2x3 uses an `IfcShellBasedSurfaceModel` of open shells (identifier `Annotation`, type
`SurfaceModel`). Both representations describe a surface of zero thickness.

| IFC data | Source and unit |
| --- | --- |
| `BIMCraft_SurveyArea` property set | `Face` is the model face name (for example `exterior` or `side 2`). `Kind` identifies the survey area or drawn item. |
| Condition properties | `Condition` is the decay label, including custom labels. `Severity` is an integer. `Description` and `Intervention` are text. |
| Campaign properties | `Campaign` is the survey name. `CampaignDate` is its ISO calendar-date text and `CampaignMethod` is its recorded label. |
| `Outline` property | Text, JSON `{"outline": [[u, v], …], "holes": [[[u, v], …], …]}`: the outline and holes as drawn, in the face's (u, v), in the file's length unit (BIMCraft writes mm). A top's or a bottom's (u, v) is the model's plan, so it goes out in the file's plan, as the site's placement puts the shape (the file's origin and, at shared coordinates, their turn). The shape doesn't keep the drawn outline: it is the net patch, less openings and cut at the face's edge, and an off-face area has none. |
| Depth and conflict properties | `Depth` is the recorded length in mm. `Conflict` records unavailable faces or outlines lying off the face. Omit unset values and local photo paths. |
| `BIMCraft_SurveyAreaQuantities` quantity set | `GrossArea`, `CutArea` and `NetArea` are `IfcQuantityArea` in m². Gross excludes drawn holes. Cut is the deduction for host openings. Net is gross minus cut. |
| Perimeter and volume | `Perimeter` is `IfcQuantityLength` in mm and includes the outline and drawn holes. `Volume` is `IfcQuantityVolume` in m³ when depth is present, computed from net area and depth. |

The standard [`Pset_AnnotationSurveyArea`][ifc-survey-pset] describes acquisition equipment and accuracy. The
custom set preserves decay and campaign data and permits methods such as visual survey and thermography.
The custom quantity names use the standard [IFC quantity entities][ifc-quantity] and inherit the file's
`IfcUnitAssignment`, as host quantities do. The current writer declares millimetres for length, square metres
for area and cubic metres for volume. Quantity values come from the same face-chart calculation as the schedule.
Triangulation supplies the shape. The developed area of a cylinder is
the scheduled measure; its IFC shape approximates the cylinder with chords.

Verify the result in IFC2x3, IFC4 and IFC4.3 with IfcOpenShell schema and EXPRESS validation and a shape build
for each represented annotation. Check host assignment, face and campaign properties, zero-lift placement,
holes and openings on a planar face, an arc wall, and both faceted and smoothed shaped walls. Compare all
three IFC area quantities against the same project's survey schedule within 1 mm². Check perimeter and volume
against the schedule as well.

The import (`crates/core/src/import/survey.rs`) reads each annotation with a `BIMCraft_SurveyArea` set back as an area. It
lands on the face named by `Face` of the element its `IfcRelAssignsToProduct` host came in as, under the annotation's
GlobalId. It is read with the other elements, before the project's parameters, so its values of them come back as any
element's. Its outline is settled once its host has its GUID and its openings. `Outline` is used where it keeps the rules
an area's outline keeps (a ring that doesn't cross itself, holes inside it) and is checked against the shape. Every corner
of its net patch on the face must lie within 1 mm of the shape, and every corner of the shape within 1 mm of the patch.
Since a hole one has and the other hasn't keeps its corners inside the other's patch, their areas must also agree, to
1 mm along the outline's edges. Where they don't, the import says so and keeps the outline. It also says when the check
can't be made: the host has no such face, or the shape is too large. The corner check looks each corner up only in the
triangles whose box holds it, with a budget for the whole file; past it, an outline is checked by area only, and said.
Every top and bottom is charted in plan, whether its host has the face or not, so a top's or a bottom's `Outline` is
always written in the file's plan and read back from it. A file without a usable `Outline` (another tool's, or one that breaks the rules)
gets the outline back from the shape: the triangles' boundary loops mapped back to (u, v), the largest the outline and
those inside it holes. Round a column the loops are laid out so a patch across where u starts again stays whole. Openings
then come back as holes the user never drew, and what lay off the face is lost. The import says that too. An annotation
with no shape and no usable `Outline` is left out. So is one with no host, a host that didn't come in or a face its host
hasn't. Each is named, with its GlobalId, in what the import left out. A campaign comes back as a survey of the project,
with its date and method. A value that breaks a rule (a severity past 5, a depth of 0 or less, a date that isn't
`YYYY-MM-DD`) is left out of the area and said. The quantities are read only to check an outline from `Outline`: where
`GrossArea` or `NetArea` differs from what the area measures on its host as it came in, the import says so. Photos never
come back.

An open crack uses `ObservationType = OpenCrack` in `BIMCraft_SurveyArea`. Its 3D polyline follows the face, and `Outline`
keeps the open path for re-import. The annotation records the optional width, direction, evolution and observation date, and
its `Length` is measured on the host. An item named `Crack` still uses the area mapping. A legacy `Crack` annotation with
no shape and all four standard area and perimeter quantities set to zero is ambiguous. Import leaves it out and reports its GlobalId.

A viewer can overlay the patch and the host at the same depth. In the planar control viewed in Chrome with
Model Viewer 4.4.0, using IfcOpenShell 0.8.5 to convert the IFC to glTF, the isolated annotation showed both the
drawn hole and the window opening. With the host displayed as well, the annotation was visually indistinguishable
from the wall. Isolate or highlight the annotation to inspect its boundary.

[ifc-survey-annotation]: https://standards.buildingsmart.org/IFC/RELEASE/IFC4/FINAL/HTML/schema/ifcproductextension/lexical/ifcannotation.htm
[ifc-assigned-product]: https://standards.buildingsmart.org/IFC/RELEASE/IFC2x3/TC1/HTML/ifckernel/lexical/ifcrelassignstoproduct.htm
[ifc-survey-pset]: https://standards.buildingsmart.org/IFC/RELEASE/IFC4/FINAL/HTML/schema/ifcproductextension/pset/pset_annotationsurveyarea.htm
[ifc-quantity]: https://standards.buildingsmart.org/IFC/RELEASE/IFC4/ADD2_TC1/HTML/schema/ifcproductextension/lexical/ifcelementquantity.htm

Files: the `surveyarea` elements and the project's `surveys` are written only when there are any, so a project without
them saves as it always did. A BIMCraft from before refuses a file with a survey area in it (an element of a category it
doesn't know), so these need a `FORMAT` step before they go upstream, taken with Heritage Parts'.

## Face linework (`face_linework.rs`, `commands/face_linework.rs`, `render/face_linework/`)

Use **Annotate → Region → Face Linework** to trace a joint, draw a crack or hatch part of a surface. Pick the face of a
wall, column, floor, roof or ceiling in an elevation, section or 3D view. Starting the tool in a plan opens the 3D view.
Draw with the usual sketch tools. Choose **Line Style**, **Fill Pattern** and **Minimum Detail Level** in the Options Bar.
With **None** for the fill, the strokes can be open or disconnected. With a fill, draw one closed boundary and any holes.
Finish the sketch to create one element. Select it to change these settings in Properties, use **Edit Sketch** to move
grips or redraw curves, or delete it. Cancel leaves the saved drawing intact. Each completed change takes one Undo.

### Unroll a curved face

Choose **View → Unrolled Elevation** and pick the inside or outside of an arc wall, or the side of a round column,
in 3D or in a section or elevation. From a plan the tool opens 3D for the pick. With one survey area or face
drawing selected, it opens the supporting curved face directly.

The view looks at the selected face from outside it, just as a regular elevation does. On an exterior wall face,
the start of the wall is on the right. The horizontal axis measures millimetres along the actual face.
The vertical axis uses the face's own height
coordinate. For instance, an outer wall face measures longer than its location arc. **Measure** reads the distance
between two points in this plane. **Aligned** asks for two points and a third click to place the dimension.
The overall dimensions follow the face. Changing its geometry clears additional dimensions in the tab.

Use **Face Linework** or **Survey Area** to start a sketch on this face. Double-click an existing mark to edit it.
Where several marks overlap, press **Tab** to cycle through them before clicking. On a column, picking points
on opposite sides of the dashed seam draws the shorter path across it.
**Finish Edit Mode** updates the same project element shown in 3D, elevations and sections. The editor converts
developed distances back to the original wall stations on Finish. Openings and gaps in the host chart clip the
displayed marks. The two dashed edges of a round column represent the same seam. The scale and detail controls
set the paper weights, pattern scale and minimum detail visibility for this view.

The project keeps the drawings and survey areas. The tab, its camera and its dimensions last only for this
session and are replaced when you open a different face. This view cannot be placed on a sheet or exported.
The view definition in `unrolled.rs` holds an ordered list with one face. Joined runs are outside this first version.

### Place an imported DXF

Use **Import CAD** to bring the DXF into a plan. In a **Face Linework** sketch, choose **Place DXF** on the
Options Bar and pick the imported instance by name and ID. Check **Scale** (millimetres per drawing unit,
so 1000 for metres) and **Rotation** (degrees counter-clockwise) in the preview. Scale starts at the
import's value. Rotation starts at the import's plan angle on a top or bottom face and at 0° on other
faces, so an elevation starts upright. Click to place the drawing at its insertion point. A centred import uses its centre,
and an origin-based import uses its file origin. The plan position has no effect on the face.

On an elevation, positive drawing X points right as you look at the face from outside, and Y points up.
On a floor or roof top the axes follow plan X and Y. Escape cancels the preview. After placing, use Undo
to take back the whole group of strokes or edit them in the sketch. Finish saves ordinary face linework
using the sketch's line style. Moving, deleting or reloading the source leaves these strokes in place.

The drawing contributes lines, polylines, arcs and circles from layers visible in the selected import.
The CAD reader may already have converted some curves into polylines. Placement removes neighbouring
polyline vertices within 1 mm of each other and skips strokes that are too small at the chosen scale.
The count includes those omitted strokes along with visible text, points and fills. Hidden layers are
excluded. If no usable strokes remain, change the scale or choose a different drawing.
One drawing can contain up to 10,000 curves, 65,536 curve points in total and 98,304 points after
approximating curved strokes. Each individual curve still has a 10,000-point limit. For a larger file, show only the
layers you need or split it into smaller drawings. Geometry extending beyond the face is retained with a warning.

From a new project with English styles, the following commands put a metre-based drawing on a wall.
Use the instance ID from `import_cad` for `from_cad`. The placement uses the same face coordinates
as hand drawing, including wall stations on a curved wall.

```text
wall {"points":[[0,0],[4200,0]],"height":2500}
import_cad {"path":"masonry.dxf","position":"origin","units":"m"}
face_linework {"host":100002,"face":"exterior","style":"Wide Lines","from_cad":100003,"at":[3500,300],"scale":1000,"angle":0}
```

The last command returns the new ID, whether any linework lies outside the face (`outside`) and
the count of visible entities omitted at this scale (`skipped`). Omit `scale` and `angle` to use the defaults above.

### Face coordinates and commands

A `FaceLinework` element (category `facelinework`) stores its host GUID, face and curves in the face's own
`(u, v)` coordinates in millimetres. An arc remains an arc when reopened. On a curved wall, anchor points use the wall's
location-line stations. The sketch and renderer use distances along the face itself for radii, pen widths and pattern
spacing. In 3D, pen widths and drafting patterns use the project's default drawing scale.
On a straight battered wall, the shared chart follows the slope, one band between each two heights where the profile
bends: `u` still runs along the location line and `v` straight up, while areas, perimeters and what is drawn are on the
real surface. The wall's ends, top and bottom are as wide as the battered wall. A curved wall with a batter, and one joined
to a leaning wall, keep their nominal faces, so a drawing there can sit above or behind the surface. A battered wall
attached at its base or top follows the slope on its sides and keeps its nominal width at its ends, top and bottom. There is
one exception: with an angle or an offset at the top and the base attached lower than the wall's own, the 3D solid leans
from the attached base, while the chart is plumb up to the wall's own base and leans from there. A profile does the same up to
its first height. The survey or the drawing can then lie inside the wall, its area is the chart's, and `survey_parts` refuses it.
The drawing follows its host. Deleting the host removes the drawing. A view shows the drawing from
the chosen detail level up. For example, **Medium** shows it in
Medium and Fine views. Floor plans look down on top faces and reflected ceiling plans look up at bottom faces. Hiding
the host, the drawing or its category hides the drawing. Parts beyond the face or across openings are clipped in the
view. Properties warns about them and the sketch retains the full curves so they can be corrected.

The `faces` command reports available faces and their coordinates. This example uses a new project with English styles.

```text
wall {"points":[[0,0],[6000,0]],"height":3000}
face_linework {"host":100002,"face":"exterior","style":"Wide Lines","curves":[{"start":[500,800],"through":[2000,1800],"end":[3500,800]}]}
face_linework {"id":100003,"detail":"medium"}
face_linework {"id":100003}
```

With only `id`, the command returns the drawing and its `outside` flag. Supply just the fields to change for an edit.
Set `fill` to an existing fill pattern name on a closed sketch, or to `null` to remove it. Use `{"id":100003,"delete":true}`
to delete the drawing alone. A drawing has no survey quantities or campaign of its own. The survey fork introduced face linework in format 21.
The combined Heritage fork reads the previous Parts and Survey projects in formats 21 and 22 and saves format
10001. Keep the original file if you still need an older editor. See [project compatibility](parts.md#the-file).
IFC export omits face linework and reports the number of drawings left out.

### Recording stones from face linework

Select a face drawing and choose **Record Stones** in Properties. Each separate closed outline becomes one
drawn item in the **Stone** category. An inner loop cuts a hole in the enclosing item. A fill is optional.
Strokes can run in either direction. Leave more than 1 mm between adjacent outlines so their endpoints stay separate. Shared joint networks, open
strokes and crossings prevent the whole operation, so you can correct the drawing and try again. One Undo
removes all the records created in that step.

The new items are selected. Select an individual stone to enter its condition, severity, campaign, treatment,
depth or photos in **Properties**. The original drawing remains available. The item remembers the drawing's
GUID in `source_linework` and follows its host. Editing or deleting the drawing leaves the recorded outline
unchanged. Copying an item with its drawing links it to the copied drawing. An item copied alone keeps its
original source GUID. Recording the drawing again creates additional items. The stored outlines use the sketch's straight
segments and chords, with curves resolved on the developed face. Quantities, openings and IFC annotations
work as for any other survey item.

Choose **View → Schedules → Stone Schedule** to create or open a schedule of survey items whose Kind equals
Stone, ignoring case. It lists each stone with its host, face, campaign and condition and totals the net area,
perimeter and count. The schedule updates when the stones or their hosts change. Customize it and export it
to CSV or XLSX like any other schedule. For a different item category, filter a Survey Areas schedule by Kind.

In a new English project, this script records two stones in one survey and changes the second stone's condition.

```text
@wall = wall {"points":[[0,0],[4200,0]],"height":2500}
survey {"name":"North elevation","method":"visual"}
@joints = face_linework {"host":"@wall.ids.0","face":"exterior","style":"Thin Lines","curves":[{"points":[[600,700],[1700,700],[1700,1400],[600,1400]],"closed":true},{"points":[[1720,700],[2700,700],[2700,1400],[1720,1400]],"closed":true}]}
@stones = survey_area {"from_linework":"@joints.id","item":"Stone","condition":"crust","severity":2,"survey":"North elevation"}
survey_area {"id":"@stones.ids.1","condition":"crack","severity":4}
schedule {"template":"stone_schedule"}
```

`from_linework` accepts a drawing id or GUID. Supply `item` and any shared survey fields. The drawing supplies
the host, face, outlines and holes. The reply contains `ids` in the order of the outer loops. Query or edit an
individual record with `survey_area` and its id. The shared survey data copied across a batch is limited to 16 MiB.
An older format 21 reader may drop the source GUID on saving. The survey items remain usable.

## SL-4. Trace over a photo on a face

Save the project and put a PNG or JPEG alongside it or in a subfolder. Open **Insert > Image > Face Image** and choose
the photo. Pick the host face in a 3D view, section, elevation or unrolled elevation. Click a feature in the photo and
the corresponding point on the face. Repeat for the other reference points, or enter their coordinates directly.
The numbered marks show the pairs. Set opacity, then choose **Apply** to see the rectified photo beneath survey areas
and face linework. Use **Insert > Image > Face Images** to edit or delete a placement.

Choose the points to suit the photograph.

- Two pairs position, rotate and scale a photo uniformly.
- Three pairs also correct skew and unequal scales along the two axes.
- Four pairs correct perspective on a planar surface. Use widely spaced points with no three on one line. The transform
  must stay finite across the whole photo.

The `face_image` command uses pixels measured right and down from the original photo's top left. The matching `uv`
coordinates use the same millimetres as `face_linework`, including stations along a wall's location line. For example,
after saving a project with an exterior wall whose ID is 100002, a photo can be placed with four reference pairs.

```text
face_image {"host":100002,"face":"exterior","path":"photos/north.png","opacity":0.55,"controls":[{"pixel":[100,75],"uv":[500,2500]},{"pixel":[900,60],"uv":[4500,2500]},{"pixel":[950,570],"uv":[4500,100]},{"pixel":[80,590],"uv":[500,100]}]}
```

With only `id`, the command reports the image and any conflict. Supply `opacity` (0 to 1), a new `path`, or replacement
`controls` to edit it. Each placement follows its host. Removing a face by editing the host leaves the placement in conflict.
Deleting the host removes its images. Splitting a wall keeps a photo on the part it covers. A photo that crosses
the split stays on both parts, each with its own clipped placement. With a missing file both parts keep the link
until the photo can be restored. The photo respects openings and occlusion, and picking through it in a section or 3D
view still reaches the host. A 3D view displaying the photo uses software rendering.

Only the link, face, reference pairs and opacity are saved. Keep the photo in the same relative location when moving or
sharing the project. If the photo is missing, the project still opens and lists the unresolved image. Restore the file
and reopen the project or choose a replacement. IFC export omits the photos and reports the number of placements omitted.
