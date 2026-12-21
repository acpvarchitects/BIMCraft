#!/usr/bin/env python3
"""Generate synthetic masonry survey DXFs and BIMCraft placement scripts."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import random
import shutil
import subprocess
from tempfile import TemporaryDirectory
from typing import NamedTuple


BAY_WIDTH = 4_000
HEIGHT = 6_000
BORDER = 15
FIELD_WIDTH = 187
SOLDIER_BOTTOM = 870
SOLDIER_TOP = 1_025
SILL_BOTTOM = 1_718
WINDOW_BOTTOM = 1_820
WINDOW_TOP = 3_745
HEADER_TOP = 3_955
ARC_DEGREES = 30
DEFAULT_SEED = 20261213
STOCK_CURVE_POINT_LIMIT = 10_000

LAYERS = {
    "FIELD": "#ede8dd",
    "JAMBS": "#e4dbcd",
    "VOUSSOIRS": "#e6dccb",
    "SILL": "#ddd2c0",
    "SOLDIERS": "#dfd5c6",
}


class Stone(NamedTuple):
    layer: str
    points: list[tuple[float, float]]


def unit_normal(a, b):
    """The inward unit normal of a counterclockwise polygon edge."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dy)
    return -dy / length, dx / length


def interpolate(a, b, fraction):
    return a[0] + (b[0] - a[0]) * fraction, a[1] + (b[1] - a[1]) * fraction


def bed_warp(x, y):
    """Give the surveyed courses a gentle drift while keeping the perimeter square."""
    taper = min(1.0, (y - BORDER) / 180.0, (HEIGHT - BORDER - y) / 180.0)
    return y + taper * (7.0 * math.sin(x / 500 + y / 230) + 3.0 * math.sin(x / 255 - y / 153))


def stone_outline(rng, corners):
    # Offset all sides inwards before chipping. Adjacent cells share a side, so
    # independent offsets leave a 6.4–9.6 mm mortar joint before the bed warp.
    inset = rng.uniform(3.2, 4.8)
    normals = [unit_normal(corners[i], corners[(i + 1) % 4]) for i in range(4)]
    rim = []
    for i, (x, y) in enumerate(corners):
        px, py = normals[i - 1]
        nx, ny = normals[i]
        scale = inset / (1 + px * nx + py * ny)
        rim.append((x + scale * (px + nx), y + scale * (py + ny)))

    bevels = set(rng.sample(range(4), rng.choice((1, 2, 2, 3, 3, 3, 4, 4, 4))))
    chips = set(rng.sample(range(4), rng.choice((0, 0, 1, 1, 1, 2, 2, 3, 4))))
    points = []
    for i, a in enumerate(rim):
        b = rim[(i + 1) % 4]
        prev = rim[i - 1]
        if i in bevels:
            for other in (prev, b):
                cut = min(rng.uniform(3.5, 23.0), 0.22 * math.dist(a, other))
                points.append(interpolate(a, other, cut / math.dist(a, other)))
        else:
            points.append(a)
        if i in chips:
            x, y = interpolate(a, b, rng.uniform(0.35, 0.65))
            dx, dy = normals[i]
            depth = rng.uniform(1.2, 6.5)
            points.append((x + dx * depth, y + dy * depth))
    return [(round(x, 3), round(bed_warp(x, y), 3)) for x, y in points]


def divisions(rng, start, end, count, variation):
    weights = [rng.uniform(1 - variation, 1 + variation) for _ in range(count)]
    scale = (end - start) / sum(weights)
    points = [start]
    for weight in weights[:-1]:
        points.append(points[-1] + weight * scale)
    return points + [end]


def wall_spans(width, openings):
    """Return the field intervals on a bed through openings or trim."""
    start = BORDER
    for left, right in openings:
        yield start, left
        start = right
    yield start, width - BORDER


