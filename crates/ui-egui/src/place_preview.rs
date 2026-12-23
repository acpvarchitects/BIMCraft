//! What the Component tool shows before its click, as Revit shows it under the cursor [unverified], so that a click is never
//! made blind: an adaptive family's next point where the click would put it, numbered as the points clicked are, and from the
//! first click on the instance stretched to the pointer, every point not clicked yet at it (a plan sketches it as it draws a
//! component, the 3D view draws it see-through); in the 3D view, a loadable family's component as the click would stand it.
//! The core builds each as the click's command would (`bimcraft_core::place_preview`); this paints it, and keeps what it built
//! until the model, the view or the points change. What a frame painted stays here for the tests to read, cleared as each frame
//! starts: another tool, another view, Escape or the pointer off the view shows nothing.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Weak};

use bimcraft_core::geom::P2;
use bimcraft_core::model::{Component, Element, Id, Model};
use bimcraft_core::place_preview::{self, Ghost, Point};
use bimcraft_core::render::{self, Drawing, Prim, View};
use bimcraft_core::view3d::P3;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};

use crate::BimApp;
use crate::canvas::Place;
use crate::style::pal;

/// The 3D view's see-through look: the Door and Window tools' shadow (`orbit/openings.rs`), faces filled faintly and edges
/// over them, so the previews of what a click would place read alike.
const SHADOW: Color32 = Color32::from_rgb(70, 120, 190);

/// A divided surface's node: the surface, and the node's column and row on its grid.
pub(crate) type Node = (Id, u32, u32);

/// Where the 3D view's next adaptive point would go: the point, the node it would be on, and the level the instance would take.
pub(crate) type Ahead = (P3, Option<Node>, Option<Id>);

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

/// What a placing tool painted this frame, which the tests read, and what it keeps between frames.
#[derive(Default)]
pub(crate) struct PlacePreview {
    /// The next adaptive point, where a click would put it, and its number.
    pub(crate) next: Cell<Option<(P3, u32)>>,
    /// The component as it would stand: an adaptive one stretched to the pointer, or a loadable one at it.
    pub(crate) component: RefCell<Option<Component>>,
    /// How much of it was painted: a plan's primitives, a 3D view's triangles.
    pub(crate) painted: Cell<usize>,
    /// Where on screen a plan's sketch of it reaches.
    pub(crate) reach: Cell<Option<Rect>>,
    sketch: RefCell<Option<Kept<Option<Drawing>>>>,
    ghost: RefCell<Option<Kept<Ghost>>>,
}

impl PlacePreview {
    /// A frame starts: nothing painted yet.
    pub(crate) fn begin_frame(&self) {
        self.next.set(None);
        *self.component.borrow_mut() = None;
        self.painted.set(0);
        self.reach.set(None);
    }

    /// Another tool, or Escape: nothing shown, and nothing kept.
    pub(crate) fn forget(&self) {
        self.begin_frame();
        *self.sketch.borrow_mut() = None;
        *self.ghost.borrow_mut() = None;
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
    /// they would make (`canvas::ghost`).
    fn sketch_plan(&self, p: &Painter, model: &Arc<Model>, v: View, c: Component) {
        let id = model.next_id;
        let mut kept = self.sketch.borrow_mut();
        if !kept.as_ref().is_some_and(|k| k.holds(model, &c, Some(v))) {
            // Built of whatever the pointer gives: what can't be drawn shows nothing.
            let e = Element::Component(c.clone());
            let made = catch_unwind(AssertUnwindSafe(|| render::sketch(model, v, id, &e))).ok();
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
                for q in points.into_iter().map(|q| place.pos(q)).filter(|q| q.is_finite()) {
                    reach = Some(reach.map_or(Rect::from_min_max(q, q), |r| r.union(Rect::from_min_max(q, q))));
                }
            }
            self.painted.set(painted);
            self.reach.set(reach);
        }
        *self.component.borrow_mut() = Some(c);
    }

