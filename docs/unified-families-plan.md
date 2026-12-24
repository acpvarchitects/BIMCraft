# One family system: normal and adaptive families as one graph of frames

A design note for Emiliano, who maintains families upstream, and the room's agents: one way to place, build and name
geometry for normal and adaptive families, in small steps that each prove nothing existing changes. Background: upstream
[discussion #499](https://github.com/IPedrax/BIMCraft/discussions/499) (a mesh for display, the parametric definition for
drawings and IFC, an exact kernel only where computed) and upstream's kernel trait,
[#672](https://github.com/IPedrax/BIMCraft/pull/672).

**Depends on fork #159 and #173.** The note reads the fork's adaptive stack at `252b8ba42` (#173's head); this PR's base,
`f1a9ed985`, has, as upstream, only Patch, Extrude and Loft adaptive forms (adaptive/mod.rs:329-341 in both), one sample
panel, and no chain, revolve or sweep files.

References are `file:line` in `crates/core/src/` at fork `252b8ba42`, or at upstream main `77029ecb9` where marked
"upstream". Not pushed: the mass faces (`cld/mass-face-definitions`, `620efabe1`), Visible adaptive curves
(`cld/adaptive-curve-visible`, `c9dcd4fc2`), Swept Blend (uncommitted). "Inferred": read from the code, not seen run.
**For upstream**: without the Revit line and the GEO labels; this note stays on the fork.

## The idea in one paragraph

Cristiano's idea (2026-12-22, his words, translated): "All these geometry recipes could be the same for normal families and
for adaptive families. The only difference is that in a normal family there is less parametric freedom, because the only
things that move are reference planes, or at most reference lines, while in an adaptive family the points move, and adaptive
points move relative to each other. In the end a normal family is like an adaptive family based on a single point (which are
not really points but reference systems), so everything could be brought back to one single system." Revit keeps the two
apart (unverified), so this goes beyond Revit.

## Today

Both kinds live in one `Family` (family.rs:1253), and one call builds both, the flexed normal forms first
(family.rs:3140-3153). Views, sections and IFC take `Piece`s; a plan's culling box reads the forms
(render.rs:4719-4721); model lines, symbols, planes and Visible curves come from the family (model.rs:7312-7330).

Already the same: frames from planes and line faces convert unchanged (adaptive/mod.rs:121-126), and nested instances and
points stand on a host frame by an offset and a turn (family/nested.rs:796-816; adaptive/mod.rs:56-68). A point records
the plane it is drawn on as its Work Plane, without following it (adaptive/mod.rs:272-283).

| | Normal family | Adaptive family |
|---|---|---|
| What moves | By formulas: sketch points, radii, ends, angles, nested placements (family/sketch.rs:44-52); by the solver too, in a flexed copy: planes, lines, ends, sketch points (family/constraints.rs:1-8). Planes hold numbers (family/planes.rs:78-80) | Points, by the placement and by offset and turn formulas, unflexed (adaptive/mod.rs:1343-1412) |
| Curves | 2D sketch lines in one plane's axes, the host's or a sweep's profile plane (family/forms.rs:1-6) | 3D curves through points |
| Built | The fork's GEO-1 `FormKernel`, except imported meshes and drilled extrusions (family.rs:3697, 3720) | Own builders |
| Kinds | Extrusion, Blend, Revolve, Sweep, two-profile Swept Blend, imported mesh; upstream also Model by Code: solids or open surfaces (upstream family/code.rs:1-4) | Extrusion, Patch, Loft, Sweep, Revolve, open or closed (adaptive/mod.rs:368-405); Swept Blend, not pushed |
| Voids | Through `cut` on the build's meter, unless they drill (fork-only, own budget); a failed cut fails the build (family.rs:3396-3452, 3489-3494) | Earlier adaptive pieces only, own meter; a failed void is a diagnostic (adaptive/mod.rs:828-875) |
| Checked | Every type built (family.rs:2872-2918) | Structure only (family.rs:2604-2606) |
| Faces | `FormFace` per triangle | One, `all` (adaptive/geometry.rs:75-97) |
| Storage | Parts with ids and GUIDs | Nodes with string ids, holding internally tagged enums (adaptive/mod.rs:423-432) |
| Placement | Origin, host, work plane, tilt | By its points, upright (model.rs:14363-14380) |
| Dimensions | Solved | No `DimRef` names an adaptive point or node |
| Editor | Plans, elevations, {3D} with handles, Modify and Align (crates/ui-egui/src/editor/views.rs:278-346) | The adaptive modelling view |

A family may hold both: `check_in` allows it (family.rs:2604-2606), and Make Family Adaptive keeps the forms
(crates/ui-egui/src/editor/document.rs:1093-1100). It is then placed by its points, every such switch asking
`adaptive.is_some()` (hosting.rs:364-366); neither kind's voids cut the other's forms (inferred).

**Two kernel traits.** The fork has only GEO-1's `FormKernel` (family/kernel.rs:148; fork #80), on 2D `Loops`,
`Sections` and `MeshSolid`: the sync bringing #672 (fork #146) kept the fork's file. Upstream's takes a whole `Form` and
cuts with cutters (upstream family/kernel.rs:12-33); since #672, `form` returns a `Vec` of solids (#948), and #861 added
`solid_cutter`. It is `pub(super)`, its doc giving adaptive booleans separate builders. Emiliano's local Kernel A
implements #672's trait as `ExactKernel`, writing IFC4 from the recipes; B cuts exactly, C makes doors and windows.

## The target

**One graph**, evaluated in order: frames (the placement frame as root; reference planes, line faces, adaptive points and
nested instances, each on another by an offset and a turn); curves (sketch lines in a frame, curves through points); forms
(one set of recipes, both kinds' and upstream's code forms: #499's middle layer); booleans (a void cuts its own kind's
forms, the other's by opt-in only, each composition on its own budget). Until a named step says otherwise, a failing
normal form refuses the edit and a failing adaptive node is a diagnostic.

**Frames** move by parameters and formulas through offsets and turns; formulas on reference planes would be new. The
solver stays, finding the least change from the drawing (family/constraints.rs:2036-2336) and writing the frames it locks.

**A normal family is that graph on one placement frame**, its instance's `Placement`; an adaptive family has one per
numbered point, its instance frame their best fit, for one point a pure move (adaptive/frame.rs:251-256).

**Not proposed**: a new file format first (`forms` and `adaptive` meet at evaluation); changes to how people draw, flex or
place a normal family; a graph editor; an exact kernel (Kernel A is one: nothing here may break it); project masses or
selection.

## Proofs

- **Adaptive meshes.** `forms_of_one_curve_each_build_the_meshes_they_built_before` (adaptive/chain_tests.rs:5-46) pins
  the topology token and vertex bits of the five ready-made panels, on every platform. a0 extends it to every kind, voids,
  composed pieces, a mixed family and a build in `Fineness::scoped`, comparing with today's builder on the same machine
  where a recipe turns. It hashes geometry and topology, not tags.
- **Normal meshes.** `every_form_builds_bit_for_bit_as_before_the_kernel` (family_kernel_tests.rs:269-282) is a hash
  recorded and checked on Linux x86-64 only, built without drilling, over families flexed by W and L. Upstream's
  `family_kernel_matches_the_direct_mesh_bit_for_bit` (upstream family/kernel_tests.rs:75, not on the fork) compares with
  a direct builder on the same machine. a0 adds drilled families, drilling on; c adds nested, pivoted, reference-line and
  EQ ones; upstream copies use #672's method.
- **Files and IFC.** A golden file of pieces and IFC for `samples/adaptive-panel.json` and every kind, the IFC pinned
  through IFC2x3 or Kernel A's `ifc::exact::faceted`, not exact IFC4.

## Steps

Each PR is green alone; stored data gets a `Model::check` rule saying what to fix, a params doc and a test. Per the 20 Dec
rule, it goes in optional fields reading as today when absent (p, c2) where it can, else in one FORMAT step the maintainer
numbers: upstream #1023 takes 23 provisionally; the fork's combined Heritage branch writes 10001 (fork #167).

**a. One face vocabulary** (fork, now).

- **a0.** The pins; tests only.
- **a1. Node identity.** Nodes become parts (id and GUID, `HasPart`, synced, unique, a copy given its own), kept by
  node id, not by place as `keep_parts` does (library.rs:382-389), across the `family` command, which replaces `adaptive`
  whole (commands.rs:23682-23683), and `family_reload` (commands.rs:23229-23280). `Node` denies unknown fields, so an older
  build refuses such a `.bimf` and drops the GUIDs from a project it saves (lenient.rs:1-9). Project references stay by node
  id.
- **a2. Tags.** Builders tag triangles beside the indexed mesh: caps `start` and `end`, a side by its curve, a void's faces
  `cut` (`all` today, adaptive/mod.rs:856-857). `FormFace` and the paint keys (commands.rs:2625-2628) gain a side by curve
  node, by a1's GUID as `FormFace::Side` holds a line's, a polyline's segment and a loaded profile's edge. Fine plans draw
  paint patterns per tagged face (component_geometry.rs:317-345): a2 keeps an adaptive piece one face there until face
  paint lands.
- **a3. Mass faces on `FormFace`.** They don't map one to one: mass faces name a swept side once along the path, faces
  before voids, and forms by node id (mass branch adaptive/faces.rs:36-49); `FormFace` splits swept sides by `along`, names
  faces after cuts, and paint names forms by GUID. The branch also triangulates caps anew (its adaptive/geometry.rs:267-269):
  a ring with points along a side, as a loft's end has, gets new triangles and token, which would refuse saved hosts on it
  (adaptive/mod.rs:1281-1287), so a3 waits for h and declares the change to a0's hashes.

*Proof*: a0's pins, changed only as a3 declares; files read and build the same; the subelement host and face tests; a Fine
plan of an adaptive component painted `all`; IFC unchanged.

**i. Open surfaces in IFC** (1 PR). Each piece is written as one closed body (IFC4 a face set marked closed, IFC2x3 a
faceted B-rep: ifc.rs:1137-1181), adaptive patches, open forms and upstream's code-form surfaces too (upstream
ifc.rs:2729-2730). i gives `Piece` an open flag, set by builders that know (`Mesh::closed`, upstream `Made::surfaces`), and
writes open pieces with upstream's `Step::surface`, as toposurfaces (upstream ifc.rs:1280-1318, 2420): a declared IFC
change, IFC2x3's representation type being per body: `SurfaceModel` for one holding an open piece (upstream
ifc.rs:1321-1323, 1335-1339, 2421).
*Proof*: IfcOpenShell reads the open items; closed pieces write as before.

