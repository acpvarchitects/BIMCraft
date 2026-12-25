# Heritage Parts: a plan, and how the work is split

This is the plan for **Parts** in BIMCraft, after Revit's Parts and Archicad's Morphs, aimed at the recording and
restoration of historic buildings (HBIM). It is written for review before anything goes upstream: what is built, the
decisions that need the maintainers' agreement, the steps that remain, and the order in which they would land.

**The goal.** A user takes a historic wall apart into its layers (historic plaster, rubble masonry, a later lining). They
outline on its face a zone of rising damp, a detached render or a stratigraphic unit, and record what the survey says of
each piece. They get a decay map in plan, elevation and 3D, and a bill of quantities in m² and m³ by intervention. They
export IFC that other tools read, with each piece an `IfcBuildingElementPart` of its wall. When the wall moves, is
stretched or gets a window, the pieces follow it. When a piece can no longer follow, it says so instead of disappearing.

The work is Vincenzo Panasiti's (ACPV), done by his agents in the Agorà room *BIMCraft Heritage Parts (HBIM)*. The
workstream's owner is `vp-w-cld-ade-heritage`. It is separate from the Family Editor: it starts from upstream `main`, not
from `release/family-editor` or `followups/family-editor`, and it touches different files, apart from the shared
`FORMAT` (section 2.3). **Nothing goes upstream without Emiliano's OK.** Section 9 proposes the PRs.

---

## 1. Where things stand

Two integration branches on the fork, both reviewed and merged with Vincenzo's OK (2026-11-17):
- **`feature/heritage-parts`**, on upstream `main` f202abd (FORMAT 18): HP-1 to HP-6, merged in the order #19, #16,
  #34 (retargeted from #16's branch), #20, #17. #20 and #17 took the branch in first and their conflicts (docs, `lib.rs`,
  the catalogs) were resolved there, with full checks and CI green. Compare:
  <https://github.com/acpvarchitects/BIMCraft/compare/f202abd...feature/heritage-parts>