class Masonry:
    def __init__(self, rng, width):
        self.rng = rng
        self.width = width
        self.stones = []

    def course(self, y0, y1, lower, upper, layer="FIELD", count=None):
        rng = self.rng
        length = (lower[1] - lower[0] + upper[1] - upper[0]) / 2
        if count is None:
            count = max(1, round(length / FIELD_WIDTH * rng.uniform(0.94, 1.06)))
        variation = 0.18 if layer in ("SOLDIERS", "VOUSSOIRS") else 0.54
        axis = divisions(rng, 0.0, 1.0, count, variation)
        bottom, top = [lower[0]], [upper[0]]
        for i in range(1, count):
            fraction = axis[i]
            room = min(fraction - axis[i - 1], axis[i + 1] - fraction)
            lean = rng.uniform(-0.19, 0.19) * room
            bottom.append(lower[0] + (lower[1] - lower[0]) * (fraction - lean))
            top.append(upper[0] + (upper[1] - upper[0]) * (fraction + lean))
        bottom.append(lower[1])
        top.append(upper[1])
        for i in range(count):
            cell = ((bottom[i], y0), (bottom[i + 1], y0), (top[i + 1], y1), (top[i], y1))
            self.stones.append(Stone(layer, stone_outline(rng, cell)))

    def field(self, y0, y1, lower=(), upper=()):
        for bottom, top in zip(wall_spans(self.width, lower), wall_spans(self.width, upper)):
            self.course(y0, y1, bottom, top)

    def field_rows(self, start, end, count):
        beds = divisions(self.rng, start, end, count, 0.24)
        for y0, y1 in zip(beds, beds[1:]):
            self.field(y0, y1)

    def build(self, windows):
        rng = self.rng
        self.field_rows(BORDER, SOLDIER_BOTTOM, 11)
        wall = (BORDER, self.width - BORDER)
        self.course(SOLDIER_BOTTOM, SOLDIER_TOP, wall, wall, "SOLDIERS", round(self.width / 74))
        self.field_rows(SOLDIER_TOP, SILL_BOTTOM, 9)

        sill_spans = [(left - 135, right + 135) for left, right in windows]
        self.field(SILL_BOTTOM, WINDOW_BOTTOM, sill_spans, sill_spans)
        for span in sill_spans:
            self.course(SILL_BOTTOM, WINDOW_BOTTOM, span, span, "SILL", 3)

        # Alternate projecting jambs across the bed joints, with occasional paired stones.
        beds = divisions(rng, WINDOW_BOTTOM, WINDOW_TOP, 25, 0.28)
        jambs = [[] for _ in beds]
        for left, right in windows:
            for i, row in enumerate(jambs):
                projection = 43 if i % 2 == 0 else -43
                row.append((left - 242 - projection + rng.uniform(-30, 30), left + rng.uniform(-13, 13),
                            right + rng.uniform(-13, 13), right + 242 - projection + rng.uniform(-30, 30)))
        for i, (y0, y1) in enumerate(zip(beds, beds[1:])):
            lower, upper = jambs[i], jambs[i + 1]
            self.field(y0, y1, [(l, r) for l, _, _, r in lower], [(l, r) for l, _, _, r in upper])
            for (lo, li, ri, ro), (hi_lo, hi_li, hi_ri, hi_ro) in zip(lower, upper):
                self.course(y0, y1, (lo, li), (hi_lo, hi_li), "JAMBS", rng.choice((1, 1, 1, 2)))
                self.course(y0, y1, (ri, ro), (hi_ri, hi_ro), "JAMBS", rng.choice((1, 1, 1, 2)))

        # A flat jack arch keeps the opening rectangular. Its radial seams fan out
        # toward the extrados while the adjacent field retains its horizontal beds.
        headers = [((left - 85, right + 85), (left - 260, right + 260)) for left, right in windows]
        for lower, upper in headers:
            # Use an odd number of stones to keep a central keystone.
            pairs = round((upper[1] - upper[0]) / 122) // 2
            self.course(WINDOW_TOP, HEADER_TOP, lower, upper, "VOUSSOIRS", 2 * pairs + 1)
        beds = divisions(rng, WINDOW_TOP, HEADER_TOP, 3, 0.18)
        spans = [[interpolate(lower, upper, (y - WINDOW_TOP) / (HEADER_TOP - WINDOW_TOP))
                  for lower, upper in headers] for y in beds]
        for i, (y0, y1) in enumerate(zip(beds, beds[1:])):
            self.field(y0, y1, spans[i], spans[i + 1])

        self.field_rows(HEADER_TOP, HEIGHT - BORDER, 27)
        return self.stones