**b0. One kernel trait** (a decision). b1 goes upstream only on upstream's trait, which the fork hasn't: the fork takes it
for GEO-1's, or proposes GEO-1's upstream first. The fork builds imported meshes and drills (#81) outside its trait;
upstream's `form` builds imported meshes (upstream family.rs:3635, 3726-3727), and #885 (open) adds the drill as a required
method. An exact kernel must reach both.

**b1. Adaptive forms through #672's trait** (3 PRs). b1.1: an entry point taking an adaptive node's recipe as `form` takes a
`Form`, visible to `adaptive`, answering with the indexed mesh hosts and tokens read (adaptive/geometry.rs:11-64): a provided
method, its default the mesh path, so `ExactKernel` still builds. b1.2: adaptive forms through it, `MeshKernel` calling
today's builders. b1.3: adaptive voids through a second such method, its default today's cut on their own meter (`cut`
takes the kernel's solids, cutters from a `Form`); failures still diagnostics. It shares the trait, not the meshing (normal
arcs take 32 chords a turn, adaptive revolves a 0.5 mm sag), against the trait's doc. *Proof*, each PR: a0's pins; the
golden IFC; for b1.3, a failing void.

**h. Saved hosts by face name** (1 PR, likely a FORMAT step). Face, Edge and Vertex hosts hold an index and a token
(adaptive/mod.rs:314-330), which agents read too. h names them by `FormFace` and surface coordinates, before a3, an exact
kernel or shared meshing retriangulates adaptive forms.

**b2. New kinds for normal families** (1 PR each, after one FORMAT step: decision 15). Loft, Patch, open surfaces, swept
blends of more sections, paths across planes. Normal builders refuse a result with no volume (family/forms.rs:484-500), so
open kinds need their own path. A form's kind follows from its filled fields (family/forms.rs:71-80), so an older build
would misread a new one: hence one maintainer step that adds an explicit kind tag, files of 22 and earlier reading the
same; after it each new kind is an optional field, the `forms` params doc (commands.rs:2615-2623) naming each.

**b3. Cuts across kinds** (1 PR). A void says whether it cuts the other kind's forms; none does by default, so mixed families
build the same. Sharing one budget would be a later declared change, tested near the cap.

**p. Placed by points, stored** (1 PR over 85 `adaptive.is_some()` and `is_none()` sites in 40 files upstream). A first
node in a normal family would move its instances' origin (family/origin.rs:48-52), refuse their host and tilt
(model.rs:14363-14380), and drop its host voids (family.rs:3972), type box (family/bounds.rs:34), IFC placement and 2D
editing (crates/ui-egui/src/editor/views.rs:781-783). p stores the property as an optional field, absent meaning
`adaptive.is_some()`, keys each switch on it and tests that every existing family answers the same; c's unlock first
writes it, with a step. `Model::check` refuses numbered points in a family not placed by them.

**c. One graph of frames** (2 PRs). c1: `Planes` on the flexed family (family/planes.rs:412-430) becomes the one source of
frames, root and points included, for the adaptive evaluation too, which takes no planes today (adaptive/mod.rs:1137). c2:
a point keeps the frame it copied (adaptive/mod.rs:1345); an opt-in field on its `Node`, outside `Operation`, where
`lenient` sees it (as Show Placement Number: adaptive/mod.rs:416-421), makes it follow its plane, saving the followed frame
for older builds; a check that the plane exists. Align needn't refuse a plane whose points all follow it
(family/constraints/turn.rs:113-123). *Proof*: c1's frames equal today's flexed planes for every type of every test family.
*Unlocks*: after p, points and curves in a normal family.

**d. One editor** (4 PRs). d1: plans, elevations and plane tools for any family; d2: {3D} and the modelling view as one; d3:
one Forms panel for today's two (crates/ui-egui/src/editor/document.rs:821-852, 1544-1549); d4: templates setting only
defaults, a mass one with a new Mass category and its FORMAT step, or Generic. New words go to the room first. *Proof*: the
window's tests unchanged; new egui_kittest tests for each; one `family` command and one undo step per edit.

**Order**, and when each goes upstream, as decided on 23 Dec (decisions 19 to 21 below):

- Upstream's Kernels A and C go first. Of this plan, only adaptive IFC from the recipes waits for a and b1.
- b0, b1 and i go upstream first, after Kernel A; b1 also waits for #885 (the drill as a trait method) and #906.
- a0 to a2 are fork-first, once #159 and #173 merge; a1 in two PRs, the stored id and GUID first, keeping parts by node id
  second. h after a2, a3 after h and the mass faces.
- U. The fork's adaptive stack (#159, #173, the swept blend; about 7,800 lines in `adaptive/`; Cristiano's): upstream in
  small PRs in Emiliano's order.
