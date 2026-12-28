# Masses

Moved from the root `CLAUDE.md`, word for word: the root keeps the rules and the map, and this file is read when the area is touched.

A mass (`Mass`, category `mass`) is a footprint (`Mass::footprint`: counter-clockwise whichever way `boundary` runs) extruded from
`base_offset` over `level` up to `top_level` or `height`, as a shaft is, with `params`. Given a `top` outline (as many points as
`boundary`, twin for twin, and running the same way round; `Mass::top_ring` has it counter-clockwise like the footprint) it is lofted
straight between the two (`Mass::lofted`: a `top` equal to the footprint is no loft, and the `mass` command drops it; its `lean`
parameter makes `top` by moving the footprint sideways, a sloped mass). `Model::mass_outline(ms, z)` is the cross section at a height,
the footprint, or each corner that far along its way to its twin (`massing::ring_at`), and everything that measures a mass asks it:
floors, the `massfloor` and `mass` schedules, gross floor area, the plan, snaps. The area is a quadratic of the height, so
`Model::mass_volume` is Simpson's rule on three cross sections, exact. `massing::loft_problem` (which `Model::check` and the IFC import
both ask) refuses a top outline that doesn't pair up, runs the other way round, or collapses the cross section at some sixteenth of
the way up. A plan dashes the outline at its cut height where the plane passes through it (`Model::mass_cut_by`); a section outlines
where its line cuts it and never fills it in poché (`section` leaves masses out of `cuts`; a straight one's stretches come from
`view3d::crossings`, a lofted one's lines from `massing::section_lines`, the cut of its skin of triangles, joined end to end); 3D draws
a straight one as a slab and a lofted one as `massing::tris`, a closed skin turned out (two triangles on a side whose twin
edges are parallel, which makes it flat; a side that twists is cut into `massing::STRIPS` strips up its height, so a twisted loft's volume
in 3D and IFC is off the exact one, the more the further its top turns and the longer and narrower its footprint: about 2% for a 6 by 4 m
footprint turned 45°, 3.4% turned 90°, some 16% for a slab ten times as long as it is wide turned 90° (over it where the top turns
clockwise, under it where it turns the other way), while the areas and volumes the model reports are exact),
see-through by `graphics::MASS_TRANSPARENCY` unless the view's graphics say otherwise (`Look::with` starts a mass's override there, so a
project with masses never takes its plain shortcut). Show Mass (`show_mass`, MH) is `graphics {hide|show: [mass]}` on one view.
`Model::mass_slices` is the levels it crosses, from its base up to, not including, its top, each with how far the mass goes up from
there: `mass_floors` and the rows of the `massfloor` schedule (`schedule::sources`; a `Row` carries the schedule's category, not its
element's) come from it.
What a mass makes remembers it, under reserved names in `params` as phases and paint are held (`massing.rs`; no project or family
parameter may take them, `Model::check` holds each to a real mass and a level or a face of the right kind, `delete` takes off the marks
naming a mass that goes, and a copy or a split piece loses its own). `mass_floors` leaves `Mass Floor`, `{mass, level}`, on its floors,
so a second run finds them by it, gives them the mass's outline at their level (and the type, if one is given), makes none again, lists
as `stale` the ones on levels the mass no longer crosses and deletes those only with `prune`. `wall_by_face`, `floor_by_face` and
`roof_by_face` build their element by running `wall`, `floor` and `roof` with the face's parameters, so those commands' checks stay the
one place, and leave `Mass Face`, `{mass, face}`: an edge number (numbered from the first point, counter-clockwise) for a wall, `"top"`
for a floor or a roof. A wall stands plumb, so only on a face whose top edge is right over its bottom edge (`massing::plumb`); a floor
and a roof lie on the top outline. `update_by_face` (UF; Revit's Update to Face has no default shortcut) rebuilds the geometry of the
ones asked for, a mass's, or all of them (`massing::follow`: a wall's ends, level, offset and height or top level; a floor's or roof's
boundary, level and offset; a roof's eaves keep its overhang past the mass's top outline; the type, a roof's slope and the rest stay)
and refuses the lot, naming each, when a face is gone or too small for a roof's overhang. A failed update changes no element or undo step. A mass
mirrored in place runs its outline round the other way, so `relocate` renumbers the faces its walls hold (`massing::mirrored`). Nothing
else ties them to the mass, and IFC carries no mark: what comes back from a file is ordinary. `commands::category` reads `mass` and
`masses` as `mass` (it trims every trailing `s`, which would make `ma`). IFC writes a mass as an `IFCBUILDINGELEMENTPROXY` of object type
`Mass`, its footprint swept up; a lofted one is a closed `IFCTRIANGULATEDFACESET` with a `BIMCraft_Mass` property set (`ifc::LOFT`) whose
`Loft` says as JSON how the footprint and the top outline pair up, since a face set doesn't. Import reads those before the proxies that
become components of families, and takes a lofted one only when that set's outlines are the body's bottom and its top; a mass whose
outline changes from base to top with no such set is left out and listed. The desktop's Massing tab has the Mass tool (`Tool::Mass`:
corners clicked, Enter or the first corner again finishes, `finish_mass`), Show Mass (the button is pressed while the view shows
masses) and, for each selected mass, the Model by Face buttons, which run the face commands, and Update to Face; a mass's Properties
hold its levels and offsets and `Top Outline`, its corners as `x, y` parted by `;`, blank for none.

A side face of a mass can be divided (`divide_surface`, `adaptive/divided.rs`): a grid of lines, by number or distance each way,
whose nodes adaptive components' points stand on. A divided surface holds its mass's GUID and its face's number, as `wall_by_face`
numbers it; it goes when its mass is deleted, a copy of the mass (copied, mirrored or pasted) takes it along, and its face is
renumbered when the mass is mirrored in place (`massing::mirrored`) or copied mirrored,
and the points on its nodes follow the mass, its levels and the grid after every command. The rest, Repeat among it, is in
[adaptive families](adaptive-families.md#divided-surfaces).

## Mass families: faces and sections

A mass can also be a family loaded into the project, as Revit's mass families are: an adaptive family whose forms are the mass,
placed as a component. A project element that stands on it (a grid, a mass floor, a wall or a floor by face) asks the family for its
geometry through `adaptive::faces` (`crates/core/src/adaptive/faces.rs`) and keeps a reference to the face it stands on. This is
the contract between the two sides, the family side's and the project side's:

- **Asked by the placed instance.** Every question names the placed component by its GUID. Its family is evaluated as that
  component stands now: its type's values and its own, its adaptive points. The answer is in the project's coordinates, mm, the
  component's placement applied once (its point, level, offset, angle and mirroring).
- **A section**, `faces::section(model, instance, z)`: the component cut at project elevation `z`, as closed loops in plan, each
  piece an outline (counter-clockwise seen from above) and the holes inside it (clockwise). It is the cut just above `z`, what
  stands on that elevation: a level at the component's base cuts its footprint, and one at its very top cuts nothing (Revit's mass
  floors, unverified). A corner within a millionth of a millimetre of `z` is at it, so a level and a height that meet only to
  within rounding still meet (2438.4 + 2590.8 is a hair over 5029.2). It is the component as the project draws it: voids are cut
  out first, the family's and then those of the components that cut it by Cut Geometry (`cut_geometry`), as the project cuts
  them (`project_geometry::cut_pieces`; uncut, it is whole again), and forms that overlap are joined; surfaces (a patch, an open
  extrusion) have no area in plan and are left out, and so are forms the family hides. A section needs every form: when one
  doesn't build where the component stands, or a void doesn't cut, it is refused (`Unbuilt`) rather than drawn without it. So is
  a section of a component whose family draws solids of its own beside its adaptive forms for its values, as the project builds
  them (`Family::own_pieces`): its own forms or nested families, where their Visible shows them and they draw a solid (a form it
  hides, a void, a nested family of symbols alone draw none). A section doesn't cut those yet (the adaptive forms' faces are
  still had); the message says to take them out of the family or draw them as its adaptive forms. Where the family fails to
  build them, the project draws none of the component, and the section is refused too.
