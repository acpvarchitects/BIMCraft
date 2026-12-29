//! What the Component tool shows before its click, as Revit shows it under the cursor [unverified], so that a click is never
//! made blind: an adaptive family's next point where the click would put it, numbered as the points clicked are, and the
//! instance stretched to the pointer, every point not clicked yet at it (before the first click every point is there, so a
//! one-point family stands there whole); a plan sketches it as it draws a component, the 3D view draws it see-through. In the
//! 3D view a loadable family's component stands as the click would stand it: on the level's face under the pointer, or, for a
//! work plane-based family, hosted on the face under it (Place on Face) or on its Placement Plane.
//!
//! The core builds each as the click's command would (`bimcraft_core::place_preview`, `bimcraft_core::component_of`); this
//! paints it, and keeps three things between frames. For each of the last few models shown, every adaptive instance's
//! points, which a click snaps to (worked out again only for another model: an edit, an undo). For the model it was built in, the shape of the
//! component shown, its family built at its type and parameters ([`Shape`]): a loadable family's is built once while the
//! pointer moves it; an adaptive one's points are part of its shape, so it is built again as they move. For that component, the
//! 3D view's see-through ghost of the shape placed, and for it and the view, a plan's sketch: a pan or a zoom sketches it
//! again from the shape kept. What a frame painted stays here for the tests to read, cleared as each frame starts: another
//! tool, another view, Escape or the pointer off the view shows nothing.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use bimcraft_core::geom::P2;
use bimcraft_core::model::{Component, Element, FaceRole, Id, Model};
use bimcraft_core::place_preview::{self, Ghost, Point, Shape};
use bimcraft_core::render::{self, Drawing, Prim, View};
use bimcraft_core::view3d::P3;
use bimcraft_core::workplane::CursorPlane;
use egui::layers::ShapeIdx;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, vec2};
use serde_json::{Value, json};

use crate::BimApp;
use crate::canvas::Place;
use crate::orbit::openings::{SHADOW, SHADOW_ALPHA, SHADOW_EDGE};
use crate::style::pal;

/// A divided surface's node: the surface, and the node's column and row on its grid.
pub(crate) type Node = (Id, u32, u32);

/// Where the 3D view's next adaptive point would go: the point, the node it would be on, and the level the instance would take.
pub(crate) type Ahead = (P3, Option<Node>, Option<Id>);

/// Where a click of the Component tool would place a loadable family in the 3D view: at a point on a level's face (`draw3d`,
/// the point and that face's plane), or on the face under the pointer with Place on Face (the element, its face, the point).
pub(crate) enum Spot {
    Plane(P3, CursorPlane),
    Face(Id, FaceRole, P3),
}

/// What a preview built, kept for the model, the component and (a plan's sketch, in its pixels) the view it was built for.
struct Kept<T> {
    model: Weak<Model>,
    of: Component,
    view: Option<View>,
    made: T,
}

impl<T> Kept<T> {
    /// Whether it was built for `c` in `model` (the model kept alive by its weak pointer, so no other takes its place) and `view`.
    fn holds(&self, model: &Arc<Model>, c: &Component, view: Option<View>) -> bool {
        std::ptr::eq(self.model.as_ptr(), Arc::as_ptr(model)) && self.view == view && self.of == *c
    }
}

/// Every adaptive instance's points in a model, with the instance each is of.
type Snaps = Rc<Vec<(Id, P3)>>;

/// How many models' points are kept at once: a plan and a 3D view tiled draw two when one hides elements for now.
const SNAPS_KEPT: usize = 4;

/// Whether `kept` was made for `model`: its weak pointer keeps the model's place, so no other model takes it.
fn of_model(kept: &Weak<Model>, model: &Arc<Model>) -> bool {
    std::ptr::eq(kept.as_ptr(), Arc::as_ptr(model))
}

