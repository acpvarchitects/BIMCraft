---
name: bimcraft-site-context
description: Set up a BIMCraft project's site and bring in its map context - map system (EPSG), shared coordinates, survey and base points, true north, then parcels, roads, buildings and terrain from GeoJSON, Shapefile, DXF, LandXML, elevation grids or OpenStreetMap, with their sources and licences, and a check of the result. Use when the user asks to georeference or locate a project, set its coordinates, or add GIS, cadastre, open data, map or site context. Not for writing scripts or buttons (bimcraft-pyaddins).
---

# A project's site and its map context

Work in this order: a map file is refused until the project has a map system, and one brought in before the place is
corrected stays where it was. **Never guess** a map system, a known point, an angle or a height: ask, and say what depends on the answer.

## Tools

Use the `bimcraft` MCP server: `execute` for one command, `script` for several, one a line. `bimcraft-cli mcp --connect` works on
the project open in the window, `bimcraft-cli mcp FILE` on a file without a window. `list_commands {filter}` shows a command's
parameters.

- The lines below are an example on invented data, for a project in English whose lowest level is `Level 1`. Replace every value.
- A leading `@parcels =` names a line for later lines of the same `script` call. In another call, write the `id` its reply gave.
- Lengths and shared coordinates are millimetres, angles degrees. x is east, y north, z up.
- A file is in other units: a map file's coordinates are in its map system's unit (metres for most, feet for some, degrees for
  longitude and latitude; `crs` in the reply of `coordinates` has the project's `unit`), and its heights are always read as metres.
  When they are in feet, stop and have the file converted; only a GeoTIFF that says so has them turned to metres, and `notes` tells.
- Give absolute paths. The files are read on the machine BIMCraft runs on.
- Give `script` `atomic` true: when a line fails nothing of it stays, so correct it and run it whole again. Without it the lines
  before the failing one stay done, and the reply does not give their ids.
- Each command that changes the project is one undo step, and so is a whole atomic script. Use `undo` only when such a command
  succeeded and its reply is wrong, and check that `undone` names it (`Script` for a script). A command that gave an error, or that
  only reads, made no step: `undo` would take back the good one before it.
- Save only when the user asks.

## 1. Read what is there

```bimcraft
coordinates
coordinates {"check": {}}
```

- `crs` is the map system, null when there is none; `georeference` is null in a project never placed.
- `active` is the name of the location in use, `location` its numbers at the Survey Point, `locations` all of them.
- `internal_origin`, `base` and `survey` are the three points, each `internal`, `shared` and, with a map system, `wgs84`
  ([longitude, latitude, height]).
- The second reply's `layers` are the drawings already in: a `map` with its system and source, or a plain `cad` drawing.

**Stop and ask** when the project already has a location: changing it moves the project in the world, and what others exchange
with it. Say what it is now and what you would change.

## 2. Agree the map system and one known point

Ask the user, or find in the surveyor's papers they give you:

1. the EPSG code the survey and the official maps are in;
2. one point of the model with its shared east, north and elevation, and which corner or mark it is;
3. the angle from project north to true north, clockwise positive (true north here is the map grid's north);
4. what heights are measured from (a national height system, or the ellipsoid as raw GPS heights are).

A search by country, city or name proposes systems. It works offline:

```bimcraft
georeference {"search": "Germany", "limit": 5}
```

`places` has the `systems` surveys use there, the likeliest first, each with `code`, `name` and `why`; `found` the systems named so.
The order is a proposal: the user or the survey decides. WGS 84, ETRS89 and a national frame may share a grid and differ by
decimetres or more, so do not swap one for another. When the survey gives a scale from ground to grid, `location` takes it as
`scale`; otherwise leave it at 1.

With no survey yet, `location` also takes `latitude` and `longitude` for the Survey Point. Use it only when the user agrees to an
approximate place, and report it as approximate.

## 3. Set the location and the points

```bimcraft
location {"name": "Internal", "crs": "EPSG:25832"}
specify_coordinates {"at": [12000, 8000, 0], "east": 500020000, "north": 5538650000, "elevation": 118500, "angle": 12.5}
coordinates {"survey": [12000, 8000, 0], "base": [0, 0, 0]}
georeference {"vertical_datum": "DHHN2016"}
convert_coordinates {"points": [[12000, 8000, 0], [0, 0, 0]], "from": "internal", "to": "shared"}
```

- `name` must be the `active` one of step 1. Any other name makes a second location and leaves the project where it was.
- `crs` names the system and converts no number. Set it first, then the point.
- `specify_coordinates` puts the model point `at` on the surveyor's numbers. Geometry does not move in the file.
- `survey` and `base` move the points alone: the Survey Point onto the known point, the Project Base Point where the user wants it.
- `vertical_datum` only records what step 2 said of heights.
- The last reply's first point must be the surveyor's numbers. A second known point is the test of the angle: convert it too, and
  stop if it is off by more than the survey's own accuracy.
- Show the user the Survey Point's `wgs84` from `coordinates`, to look at on a map.

## 4. Official data first

Use the city's, region's or state's own data, already clipped to the site, and OpenStreetMap only for what they do not have.

```bimcraft
@parcels = import_cad {"path": "/data/site/parcels.geojson", "layer_by": "use", "source": "Invented City open data", "licence": "CC BY 4.0", "date": "2026-01-31"}
@roads = import_cad {"path": "/data/site/roads.shp", "crs": "EPSG:25832", "layer_by": "class", "source": "Invented City open data", "licence": "CC BY 4.0", "date": "2026-01-31"}
@plot = import_cad {"path": "/data/site/survey.dxf", "position": "shared", "units": "m"}
```

- **GeoJSON and Shapefile** go by their coordinates. Give `crs` only when the file does not say its system and its publisher does
  (these roads have no .prj), never to get past a refusal. `layer_by` is a property whose values become layers; the reply's `fields` lists the properties.
  Always give `source`, `licence` and `date` (the data's, not today's): they stay with the drawing.
- **DXF** (or DWG) names no map system: BIMCraft takes its numbers for the project's. Ask which system it was drawn in, and do not
  bring it in when that is another. It takes no `source`, so put its source in your report. Leave `acquire` alone: it moves the
  project's location onto the drawing.
- Give `units` only when the file names none or a wrong one, as they are believed over the file, and ask the user which (this DXF
  names none). Read `unit` and `extents` in the reply: stop when `unit` says the file says something else and nobody confirmed it, or
  when `extents`, in the project's own millimetres, are not on the site. An error that it lands past what a model reaches usually
  means the wrong unit or map system: do not take its advice to use `acquire`.
- A **Shapefile**'s .prj says its map system; without one, give `crs` as above, once the publisher has confirmed the system. Its
  .dbf holds the properties, which `layer_by` needs: when it is missing, ask for it. Keep both beside the .shp, under the same name.
  A project on a central folder refuses a Shapefile: ask for GeoJSON.
- An **orthophoto or a scanned map** (PNG or JPEG with its world file, such as .pgw or .jgw, beside it) goes under the plan by `image` with
  `position` shared, and `crs` when it has no .prj. It must be in the project's map system, and the project not turned from its map, as
  this example's is: otherwise it is refused, never fitted by eye. In a plan turned by its scope box it does not lie on the map: `notes`
  names the plans turned now, and nothing warns of one turned later. The picture keeps no source, and the check does not see it: put
  its source, licence and date in your report, and delete it and bring it in again after a change of the location.

Read each map's reply. Its systems, `converted`, `heights` and `left_out` are under `map`:

| Reply | Means | Do |
|---|---|---|
| `converted` false, `file_crs` and `site_crs` the same | the file's own numbers | go on |
| `converted` false, two codes | one grid on two frames, nothing corrected: decimetres or more may be off | tell the user; for survey work ask for the file in the project's system |
| `converted` true | longitude and latitude were projected; `notes` says how good that is | context only, and report it |
| an error naming two systems | BIMCraft does not convert between them | stop: the file must be converted in a GIS program |
| an error asking for `crs` | the file does not say its system | stop: find it with the publisher, never by trying codes |
| an error saying how many km off it lands | wrong place, or wrong system | stop: check step 3 and the file |
| `heights` "as in the file; reference unverified" | heights are never converted | ask what they are measured from |
| `left_out`, `notes`, `warning` | what did not come in, and doubts | read all, report what matters |

## 5. OpenStreetMap, where there is nothing official

It brings buildings, as masses standing on a level, not on the terrain, and with `context` what is round them: `roads`, `rail`, `water`
and `green`, as one drawing in plan with a layer for each. One of the two:

```bimcraft
fetch_osm {"radius": 300, "context": true}
import_osm {"path": "/data/site/buildings.json", "bbox": [49.998, 8.997, 50.003, 9.004], "context": ["roads", "water"]}
```

- `fetch_osm` is the one command here that reaches the network, and only in the desktop app (`mcp --connect`). It sends the area's
  box to an OpenStreetMap server, so run it only when the user has asked for OpenStreetMap data or agreed to it. `radius` is metres
  each way from the project's origin.
- Without the desktop it is refused: `import_osm` reads a file (Overpass JSON or OSM XML) the user has. Do not download one unasked.
- The licence is the ODbL: anything published with the data must credit "OpenStreetMap contributors". The reply's `attribution` has
  the wording, and the project keeps it too.
- `made`, `updated` and `skipped` count the buildings. `defaulted_height` counts those with no height in the data, drawn 6 m high:
  tell the user. Volunteers draw the outlines: they are context, not survey.
- Give `context` true for all four classes, or a list without those the official data already has, so that no street is drawn twice.
  Streets, railways and streams are centrelines, not widths. The reply's `context` has the drawing's `id` for step 6, `features` for
  each class, `left_out` and `notes`.
- There is one such drawing: importing again redraws it, and it holds only the classes the last import asked for. For a second area
  give `replace` false, or its streets take the place of the first one's.

## 6. Layers

```bimcraft
cad_layers {"id": "@parcels"}
cad_layers {"id": "@parcels", "hide": ["park"]}
cad_layers {"id": "@roads", "hide": ["track"], "view": "Level 1"}
```

The first lists them, each with `shown`, and with `view` also `shown_in_view`, which is the one to read for that view. `hide` and
`show` work in every view, or with `view` in that one alone. Hide what the drawing does not need, never delete it, and ask what the
plan is for when it is not clear. Maps are drawn in plans, not in 3D or IFC.

## 7. Terrain

One of the three, by what the user has. A **LandXML** surface, first told, then brought in as ground to edit:

```bimcraft
landxml_info {"file": "/data/site/ground.xml"}
landxml_import {"file": "/data/site/ground.xml", "position": "shared", "as": "toposolid"}
```

- `crs` is what the file says of its map system; it is never converted. When it is not the project's, or null, stop and ask.
- `position` must be `shared`: the default puts the surface's middle on the origin and loses its place.

**An elevation grid** (a terrain model as an ESRI ASCII grid, .asc, or a GeoTIFF, .tif), clipped to the site:

```bimcraft
toposolid_import {"file": "/data/site/terrain.asc", "crs": "EPSG:25832", "boundary": [[-10000, -10000], [60000, -10000], [60000, 30000], [-10000, 30000]], "name": "Terrain model"}
```

- An .asc never says its map system: a .prj beside it may, else give `crs` as its publisher states it. A GeoTIFF names its own, so leave
  `crs` out; one that says another is refused. Nothing is converted.
- `boundary` is in the project's own coordinates, or the id of a property line. Without one a large grid is thinned hard.
- Read `grid` in the reply: `largest_error` is the most any cell read lies off the ground, mm. When it is too much for the drawing,
  take a smaller `boundary`. `step` 2 keeps every second cell each way, for ground lighter to work with.
- Cells without a height are holes in the ground (`holes`), and `notes` says what else has none. Do not fill them in by hand.
- A GeoTIFF is read when it is one band of heights with north up. One that is not is refused with what to
  change. A grid in another format is not read. Have either saved again in a GIS program, in the project's map system.

**Contours or height points in a map file**, whose heights are in its geometry (the reply's `elevations` counts them):

```bimcraft
@contours = import_cad {"path": "/data/site/contours.geojson", "source": "Invented City open data", "licence": "CC BY 4.0", "date": "2026-01-31"}
toposolid_import {"import": "@contours", "name": "Existing ground"}
```

- The site's elevation is taken off a map's heights, as it is off a grid's. It is not taken off a DXF's: those heights are read as
  the project's own, so ask what they are measured from, and lower the ground (`modify` with `offset`) when it is the map's zero.
- The same command reads a text file of points (`file`) in the project's map system, with `position` `shared`: without it the points'
  middle goes on the origin and their place is lost.

For all, `top` is the lowest and highest ground in the project's own millimetres (a LandXML's is in each of `surfaces`). For a grid and a
map file `heights` says that nobody checked what they are measured from. A LandXML's reply has no `heights`, and nobody checked them
either: ask the user. Ask too whether `top` fits the building: a jump of tens of metres usually means heights from the ellipsoid.

## 8. Check, then look

The numbers are invented rules, to show the form. Use the user's or the office's own, or `{}`, which lists the maps alone.

```bimcraft
coordinates {"check": {"crs": {"severity": "error", "allowed": ["EPSG:25832"]}, "true_north": {"severity": "error", "angle": 12.5, "tolerance": 0.1}, "base_height": {"severity": "warning", "min": 100000, "max": 140000}, "layers_same_crs": {"severity": "warning"}, "layers_need_source": {"severity": "error"}}}
render {"view": "Level 1", "path": "/data/site/plan.png"}
```

- It only reads. Each of `findings` has a `rule`, its `severity`, what was `found` and a `fix`. Do not run a `fix` that changes the
  location without asking: a finding may be the survey's business.
- `layers_same_crs` always finds the OpenStreetMap drawing, as its longitudes and latitudes were converted: that is expected of context.
  Report it, and do not take the drawing out for it.
- In `layers`, `off_mm` is how far a map stands from where its coordinates put it now. Above 1, it was moved by hand or the location
  changed after it came in: ask which is right. To put it back, delete it and bring it in again.
- `off_mm` is in plan, and for maps only: the check does not see that a DXF, the terrain or the OpenStreetMap buildings are left
  behind. After any change of the location, height included, delete the DXF drawings and the terrain and bring them in again.
  `import_osm` or `fetch_osm` run again moves the same buildings, and the drawing round them when `context` is given again.
- Look at the plan: do parcels, roads, buildings and the survey agree with each other and with the building? Things turned or a few
  metres apart are a wrong angle or system, not something to nudge by hand.

## 9. Report

Tell the user, in a few lines:

- **Place**: the map system (code and name), the known point and its numbers, the angle, exact or approximate.
- **Heights**: what they are measured from, or that nobody confirmed it.
- **For each file or fetch**: what it is, its source, its date, its licence, its own system, and whether its numbers were untouched,
  the same grid on another frame, or converted.
- **Open**: findings of the check, what was left out, heights that were assumed, and every question you still need answered.