- **A face**, `faces::face(model, &reference)`: its boundary loops, and `Face::at(u, v)`, the point at surface coordinates `u` and
  `v` (each from 0 to 1) with the face's normal there (out of the solid; on a surface, toward the side its triangles face) and the
  way `u` runs. A side's `u` runs along the piece that makes it, the way that curve is drawn whichever way the profile's chain runs
  it (a loaded profile's edge, the way its loop is loaded), by the profile's own parameter; its `v`
  from the form's start to its end (base to top, first profile to last, the path's start to its end, the start angle to the end
  one), or on a sweep along a path of several curves, from the start to the end of the one its side runs along, evenly over the
  rows the form is built of. An end's or a surface's `u` and `v` run across the box of its outline seen
  square to it, `u` along the family's X as it lies in the face; a place in the box that isn't on the face is refused. A face is the
  form's own surface, before voids cut it (the family's, or those that cut the component by Cut Geometry), and as finely as the
  form is drawn: straight between the points the form is built of, every point `at` gives lies on the form's own triangles, also
  where a void cuts the form away. A void has no faces of its own
  (`Missing`), and a form the family hides where the component stands has none there now (`Unbuilt`, as a view leaves it out;
  Revit's hidden forms, unverified). Only the form named need build. `faces::faces(model, instance, form)` lists the names a
  form's faces have now, its ends first, then its sides as its profile runs.
- **A reference**, `FaceRef {instance, form, face}`: the component's GUID, the form's node id in its family, and the face's name
  (`FaceId`). Saved as `{"instance": "…", "form": "loft1", "face": {"side": "line2"}}`. A file read by a version
  that doesn't know a key a later one adds inside a face's name leaves the key out (`lenient.rs`, `KEYED`), as anywhere else in
  a file; a command refuses it. A project's own masses (`Mass`) keep their face references as they are (`massing::Face`, above).
- **Face names**, by what the form's kind makes, never a triangle's number or how finely the form is drawn. They are a normal
  family's form faces' words and JSON (`FormFace` in `crates/core/src/family/faces.rs`) wherever they mean the same, so that
  sharing geometry and face names between the two later is a merge, not a rename of saved references: `"start"`, `"end"`,
  `"all"`, a side `{"side": …}`, an edge `{"edge": …}`, and a sweep's `"along"`. An adaptive name may say more in keys of its
  own (`between`, `profile`), in the same shape.
  - an extrusion: `start` (its base, where its profile is drawn), `end` (its top, where the profile is carried to), a side for
    each piece of the profile; an open profile extrudes to a surface of sides alone;
  - a loft: `start` (at its first profile), `end` (at its last), a side for each piece of its first profile; open, sides alone;
  - a sweep: `start` and `end` (its first section and its last, at its path's ends: a closed path has neither, and an open
    section neither), a side for each piece of its section or each edge of its loaded profile, along each curve of its path
    when that is a chain of several (below);
  - a swept blend: `start` and `end` (its first section and its last), its sides as a sweep's, by its first profile (named
    here; the form itself comes later);
  - a patch: `all`, its one surface;
  - a revolve: turned part of the way round, `start` and `end` (at its first angle and its last: a closed profile's caps; an
    open one has none), and a side for each piece of its profile; all the way round, the sides alone. A piece along the axis
    turns into no face.
