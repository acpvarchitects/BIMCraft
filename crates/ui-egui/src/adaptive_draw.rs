//! The adaptive family editor's Draw panel shapes, the project's Draw panel's own (`crate::draw`: their icons, names, tips,
//! prompts and Options Bar): Rectangle, Inscribed Polygon, Circle, Center-ends Arc and Ellipse, whose clicks the core makes
//! points and curves of (`bimcraft_core::adaptive::Definition::add_rectangle` and its like), and Spline Through Points, which takes or makes a
//! point at each click as Line does and a spline through them (`Definition::add_spline`). The modelling view
//! (`adaptive_view.rs`) calls in here for these tools' clicks, keys, prompts and previews. Detail:
//! [adaptive families](../../../docs/areas/adaptive-families.md#the-draw-panels-shapes).

use crate::adaptive_view::{Draw, Modeller};
use bimcraft_core::adaptive::{Click, Definition, Evaluation, Picked, shape_outline, spline};
use bimcraft_core::draw::{Options, Shape};
use bimcraft_core::family::Planes;
use bimcraft_core::units::Units;
use bimcraft_core::view3d::P3;
use bimcraft_i18n::msg;
use egui::{Context, Id, Painter, Pos2, Stroke, Ui};

/// The Options Bar's Sides and Radius as typed, kept for the session as the family sketch keeps its Chain (in the window's
/// memory), and the project's units they read in, as the Options Bar last had them.
#[derive(Clone, Debug)]
struct Fields {
    sides: String,
    radius_on: bool,
    radius: String,
    units: Units,
}

impl Default for Fields {
    /// As the project's Options Bar begins.
    fn default() -> Fields {
        let d = crate::draw::Drawing::default();
        Fields { sides: d.sides, radius_on: d.radius_on, radius: d.radius, units: Units::default() }
    }
}

impl Fields {
    fn key() -> Id {
        Id::new("adaptive-draw-fields")
    }

    fn of(ctx: &Context) -> Fields {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Fields>(Fields::key()).clone())
    }

    /// As typed, what can't be read taken as its default.
    fn read(&self) -> Options {
        let radius = crate::draw::radius(self.radius_on, &self.radius, self.units);
        Options { sides: crate::draw::sides(&self.sides), radius, offset: 0. }
    }

    /// What `shape` is made with, or what the Options Bar holds that it can't read, as the project's Options Bar says it.
    fn options(&self, shape: Shape) -> Result<Options, String> {
        match crate::draw::size_error(shape, &self.sides, self.radius_on, &self.radius, self.units) {
            Some(e) => Err(e),
            None => Ok(self.read()),
        }
    }
}

/// The shape of the tool in hand, if it is one of these.
fn in_hand(tool: &Draw) -> Option<Shape> {
    match tool {
        Draw::Shape { shape, .. } => Some(*shape),
        Draw::Through(_) => Some(Shape::FitSpline),
        _ => None,
    }
}

/// The Draw panel's button for `shape` (one of those here), as the project's Draw panel has
/// it, lit while its tool is in hand: clicked, that tool picked up afresh. Whether it was clicked.
pub(crate) fn button(ui: &mut Ui, m: &mut Modeller, shape: Shape) -> bool {
    let on = in_hand(&m.tool) == Some(shape);
    let clicked = crate::small_button(ui, crate::draw::icon(shape), shape.label(), on, crate::draw::tip(shape)).clicked();
    if clicked {
        m.tool = match shape {
            Shape::FitSpline => Draw::Through(Vec::new()),
            _ => Draw::Shape { shape, clicks: Vec::new() },
        };
    }
    clicked
}

/// The Options Bar's Sides and Radius while the tool in hand takes them, the project's fields (`draw::shape_fields`), read in
/// the project's `units`. Radius ticked once the centre is clicked makes the polygon or circle of its next click alone, so the click held is
/// let go: the prompt and the preview then ask for the centre, as the next click takes it.
pub(crate) fn options_bar(ui: &mut Ui, m: &mut Modeller, units: Units) {
    let Some(shape) = in_hand(&m.tool).filter(|s| crate::draw::sized(*s)) else { return };
    let mut f = Fields::of(ui.ctx());
    f.units = units;
    ui.separator();
    crate::draw::shape_fields(ui, shape, &mut f.sides, &mut f.radius_on, &mut f.radius, units);
    if let Draw::Shape { clicks, .. } = &mut m.tool
        && clicks.len() >= shape.clicks(&f.read())
    {
        clicks.clear();
    }
    ui.ctx().data_mut(|d| d.insert_temp(Fields::key(), f));
}