/// What a placing tool painted this frame, which the tests read, and what it keeps between frames.
#[derive(Default)]
pub(crate) struct PlacePreview {
    /// The next adaptive point, where a click would put it, and its number.
    pub(crate) next: Cell<Option<(P3, u32)>>,
    /// The component as it would stand: an adaptive one stretched to the pointer, or a loadable one at it.
    pub(crate) component: RefCell<Option<Component>>,
    /// How much of it was painted: a plan's primitives, a 3D view's triangles.
    pub(crate) painted: Cell<usize>,
    /// Where on screen what was painted of it reaches.
    pub(crate) reach: Cell<Option<Rect>>,
    /// The points a click snaps to in each model shown, the newest last.
    snaps: RefCell<Vec<(Weak<Model>, Snaps)>>,
    /// The shape of the component shown, and the model it was built in.
    shape: RefCell<Option<(Weak<Model>, Rc<Shape>)>>,
    sketch: RefCell<Option<Kept<Option<Drawing>>>>,
    ghost: RefCell<Option<Kept<Ghost>>>,
    /// How many times the points a click snaps to were worked out: what a test reads to see them kept.
    #[cfg(test)]
    pub(crate) snap_builds: Cell<usize>,
    /// How many times a shape was built: what a test reads to see it kept as the pointer moves.
    #[cfg(test)]
    pub(crate) shape_builds: Cell<usize>,
}

impl PlacePreview {
    /// A frame starts: nothing painted yet.
    pub(crate) fn begin_frame(&self) {
        self.next.set(None);
        *self.component.borrow_mut() = None;
        self.painted.set(0);
        self.reach.set(None);
    }

    /// Another tool, points clicked let go, or Escape: nothing shown, and nothing kept.
    pub(crate) fn forget(&self) {
        self.begin_frame();
        self.snaps.borrow_mut().clear();
        *self.shape.borrow_mut() = None;
        *self.sketch.borrow_mut() = None;
        *self.ghost.borrow_mut() = None;
    }

    /// Every adaptive instance's adaptive points in `model`, with the instance each is of: what a click of the Component tool
    /// snaps to (`BimApp::adaptive_snaps`), kept while the model is.
    pub(crate) fn snaps(&self, model: &Arc<Model>) -> Snaps {
        let mut kept = self.snaps.borrow_mut();
        if let Some((_, snaps)) = kept.iter().find(|(m, _)| of_model(m, model)) {
            return Rc::clone(snaps);
        }
        kept.retain(|(m, _)| m.strong_count() > 0);
        if kept.len() >= SNAPS_KEPT {
            kept.remove(0);
        }
        let snaps = Rc::new(BimApp::adaptive_snaps(model));
        #[cfg(test)]
        self.snap_builds.set(self.snap_builds.get() + 1);
        kept.push((Arc::downgrade(model), Rc::clone(&snaps)));
        snaps
    }

    /// The shape of component `c` in `model`: the one kept while it fits, else built.
    fn shape(&self, model: &Arc<Model>, c: &Component) -> Rc<Shape> {
        let mut kept = self.shape.borrow_mut();
        if let Some((m, shape)) = kept.as_ref()
            && of_model(m, model)
            && shape.fits(model, c)
        {
            return Rc::clone(shape);
        }
        let shape = Rc::new(Shape::of(model, c));
        #[cfg(test)]
        self.shape_builds.set(self.shape_builds.get() + 1);
        *kept = Some((Arc::downgrade(model), Rc::clone(&shape)));
        shape
    }

    /// Adaptive point `n` at `at`, `s` on screen: a dot and its number, as the points clicked are drawn (`adaptive_overlay`).
    fn next_point(&self, p: &Painter, s: Pos2, at: P3, n: u32) {
        self.next.set(Some((at, n)));
        if s.is_finite() {
            let ink = pal().accent;
            p.circle_filled(s, 4.0, ink);
            p.text(s + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, n.to_string(), FontId::proportional(13.0), ink);
        }
    }

