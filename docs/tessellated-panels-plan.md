# Panels on a tessellated surface: a plan

Status: **requirements only, nothing built.** Asked for by Cristiano on 2026-12-28 as future work on adaptive families and
masses. This note records what was asked, what it needs first, and what is still open. Where a line is our reading and not his
words, it says so.

The nearest thing in Revit is the pattern-based curtain panel on a divided surface. This is close to it and not the same:
the differences are the point of sections 2 and 3.

## Today

A [divided surface](areas/adaptive-families.md#divided-surfaces) is a grid of lines on a side face of a mass, a count along
and a count up, with nodes where the lines cross. A panel is an ordinary adaptive family whose points are placed on the nodes:
the four-point panels, the six- and nine-point panels and the two framed panels. Repeat fills the grid with one. A panel knows
nothing of the surface between its points: its edges are straight between nodes, and at the edge of the face nothing is cut.

## 1. A divided surface's tessellation

**First step; the panels below need it.** A divided surface in a mass gets a tessellation that can be changed. Today's grid of
rectangles becomes one choice among several:

- the rectangular grid (today's);
- a diagrid;
- masonry bonds of several kinds (each course shifted by a half, a third, …);
- lozenges;
- and others of the same kind.

A tessellation says where the nodes are and which nodes make a cell. The counts and spacing a divided surface has today stay
its own; the tessellation is what the lines between them do.

## 2. The panel: an adaptive component with fixed points, borders and a surface

A panel for a tessellated surface is a variant of the adaptive component and works the same way. Two differences:

1. **Its adaptive points are fixed.** They are the nodes of one cell of the chosen tessellation; the author does not add,
   remove or reorder them.
2. **Besides the points it has border lines and a surface** (a conceptual surface: the cell itself). In the family they are
   there to host on. Once the panel is placed, the border lines and the surface take the shape of the host surface under them,
   so everything hosted on them follows the host surface:
   - a point hosted on a **border line** always has its **y perpendicular to the host surface**;
   - a point hosted on the **surface** always has its **z along the host surface's normal**.

Our reading, to confirm with Cristiano:

- A border line of a placed panel lies on the host surface between its two nodes (it is not the straight chord), and the
  panel's surface is the piece of the host surface inside those borders.
- For a point on a border line, z runs along the line, y is the host surface's normal there, and x lies in the surface,
  across the line. For a point on the surface, z is the normal and x and y lie in the surface.

## 3. At the edge of the tessellation

The host surface is cut at its edge, so the panels there are **cut clean at the edge** too.

One exception, a choice the author has: a **sweep, or similar geometry, whose path runs along the border lines** either

- follows the cut panel's border, the cut edge included, or
- is cut clean like everything else.

The first applies only where the cut panel is large enough for the geometry to be built; a smaller one is cut clean.

## What it needs, in order

1. Tessellations on a divided surface: nodes, lines and cells for each kind; drawing, picking, and a divided surface's
   properties (section 1).
2. The panel family: a template for each cell shape with its fixed points, its border lines and its surface, opened in the
   adaptive modeller (section 2).
3. Hosting on a border line and on the panel's surface, with the frames of section 2, in the family and once placed.
4. Filling a tessellated surface with a panel, as Repeat does for the grid.
5. Cutting at the edge, then the sweep's choice (section 3).

Steps 1 and 2 change what a file holds (a divided surface's tessellation; a family's borders and surface), so each goes with
optional fields an older version skips, or asks for a format step.

## Open questions

For Cristiano, when the work starts:

1. Which tessellations come first, and for each bond its shift (half, third, …)? Are triangles and hexagons among the others?
2. Is a panel family made for one cell shape (four nodes for a rectangle or a lozenge, six for a hexagon, …) and usable on
   every tessellation with that shape, or for one tessellation only?
3. The frames in section 2: is our reading right?
4. The sweep's choice at a cut edge: is it set in the family, on each placed panel, or on the divided surface? And what makes
   a cut panel large enough: an area, a shortest side, or simply that the geometry can be built?
5. Do the panels there are today (four, six and nine points, framed) stay as they are beside these, or become panels of the
   rectangular tessellation?
6. Is this for divided surfaces on masses in a project only, or also where a mass is drawn in a family?