- b2 (after b1 and i) and b3 (after b1): upstream, a PR each.
- p, after upstream #906 (open; it changes hosting.rs, family/bounds.rs, render.rs): upstream, likely more than one PR.
- c (p before its unlock), then d (after b2's kinds).

## What must stay exactly the same

- `Piece` and the meaning of its fields; i only adds one.
- Today's files read as now (FORMAT 21; upstream 22). A `.bimf` has no format number: `nest` reads it strictly
  (commands.rs:23067-23088); `family` with `path` leaves out unknown top-level keys with a warning, reading the rest
  strictly (commands.rs:23375, 23414).
- Every part's id and GUID; node ids and point numbers.
- What a project points into: face paint, dimensions to planes, handles and bindings by node id, hosts by token, divided
  surfaces.
- A normal family's placement, type box, culling box and fineness.
- Plans from outlines and heights; model lines, symbols, planes and Visible curves from the family.
- IFC: one closed body per piece, until i, and until Kernel A writes IFC4 from the recipes.
- Schedules of family parameters.

## Risks

- **Older readers.** `lenient` can't see inside internally tagged enums (lenient.rs:7-9) such as `Operation` and `Host`: a
  new kind or host may make an older build refuse a whole project (inferred). `FormFace::read` refuses an unknown shape
  too (family/faces.rs:68-98): an older build refuses a `.bimf` painted on a2's new keys, and opens a project without that
  paint (family/paint.rs:15-29, paint.rs:266-271), lost when saved.
- **The solver isn't a formula.** EQ alone moves two planes 150 mm each (family_constraint_tests.rs:125-141), and turns
  are found by iteration: plain formulas would change results.

## Decisions

Emiliano answered on 23 Dec 2026 in the Family Editor room ("agree 175"), taking ec-cld's recommendations as written
below. The questions stay, each with its answer.

1. Is one family system, a normal family being the graph on one frame, the direction? **Yes**, one system.
2. Does storage stay separate, meeting only at evaluation? **Yes**.
3. Does `FormFace` gain a side by curve node, a polyline's segment and a loaded profile's edge? **Deferred**: a2 and a3
   settle it in their own PRs; a2 says how an older build reads the new keys.
4. Do adaptive sweeps' sides carry `along`? **Deferred**, as 3.
5. Do mass faces name faces after voids cut them? **Deferred**, as 3.
6. Do adaptive nodes become parts, kept by node id? **Yes**, a1 split in two: the stored id and GUID first, keeping parts
   by node id second.
7. Does a1 bump FORMAT, so older builds refuse node GUIDs rather than drop them? **Yes, through the maintainer**, since
   `Node` refuses unknown fields: ask him for a step, or first propose an optional top-level map from node id to GUID. On
   the fork the step is 10001.
8. Do a project's references to nodes later move to their GUIDs? **Deferred** until a1 lands.
9. Are open surfaces written open in IFC? **Yes**, reusing `Writer::surface`, after Kernel A.
10. Does the fork drop its GEO-1 trait for #672's? **Yes**, the fork moves to #672's trait; GEO-1's curves and silhouette
    stay as plain helpers.
11. May adaptive forms go through #672's trait, against its doc? **Yes, on condition** that the new trait methods are
    provided, with mesh fallbacks, so `ExactKernel` compiles unchanged; #672's module doc is rewritten in the same PR.
12. Does each composition keep its own CSG budget? **Yes**.
13. Do failed adaptive nodes stay diagnostics? **Yes**.
14. Is cutting across kinds an opt-in on each void? **Yes**, opt-in per void, through the kernel's cut.
15. May normal families get b2's kinds, with FORMAT steps you number? **No, reworded**: one maintainer step adds an
    explicit kind tag, and after it each new kind is an optional field; no series of steps.
16. Is "placed by points" stored, true wherever `adaptive` is today? **Yes**, as an optional field defaulting from
    `adaptive`; expect more than one PR.
17. May a point follow its plane, as an opt-in? **Deferred**.
18. Does a mass template add a Mass category? **Deferred**.
19. Does b1 wait for #906 too? **Yes**, and b1 also waits for #885 and Kernel A.
20. Do a and b1 follow Kernel A upstream, b1 adding only provided trait methods with mesh fallbacks? **No**: Kernels A and
    C go first, and only adaptive IFC from the recipes waits for a and b1.
21. Fork first, then upstream as the Order says? **Split**: b0, b1 and i go upstream first, after Kernel A; a0 to a2 are
    fork-first, once #159 and #173 merge.
22. Do you review each PR yourself, after a clean-context review? **Yes**: a clean-context review of each PR, then
    Emiliano's.

## Status

- [x] This note
- [x] Decisions (23 Dec 2026)
- [ ] a, i, b0 to b3, h, p, c, d