    /// Component `c` sketched as plan `v` of `model` would draw it, in the accent as the plan's other placing tools sketch what
    /// they would make (`canvas::ghost`): sketched again for another view from the shape kept.
    fn sketch_plan(&self, p: &Painter, model: &Arc<Model>, v: View, c: Component) {
        let id = model.next_id;
        let mut kept = self.sketch.borrow_mut();
        if !kept.as_ref().is_some_and(|k| k.holds(model, &c, Some(v))) {
            let pieces = self.shape(model, &c).pieces(model, &c);
            // Built of whatever the pointer gives: what can't be drawn shows nothing.
            let e = Element::Component(c.clone());
            let made = catch_unwind(AssertUnwindSafe(|| render::sketch_with(model, v, id, &e, &pieces))).ok();
            *kept = Some(Kept { model: Arc::downgrade(model), of: c.clone(), view: Some(v), made });
        }
        if let Some(d) = kept.as_ref().and_then(|k| k.made.as_ref()) {
            let place = Place::at(p.clip_rect().min);
            crate::canvas::ghost(p, place, d, &[id], &|q| q);
            let (mut painted, mut reach) = (0, None::<Rect>);
            for (i, prim) in d.paint_prims() {
                let points: Vec<(f32, f32)> = match prim {
                    _ if d.owners.get(i).copied().flatten() != Some(id) => continue,
                    Prim::Fill { rings, .. } => rings.iter().flatten().copied().collect(),
                    Prim::Line { pts, .. } => pts.clone(),
                    _ => continue,
                };
                painted += 1;
                for q in points.into_iter().map(|q| place.pos(q)) {
                    reach = reached(reach, q);
                }
            }
            self.painted.set(painted);
            self.reach.set(reach);
        }
        *self.component.borrow_mut() = Some(c);
    }

    /// Component `c` drawn see-through over the 3D view, `screen` putting the project's points on it, as the Door and Window
    /// tools draw an opening's shadow (`orbit/openings.rs`): its solids' faces filled faintly, their creases over them. The
    /// shapes, for the view to paint under its marks.
    fn ghost_3d(&self, model: &Arc<Model>, c: Component, screen: &dyn Fn(P3) -> Pos2) -> Vec<egui::Shape> {
        let mut kept = self.ghost.borrow_mut();
        if !kept.as_ref().is_some_and(|k| k.holds(model, &c, None)) {
            let made = self.shape(model, &c).ghost(model, &c);
            *kept = Some(Kept { model: Arc::downgrade(model), of: c.clone(), view: None, made });
        }
        let mut shapes = Vec::new();
        if let Some(g) = kept.as_ref().map(|k| &k.made) {
            let fill = Color32::from_rgba_unmultiplied(SHADOW.r(), SHADOW.g(), SHADOW.b(), SHADOW_ALPHA);
            let (mut mesh, mut reach) = (egui::Mesh::default(), None::<Rect>);
            for t in &g.tris {
                let s = t.map(screen);
                if s.iter().all(|q| q.is_finite()) {
                    let first = mesh.vertices.len() as u32;
                    for q in s {
                        mesh.colored_vertex(q, fill);
                        reach = reached(reach, q);
                    }
                    mesh.add_triangle(first, first + 1, first + 2);
                }
            }
            self.painted.set(mesh.indices.len() / 3);
            self.reach.set(reach);
            shapes.push(egui::Shape::mesh(mesh));
            for [a, b] in &g.edges {
                let (a, b) = (screen(*a), screen(*b));
                if a.is_finite() && b.is_finite() {
                    shapes.push(egui::Shape::line_segment([a, b], Stroke::new(SHADOW_EDGE, SHADOW)));
                }
            }
        }
        *self.component.borrow_mut() = Some(c);
        shapes
    }
}

/// `reach` grown to take in `q`, where it is on screen.
fn reached(reach: Option<Rect>, q: Pos2) -> Option<Rect> {
    if !q.is_finite() {
        return reach;
    }
    let at = Rect::from_min_max(q, q);
    Some(reach.map_or(at, |r| r.union(at)))
}