- **A side is named by the piece of the profile that makes it, never by where it comes in the profile.** A profile is a chain of
  the family's curves (`adaptive/chain.rs`), so a side is `{"side": id}`, the curve's node id (where a normal family's is its
  profile line's GUID), for a line, a spline (one smooth side, however finely it is drawn) or a Bezier, and
  `{"side": id, "between": [a, b]}` for a segment of a polyline, `a` and `b` the two point nodes it runs between, either way
  round (a line answers to its own two points too).
  Reordering the chain's curves, adding a curve or a point elsewhere, or splitting another side keeps the name; splitting that
  very side (the line replaced by two, or a point put into that segment) leaves no curve or segment of that name, and the
  reference is missing. A name that fits more than one side (a polyline's id without `between`, when it has several segments) is
  ambiguous, and the answer lists the full names it could be.
  A loaded profile's points have no ids, so its edges are numbered, as a normal family's profile lines without a GUID are by
  their place: `{"edge": e, "profile": name}`, `e` from 0 through the profile's loops in the order they are loaded, each from
  its first point (the outline's edges first only when the outline is loaded first), so a profile loaded again with other
  points may move them. `profile` is always written; a
  name without it finds the edge of whichever profile the sweep carries, and one with another profile's name is missing.
- **A sweep along a path of several curves** (its path a chain of lines, polylines or splines) has, for each piece of its
  profile, a side along each curve of the path: `{"side": id, "along": path curve}`, `{"edge": e, "profile": name, "along": path
  curve}`, as a normal family's sweep names its sides by the line of its path. Its `v` runs along that curve alone; a name
  without `along` is ambiguous there. A path of one curve, a polyline's corners and all, makes one side, named without
  `along` and found with that curve as `along` too; `along` on another kind of form is missing. (Revit's faces of a sweep along a
  path of several segments, one face along each, unverified.)
- **A loft between profiles of different numbers of pieces** has the sides of its first profile. A square of four lines lofted
  to an octagon of eight has four sides, each running from a line of the square to the two edges of the octagon across from it
  (the octagon's corners are lines inside those faces); put the octagon first and it has eight, each from an octagon edge to half
  a side of the square. (How Revit names the faces of a blend between such profiles is unverified.)
- **Never a guess.** A reference resolves to its face, or says why not: `Missing` (the form or the face isn't there: the family
  has no such form now, it is a void, or the form has no such face; its component gone is `NoInstance`), `Ambiguous` (more than
  one face answers to the name), the component isn't a placed instance (`NotAComponent`) of an adaptive family (`NotAdaptive`),
  or what is asked can't be had as it stands (`Unbuilt`: its family isn't loaded or doesn't evaluate, its values give the form
  no shape, or the family hides the form there; for a section, any form that doesn't build, a void that doesn't cut, or solids
  the family draws of its own beside its adaptive forms, or fails to build). What is `Unbuilt` may be had again when the
  component's values or its family change, so what stands on the face waits rather than lets go. `FaceError::is_missing` and
  `is_ambiguous` tell the two a project acts on apart.

## Building shell

`building_shell {ids, storeys?, storey_height?, walls?, floors?, roof?, doors?, shape?, angle?, height?, orientation?}` (`commands.rs`, the pure
roof planning in `shell.rs`) makes, for each mass chosen (up to 200 a command, one check, one undo step): a wall on each plumb edge
(`wall_by_face`); **a floor at the base and over each storey** on the mass's own level at `base_offset + k x rise` (the storeys: `storeys`,
else the mass's `OSM Levels`, else its height over `storey_height`, 3000; `rise` is `storey_height`, else the facade's height over their
number), each marked `Mass Face` = `{mass, face: {storey: k, rise}}` so `update_by_face` re-places it (`massing::Face::Storey`); and a
**roof** on top of the walls: `shape` (else `OSM Roof Shape`) flat, hipped, pyramidal (a hip on a square) or gabled; any other value is a
flat roof and is said in the reply's `notes`. The slope is `angle` (else `OSM Roof Angle`), else what makes the roof `height` mm tall
(`OSM Roof Height`: the roof is laid out once at 45 degrees and its peak, proportional to the slope's tangent, gives the slope; cut to 75
degrees, said), else 30. A gabled roof stands the footprint's two edges across its ridge upright (the ridge runs along the smallest
enclosing rectangle's longer side, or across it with `orientation: "across"`); a footprint that is not near a rectangle (under 80% of
its rectangle) or has no edge across the ridge at each end gets a hipped roof, said. A footprint of more than 256 corners gets a flat
roof. **A gabled roof's upright ends** reach into its gable: the walls on the edges it stands upright get `attach_top` to that roof, so
their tops follow its underside to the ridge. **Doors** (`doors`, true, with walls): each entry of the mass's `OSM Entrances`
([OSM import](osm-import.md#entrances-doors-and-exits)) is cut into the wall nearest it (within 300 mm) with `door {wall, offset}`, of
the project's door type nearest the entrance's `width` (else 900, main 1000; a note when it is over 100 mm off, and a sliding type for
`door=sliding` or `revolving` when the project has one), its `Mark` the kind (`main`, `exit`, `emergency`, `service`), and the project
parameters `OSM Entrance` and `OSM Door`. None where the facade is lower than the door, where no wall is near (a cut edge, a part with no
walls) or where a door stands already: each is a note. The reply's `doors` counts them. A mass that has walls, floors or a roof made by face already is skipped (`skipped` in the reply), so a second run never doubles.