    /// Component `c` drawn see-through over the 3D view, `screen` putting the project's points on it: its solids' faces and
    /// their folds ([`place_preview::ghost`]), kept while the model and the component stay.
    fn ghost_3d(&self, p: &Painter, model: &Arc<Model>, c: Component, screen: &dyn Fn(P3) -> Pos2) {
        let mut kept = self.ghost.borrow_mut();
        if !kept.as_ref().is_some_and(|k| k.holds(model, &c, None)) {
            *kept = Some(Kept { model: Arc::downgrade(model), of: c.clone(), view: None, made: place_preview::ghost(model, &c) });
        }
        if let Some(g) = kept.as_ref().map(|k| &k.made) {
            let fill = Color32::from_rgba_unmultiplied(SHADOW.r(), SHADOW.g(), SHADOW.b(), 46);
            let mut mesh = egui::Mesh::default();
            for t in &g.tris {
                let s = t.map(screen);
                if s.iter().all(|q| q.is_finite()) {
                    let first = mesh.vertices.len() as u32;
                    for q in s {
                        mesh.colored_vertex(q, fill);
                    }
                    mesh.add_triangle(first, first + 1, first + 2);
                }
            }
            self.painted.set(mesh.indices.len() / 3);
            p.add(Shape::mesh(mesh));
            for [a, b] in &g.edges {
                let (a, b) = (screen(*a), screen(*b));
                if a.is_finite() && b.is_finite() {
                    p.line_segment([a, b], Stroke::new(1.5, SHADOW));
                }
            }
        }
        *self.component.borrow_mut() = Some(c);
    }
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
    /// `level`): the points clicked, and every one after them there. None before the first click, when the point shows alone.
    fn adaptive_ahead(&self, at: P3, node: Option<Node>, level: Option<Id>) -> Option<Component> {
        if self.adaptive_clicks.is_empty() {
            return None;
        }
        let (family, ty) = self.placing()?;
        place_preview::adaptive(&self.session.model, &family, &ty, level, &self.adaptive_clicked(), Point { at, node })
    }

    /// A plan's preview before a click of the Component tool with an adaptive family: its next point at `at`, where a click on
    /// plan `v` of `level` would put it (`adaptive_click`'s choice), numbered; from the first click on, the instance stretched
    /// to it, sketched as the plan draws a component.
    pub(crate) fn adaptive_preview_plan(&self, p: &Painter, v: &View, level: Id, at: P3) {
        if let Some(c) = self.adaptive_ahead(at, None, Some(level)) {
            self.place_preview.sketch_plan(p, &self.session.model, *v, c);
        }
        let s = crate::canvas::pos(p.clip_rect().min, v.px(P2(at[0], at[1])));
        self.place_preview.next_point(p, s, at, self.adaptive_next());
    }

    /// The 3D view's preview before a click of the Component tool, `screen` putting the project's points on it. With an adaptive
    /// family, `adaptive` is where the next point would go (`adaptive_pick`'s choice: the node it would be on, and the level the
    /// instance would take): the point, numbered, and from the first click on the instance stretched to it, see-through. With
    /// another family, `component` is where a click on a level's face would stand it (`draw3d`: the point, its level and
    /// offset): the component there, turned as the click would turn it, see-through. A work plane-based family that the click
    /// hosts on the face under it (Place on Face) or on a reference plane (Placement Plane) stands otherwise (`place_component`),
    /// and the view shows only where the click lands, as it does for an annotation symbol, which goes on no 3D view.
    pub(crate) fn placing_preview_3d(
        &self,
        p: &Painter,
        screen: &dyn Fn(P3) -> Pos2,
        adaptive: Option<Ahead>,
        component: Option<(P3, Id, f64)>,
    ) {
        let model = &self.session.model;
        if let Some((at, node, level)) = adaptive {
            if let Some(c) = self.adaptive_ahead(at, node, level) {
                self.place_preview.ghost_3d(p, model, c, screen);
            }
            self.place_preview.next_point(p, screen(at), at, self.adaptive_next());
            return;
        }
        // As `place_component` reads them: on a face, or on a reference plane of the project, the click hosts it.
        let hosted = self.placing_on_work_plane()
            && (self.place_on_face || self.placement_plane.is_some_and(|g| self.placement_planes().iter().any(|(q, _)| *q == g)));
        let Some((q, level, offset)) = component.filter(|_| !hosted && self.placing_annotation().is_none()) else { return };
        let Some((family, ty)) = self.placing() else { return };
        if let Some(c) = place_preview::component(model, &family, &ty, level, P2(q[0], q[1]), Some(offset), self.component_angle) {
            self.place_preview.ghost_3d(p, model, c, screen);
        }
    }
}