impl BimApp {
    /// The points clicked so far for the adaptive instance being placed, each with the node it is on.
    fn adaptive_clicked(&self) -> Vec<Point> {
        let node = |k: usize| u32::try_from(k + 1).ok().and_then(|n| self.adaptive_hosts.get(&n).copied());
        self.adaptive_clicks.iter().enumerate().map(|(k, at)| Point { at: *at, node: node(k) }).collect()
    }

    /// The number the next adaptive point clicked takes.
    fn adaptive_next(&self) -> u32 {
        u32::try_from(self.adaptive_clicks.len()).map_or(u32::MAX, |n| n.saturating_add(1))
    }

    /// The adaptive instance the Component tool places as it would stand with its next point at `at` (on `node`, the instance on
    /// `level`): the points clicked, and every one after them there; before the first click, every point there.
    fn adaptive_ahead(&self, at: P3, node: Option<Node>, level: Option<Id>) -> Option<Component> {
        let (family, ty) = self.placing()?;
        place_preview::adaptive(&self.session.model, &family, &ty, level, &self.adaptive_clicked(), Point { at, node })
    }

    /// A plan's preview before a click of the Component tool with an adaptive family: its next point at `at`, where a click on
    /// plan `v` of `level` would put it (`adaptive_click`'s choice), numbered, and the instance stretched to it, sketched as the
    /// plan draws a component.
    pub(crate) fn adaptive_preview_plan(&self, p: &Painter, v: &View, level: Id, at: P3) {
        if let Some(c) = self.adaptive_ahead(at, None, Some(level)) {
            self.place_preview.sketch_plan(p, &self.session.model, *v, c);
        }
        let s = crate::canvas::pos(p.clip_rect().min, v.px(P2(at[0], at[1])));
        self.place_preview.next_point(p, s, at, self.adaptive_next());
    }

    /// What a click of the Component tool on work plane `plane` at `q` of the 3D view runs `component` with, before its
    /// Placement Plane (`component_params`): the family's type on the plane's level, at its offset there, turned as the tool
    /// turns it. None with no family to place, or an annotation symbol, which goes on no 3D view.
    pub(crate) fn drawn_params(&self, q: P3, plane: CursorPlane) -> Option<Value> {
        if self.placing_annotation().is_some() {
            return None;
        }
        let (family, ty) = self.placing()?;
        Some(json!({"family": family, "type": ty, "at": [q[0], q[1]], "level": plane.level, "offset": plane.offset,
                    "angle": self.component_angle}))
    }

    /// The 3D view's preview before a click of the Component tool, `screen` putting the project's points on it; what it draws
    /// see-through goes in at `under`, under the view's marks. With an adaptive family, `adaptive` is where the next point would
    /// go (`adaptive_pick`'s choice: the node it would be on, and the level the instance would take): the point, numbered, and
    /// the instance stretched to it. With another family, `spot` is where the click would place it: the component the click
    /// would make there (`draw3d` and `place_component`, or `place_component_on_face`), as the `component` command makes it.
    pub(crate) fn placing_preview_3d(
        &self,
        p: &Painter,
        under: ShapeIdx,
        screen: &dyn Fn(P3) -> Pos2,
        adaptive: Option<Ahead>,
        spot: Option<Spot>,
    ) {
        let model = &self.session.model;
        if let Some((at, node, level)) = adaptive {
            if let Some(c) = self.adaptive_ahead(at, node, level) {
                p.set(under, egui::Shape::Vec(self.place_preview.ghost_3d(model, c, screen)));
            }
            self.place_preview.next_point(p, screen(at), at, self.adaptive_next());
            return;
        }
        let params = match spot {
            Some(Spot::Plane(q, plane)) => self.drawn_params(q, plane).and_then(|params| self.component_params(params, plane.z).ok()),
            Some(Spot::Face(id, face, at)) => self.on_face_params(id, face, at),
            None => None,
        };
        if let Some(c) = params.and_then(|params| bimcraft_core::component_of(model, &params).ok()) {
            p.set(under, egui::Shape::Vec(self.place_preview.ghost_3d(model, c, screen)));
        }
    }
}