/// What the tool in hand asks for, as the status bar says it: the project's Draw panel's prompts for a shape, and Line's for Spline Through Points, which clicks, closes and finishes as Line does.
pub(crate) fn prompt(tool: &Draw) -> &'static str {
    match tool {
        Draw::Shape { shape, clicks } => crate::BimApp::draw_prompt(*shape, clicks.len(), false).unwrap_or_default(),
        Draw::Through(points) if points.is_empty() => {
            msg!("Click points or the work plane; click the first point again to close the profile.")
        }
        _ => msg!("Click the next point; the first again closes the profile; Enter or Escape finishes it open."),
    }
}

/// What a tool of these says in the status bar after a click or a key (the family document reads it, as it reads the Forms
/// panel's tools'): nothing wrong, or what went wrong.
fn said(ui: &Ui, done: Result<(), String>) {
    crate::adaptive_view::said(ui, done);
}

/// Clicks on points no more there (taken back by Undo) let go, and no point left twice in a row.
fn forget_gone(d: &Definition, m: &mut Modeller) {
    let there = |id: &String| d.nodes.iter().any(|n| &n.id == id);
    match &mut m.tool {
        Draw::Shape { clicks, .. } => clicks.retain(|c| match c {
            Click::Point(id) => there(id),
            Click::At(_) => true,
        }),
        // The point between two clicks on the same one gone, that one is there once.
        Draw::Through(points) => {
            points.retain(there);
            points.dedup();
        }
        _ => {}
    }
}

/// A click in the modelling view with a shape or Spline Through Points in hand: on the point `picked`,
/// else at `position` on the work plane, `r` as the view evaluates `d` and `planes` the family's planes. A shape is made on its
/// last click, its points and lines all at once (one step of the history), and selected, the tool staying in hand; what can't be
/// made, or an Options Bar it can't read, is said in the status bar, and the click taken back. Spline Through Points takes the
/// point clicked, or makes one where the click falls on the work plane, as Line does; the first point clicked again closes it.
pub(crate) fn click(
    ui: &Ui,
    d: &mut Definition,
    m: &mut Modeller,
    picked: Option<Picked>,
    position: Option<P3>,
    r: &Evaluation,
    planes: Planes,
) {
    forget_gone(d, m);
    let point = match picked {
        Some(Picked::Point(id)) => Some(id),
        _ => None,
    };
    match &mut m.tool {
        Draw::Shape { shape, clicks } => {
            let shape = *shape;
            let options = match Fields::of(ui.ctx()).options(shape) {
                Ok(o) => o,
                Err(e) => return said(ui, Err(e)),
            };
            clicks.push(match (point, position) {
                (Some(id), _) => Click::Point(id),
                (None, Some(p)) => Click::At(p),
                (None, None) => return,
            });
            let wanted = shape.clicks(&options);
            if clicks.len() < wanted {
                return said(ui, Ok(()));
            }
            let made = match shape {
                Shape::Rectangle => d.add_rectangle(&m.work_plane, clicks, r, planes),
                Shape::Circle => d.add_circle(&m.work_plane, clicks, &options, r, planes),
                Shape::CentreArc => d.add_arc(&m.work_plane, clicks, r, planes),
                Shape::Ellipse => d.add_ellipse(&m.work_plane, clicks, r, planes),
                _ => d.add_polygon(&m.work_plane, clicks, &options, r, planes),
            };
            match made {
                Ok(curves) => {
                    clicks.clear();
                    m.selection = curves;
                    said(ui, Ok(()));
                }
                // Clicks that make nothing (a side of no length): the last taken back, as the project's Draw panel does.
                Err(e) => {
                    clicks.pop();
                    said(ui, Err(e));
                }
            }
        }
        Draw::Through(points) => {
            let closes = points.len() >= 3 && point.is_some() && points.first() == point.as_ref();
            if points.len() >= spline::MAX_POINTS && !closes {
                return said(ui, Err(format!("A spline runs through at most {} points", spline::MAX_POINTS)));
            }
            let id = match (point, position) {
                (Some(id), _) => id,
                (None, Some(p)) => match d.add_point_on(&m.work_plane, p, r, planes) {
                    Ok(id) => id,
                    Err(e) => return said(ui, Err(e)),
                },
                (None, None) => return,
            };
            if closes {
                let made = d.add_spline(points, true);
                points.clear();
                if let Ok(spline) = &made {
                    m.selection = vec![spline.clone()];
                }
                said(ui, made.map(|_| ()));
            } else {
                if points.last() != Some(&id) {
                    points.push(id);
                }
                said(ui, Ok(()));
            }
        }
        _ => {}
    }
}

