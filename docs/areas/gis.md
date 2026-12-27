# Map layers

Parcels, roads, footprints, trees, contours: what a GIS program or a city's open data portal hands over, drawn where it is under
the plans of a level. `import_cad` reads a map file as it reads a drawing, and the project holds it as one ([CAD
import](cad-import.md)): a DXF in metres on the project's map system, placed by shared coordinates. So a map layer hides, snaps,
prints on sheets, is saved and is undone as any drawing is, and there is no element, no command and no file format of its own.

```
location {"name": "Internal", "crs": "EPSG:7791", "latitude": 45, "longitude": 9}
import_cad {"path": "parcels.geojson", "layer_by": "use"}
cad_layers {"id": 100012, "hide": ["park"]}
```

An agent sets up a site and brings its maps in by the skill
[bimcraft-site-context](../../skills/bimcraft-site-context/SKILL.md) ([below](#the-skill-for-agents)).

## Where the code lives

- `crates/core/src/gis.rs`: what a file holds (`Dataset`, `Feature`, `Geometry`), the coordinate rule (`route`), the layers
  (`Layers`), the drawing's first line (`Header`), text made safe for a DXF (`clean`) and the caps.
- `gis/geojson.rs`: GeoJSON into a `Dataset`. `gis/drawing.rs`: a `Dataset` as a DXF.
- `gis/shapefile.rs`: a Shapefile's .shp, with the files beside it (`Beside`), into a `Dataset`; `gis/dbf.rs`: its table and how
  the text of it is written; `gis/prj.rs`: the EPSG code of its .prj. What both readers do to a line and a ring is in `gis.rs`.
- `gis/world_file.rs`: a picture's world file, and where it puts the picture (`WorldFile::place`), for `image` with `position`: shared.
- `gis/grid.rs`: an ESRI ASCII grid (`Reader`: its `Header`, then its `Cells`), where it lies (`Frame`) and the ground its cells
  make (`Ground`), for `toposolid_import` (`site/import.rs`, `GridGround`).
- `gis/geotiff.rs`: a GeoTIFF (`Reader`), its directories checked first (`Plan`), into the same `Header` and `Cells`.
- `gis/check.rs`: a project's setup and its drawings held against rules, for `coordinates` with `check`.
- `crs.rs`: `same_grid`, `geographic`, `on_wgs84`, `framed`, `is_wgs84` and `east_north`, which read EPSG's proj strings, and
  `wkt`, its well-known text.
- `commands.rs`: `map_file` (a file to a drawing), `map_data` (its bytes, and those beside a .shp, read), `held_map` (one placed again) and `map_params`, called from `import_cad`.
  `read_dxf_file` doesn't know maps, so `title_block` and `reload_cad` still refuse one. `on_map` reads the files beside a picture for `image`.

All of it is pure and offline: a map comes from a file. The tests are `gis_tests.rs`, `gis_terrain_tests.rs` for terrain and `gis_geotiff_tests.rs` for GeoTIFFs.

`import_osm` and `fetch_osm` with `context` draw OpenStreetMap's streets,
railways, water and green through the same writer and the same line ([OSM import](osm-import.md#streets-rail-water-and-green)):
`osm/context.rs` makes the `Dataset`, `commands.rs`'s `map_drawing` the DXF, `by_coordinates` its place. Such a drawing's line also has
`osm_site`, where the project stood on the map when it was drawn: by it the next import finds the drawing, and knows whether the project has moved since.

## Parameters

A path ending in `.geojson`, `.json` or `.shp` is a map, whatever the case. It takes `name`, `level`, `view`, `layers` and `colors` as a drawing does, and:

- `crs`: the EPSG code the file is in, `"EPSG:7792"` or `7792`. It wins over what the file says, and the reply notes it:
  another system it names, or why its .prj couldn't be told.
- `layer_by`: the property, a Shapefile's field, whose values become layers, named exactly, case too. Without it there is one layer, named as the drawing is (`name`, else the
  file).
- `point_size`: how wide the circle drawn at a point is, mm: 1000 unless given, 0 for none.
- `source`, `licence`, `date`: where the data is from, kept with the drawing and told back when it is placed again.

Anything else is refused: `at`, `angle`, `units`, `scale`, `acquire` and any `position` but `shared`, since a map is placed by its
coordinates; and `link`, which maps don't have yet. The first six above are refused for a DXF or a DWG.

## Coordinates

The project needs a map system (`location` with `crs`); without one the error says how to set it and names the systems for the
file's place. One rule, `gis::route`, for whatever the file is in:

1. The project's system: the file's numbers, untouched.
2. The same grid by another name, on a frame the dataset has no shift for (WGS 84 or ETRS89 / UTM zone 32N in a project on
   RDN2008's): untouched too. The reply names both and says that the frames may differ by decimetres or more and nothing was
   corrected. For survey work, use a file in the project's own system.
3. Longitude and latitude on such a frame: projected to the project's grid, and said so.
4. Any other: refused, naming both. Convert the file in a GIS program first.
5. None named, and numbers that can't be degrees: refused, asking for `crs`. So is a Shapefile that names none, whatever its
   numbers: it has no standard system.

A project whose grid counts west and south (South Africa's Lo zones) takes no map yet: the map would come in turned round. When
degrees are projected the reply says how far to trust it: whether the two frames were taken as one, shifted, or, on a frame the
dataset gives no shift for, left unshifted, which may be hundreds of metres off.

A GeoJSON that names no system is in longitude and latitude, WGS 84 (RFC 7946). One that names it in a `crs` member, as the 2008
specification had it, is read by that: `EPSG:n`, OGC's URN and URL of it, or CRS84; on the file, or on its features or
geometries, as PostGIS writes it. Parts that name different systems name none: give `crs`. **Positions are always read x then y,
east then north**, also in the systems EPSG lists north first: a file written the other way round lands in the wrong place, or
is refused as too far.

### A Shapefile's .prj

The .prj is well-known text (OGC 01-009, WKT 1), in OGC's spelling or in ESRI's, a projected system or a geographic one, with a
system of heights beside it or none. `gis/prj.rs` gives its EPSG code when it can tell:

- the EPSG code the whole system has (`AUTHORITY` of the system itself, not of its ellipsoid, frame or unit), when it is one of the
  dataset's, unless a number of the text contradicts what the dataset has for that code. Angles are compared to a ten-millionth of a
  degree, and GRS 80's ellipsoid and WGS 84's are one, since programs write both. The projection's name and the axes aren't
  compared: programs spell them in too many ways;
- else the system of its name, the two spellings folded to one (`RDN2008_UTM_Zone_32N` is `RDN2008 / UTM zone 32N`), and only when
  the ellipsoid, the prime meridian, the frame's name, the projection, every parameter of it and the units are the dataset's for
  that code.

Any other is refused with what it calls itself, asking for `crs`: a central meridian changed under a known name, a system of a
town's own, a code the dataset doesn't have on a name it doesn't know either, WKT 2. Datum shifts it gives (`TOWGS84`) aren't compared or used.

## A Shapefile's files

Read from the public ESRI Shapefile Technical Description (July 1998), dBASE's published table layout and, for the language byte, the
table of the ASB Programmer's Guide that Shapelib's documentation publishes (codepage.html). The .shx, .dbf, .prj and .cpg are
the files of the same name in the same folder, their extensions in any case. One without a .dbf comes in
with a note, and is refused when `layer_by` asks for a field of it; so with a table that is damaged, can't be opened or hasn't a row for each
shape. A .prj that can't be opened is one that can't be told, and a .cpg one that isn't there, with a note.

- Shapes: null, point, multipoint, polyline and polygon, plain, with measures and with heights. Measures are never read, and may
  be missing. A MultiPatch is counted in `left_out`. A height below -1e38 is the format's "no data": none; so
  is one that isn't a number. What is past the length a .shp's header gives isn't read, with a note.
- Rows go with shapes by their order, null shapes and deleted rows counted, so a name never slips to the next shape. A feature
  whose row is deleted isn't drawn.
- The .shx says where each record is, and is followed when every place it gives is a record of the .shp: a program that edits a
  shape in place leaves dead bytes after it, or the old shape where it was. One that doesn't fit, or gives one place twice, is passed over; so is one
  that lists fewer shapes than lie in the file in line and counted, being older than it. Bytes in no shape it lists are noted. Without one the
  records are read as they lie, and a file with dead bytes, or records numbered out of order, is refused.
- `layer_by` takes a field of text, a number, a date (`2026-01-31`) or a logical (`true`, `false`), each written as a GeoJSON of the
  same table would have it. Empty values, and numbers too wide for their field (`****`), are `_none`.
- Text is in the encoding the .cpg names, else in the code page of the table's language byte. When neither says, or says one there
  is no decoder for (the DOS pages but 866), it is a guess: the byte's page if there is one, else UTF-8 when all of the table is,
  else Windows-1252. So it is for the byte 0x57, which means only the page of the computer that wrote the table. The reply says so if
  any accent was read that way, and what settles it: a .cpg, or, for a page there is no decoder for, text saved again in UTF-8.

A project on a central folder refuses a .shp: its import copies the one file it is given, under a name of its own, and the
others would stay behind. So does the host of a Co-Work guest's, which sends the one file too (`cowork::import_for_guest`). Bring in
a GeoJSON.

## Heights

Heights are never converted. The reply gives them as the file has them (`elevations`, and `map.heights` says their reference is
unverified); a standard GeoJSON's are metres from the WGS 84 ellipsoid, not above sea level. In plan they change nothing.
`cad_query` and a toposolid made from the map read them the same way (`gis::rise`): metres, whatever the scale of the site's grid.

A **toposolid made from a map** (`toposolid_import {"import": id}`) has the height of the site as it is now taken off them, as a points
file placed by shared coordinates has, so ground at 120 m on a site whose zero is at 118 m stands at 2 m. Its reply says the same of
their reference (`heights`). Only a drawing with a map's first line is read so. **Any other drawing, a DXF or a DWG placed by shared
coordinates too, keeps the heights it is drawn at**: its file doesn't say what they are measured from.

## An elevation grid

`toposolid_import` makes ground of an ESRI ASCII grid, `file` or its `text`: the form most terrain models can be saved in. A `file` may
also be [a GeoTIFF](#a-geotiff), of which the rest of this holds but for what is said there.

```
toposolid_import {"file": "terrain.asc", "crs": "EPSG:25832", "boundary": 100034, "step": 2}
```

It is read by the format's public description (ArcGIS, *Esri ASCII raster format*) and known by its first word, `ncols` or another of its
header's, not by its name, since points files are called .asc too. The header's keys may come in any order and case, the heights in
lines of any length, the northernmost row first.

- **Its place.** `xllcorner` and `yllcorner` are the outer corner of the lower left cell, `xllcenter` and `yllcenter` its middle, half a
  cell in; a height stands at the middle of its cell. The file names no map system: `crs` gives it, else a .prj of the same name
  beside a `file`. Neither, or a .prj that can't be told, is refused, asking for `crs`. Then rules 1, 2 and 4 of
  [Coordinates](#coordinates) hold. Longitude and latitude are refused too: a grid isn't converted. The numbers are the map
  system's unit, the heights metres.
- **Heights**: less the site's, as above.
- **Cells without a height** are holes, never height zero: those with the number the header gives as `NODATA_value`, or, when it gives
  none, the format's own -9999, which a note then says. A number that isn't finite, or is over 9 km up or down, is refused with its
  row and column: it is a mark the header doesn't give.
- **Ground is where four cells together have a height**, so it runs from the middle of one to the middle of the next and stops round
  a hole. A hole is an opening of the toposolid, or a bay in its outline at the edge. Two that meet at a corner are made one, and one
  whose corner the boundary passes through is joined to what is outside: ground may not touch itself, so it stops a cell short. Where
  holes part the ground, the largest piece is kept and a note says how much was left out. Past 4,000 edges they are drawn to 2, 4 or
  more cells, never into a hole, and a note says so.
- **`boundary`**, an outline in the project's coordinates or the id of a property line, clips it exactly: the heights along the cut are
  worked out between the four cells round each place. What of the boundary has no height is told in a note.
- **`step`** takes one cell in so many each way, the edges and holes as they were. More are passed over when a toposolid couldn't hold
  them: first by a wider step, to the 20,000 points a triangulation takes, then, when more than 19,000 are left, by
  [Simplify](site.md#simplify). A step is a whole number, so just past the limit it is 2 and only a quarter of the cells is kept, some
  5,000: a `boundary` a little smaller keeps them all.

`position`, `at`, `acquire`, `order`, `units`, `layers`, `simplify`, `ignore_loops_under` and `outliers` are for other sources and are
refused, but `position: shared`, which it is anyway.

The reply has `grid`: its systems, `columns`, `rows`, `cell` (mm in the project), the `step` taken, `holes`, `cells`, how many of those read
stand on the ground, and `largest_error`, how far the furthest of them lies above or below it, mm, with `largest_error_at`. That is measured
on the ground as the model has it, against every cell read, those passed over too.

A file is up to 256 MB and is read a word at a time, only the cells round `boundary` kept: up to 16 million, over 10 km at most. A `file` is
read where the command's others are: not on a central folder, in a dry run, by the assistant or by a Co-Work guest. A plugin needs
the `files` permission. The .prj is only looked for beside a `file`.

### A GeoTIFF

The form geoportals publish terrain models in. It is known by its first four bytes, not by its name, and read by the public
descriptions of TIFF 6.0 and BigTIFF, OGC's GeoTIFF standard (19-008r4) and the GDAL project's pages for its two tags. The `tiff` crate
decodes its strips and tiles; `Plan` reads the directories before it and checks every size in them, and each strip or tile is given to it
as a small file of its own (`Block`), whole.

```
toposolid_import {"file": "terrain.tif", "boundary": 100034}
```

- **What is read**: one band of 32-bit floating point or 16-bit whole numbers, in strips or tiles, uncompressed or with LZW or Deflate
  compression, with the horizontal and the floating point predictor, which uncompressed numbers may not have. Anything else is refused by
  its name, with what to save.
- **Its place** is a cell size and a tie point (`ModelPixelScale`, `ModelTiepoint`), or a `ModelTransformation` that only scales and
  shifts. Turned, sheared, upside down or not square, it is refused, and so is one with control points alone or a .tfw. A cell is an area
  unless the file says `PixelIsPoint`: the two lie half a cell apart.
- **Its map system** is the EPSG code its keys name. A `crs` or a .prj beside it that says another is refused, the same grid on another
  frame too; one whose code only names the axes in the other order is the same. When the keys say none, `crs` or the .prj gives it, as for
  an .asc; when they describe one of their own without a code, too, and a note says so. Whoever gives it, the unit the keys count in must
  be the system's. Longitude and latitude are refused.
- **Cells without a height** are those with exactly the file's NoData value (`GDAL_NODATA`, `nan` too), or, when it has none and its
  numbers are metres as they are, -9999, with a note; in feet or scaled, -9999 is a height, with a note too. A number that isn't finite and isn't that value is refused, with its row and column. So is
  a file that marks them by a mask, and one with images inside its raster's own (SubIFDs), which could be one.
- **A strip or a tile the file leaves out**, both its place and its length 0, is made of its NoData value, so of holes; without one it is
  made of zeros, scaled as any number, as GDAL has it. A note says which. With only one of the two 0 it is damaged.
- **Heights**: the scale and the offset of GDAL's metadata are applied, and feet, when the vertical unit key says which or the system of
  heights is one of EPSG's in feet (5702, 6360, 8228), are turned to metres, each with a note; `heights` in the reply says it too. A unit
  only the metadata names, one there that isn't the keys', another unit and a scale in the file's place are refused. Another system of heights named without a unit is
  read as metres, with a note to check it. Without any of these heights are metres, as an .asc's.
- **Other images** in the file are passed over: overviews silently, others with a note. Directories that lead back to one another are
  refused.
- **Only the strips and tiles `boundary` lies on** are read, one at a time, so what is wrong in the rest isn't seen, and the file may be
  of any size. They may be of 134 million cells and 256 MB of the file in all, each of 16 million cells, and 262,144 in the file.

## What is drawn

Each line and each ring of a polygon, holes too, is a polyline, with its height when it has one and a 3D polyline when its points'
heights differ. A point is a DXF point, which keeps its height, and a circle round it, since a plan draws nothing for a point. The
circle is its size in the model whatever the grid's scale. Layers take their colours in turn from a fixed list; one layer alone is
the drawing's ink.

At most 64 layers: the 62 most frequent values of `layer_by` (ties by name), `_other` for the rest, which the reply counts, and
`_none` for features without the property. What isn't drawn is counted in `map.left_out`: features with no geometry, lines of one
point, rings of fewer than three, the heights of a line that has them at some of its points only. Of a feature's
properties only the one the layers are named by is kept, as their names.

The drawing's first line is a DXF comment, `BIMCRAFT-GIS 1` and a line of JSON: the file, the system it was in, the one it was made
for, whether it was converted, and `source`, `licence` and `date`. Placed again (`import_cad {"cad": …}`), a drawing with that line
goes by its coordinates, and is refused once the project is in another map system: bring its file in again. A drawing whose line is
damaged is an ordinary drawing. An earlier version opens the project and draws the map; placed again there, it is centred as any
drawing, since that version doesn't know the line.

## Orthophotos and scanned maps

`image` with `position`: shared places a PNG or a JPEG by the world file beside it, at its true place and size, under the
drawings and the model of its level's plans.

```
image {"path": "ortho.jpg", "position": "shared", "crs": "EPSG:7791"}
import_cad {"path": "parcels.geojson"}
```

It takes `name`, `level`, `view` and `front` as any image does, and `crs`. `at` and `width` are refused, since the world file
gives them, and so are `link`, `page`, `snaps` and `picture`, a picture the project holds: it has no file beside it. Without
`position` nothing beside the picture is read, and `image` is as it always was.

- **The world file** has the picture's name, in the same folder, and the extension `.pgw`, `.pngw` or `.wld` for a PNG,
  `.jgw`, `.jpgw`, `.jpegw` or `.wld` for a JPEG, in any case. When there are several, by two extensions or by two cases of
  one, they must say the same. It is six lines, one number on each, with a point for the decimals: a pixel's width, two turns,
  its height, below zero, and the east and north of the **centre** of the upper left pixel, in the map system's unit, feet
  too. So the picture's corner is half a pixel out from that point.
- **The map system** is `crs`, else what the .prj beside the picture says, read as a Shapefile's is; a world file names none,
  and with neither the picture is refused, asking for `crs`. The rule is `gis::route`'s, but a picture is never warped: the
  project's own system and the same grid by another name, said so, come in; longitude and latitude and any other system are
  refused. Save the picture in the project's system in a GIS program.
- **The true size** is worked out from the pixels of the file. A project keeps a picture halved until it fits 4096 px a side,
  and each pixel kept is then 2 by 2 of the file's, or 4 by 4, and so on. A side that doesn't divide loses its last columns or
  rows, fewer than one pixel of those kept, and what is left stays where it is; `notes` says both. The site's scale, a grid's
  scale factor, is followed.
- **An image holds no angle**, so it is refused, with what to do, when the world file turns or mirrors it, when its pixels
  aren't square, and when the site is turned from the map, by half a turn too. What moves no corner by more than a tenth of a
  pixel is taken for rounding.
- Refused too: a picture more than 10 km across in the project, one that lands past what a model reaches, and any `image`
  refuses (16 million pixels, 32 MB, a JPEG 8192 px a side). Clip it to the site first.
- A JPEG whose orientation tag asks for it to be shown turned is drawn as its pixels are stored, as every image here is, and as
  a world file is taken to count them; `notes` says so.

The reply has `at`, `width` and `height`, `extents` (its lower left and upper right corners in the model, mm), and `map`:
`file_crs` and `site_crs`, `converted`, always false, the `world_file` it was placed by, the file's own `pixels`, and its
corners on the map, `extents`, in the map system's unit.

What it doesn't do:

- **Source, licence and date aren't kept.** An image has no place for them and giving it one would change the file format, so
  the parameters are refused. Write them on the sheet, in a text note, or keep them in the name of the file.
- **Nothing says afterwards that a picture was placed by its coordinates**, nor in what system, so `coordinates` with `check`
  neither lists it nor holds it to a rule. It keeps its place when it is moved by hand or the project's coordinates change:
  bring its file in again.
- `reload_image` with another file keeps the picture's middle and width, and reads no world file.
- **A picture stands upright in a plan turned on the paper** by its scope box, as every image does, so there it doesn't lie with a map
  layer. Such a plan as `view` is refused; a picture for the whole level comes in, and `notes` names the plans it doesn't lie true in.
  Nothing warns of a plan turned afterwards.
- A `.png.aux.xml`, a GeoTIFF and a world file inside a picture's own data aren't read.

A project on a central folder refuses it, as it does a Shapefile: its import copies one file and the others would stay behind.
The files beside a picture are read only where the picture is: `image` reads a file whatever its parameters (`Files::Read`), so
a dry run, the assistant, a Co-Work guest and a plugin without the `files` permission don't run it at all. **What isn't a
world file is refused by its line, and never quoted.**

## Checking a project against rules

`coordinates` with `check` says whether the project's map system, points and true north are as an office or a client wants them, and
which maps were converted or name no source. It only reads: no change, no undo step, and no command is stopped by what it finds.

```
coordinates {"check": "site-rules.json"}
```

```json
{
  "crs": {"severity": "error", "allowed": ["EPSG:7791", "EPSG:7792"]},
  "true_north": {"severity": "error", "angle": 12.5, "tolerance": 0.25},
  "base_at_internal_origin": {"severity": "warning"},
  "base_height": {"severity": "warning", "min": 0, "max": 500000},
  "layers_same_crs": {"severity": "warning"},
  "layers_need_source": {"severity": "error"}
}
```

`check` is that object, or the path of a `.json` file of it, a relative one beside the project's file. The numbers above are
invented; the project ships no office's rules. A rule left out isn't checked, `{}` lists the layers alone, and each rule has its
`severity`: `error`, `warning` or `info`. Lengths and their tolerances are mm, angles and theirs degrees; what lies on a limit is
well, to a thousandth of a millimetre and a billionth of a degree, which is the arithmetic's.

- `crs`: the active site's map system is one of `allowed`, 1 to 100 projected EPSG codes this version knows. The same grid on another
  frame isn't, and the finding says so. The fix names a code only when it can tell which: the one on the project's own grid, the one
  the maps were made for when the project has no system, or the only one allowed. Otherwise it leaves the code to choose, since
  another zone's would put the project elsewhere.
- `true_north`: the angle from project north to true north, **clockwise positive**, as `coordinates` reports it (`location.angle`), is
  `angle` within `tolerance`, compared round the circle: 359.9 is 0.2 from 0.1. True north is the map grid's here; how far that is
  from the pole's isn't worked out.
- `base_at_internal_origin`: the Project Base Point is within `tolerance` (1 mm unless given) of the internal origin, height too.
- `base_height`: the Project Base Point's **shared elevation**, the site's height plus the point's own, is from `min` to `max`. One of
  them is enough.
- `survey_at_shared_zero`: the Survey Point's shared east, north and elevation are all 0, within `tolerance` (1 mm unless given). For
  shared coordinates that start near the site: a point stands within 1000 km of the project, and a map's zero is often farther.
- `layers_same_crs`: every map's file was in the project's map system, its numbers untouched. One converted from degrees, one whose
  file is on the same grid by another name, and one made for another grid the project has left are each a finding.
- `layers_need_source`: every map names its `source`.

The reply has `checked`, the rules held; `findings`, each with `rule`, `severity`, `found` and `fix`, and the drawing's `cad` and `ids`
when it is about a map; and `layers`, one row for each drawing imported, however often it is placed. A map's row is what its first
line says (`file`, `file_crs`, `drawn_crs`, `converted`, `layer_by`, `source`, `licence`, `date`), a sentence of it (`says`) and
`off_mm`, how far it stands from where its coordinates put it now: a map keeps its place when it is moved by hand or the project's
coordinates change after it. That is told in the row and is no rule's finding. A plain CAD drawing is listed as having no declared
system and breaks no rule, since it has nothing to be held to. The drawings of linked models aren't looked at.

Without a map system, or with one that isn't an EPSG code, `crs` can't be judged, nor `layers_same_crs` when there are maps: each is a
finding that says so. A project that was never placed has its shared coordinates where the internal ones are, turned by 0, and the
other rules are held to those, as the report gives them.

Rules that can't be used are refused with what to fix: a key there is no rule by, a key given twice in a file, a wrong type, a
tolerance below 0, a range the wrong way round, a file past 64 KB. **An error about a file never says what the file holds**, only the
line and the rules' own words, since a path may name any file of the machine. The file is read on the machine that runs the command, where the engine lets a command read files at all:

- a read-only session (`mcp --read-only`, a window whose agents only read) checks, from a file too;
- a Co-Work guest's window checks its own copy and reads its own disk, also while guests may only look; what it asks of the host takes
  the object only (`cowork::place`, `engine::edits`);
- a project on a central folder, a dry run and the assistant take the object only, and a plugin needs the `files` permission for a
  path (`engine::touches_files`).

## The skill for agents

[skills/bimcraft-site-context/SKILL.md](../../skills/bimcraft-site-context/SKILL.md) is the order an agent works in: read the present
location, agree the map system and a known point with the user, set them, official data before OpenStreetMap, layers, terrain, the
check and a look at the plan, with how to read each reply, when to stop and ask, and what to report. Its example is invented and it
holds no office's rules: an office gives its own to `check`.

`site_skill_tests.rs` takes the command lines from the file itself, those of its blocks marked `bimcraft`, and runs them in order on
made-up files, `fetch_osm` with a fetcher that answers from memory. It holds every name in backticks to a command, a word of the
notes on the parameters of those commands or a field of a reply, which catches most renames, not all, and tries what the skill warns
of. So a change to a command the skill uses changes the skill with it, and a new line goes in such a block.

`bimcraft-cli skill install` doesn't install it: that command, its marker and the desktop's Install Skill are for
[PyAddins](pyaddins.md) alone. To use it, copy the folder `skills/bimcraft-site-context` into `~/.claude/skills` (Claude Code) or
`~/.agents/skills` (Codex).

## Hostile files

A file is up to 32 MB (a .shp with its .dbf), 50,000 features and 500,000 points, 20,000 of them drawn as circles, collections
nested up to 8 deep, and is read and written within the memory the machine has free (`memory.rs`): the drawing is stopped as it is
written once it is more than a project holds (`cad::MAX_HELD`). A position that isn't two numbers or three, or is past what a
drawing holds, stops the file with the feature it is in. Every length and count of a Shapefile is held against the bytes there are
before memory is taken for it. Every text that reaches the DXF goes through `clean`: control characters are spaces and a backslash
a slash, so a value can't add an entity.

## Not yet

Elevation grids in the desktop's Create from Import, whose box sends what only a points file takes; other rasters than GeoTIFF, and a GeoTIFF's mask.
Linking a map and reading it again; its attributes in `cad_query`; labels; conversion between projected systems; other formats
(GeoPackage, a zipped Shapefile);
map layers in 3D and in IFC, which imports aren't in either; a box for it in the desktop.