def write_dxf(path, width, stones, *, lines=(), circles=()):
    with path.open("w", encoding="ascii", newline="\n") as out:
        def groups(*values):
            out.write("\n".join(map(str, values)) + "\n")

        groups(0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1015", 9, "$INSUNITS", 70, 4,
               9, "$INSBASE", 10, 0, 20, 0, 30, 0, 9, "$EXTMIN", 10, 0, 20, 0, 30, 0,
               9, "$EXTMAX", 10, width, 20, HEIGHT, 30, 0, 0, "ENDSEC")
        groups(0, "SECTION", 2, "TABLES", 0, "TABLE", 2, "LAYER", 70, len(LAYERS) + 1)
        for name in ("0", *LAYERS):
            groups(0, "LAYER", 100, "AcDbSymbolTableRecord", 100, "AcDbLayerTableRecord",
                   2, name, 70, 0, 62, 7, 6, "CONTINUOUS")
        groups(0, "ENDTAB", 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES")
        for layer, points in stones:
            groups(0, "LWPOLYLINE", 100, "AcDbEntity", 8, layer, 100, "AcDbPolyline", 90, len(points), 70, 1)
            for x, y in points:
                groups(10, f"{x:.3f}", 20, f"{y:.3f}")
        for (x0, y0), (x1, y1) in lines:
            groups(0, "LINE", 100, "AcDbEntity", 8, "FIELD", 100, "AcDbLine",
                   10, f"{x0:.3f}", 20, f"{y0:.3f}", 11, f"{x1:.3f}", 21, f"{y1:.3f}")
        for (x, y), radius in circles:
            groups(0, "CIRCLE", 100, "AcDbEntity", 8, "FIELD", 100, "AcDbCircle",
                   10, f"{x:.3f}", 20, f"{y:.3f}", 40, f"{radius:.3f}")
        groups(0, "ENDSEC", 0, "EOF")


def write_noisy_bay(path, width, stones):
    # Keep the original first edge after a sub-millimetre adjacent vertex is removed.
    layer, points = stones[0]
    a, b = points[:2]
    near = interpolate(a, b, 0.6 / math.dist(a, b))
    noisy_stones = list(stones)
    noisy_stones[0] = Stone(layer, [a, near, *points[1:]])

    # Put the standalone artifacts in the window void, where they cannot alter a stone.
    x = width / 2
    noisy_stones.append(Stone("FIELD", [(x, 2700), (x + 0.6, 2700), (x + 0.3, 2700.45)]))
    lines = (((x, 2400), (x, 2400)), ((x, 2500), (x + 0.6, 2500)))
    circles = (((x, 2600), 0.6),)
    write_dxf(path, width, noisy_stones, lines=lines, circles=circles)

    vertices = sum(len(stone.points) for stone in noisy_stones)
    return {
        "dxf": path.name,
        "raw_entities": len(noisy_stones) + len(lines) + len(circles),
        "raw_entities_by_type": {"LWPOLYLINE": len(noisy_stones), "LINE": len(lines), "CIRCLE": len(circles)},
        "raw_closed_polylines": len(noisy_stones),
        "raw_polyline_vertices": vertices,
        "raw_curve_points": vertices + 2 * len(lines) + len(circles),
    }


def write_svg(path, width, stones):
    with path.open("w", encoding="ascii", newline="\n") as out:
        out.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {HEIGHT}">\n')
        out.write('<title>Synthetic stone survey</title>\n')
        out.write('<rect width="100%" height="100%" fill="#faf8f3"/>\n')
        out.write(f'<g transform="translate(0 {HEIGHT}) scale(1 -1)" stroke="#514b44" stroke-width="2.8" stroke-linejoin="round">\n')
        for layer, points in stones:
            coords = " ".join(f"{x:.3f},{y:.3f}" for x, y in points)
            out.write(f'<polygon fill="{LAYERS[layer]}" points="{coords}"/>\n')
        out.write('</g>\n</svg>\n')


def write_project_scripts(base, kind, width):
    wall = {"points": [[0, 0], [width, 0]], "height": HEIGHT, "location": "exterior-finish"}
    if kind == "arc":
        sweep = math.radians(ARC_DEGREES)
        # Use the outer finish as the location line so its station is already a
        # distance on the developed face, independent of the wall thickness.
        wall["points"][1][0] = round(width * 2 * math.sin(sweep / 2) / sweep, 6)
        wall["arc"] = ARC_DEGREES
    cad = {"path": str(base.with_suffix(".dxf")), "position": "origin", "units": "mm"}
    placement = {
        "host": "@wall.ids.0", "face": "exterior", "from_cad": "@cad.id", "at": [width, 0],
        "scale": 1, "angle": 0, "style": "Thin Lines", "detail": "coarse",
    }
    host_text = f"@wall = wall {json.dumps(wall)}\n@cad = import_cad {json.dumps(cad)}\n"
    host = base.with_name(f"{base.name}-{kind}-host.txt")
    place = base.with_name(f"{base.name}-{kind}.txt")
    host.write_text(host_text, encoding="ascii")
    place.write_text(host_text + f"face_linework {json.dumps(placement)}\n", encoding="ascii")
    return host, place


def build_project(cli, script, allow_cap=False):
    target = script.with_suffix(".bimc")
    with TemporaryDirectory(dir=target.parent) as temp:
        staged = Path(temp) / target.name
        result = subprocess.run([cli, "run", "--script", str(script), "--save", str(staged)],
                                capture_output=True, encoding="utf-8", errors="replace", check=False)
        if result.returncode:
            message = result.stderr.strip() or result.stdout.strip()
            if allow_cap and "10000 curve points" in message and "face_linework" in message:
                return {"status": "curve_point_limit", "message": message}
            raise RuntimeError(f"{script.name}: {message or f'CLI exited with {result.returncode}'}")
        if not staged.is_file():
            raise RuntimeError(f"{script.name}: CLI returned without writing {target.name}")
        if not script.stem.endswith("-host"):
            replies = result.stdout.splitlines()
            if len(replies) != 4:
                raise RuntimeError(f"{script.name}: expected CLI replies for wall, import, placement and save")
            placement = json.loads(replies[2])
            if placement.get("outside") is not False or placement.get("skipped") != 0:
                raise RuntimeError(f"{script.name}: unexpected face placement result {placement}")
        staged.replace(target)
    return {"status": "saved", "path": target.name}


def fixture(outdir, name, width, bays, rng):
    bay_width = width / bays
    nominal_opening = min(1_070, bay_width * 0.39)
    windows = []
    for index in range(bays):
        centre = bay_width * (index + 0.5) + rng.uniform(-86, 86)
        half = (nominal_opening + rng.uniform(-60, 60)) / 2
        windows.append((centre - half, centre + half))
    stones = Masonry(rng, width).build(windows)
    counts = Counter(len(points) for _, points in stones)
    vertices = sum(size * count for size, count in counts.items())
    if name == "small" and vertices > STOCK_CURVE_POINT_LIMIT:
        raise RuntimeError("small fixture exceeds the stock curve point limit")

    base = outdir / name
    write_dxf(base.with_suffix(".dxf"), width, stones)
    write_svg(base.with_suffix(".svg"), width, stones)
    variants = {}
    for kind in ("straight", "arc"):
        host, place = write_project_scripts(base, kind, width)
        variants[kind] = {"host_script": host.name, "placement_script": place.name}
    details = {
        "size_mm": [width, HEIGHT],
        "openings": [{"left_mm": round(left, 3), "right_mm": round(right, 3),
                      "bottom_mm": WINDOW_BOTTOM, "top_mm": WINDOW_TOP} for left, right in windows],
        "dxf": f"{name}.dxf",
        "preview": f"{name}.svg",
        "closed_polylines": len(stones),
        "vertices": vertices,
        "vertices_per_polyline": dict(sorted(counts.items())),
        "polylines_by_layer": dict(Counter(layer for layer, _ in stones)),
        "variants": variants,
    }
    if name == "bay":
        details["noisy"] = write_noisy_bay(outdir / "bay-noisy.dxf", width, stones)
    return details


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("outdir", type=Path, help="directory for DXFs, scripts and metadata")
    parser.add_argument("--seed", type=int, default=DEFAULT_SEED, help=f"random seed (default: {DEFAULT_SEED})")
    parser.add_argument("--cli", metavar="PATH", help="also build .bimc projects with this BIMCraft CLI")
    args = parser.parse_args()
    cli = shutil.which(args.cli) if args.cli is not None else None
    if args.cli is not None and cli is None:
        parser.error(f"CLI is not executable: {args.cli}")

    outdir = args.outdir.resolve()
    rng = random.Random(args.seed)
    metadata = {"seed": args.seed, "units": "mm", "origin": [0, 0], "border_mm": BORDER,
                "arc_degrees": ARC_DEGREES, "stock_curve_point_limit": STOCK_CURVE_POINT_LIMIT, "fixtures": {}}
    try:
        outdir.mkdir(parents=True, exist_ok=True)
        for name, width, bays in (("bay", BAY_WIDTH, 1), ("facade", 4 * BAY_WIDTH, 4), ("small", BAY_WIDTH // 2, 1)):
            details = fixture(outdir, name, width, bays, random.Random(rng.getrandbits(64)))
            metadata["fixtures"][name] = details
            print(f"{name}: {details['closed_polylines']:,} closed polylines, {details['vertices']:,} vertices")
        try:
            if cli:
                for details in metadata["fixtures"].values():
                    exceeds_stock = details["vertices"] > STOCK_CURVE_POINT_LIMIT
                    for variant in details["variants"].values():
                        variant["host_project"] = build_project(cli, outdir / variant["host_script"])
                        placed = build_project(cli, outdir / variant["placement_script"], exceeds_stock)
                        variant["placed_project"] = placed
                        if placed["status"] == "curve_point_limit":
                            print(f"  {variant['placement_script']}: stock curve point limit, host project saved")
        finally:
            (outdir / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="ascii")
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