/// These tools' keys and the right click, each frame (`escape` and `right` only over the view): Escape or a right click drops a
/// shape's clicks, and Escape with none puts the tool down; Enter, Escape or a right click finish a spline through two points or
/// more open, as they finish Line's chain, and Escape with fewer puts the tool down.
pub(crate) fn finish(ui: &Ui, d: &mut Definition, m: &mut Modeller, enter: bool, escape: bool, right: bool) {
    forget_gone(d, m);
    match &mut m.tool {
        Draw::Shape { clicks, .. } => {
            if (escape || right) && !clicks.is_empty() {
                clicks.clear();
            } else if escape {
                m.tool = Draw::Modify;
            }
        }
        Draw::Through(points) if enter || escape || right => {
            if points.len() >= 2 {
                let made = d.add_spline(points, false);
                points.clear();
                if let Ok(spline) = &made {
                    m.selection = vec![spline.clone()];
                }
                said(ui, made.map(|_| ()));
            } else if escape {
                m.tool = Draw::Modify;
            }
        }
        _ => {}
    }
}

/// The points the spline through `points` and on to the pointer at `cursor` is shown through, and whether it is shown closed: with
/// the pointer on its first point, once there are three, closed; on its last, where a click adds nothing, as it is.
fn shown(mut points: Vec<P3>, cursor: P3) -> (Vec<P3>, bool) {
    let closed = points.len() >= 3 && points.first() == Some(&cursor);
    if !closed && points.last() != Some(&cursor) {
        points.push(cursor);
    }
    (points, closed)
}

/// What the next click would make with the pointer at `pointer` (`r` as the view evaluates the family, `at` where a model point
/// shows), in the selection's colour: a shape's outline (`shape_outline`, what the click makes), or the spline through the
/// points clicked and on through the pointer, closed when the pointer is on its first point.
pub(crate) fn preview(p: &Painter, at: &dyn Fn(P3) -> Pos2, r: &Evaluation, planes: Planes, m: &Modeller, pointer: Option<P3>) {
    let Some(cursor) = pointer else { return };
    let ink = Stroke::new(1.0, crate::style::canvas_pal().accent);
    match &m.tool {
        Draw::Shape { shape, clicks } => {
            // What the Options Bar holds can't be read: the click makes nothing.
            let Ok(options) = Fields::of(p.ctx()).options(*shape) else { return };
            for [a, b] in shape_outline(*shape, &m.work_plane, clicks, cursor, &options, r, planes) {
                p.line_segment([at(a), at(b)], ink);
            }
        }
        Draw::Through(points) if !points.is_empty() => {
            let (through, closed) = shown(points.iter().filter_map(|id| r.origin(id)).collect(), cursor);
            if through.len() < 2 {
                return;
            }
            let mut line: Vec<Pos2> = spline::samples(&through, closed).into_iter().map(at).collect();
            if closed && let Some(first) = line.first().copied() {
                line.push(first);
            }
            p.add(egui::Shape::line(line, ink));
        }
        _ => {}
    }
}

#[cfg(test)]
mod shown_tests {
    use super::shown;

    #[test]
    fn a_spline_is_shown_as_the_next_click_makes_it() {
        let (a, b, c, d) = ([0.; 3], [100., 0., 0.], [100., 100., 0.], [0., 100., 0.]);
        assert_eq!(shown(vec![a, b], c), (vec![a, b, c], false), "on to the pointer");
        assert_eq!(shown(vec![a, b, c], c), (vec![a, b, c], false), "the pointer still on the point just clicked: no stub");
        assert_eq!(shown(vec![a, b, c], a), (vec![a, b, c], true), "back on the first: closed");
        assert_eq!(shown(vec![a, b], a), (vec![a, b, a], false), "two points close nothing");
        assert_eq!(shown(vec![a, b, c], d), (vec![a, b, c, d], false));
    }
}