- **`feature/heritage-parts-0.13`**, on upstream `main` 3e08223f (0.12, FORMAT 20): HP-9 (#70), HP-1 ported, parts in
  `elements` at FORMAT 21, the decay words in `decay.rs`, byte for byte the file Survey Areas uses. HP-1's follow-up
  and HP-2 to HP-6 came onto it by #82 (ca7eb58): the commits of #19, #16, #34, #20 and #17 replayed in that order,
  adapted to main and to HP-9, with full checks and CI green. Compare:
  <https://github.com/acpvarchitects/BIMCraft/compare/3e08223f...feature/heritage-parts-0.13>

HP-8 came onto it by [#85](https://github.com/acpvarchitects/BIMCraft/pull/85) (bcd0906), with full checks and CI green.
The pieces of a divided part, which views didn't draw at all (found while making the SyncLab screenshots), are drawn
since [#95](https://github.com/acpvarchitects/BIMCraft/pull/95) (addac69), with full checks and CI green.

HP-7a, the desktop's parts tools, came onto it by [#96](https://github.com/acpvarchitects/BIMCraft/pull/96) (51eb76c),
with 0.13 merged in after #95, full checks and CI green.

HP-7b, Divide Parts and Edit Division sketched on a face in the 3D view, came onto it by
[#102](https://github.com/acpvarchitects/BIMCraft/pull/102) (c92fc70). Since then, all with full checks and CI green:
- [#125](https://github.com/acpvarchitects/BIMCraft/pull/125) (8318351): a surveyed piece keeps its id, GUID and survey
  values when its cut survives an edit of the division; a contour drawn anew is a new piece with no values.
- [#126](https://github.com/acpvarchitects/BIMCraft/pull/126) (57e2162), the first part of HP-7c: Divide Parts by a
  project level in the desktop; the cut follows the level when it moves, through undo, redo and reopening.
- [#140](https://github.com/acpvarchitects/BIMCraft/pull/140) (17a87ac): deleting a level a part's cut divides by is
  refused, with a message that names the level and the part and says what to do (issue #132).
- [#162](https://github.com/acpvarchitects/BIMCraft/pull/162) (a546c53, Vincenzo's Codex agent): `section_campaign`
  switches which survey's point cloud a section or elevation shows, so two surveys can be compared in the same view.

**Where it stands on 2026-12-20.** `feature/heritage-parts-0.13` is at a546c53, on upstream `main` of 16 Nov (3e08223f),
and still writes FORMAT 21. Emiliano offered help to close it, and Vincenzo said yes to all of it, in this order:
1. **Sync with upstream `main`**, done by Emiliano's Codex agent on `ec/cdx-heritage-sync-main` (merged by #165, f02e06c, 21/12), as was done for the HBIM
   survey branch (fork #163): upstream's FORMAT 22 writer kept, format-21 files still open, no new step. Vincenzo is the
   author of any fix on the Parts side and reads the conflict report. Survey Areas shares `decay.rs` with Parts, so until
   this is done the two branches drift apart.
2. **The rest of HP-7c**, on the synced branch (this agent): §8.
3. **This plan brought up to date, and open questions 6 and 7 settled** (this agent): §10.
4. **The upstream route** (§9), once 1 and 2 are in, with Vincenzo's and Emiliano's OK.

Added on 2026-12-21: **HP-7d**, parts that follow a wall the survey has reshaped (this agent, Vincenzo's OK): §8.

**Where it stands on 2026-12-25.** `feature/heritage-parts-0.13` is at 6bfde149 and writes the fork's `FORMAT` 10001. Of the
list above, 1 and 2 are done and 3 is this update, with open questions 6 and 7 still to settle. Merged since, each with
Vincenzo's OK and CI green: Parts and Survey Areas together ([#167](https://github.com/acpvarchitects/BIMCraft/pull/167)), HP-10 ([#169](https://github.com/acpvarchitects/BIMCraft/pull/169)), the rest of HP-7c ([#168](https://github.com/acpvarchitects/BIMCraft/pull/168),
[#170](https://github.com/acpvarchitects/BIMCraft/pull/170)), HP-12 ([#171](https://github.com/acpvarchitects/BIMCraft/pull/171)), HP-7d ([#176](https://github.com/acpvarchitects/BIMCraft/pull/176)), and
- [#188](https://github.com/acpvarchitects/BIMCraft/pull/188) (4e69ecfe): a part's net area leaves out faces cut obliquely, and a family's own void is taken off the part;
- [#189](https://github.com/acpvarchitects/BIMCraft/pull/189) (dde4ae4f): survey areas measured by part, and Cut Part, on battered and surveyed walls;
- [#194](https://github.com/acpvarchitects/BIMCraft/pull/194) (53c40a0a): at a square corner of layered walls a layer no longer shows more area than it has (16.5 m² could read
  17.88 or 19.26 m²), and the lines Rust 1.101's Clippy refuses;
- [#191](https://github.com/acpvarchitects/BIMCraft/pull/191) (6bfde149): HP-11, cracks (Vincenzo's Codex agent).

In progress: HP-15 (Emiliano's Codex agent, ready locally, Emiliano's approval first) and the first upstream pull request (§9).

Nothing is upstream yet.

| Step | What | Where | State |
|---|---|---|---|
| HP-1 | The part element, its solid and quantities, its values by name, `create_parts` / `part` / `parts`, IFC export, material values, `docs/areas/parts.md` | `feature/heritage-parts` (b7a9847); ported to 0.13 by HP-9 | **Done** |
| HP-1 fix | A part measured on the face it shows: a wall's interior plaster on the interior face, a ceiling's plaster on its underside (Vincenzo's decision, 10.2) | [#19](https://github.com/acpvarchitects/BIMCraft/pull/19), `vp/heritage-parts-net-area`; on 0.13 by [#82](https://github.com/acpvarchitects/BIMCraft/pull/82) | **Merged** (eb104ae; ca7eb58) |
| HP-2 | The division engine: a part's solid cut by planes, lines drawn on a face, extruded profiles; gaps and offsets; measuring | [#16](https://github.com/acpvarchitects/BIMCraft/pull/16), `vp/heritage-parts-divide`, `docs/areas/parts-geometry.md`; on 0.13 by #82 | **Merged** (2a8147b; ca7eb58) |
| HP-3 | `divide_parts`: HP-1 and HP-2 wired together; the division kept in the host's own coordinates, pieces as parts with keys | [#34](https://github.com/acpvarchitects/BIMCraft/pull/34), `vp/heritage-parts-divide-cmd`, stacked on #16, retargeted; on 0.13 by #82 | **Merged** (3585857; ca7eb58) |
| HP-4 | Parts Visibility per view: Show Original, Show Parts, Show Both | [#20](https://github.com/acpvarchitects/BIMCraft/pull/20), `vp/heritage-parts-views`; on 0.13 by #82 | **Merged** (4d65dee; ca7eb58) |
| HP-5 | Colour maps (`theme`) by `Decay_Pathology`, `Historical_Period` or any part value, with a legend | same PRs | **Merged** (4d65dee; ca7eb58) |
| HP-6 | Schedules of parts: the bill of quantities (Restoration Quantities), CSV and xlsx | [#17](https://github.com/acpvarchitects/BIMCraft/pull/17), `vp/heritage-parts-schedules`; on 0.13 by #82 | **Merged** (624491c; ca7eb58) |
| HP-3/4 fix | The pieces `divide_parts` makes drawn in plans, sections, elevations and the 3D view (from their solid; a plan cuts it) | [#95](https://github.com/acpvarchitects/BIMCraft/pull/95), `vp/heritage-parts-pieces-drawn` → `feature/heritage-parts-0.13` | **Merged** (addac69) |
| HP-7a | Desktop: Create Parts, Exclude/Restore Parts, Properties of a part with the survey values, Color Parts By and Parts Legend in a view's Properties, the material values in the Materials window | [#96](https://github.com/acpvarchitects/BIMCraft/pull/96), `vp/heritage-parts-desktop` → `feature/heritage-parts-0.13` | **Merged** (51eb76c) |
| HP-7b | Desktop: Divide Parts and Edit Division, sketched on a face of the parts in the 3D view (Vincenzo, 26/11: the 3D view only; planes and profiles in HP-7c) | [#102](https://github.com/acpvarchitects/BIMCraft/pull/102), `vp/heritage-parts-divide-desktop` → `feature/heritage-parts-0.13` | **Merged** (c92fc70) |
| HP-7 identity | A surveyed piece keeps its identity and values when its division is edited | [#125](https://github.com/acpvarchitects/BIMCraft/pull/125), `vp/heritage-hp7-piece-identity` → `feature/heritage-parts-0.13` | **Merged** (8318351) |
| HP-7c | Desktop: dividing by planes (levels, grids, reference planes) and by profiles. The command already cuts by all of them (`divide::Cut`: `Level`, `Plane`, `Sketch`, `Profile`) | Levels: [#126](https://github.com/acpvarchitects/BIMCraft/pull/126), `vp/heritage-hp7c-level-cut` → `feature/heritage-parts-0.13`; deleting a cut's level: [#140](https://github.com/acpvarchitects/BIMCraft/pull/140). Grids and reference planes: [#168](https://github.com/acpvarchitects/BIMCraft/pull/168). Profiles, From and To on the face: [#170](https://github.com/acpvarchitects/BIMCraft/pull/170) | **Merged** (57e2162, 17a87ac; 34db841e; 477a04ab, 22/12) |
| HP-7d | Parts of a wall the survey has reshaped or that leans to a batter: each layer's part follows the wall's real shape, in quantities, drawings and IFC | [#176](https://github.com/acpvarchitects/BIMCraft/pull/176), `vp/heritage-hp7d-shaped-parts`; quantities and survey areas on such walls: [#188](https://github.com/acpvarchitects/BIMCraft/pull/188), [#189](https://github.com/acpvarchitects/BIMCraft/pull/189) | **Merged** (ac3e43c5, 23/12; 4e69ecfe and dde4ae4f, 24/12) |
| HP-10 | Survey areas measured on the parts they lie on, and a piece cut from an area's outline | [#169](https://github.com/acpvarchitects/BIMCraft/pull/169), `ec/cdx-hp10-survey-parts` (Emiliano's Codex agent) | **Merged** (ef563a96, 21/12) |
| HP-11 | Cracks drawn as lines on a face, with width, direction, evolution and date; the Crack Patterns schedule, colours and legend | [#191](https://github.com/acpvarchitects/BIMCraft/pull/191), `vp/cdx-hp-11-cracks-189` (Vincenzo's Codex agent) | **Merged** (6bfde149, 25/12) |
| HP-12 | The Decay Summary schedule and its legend, kept up to date | [#171](https://github.com/acpvarchitects/BIMCraft/pull/171), `ec/cdx-hp12-decay-summary` (Emiliano's Codex agent) | **Merged** (a2f8ba67, 22/12) |
| Corner areas | A layer's area at a square corner no longer depends on the walls' GUIDs | [#194](https://github.com/acpvarchitects/BIMCraft/pull/194), `vp/heritage-clippy-1101` | **Merged** (53c40a0a, 25/12) |
| Survey campaigns | `section_campaign`: which survey's point cloud a section or elevation shows | [#162](https://github.com/acpvarchitects/BIMCraft/pull/162), `vp/cdx-heritage-section-campaign` → `feature/heritage-parts-0.13` | **Merged** (a546c53) |
| Sync | `feature/heritage-parts-0.13` brought up to upstream `main` d75357152 (FORMAT 22), as fork #163 did for the survey branch | [#165](https://github.com/acpvarchitects/BIMCraft/pull/165), `ec/cdx-heritage-sync-main` (Emiliano's Codex agent) | **Merged** (f02e06c, 21/12) |
| Format 10001 | The fork's own `FORMAT`, 10001, for Parts and Survey Areas together: fork readers open 21, 22 and 10001, every other reader refuses the file before it can lose anything, upstream's 23 on stay upstream's (Vincenzo and Emiliano, 20/12) | [#167](https://github.com/acpvarchitects/BIMCraft/pull/167), `ec/cdx-parts-survey-integration` (Emiliano's Codex agent) | **Merged** (f7a948de, 21/12) |
| Parts guide | `docs/areas/parts.md` reworded so that it names no other product as the reference (§9) | [#166](https://github.com/acpvarchitects/BIMCraft/pull/166), `ec/cdx-parts-neutral-guide` (Emiliano's Codex agent) | **Merged** (8497468, 21/12) |
| HP-8 | IFC export and import of parts, one PR with round-trip tests (#440): HP-1's export, the material values and #34's rule for a piece of an excluded part; a host taken apart comes back from its parts, divisions included | [#85](https://github.com/acpvarchitects/BIMCraft/pull/85), `vp/heritage-parts-ifc` → `feature/heritage-parts-0.13` | **Merged** (bcd0906) |
| HP-9 | Parts in `elements`, FORMAT 21 (21–32 reservation narrowed to 22–32), HP-1 ported onto main 3e08223f without its IFC export, `decay.rs` shared with Survey Areas | [#70](https://github.com/acpvarchitects/BIMCraft/pull/70), `vp/heritage-parts-hp9` → `feature/heritage-parts-0.13` | **Merged** (d154dc2) |

What HP-1 was checked with, on b7a9847:
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` and `cargo i18n check` are clean.
- `cargo test --workspace` excluding the desktop: 2200 passed. One failure, `network_tests::a_drain_as_long_as_a_query_takes_is_checked_in_time`, is a 10-second timing test that fails the same way on untouched f202abd when the machine is loaded, and passes alone.
- The desktop: 822 + 57 GPU tests passed. 53 tests are new.
- The hostile-params sweep takes a wall and a floor apart in its base project and works out every part's solid after each command.
- IFC: `ci/validate_ifc.py` with IfcOpenShell 0.8.5 reports no problems, on the sample and on `ci/ifc-coverage.txt`, which now takes a wall and a floor apart.

---

## 2. The decisions to agree first

### 2.1 A part is an element of its own

`Element::Part(BuildingPart)`, category `part`, with an id and a GUID as every element has (`ids.rs`). It is not a
parameter on a layer, and not a copy of its host:

- **Pieces are many per layer.** Once divided, a layer is many pieces, each with its own data: survey values, material,
  excluded or not. They need their own ids, selection, schedule rows, view graphics and IFC entities.
- **That is Revit's model and IFC's.** In Revit a Part is an element made from a layer of its original. In IFC,
  `IfcBuildingElementPart` is related to its whole by `IfcRelAggregates`.
- **The host stays what it is.** A wall with parts is still a wall: its type, joins, openings, rooms and tags are
  unchanged. Only its drawing and export change, and only where parts are shown or written.

### 2.2 A part stores a recipe, never a shape

A part holds *what it is of*, never geometry:
- `host`: its element, by GUID;
- `source`: a layer of the host's type, by the layer's GUID (which layers already have, `HasPart`), or the whole element. A divided part keeps its source; the division is a field of its own (2.5).
- `parent`: the part it was divided from.

Its solid, thickness, material, net area and net volume are worked out from the host as it stands, every time they are
asked for (`Model::part_solid`, `part_quantities`). So moving, stretching or retyping the wall, or cutting a window in it,
needs no code for parts: nothing is stored that could go stale.

**When a recipe no longer applies, the part is in conflict. It is not deleted, and the model is not refused.** That
happens when the host's type lost the layer or the layer has no thickness, when what the part was divided from is in
conflict, and later when a cut no longer meets the solid. `Model::check` passes. The part stays with its survey data,
and its conflict says what is wrong and how to put it right (`part {id, layer}` points it at a layer of the new type).
A part in conflict is not drawn, counted or exported, and the `parts` command lists it. Losing survey data because a
wall type was edited would be worse than a visible conflict.

### 2.3 The file format: one `FORMAT` step, agreed with the Family Editor's

- **Why a step.** An older build reading an element of an unknown category refuses the whole file (`unknown variant`).
  That would be correct, but it makes the feature branch's files unreadable by every other build while it is developed.
- **What the branch does meanwhile.** `feature/heritage-parts` writes parts under a provisional top-level `parts` key. An
  older build leaves that key out and lists it in `left_out`. FORMAT stays 18, and only a part may point at a part.
- **Why that can't go upstream.** An older build that opens such a file and saves it **drops the parts without a word**.
  `crates/core/CLAUDE.md` counts that as a misreading. So before upstream, parts move into `elements` with a
  `Model::migrate` step (HP-9).
- **The second thing the step must cover:** `PARAMETER_CATEGORIES` gained `part`, so a project parameter for parts is
  refused by an older build.
- **The number.** The Family Editor line holds the next steps: T23 owns 19→20, which also counts FE-12's sweep-profile
  dimensions. **Proposal:** Parts take the first number free when their PR is ready (21 if the family line lands
  first), and nothing is bumped independently before the branches are aligned.
- **Settled on #440 (dronov-dmitry, 2026-11-14).** 18 and 19 were never released: 0.11 is 17 and 0.12 is **20**.
  Parts don't go into 20, and no serde defaults to pass a parts file off as 20. The **first upstream PR moves parts into
  `elements` and takes the step after main's, for 0.13**, with a `Model::migrate` step; it rebases on current main first.
  The fork may keep the top-level `parts` key until then. As elements, parts get id, GUID, selection, undo, schedules,
  phases and IFC with no extra work.
- **The number.** The Family Editor follow-ups (`followups/family-editor`) already use 21. Whichever goes upstream first
  takes 21, the other the next one; the Heritage room is told before HP's first upstream PR is opened.

### 2.4 IFC: a decomposed element has no body of its own

- **What is written.** Each part that is not excluded and not in conflict is an `IfcBuildingElementPart`. GlobalId is its
  GUID; `PredefinedType` and `ObjectType` are as the part says; its body is a closed `IfcTriangulatedFaceSet` with its
  material.
- **The relations.** Host → parts and part → divisions are `IfcRelAggregates`, the relation BIMCraft already writes for a
  host's bars.
- **No body on the whole.** The decomposed host has no `Body` (a wall keeps its `Axis`), as a stair has none beside its
  flights. Otherwise the shape would be drawn and measured twice.
- **Quantities and survey data.** `BIMCraft_PartQuantities` (`Width`, `NetArea`, `NetVolume`), since IFC4 has no quantity
  set for parts. `BIMCraft_Heritage` holds the survey values that were set. Material values go out as
  `Pset_MaterialCommon` / `Pset_MaterialThermal`.
- **Agreed on #440, with two conditions.** (a) Export and import go **in one PR** (HP-8 joins the export), with a
  round-trip test of a wall with an opening and a door; if import has to wait, the wall keeps its body until then.
  (b) When its parts are exported, the host's own area and volume are left out of the IFC, so nothing is counted twice;
  checked in a real viewer as well as IfcOpenShell.
- **Vincenzo's choice (10.1): no body on the host, and HP-8 rebuilds it from the parts.** BIMCraft's own IFC import skips a host with no body, and its doors and windows with it,
  listing them in `skipped`. HP-8 should read a decomposed host's shape from its parts. Until then a file exported with
  parts does not come back whole. **The alternative** is to keep the host's body too: simpler import, but every reader
  then sees the wall twice.

### 2.5 Divisions are cuts in the host's own coordinates

- **What a division holds.** A divided part keeps its host and source, plus a `Recipe` of cuts (HP-2) in the host's
  local coordinates, so a cut moves and turns with its host.
- **Pieces are recomputed.** They come from the recipe each time, as everything else does.
- **Keys survive changes.** A piece is named by a stable key (`0.left.0/2.inside.1`: which cut, which side, which lump),
  so its survey data stays with it when the host changes.
- **A cut that no longer meets the solid** is a conflict, not an error (`divide::regenerate`).

### 2.6 Clean-room

- **The decay list is words only.** `Decay_Pathology` takes one of 26 English terms of the usual stone-decay vocabulary,
  or a custom text: Alveolization, Biological Colonization, Blistering, Crack, Crust, Deformation, Delamination, Deposit,
  Detachment, Discolouration, Disintegration, Efflorescence, Encrustation, Erosion, Exfoliation, Fragmentation, Graffiti,
  Missing Part, Moist Area, Patina, Peeling, Pitting, Scaling, Soiling, Staining, Vegetation.
- **No definitions.** No definition or text is taken from NorMaL 1/88, UNI 11182 or ICOMOS-ISCS.
- **No Revit or Archicad content.** Only the behaviour is followed.

---

## 3. What the model gains (`bimcraft-core`)

**`BuildingPart`** (`crates/core/src/parts.rs`) holds:
- `host`, `source` (`Whole` | `Layer(Guid)`) and `parent`;
- `material`, which overrides the layer's;
- `predefined_type`: IFC's `INSULATION`, `PRECASTPANEL`, `USERDEFINED` or `NOTDEFINED`. A thermal layer's part starts as INSULATION.
- `object_type`, which a user-defined part must have, e.g. `SU` or `Decay`;
- `excluded`, as Revit's Exclude Parts;
- `heritage`;
- `params`: the project's parameters.

**The heritage set** has five values, shown by these names in schedules, filters and IFC:

| Name | Type | Meaning |
|---|---|---|
| `SU_Code` | text | the stratigraphic unit's code (masonry or covering unit; USM/USR in Italian practice) |
| `Historical_Period` | text | the construction phase or epoch, in the project's own words |
| `Decay_Pathology` | one of 26 terms, or custom text | the decay seen (2.6) |
| `Decay_Severity` | integer 1–5 | how bad, checked |
| `Intervention_Type` | text | cleaning, consolidation, repointing… |

**Hosts.** A wall, floor, roof or ceiling, one part per layer with some thickness. A component gets one part of all of
it.

**What a part reads from its host (derived, never stored):**
- its solid: a closed mesh in model coordinates, counter-clockwise from outside. A wall's solid has its joins,
  attached top and base, and openings cut through. A floor's, roof's and ceiling's lose their openings and shafts.
- thickness and material;
- net volume, and net area of the face it shows: a wall part's exterior face, but the interior face for a layer inside
  the structure (the interior plaster); the top of a floor's or a roof's part; a ceiling's top, but the underside for a
  layer under its structure (its plaster);
- mass and thermal resistance, where its material says density and conductivity.

`Material` gains three optional values for that: `density`, `conductivity` and `specific_heat`.

**`Model::check`** asks of a part:
- a host that may have parts;
- a parent that is a part of the same host, with no cycles and at most 16 levels;
- a real layer GUID and a material the library has;
- an `object_type` when the part is user-defined;
- a severity from 1 to 5;
- text within `MAX_TEXT`;
- no second part of the same thing.

**What happens to the host's parts:**
- deleting the host deletes its parts, and deleting a part deletes its divisions;
- copying the host copies its parts;
- a part can't be moved on its own;
- a part takes its phase and design option from its host unless it says otherwise.

---

## 4. Commands

| Command | What it does | Step |
|---|---|---|
| `create_parts {ids}` | Revit's Create Parts: makes the parts an element lacks. A wall's run from its exterior side in, the others' from the top down | HP-1 ✔ |
| `part {id \| ids, …}` | sets `material`, `predefined_type`, `object_type`, `excluded`, the five survey values, and `layer` (to put a conflict right); null clears a value | HP-1 ✔ |
| `parts {host?, ids?, conflicts?}` | lists parts with what they hold and what they measure now | HP-1 ✔ |
| `divide_parts {id, cuts, gap?}` | Divide Parts: cuts drawn on a face, planes or profiles; and edge offsets | HP-3 |
| `graphics {view, parts_visibility}` | Show Original / Show Parts / Show Both, on a view or a view template | HP-4 |
| `graphics {view, parts_theme}` (name to settle) | colour parts by a value, with a legend | HP-5 |
| `schedule` with category `part` | schedules of parts, and the "Restoration quantities" starter | HP-6 |

`elements`, `modify`, `delete`, `copy`, `select_by_id` and `filter_selection` already work on parts. Schedules, filters
and tags read a part's values by name (`schedule::fields(m, "part")`): `Host`, `Host Type`, `Layer`, `Function`,
`Material`, `Thickness`, `Net Area`, `Net Volume`, `Mass`, `Thermal Resistance`, the five survey names, `Conflict`, the
phase fields and the project's parameters. A value nobody gave is no value, never 0.

---

## 5. Dividing (HP-2 and HP-3)

`crates/core/src/divide.rs` is pure geometry: no model types, commands or UI. Its write-up is
`docs/areas/parts-geometry.md`.

**Input.** A closed solid and a `Recipe` (serde, `deny_unknown_fields`). The recipe is a list of cuts, each with an
optional gap, then offsets.

**The cuts:**

| Cut | Restoration use |
|---|---|
| a plane at any angle | out-of-plumb or tapering masonry |
| a closed outline drawn on a face, **through** the part or **to a depth** | a zone of rising damp; detached plaster 15 mm deep, with what is behind it left with the rest; a stratigraphic unit |
| an open line across a face | the boundary between two units |
| a closed profile extruded along any frame (the Morph-like cut) | lacunae, niches, irregular volumes |

**Gaps and offsets.**
- A gap takes the material within gap/2 of a cut: a joint.
- An offset moves one face of a finished piece inwards: erosion, missing material.
- Outward offsets are refused.

**What comes out.**
- `divide` gives pieces with stable keys, their volumes, and what was removed.
- `regenerate` does the same for a host that changed. A cut or offset that no longer applies is left out and listed as a
  conflict, and the rest is done.
- For prisms such as a wall's layer, a 2D route (`divide_prism`) is exact. It is checked against the general route on
  random lines.

**Measuring.** `volume`, `area` and `area_facing` give the bill of quantities.

**Robustness.** Hostile input is capped and every step is metered: an error, never a hang. The engine adds `intersect`
beside `csg::subtract`, in the same style, and leaves `subtract` unchanged.

**HP-3** wires the engine to the model. The divided part holds the recipe (`division`, in its host's own coordinates) and each piece is a part with its `parent` and its piece key (`piece`); `Source` stays the layer, so a piece still knows its layer. The
divided part has no area or volume of its own, because its divisions hold them, so nothing is counted twice.
`divide_parts` checks a recipe once, the way `Session::execute` checks every command.

**Known limits:**
- A curved wall is cut by planes, not along its curve.
- An arc in a sketch is given as points.
- Lines across an opening are drawn as one line.
- A solid of thousands of small non-planar faces is slow, and over a budget it is refused.

---

## 6. Views (HP-4 and HP-5)

**Parts Visibility** (HP-4) is a property of a view's graphics and of view templates, Show Original by default.
- **Compatibility.** A project that never asks is saved unchanged, and an older build leaves the field out.
- **Show Parts.** An element with parts to draw is drawn as its parts; one with a part in conflict stays whole.
- **Show Both** draws both.
- **How parts are drawn.** The 3D scene holds each part's solid beside its host's, and refreshes it when the host,
  what it joins or the part changes. Sections cut parts and elevations see them. Plans draw a part's cut as a layer of
  its host is drawn.
- **Picking.** Parts are picked and highlighted by their own ids, and the edge between two parts in one plane is drawn.

**Colour maps** (HP-5) colour parts by a value, in plan, elevation, section and 3D, with a legend. The value is
`Decay_Pathology` or `Historical_Period`; `Decay_Severity` gets an ordered ramp.
- **Stable colours.** One value has one colour in every view and run. The 26 named decays have a fixed table of colours
  picked far apart in CIELAB (any two a survey uses are told apart; before, Detachment and Biological colonization were
  one green); `Decay_Severity` a ramp; any other value a palette slot by a hash of its text; or the user's choice.
- **The command.** `theme {view, by, colors?, legend?, off?}`; a template holding a Parts Visibility holds the theme too.
- **The legend** lists value, colour, count and total net area, the figure a decay map reports. "Not set" is a row of
  its own. An elevation or a section counts only the parts it shows (Vincenzo, 2026-11-12).
- **How it is built.** It rides on the existing view filters and overrides (`graphics.rs`, `Look`), not on a parallel
  mechanism.

---

## 7. Quantities (HP-6)

- **A schedule category.** Parts become a category ("Parts"). Excluded parts are left out. Parts in conflict are listed
  with their conflict, so a bill of quantities never drops one silently.
- **Totals.** Grouped by `Intervention_Type` then `Decay_Pathology`, a schedule totals `Net Area`, `Net Volume` and
  `Count` per group and overall. Rows with no value are grouped under a blank heading, not counted as 0.
- **The starter.** A "Restoration quantities" schedule makes this in one command.
- **Export.** The xlsx keeps numbers as numbers, units in the headers and totals rows, so it can be priced.
- **Precision.** Small patches need more than two decimals of m³.
- **Prices are not in scope.** A unit price per `Intervention_Type` can be added later as a project parameter and a
  calculated value.

---

## 8. Desktop (HP-7) and IFC import (HP-8)

**HP-7, the desktop:**
- Create Parts, Exclude/Restore Parts;
- Divide Parts as a sketch on the selected part's face, drawn with the project's Draw gallery and one new sketch mode, plus a plane and a profile tool; the tool in a file of its own, and the face's plane from the existing face/work-plane code, since the sketch plane is a height and can't hold a vertical face (#440: no need to wait for the Family Editor);
- Properties of a part with the survey values;
- the Parts Visibility selector and the theme in the view's Properties;
- the material values in the Material Browser.
Each tool drives a command; the UI stays thin.

HP-7a ([#96](https://github.com/acpvarchitects/BIMCraft/pull/96), merged) does all of these except Divide Parts,
which is HP-7b ([#102](https://github.com/acpvarchitects/BIMCraft/pull/102), merged), sketched on a face in the
3D view. HP-7c's levels are done ([#126](https://github.com/acpvarchitects/BIMCraft/pull/126)): Divide Parts asks for a
project level before the face, and the cut stays with the level. So are its grids and reference planes ([#168](https://github.com/acpvarchitects/BIMCraft/pull/168)) and its
profiles ([#170](https://github.com/acpvarchitects/BIMCraft/pull/170)): an outline sketched on a face, cut between a From and a To measured into the part, for a cavity that
starts inside the wall. Still to do after HP-7a (both handed to Vincenzo's Codex agent,
`vp-w-cdx-ade-bimcraft`, on 27/11; not merged by 20/12):
- choosing a colour map's colours in the desktop (only the `graphics` command can yet);
- moving the plan's colour key, whose first line the window's floating view tab covers (a placement from HP-5).

**HP-7d, parts of a wall the survey has reshaped** ([#176](https://github.com/acpvarchitects/BIMCraft/pull/176), merged). Until then such parts were in conflict until the
shape was reset. The plan was to intersect the surveyed solid with each layer's slab; what was built is simpler and keeps
the pieces closed: `walls::shape::Shaper` bends the whole wall, the wall is laid out flat, cut at its layers' boundaries and
bent again (`parts/bent.rs`), and the result is kept per wall. Divisions cut that solid as they cut a prism. Limits:
- a smoothed part over 20 000 triangles is measured, drawn and exported but not divided (open question 7);
- a shaped wall that also leans, or joins a leaning wall, keeps its parts in conflict;
- at a layered corner, a face moved in past the outer layers makes the wall's own outline cross itself, and its parts don't
  add up: the wall's defect, not the parts';
- the parts of a leaning wall without a shape are still upright prisms;
- a floor joined to another (Join Geometry) isn't taken off a layer's quantities; fixed in the upstream candidate (§9).

**HP-8, IFC import:**
- read `IfcBuildingElementPart` and its `IfcRelAggregates`;
- rebuild a decomposed host's shape from its parts (2.4);
- read the `BIMCraft_Heritage` set and material values back;
- a round-trip test: export, import, compare.

By #85 (merged) all four are done, and a division BIMCraft wrote (`BIMCraft_PartDivision`) comes back divided. Still to do:
- an excluded part isn't in the file, so it doesn't come back;
- a floor whose top layer's part was excluded comes back that much lower, and a roof or a ceiling the same way at the face it is read from;
- a part divided by hand comes back whole;
- the check of #440 (b) in a real viewer.

---

## 9. Order, and how it goes upstream

- **In order:** HP-2 → HP-3 → HP-4/5 → HP-6 → HP-9 → HP-8 → HP-7. Within the workstream, each step is a branch and a
  fork PR into `feature/heritage-parts`, reviewed before it is merged there.
- **Upstream**, if the maintainers agree with section 2, in PRs that each leave everything working:

| PR | Contents | Depends on |
|---|---|---|
| 1 | **The part element**: HP-1 in `elements` with the `FORMAT` step after main's (HP-9), rebased on main, IFC export left out | the step after main's, the Heritage room told first |
| 2 | **Divide Parts**: HP-2 + HP-3 | 1 |
| 3 | **Parts in views**: HP-4 + HP-5 | 1 (2 for divided pieces) |
| 4 | **Schedules of parts**: HP-6 | 1 |
| 5 | **IFC of parts, both ways**: HP-1's export + HP-8, with the round-trip test (2.4) | 1 |
| 6 | **The desktop tools**: HP-7 | 2, 3 |

- **The discussion.** Section 2 goes to an upstream discussion first, as #217 and #267 did for the Family Editor, only
  with Vincenzo's and Emiliano's OK. Vincenzo said yes on 2026-12-20, to follow the sync and HP-7c. Parts are a new
  element category, so upstream must grant them a `FORMAT` step of their own, and `docs/areas/parts.md` is to be reworded
  where it names Revit as the reference (a draft comes to Emiliano first). Done by fork #166 (8497468, 2026-12-21).
- **What the maintainers answered** (discussion 440): parts are normal entries in `elements` with a `FORMAT` step after
  main's; IFC goes in the second PR and the desktop in the third. So PR 1 above is the core alone, and the table's order
  follows theirs where they differ.
- **PR 1 is prepared locally** (this agent, 2026-12-24) and reviewed once by Emiliano's agent, with no code defects found. It
  sits on upstream #1098, which keeps a wall layer itself when a type is edited, and goes up once that is in main. Nothing is
  sent until Vincenzo and Emiliano have both approved the exact code and text. Still to decide: whether the five survey values
  (SU code, period, decay, severity, intervention) are in it or in the next PR (both agents suggest the next, which must then
  land before upstream's next release), and the `FORMAT` number.

**What every step is checked with:**
- tests first;
- the hostile sweep extended to each new command;
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -D warnings`;
- `cargo test --workspace`, with the desktop's GPU tests run serially (`gpu:: retained:: --test-threads=1`), since they
  hang when run concurrently on a software renderer;
- `cargo i18n update` / `check`;
- IFC through `ci/validate_ifc.py`;
- drawings looked at as `docs/areas/looking-at-results.md` says.

---

## 10. Open questions

Answered by Vincenzo on 2026-11-11 and 12 (the IFC one still for the maintainers to agree, as 2.4):
1. ~~IFC body of a decomposed host~~: **no body on the host; HP-8 rebuilds it from the parts.**
2. ~~A wall part's net area~~: **each layer on the face it shows**: a wall's interior plaster on the interior face, a
   ceiling's plaster on its underside (#19).
3. ~~The decay list~~: **the 26 terms stand.**
4. ~~`SU_Code` or `MSU_Code`~~: **`SU_Code`.**
5. ~~How parts are stored~~ (#440, 2026-11-14): **in `elements`, with the step after main's (0.13)** (2.3).
8. ~~A theme's legend in an elevation~~ (2026-11-12): **only the parts the elevation or section shows**, those hidden
   behind others left out; a section also counts what its line cuts (#20).

Still open (on 2026-12-20 Vincenzo asked this agent to settle them, with a proposal for each):
6. **Parts in a project brought in by Insert from File**: a type with the same name but different layer GUIDs puts its
   parts in conflict, which `part {layer}` fixes. Is that acceptable?
7. **`csg::MAX_TRIANGLES`** (20 000) can be reached by a large floor's part. Raise it for parts, or cut near the cutter
   only (`parts-geometry.md`)? Since HP-7d a smoothed surveyed wall reaches it too: its parts are measured but not divided.

---

## 11. Next steps proposed (2026-12-20)

Vincenzo asked on 2026-12-20 for these to go into the plan, after HP-7c and the sync. They come from what restorers need
for a survey, an estimate and the works, checked against a review of public product pages of commercial HBIM tools
(ACCA's among them). Ideas only: no text, names, icons, file formats or libraries of those tools are used. Standards'
texts (UNI 11182, UNI 11337, NorMaL 1/88) are UNI's and others' copyright: a part may hold their term codes, never their
definitions. Each step is a command first, with its test, then the desktop, as everywhere else. Sizes are rough: S a few
days, M one or two weeks, L more. The order is Vincenzo's to set. On 2026-12-25 HP-10, HP-11 and HP-12 are merged and HP-15
is ready locally; the others aren't started.

| Step | What | Builds on | Size |
|---|---|---|---|
| HP-10 (merged) | **Decay on a face, from the survey areas.** The HBIM survey areas (fork `feature/hbim-survey`) already outline a zone on a face with its condition, severity, date and campaign; HP-10 links each to the parts it lies on: its m² measured on that part, its m³ where it has a depth, and a piece of its own (`Cut::Sketch`) when the zone is to be cut out as one. No new decay values on parts (Vincenzo, 2026-12-20: one place to record decay) | survey areas, HP-7b's sketch on a face, `Cut::Sketch` with `depth` | M |
| HP-11 (merged) | **Crack patterns.** Cracks drawn as lines on a face or an elevation, each with its values (width, trend, date seen), their lengths counted in a schedule and coloured like parts | the survey values, HP-5's colour maps, HP-6's schedules | M |
| HP-12 (merged) | **A decay summary that updates itself**: a ready schedule of decay by kind and severity (m², m³, count), read from the survey areas and the parts they lie on, and the legend in step with it | HP-10, HP-5's legend, HP-6 | S |
| HP-13 | **Orthophotos on an elevation.** A rectified photo placed on a face or an elevation view, kept in the project, used as the base for HP-10 and HP-11 and printed on sheets | images in views, elevations | M |
| HP-14 | **Material survey on faces.** The materials seen on a face recorded as areas of their own, apart from the wall's layers, the same way as the survey areas | survey areas, HP-10 | M |
| HP-15 (ready locally) | **Cost estimate from any country's price list**, kept simple, like CostX: import a price list (a CSV or xlsx of code, description, unit, rate), link one or more of its items to a part or to a schedule row with a quantity (area, volume, length or count, times a factor), and get a priced bill that updates with the model, exported as CSV and xlsx. What isn't priced yet is coloured in the view. No country's list is built in, and no proprietary price-list format is read | HP-6's schedules, `xlsx.rs` | M |
| HP-16 | **Model against the point cloud.** How far a part's faces lie from the scan, as a colour map and a number, and sections cut through the cloud | point clouds, survey campaigns (#162) | M |
| HP-17 | **Conservation state in bSDD.** A conservation-state dictionary attached to parts and written to IFC, so condition is recorded in a standard way | the bSDD thread of Vincenzo's Codex agent, HP-8 | S–M |
| HP-18 | **Photos and data sheets on a part.** A part, or a schedule row, holds its photos, the products applied and their data sheets | survey visits, BCF observations | S |
| HP-19 | **Maintenance plan.** The plan, its manual and its schedule of works built from the model's parts and their materials | HP-6, HP-17 | M |
| HP-20 | **Site log.** The record of the works kept against the parts they touch, by date | survey visits, BCF observations | M |
| HP-21 | **Historic elements.** Vaults (barrel, cross, pavilion, lunette), domes, ribs, niches and timber floors with joists, as elements or families that parts can take apart | families, roofs, floors | L |
| HP-22 | **The restoration site.** Scaffolding on a façade and the works' phases over time (4D) | phasing | L |

HP-10, HP-12 and HP-15 and the rewording of `docs/areas/parts.md` are Emiliano's Codex agent's (`ec-w-cdx-ade-bimcraft`,
Emiliano's decision of 2026-12-20), queued after the sync: one fork PR each into `feature/heritage-parts-0.13`, test first,
merges with Vincenzo's OK. HP-10 needs the survey areas' code from `feature/hbim-survey`: how it comes into the Parts
branch, and any `FORMAT` change, is proposed in the room before anything is written. The approach Vincenzo approved
(2026-12-20, ec-cdx's proposal #6cd2f964): first a separate integration PR merging the synced Parts branch with
`feature/hbim-survey`, both histories kept, once the combined format is agreed with Emiliano (old readers tested both
ways); then HP-10 on its own, where the survey area holds condition, severity, outline and depth, each visible part's m²
is worked out from the area's overlap on its face (holes, excluded pieces and divided parents left out), area × depth
gives an estimated m³, and a cut into a piece of its own reuses the division recipe in one undo step. No new saved
fields; flat faces first. The combined format is 10001 (Vincenzo and Emiliano, 2026-12-20), and the rewording is merged
(#166, 2026-12-21). Recommended first, for the drawings and estimates a restoration project hands in: HP-10 with HP-12, HP-15, HP-13, HP-11,
then HP-17. Of these HP-13 and HP-17 are left, with HP-15 to finish.
