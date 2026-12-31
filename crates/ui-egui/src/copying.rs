//! Copies of the project's selection: what a Ctrl+drag or the Copy tool makes, whichever view it is made in, and the drags of a
//! section, an elevation and the 3D view (a plan's is `canvas::Drag::Move`, which copies or moves the same way).
//!
//! A drag from an element with Ctrl held copies the selection to where it is let go, the element first added to the selection if
//! it isn't in it. Ctrl as the button comes up decides: let go before it, the drag moves the originals instead. Nothing is done
//! to the model until then, so the pointer snaps to it as it was when the drag began, the originals included. Escape gives the
//! drag up and brings back the selection it began with (on Windows Ctrl is let go first: Ctrl+Esc is the system's); a press that
//! comes up as quickly as a click is one, and adds the element or not as a click does; one that comes up where it went down copies
//! nothing. Ctrl from empty space still draws the box that adds to the selection.
//!
//! The copies are selected, not the locks, tags and spots that came along with them (`along` in the reply of `copy`).
use std::sync::Arc;

use bimcraft_core::drawing_plane::DrawingPlane;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id, Model, TOL};
use bimcraft_core::render::{Drawing, View};
use bimcraft_core::view3d::Image;
use bimcraft_i18n::msg;
use egui::{Modifiers, Painter, PointerButton, Pos2, Rect, Response, Stroke, Ui};
use serde_json::{Value, json};

use crate::canvas::{Place as Laid, click_modifiers, ghost};
use crate::lang::{t, tf};
use crate::orbit::EditPoint;
use crate::{BimApp, Sheet, Status, Tool};

/// Whether `mods` hold Ctrl (Command on a Mac), which copies.
pub(crate) fn copies(mods: Modifiers) -> bool {
    mods.ctrl || mods.command
}

/// Take an Escape pressed this frame, whatever is held with it. Whether there was one.
pub(crate) fn take_escape(i: &mut egui::InputState) -> bool {
    let at = i.events.iter().position(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
    at.map(|k| i.events.remove(k)).is_some()
}

/// What the status bar says of copying by a drag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Hint {
    #[default]
    None,
    /// Ctrl is held over what is selected: a drag from there copies it.
    Over,
    /// The selection is being dragged as a copy.
    Copying,
}

/// Where a drag is: the point pressed, snapped, and the one under the pointer.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    /// In a section or an elevation, in its own (along, up).
    Vertical { base: P2, to: P2 },
    /// In the 3D view: the pixel pressed until the next frame makes a point of it as the Copy tool makes its base.
    Space { pressed: (f64, f64), base: Option<EditPoint>, to: Option<EditPoint> },
}

/// A drag of the selection begun with Ctrl in a section, an elevation or the 3D view.
#[derive(Clone, Debug)]
pub(crate) struct CopyDrag {
    /// The view it is in, and the model it began on: another of either gives it up.
    sheet: Sheet,
    model: Arc<Model>,
    /// The selection before the press.
    prior: Vec<Id>,
    pub(crate) place: Place,
}

impl CopyDrag {
    /// One begun from element `id` at `place`, which `selection` is given if it hasn't it.
    pub(crate) fn begin(sheet: Sheet, model: &Arc<Model>, selection: &mut Vec<Id>, id: Id, place: Place) -> CopyDrag {
        let prior = selection.clone();
        if !selection.contains(&id) {
            selection.push(id);
        }
        CopyDrag { sheet, model: Arc::clone(model), prior, place }
    }
}

/// Where a section's picture shows what is being moved or copied: the picture, the elements, and the box round each in it.
pub(crate) struct Boxes {
    picture: Arc<Image>,
    of: Vec<Id>,
    boxes: Vec<[(f64, f64); 2]>,
}

/// How a frame leaves a [`CopyDrag`].
enum Step {
    Held(CopyDrag),
    /// Let go, with Ctrl or without.
    Done(CopyDrag, bool),
    Gone,
}

/// How a copy was asked for: by the Copy tool, which goes by its Keep host, or by a Ctrl+drag, which always keeps the hosts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Copying {
    Tool,
    Drag,
}

impl BimApp {
    /// Copy the selection by `p` (`by`, and a section's `view`) and select the copies, `how` they were asked for. Whether it was
    /// done; else the status bar says why not.
    pub(crate) fn copy_selection(&mut self, mut p: Value, how: Copying) -> bool {
        p["ids"] = json!(self.selection);
        if how == Copying::Tool {
            self.host_params(&mut p);
        }
        let Some(made) = self.run("copy", p) else { return false };
        self.select_copies(&made);
        true
    }

    /// Select what a command that copies `made`: the copies, without the locks, tags and spots that came along with them.
    /// The locks to what wasn't copied that no longer hold where the copies are, dropped, are said.
    pub(crate) fn select_copies(&mut self, made: &Value) {
        self.selection = copies_of(made);
        if let Some(text) = made["dropped"].as_u64().and_then(dropped_said) {
            self.status = Status { text, error: false };
        }
    }

    /// Keep host off, as `copy` takes it in `p`: the 3D view's work plane where that is a reference plane, else none,
    /// which leaves a copy on its level.
    pub(crate) fn host_params(&self, p: &mut Value) {
        if self.keep_host {
            return;
        }
        p["keep_host"] = json!(false);
        let m = &self.session.model;
        if self.sheet == Sheet::View3D
            && let Some(plane) = m.work_plane(m.default_3d()).ref_plane.and_then(|g| m.elements.id(g))
        {
            p["work_plane"] = json!(plane);
        }
    }

    /// Keep host's box, for the project's tools that copy.
    pub(crate) fn keep_host_option(&mut self, ui: &mut Ui) {
        keep_host_box(ui, &mut self.keep_host);
    }

    /// Element `id`, under a press with Ctrl, added to the selection a drag takes: the one it replaces, if it wasn't in it.
    pub(crate) fn add_to_copy(&mut self, id: Id) -> Option<Vec<Id>> {
        if self.selection.contains(&id) {
            return None;
        }
        let prior = self.selection.clone();
        self.selection.push(id);
        self.raise_context();
        Some(prior)
    }

    /// Whether the selection is being dragged in the view on screen, to move it or to copy it.
    pub(crate) fn selection_dragged(&self) -> bool {
        self.copy_drag.is_some() || self.canvas.moving()
    }

    /// Give up the drag that moves or copies the selection in the view on screen: nothing changed, the selection as it was
    /// before the press. Whether there was one.
    pub(crate) fn cancel_selection_drag(&mut self) -> bool {
        if let Some(drag) = self.copy_drag.take() {
            self.selection = drag.prior;
            return true;
        }
        let Some(prior) = self.canvas.cancel_move() else { return false };
        if let Some(prior) = prior {
            self.selection = prior;
        }
        true
    }

    /// The copy drag of the view on screen as this frame finds it. A press as quick as a click brings the selection back for the
    /// click to change.
    fn copy_drag_step(&mut self, ui: &Ui) -> Step {
        if self.passive {
            return Step::Gone;
        }
        let Some(drag) = self.copy_drag.take() else { return Step::Gone };
        if drag.sheet != self.sheet || !Arc::ptr_eq(&drag.model, &self.session.model) || self.tool != Tool::Modify {
            return Step::Gone;
        }
        let (down, released) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released()));
        if released {
            if self.canvas.quick() || self.canvas.stayed(ui) {
                self.selection = drag.prior;
                return Step::Gone;
            }
            return Step::Done(drag, copies(click_modifiers(ui)));
        }
        if down { Step::Held(drag) } else { Step::Gone }
    }

    /// Note for the status bar what Ctrl does here: over `hovered`, or in the drag held (`copying`).
    pub(crate) fn hint_copy(&mut self, ui: &Ui, hovered: Option<Id>, dragging: bool) {
        if self.passive {
            return;
        }
        let ctrl = self.tool == Tool::Modify && self.sketch.is_none() && copies(ui.input(|i| i.modifiers));
        self.copy_hint = match (ctrl, dragging) {
            (true, true) => Hint::Copying,
            (true, false) if hovered.is_some_and(|id| self.selection.contains(&id)) => Hint::Over,
            _ => Hint::None,
        };
    }

    /// The Ctrl+drag of section or elevation `id`: begun on `pressed`, the element under a press with Ctrl, taken to the pointer
    /// and, let go, done. Whether it has the pointer, so no box is drawn.
    pub(crate) fn section_copy_drag(
        &mut self,
        ui: &Ui,
        response: &Response,
        (rect, view, id): (Rect, View, Id),
        pressed: Option<Id>,
        hovered: Option<Id>,
    ) -> bool {
        let model = Arc::clone(&self.session.model);
        let local = |p: egui::Pos2| (p.x - rect.min.x, p.y - rect.min.y);
        if let Some(on) = pressed.filter(|_| !self.passive && response.drag_started_by(PointerButton::Primary))
            && let Some(o) = ui.input(|i| i.pointer.press_origin()).map(local)
        {
            let base = self.section_snap(&model, id, view, Some(on), view.mm(o), &[]);
            let place = Place::Vertical { base, to: base };
            self.copy_drag = Some(CopyDrag::begin(self.sheet, &model, &mut self.selection, on, place));
            self.raise_context();
        }
        let at = ui.input(|i| i.pointer.latest_pos()).map(local);
        let square = click_modifiers(ui).shift || self.constrain;
        let take = |app: &mut BimApp, mut drag: CopyDrag| {
            if let (Place::Vertical { base, to }, Some(q)) = (&mut drag.place, at) {
                let q = app.section_snap(&model, id, view, hovered, view.mm(q), &[*base]);
                *to = if square { squared(*base, q) } else { q };
            }
            drag
        };
        match self.copy_drag_step(ui) {
            Step::Held(drag) => {
                let drag = take(self, drag);
                self.copy_drag = Some(drag);
                true
            }
            Step::Done(drag, copy) => {
                if let Place::Vertical { base, to } = take(self, drag).place {
                    self.shift_in_section(id, to - base, copy.then_some(Copying::Drag));
                }
                true
            }
            Step::Gone => false,
        }
    }

    /// The way `by` (along, up) takes the selection in a section or an elevation: to the millimetre, and levels alone only up or
    /// down.
    fn section_way(&self, by: P2) -> P2 {
        let levels = self.selection.iter().all(|id| matches!(self.session.model.elements.get(*id), Some(Element::Level(_)) | None));
        P2(if levels { 0.0 } else { by.0.round() + 0.0 }, by.1.round() + 0.0)
    }

    /// The selection as a move or a copy takes it: a group's members too.
    pub(crate) fn shifted(&self) -> Vec<Id> {
        bimcraft_core::groups::with_members(&self.session.model, &self.selection)
    }

    /// What the drag, or Move or Copy in hand, takes in a section or an elevation, as it will stand: the lines it draws over its
    /// picture, and the box round each element in the picture shown (`displaying`), `pixel` where a point of that is on screen.
    pub(crate) fn paint_section_ghost(
        &mut self,
        p: &Painter,
        (view, place): (&View, Laid),
        d: &Drawing,
        displaying: bool,
        pixel: &dyn Fn((f64, f64)) -> Pos2,
    ) {
        // It is in the view the hand is in: another section beside it shows none.
        if self.passive {
            return;
        }
        let by = match (self.copy_drag.as_ref().map(|d| d.place), &self.tool) {
            (Some(Place::Vertical { base, to }), _) => Some(to - base),
            (None, Tool::Move(Some(base)) | Tool::Copy(Some(base))) if !self.curtain_face_tool() => self.canvas.cursor.map(|q| q - *base),
            _ => None,
        };
        let Some(by) = by.map(|by| self.section_way(by)).filter(|by| by.length() > TOL) else { return };
        let (a, b) = (view.px(P2(0.0, 0.0)), view.px(by));
        let by = egui::vec2(b.0 - a.0, b.1 - a.1);
        let of = self.shifted();
        ghost(p, place, d, &of, &|q| q + by);
        let Some(picture) = self.cut.image.as_ref().filter(|_| displaying) else { return };
        if self.copy_boxes.as_ref().is_none_or(|b| b.of != of || !Arc::ptr_eq(&b.picture, picture)) {
            let boxes = picture.boxes(&of.iter().copied().collect()).into_values().collect();
            self.copy_boxes = Some(Boxes { picture: Arc::clone(picture), of, boxes });
        }
        let stroke = Stroke::new(1.0, crate::style::pal().accent);
        for [lo, hi] in self.copy_boxes.iter().flat_map(|b| &b.boxes) {
            let r = Rect::from_two_pos(pixel(*lo), pixel(*hi)).translate(by);
            p.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Middle);
        }
    }

    /// The Ctrl+drag held in the 3D view, over its picture: what the Copy tool shows of the same two points.
    pub(crate) fn paint_copy_drag_3d(&mut self, p: &Painter, screen: &dyn Fn([f64; 3]) -> Pos2) {
        if let Some(Place::Space { base: Some(base), to, .. }) = self.copy_drag.as_ref().map(|d| d.place) {
            self.as_copy_tool(Some(base), |app| app.paint_edit(p, to, screen));
        }
    }

    /// Copy (`copy`, how) or move the selection by `by` (along, up) in section or elevation `view`, to the millimetre: a level's only
    /// up or down. Whether it was done; by nothing, it isn't.
    pub(crate) fn shift_in_section(&mut self, view: Id, by: P2, copy: Option<Copying>) -> bool {
        let by = self.section_way(by);
        if by.length() <= TOL {
            return false;
        }
        let m = &self.session.model;
        let annotation = self.selection.iter().filter_map(|id| m.elements.get(*id)).any(|e| m.annotation_plan(e).is_some());
        if let Some(how) = copy {
            return self.copy_selection(json!({"view": view, "by": [by.0, by.1]}), how);
        }
        // What the view draws of its own moves in its coordinates; model elements anywhere in the model.
        let p = match DrawingPlane::of(m, view) {
            Some(plane) if !annotation => json!({"ids": self.selection, "by": plane.vector(by).map(|v| v + 0.0)}),
            _ => json!({"ids": self.selection, "view": view, "by": [by.0, by.1]}),
        };
        self.run("move", p).is_some()
    }

    /// The Ctrl+drag of the 3D view, before the frame's picture: taken to the pointer at pixel `at` as the Copy tool takes its
    /// second point in `model`, as the view shows it, and, let go, done. Whether it has the pointer.
    pub(crate) fn copy_drag_3d(&mut self, ui: &Ui, model: &Model, at: Option<(f64, f64)>) -> bool {
        let shift = click_modifiers(ui).shift;
        let take = |app: &mut BimApp, mut drag: CopyDrag, clicking: bool| {
            if let Place::Space { pressed, base, to } = &mut drag.place {
                if base.is_none() {
                    *base = app.as_copy_tool(None, |app| app.edit_point(model, Some(*pressed), false, true));
                }
                *to = base.and_then(|b| app.as_copy_tool(Some(b), |app| app.edit_point(model, at, shift, clicking)));
            }
            drag
        };
        match self.copy_drag_step(ui) {
            Step::Held(drag) => {
                let drag = take(self, drag, false);
                self.copy_drag = Some(drag);
                true
            }
            Step::Done(drag, copy) => {
                if let Place::Space { base: Some(a), to: Some(b), .. } = take(self, drag, true).place {
                    let by = [b.at[0] - a.at[0], b.at[1] - a.at[1], b.at[2] - a.at[2]];
                    let facing = self.as_copy_tool(Some(a), |app| app.facing_now().is_some());
                    self.shift_in_space(by, facing, copy);
                }
                true
            }
            Step::Gone => false,
        }
    }

    /// Copy (`copy`) or move the selection by `by` in the 3D view: up and down too where it works on a plane `facing` it, else
    /// over its level. Whether it was done; by nothing, it isn't.
    pub(crate) fn shift_in_space(&mut self, by: [f64; 3], facing: bool, copy: bool) -> bool {
        let by: Vec<f64> = if facing { by.iter().map(|v| v.round() + 0.0).collect() } else { vec![by[0], by[1]] };
        if by.iter().all(|v| v.abs() <= TOL) {
            return false;
        }
        if copy {
            return self.copy_selection(json!({"by": by}), Copying::Drag);
        }
        self.run("move", json!({"ids": self.selection, "by": by})).is_some()
    }

    /// What `f` finds with the Copy tool in hand, its base point `base`: how a drag takes the 3D view's points.
    pub(crate) fn as_copy_tool<T>(&mut self, base: Option<EditPoint>, f: impl FnOnce(&BimApp) -> T) -> T {
        let tool = Tool::Copy(base.map(|b| P2(b.at[0], b.at[1])));
        let tool = std::mem::replace(&mut self.tool, tool);
        let held = self.orbit.set_base(base.map(|b| b.at), base.and_then(|b| b.plane));
        let found = f(self);
        self.orbit.put_base(held);
        self.tool = tool;
        found
    }
}

/// `q` square to `base`: only along or only up, whichever it is farther.
pub(crate) fn squared(base: P2, q: P2) -> P2 {
    let d = q - base;
    base + if d.0.abs() > d.1.abs() { P2(d.0, 0.0) } else { P2(0.0, d.1) }
}

/// The copies in the reply of a command that copies: its `ids` without those that came `along`.
pub(crate) fn copies_of(made: &Value) -> Vec<Id> {
    let ids = |key: &str| made[key].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<Id>>()).unwrap_or_default();
    let along = ids("along");
    ids("ids").into_iter().filter(|id| !along.contains(id)).collect()
}

/// The Options Bar's Keep host, wherever something is copied: on, each copy stays on what its original is on.
pub(crate) fn keep_host_box(ui: &mut Ui, on: &mut bool) {
    ui.checkbox(on, t(msg!("Keep host")))
        .on_hover_text(t(msg!("Unchecked: the copies go on the current work plane instead of their hosts.")));
}

/// What the status bar says of the `n` locks a copy dropped, if any.
pub(crate) fn dropped_said(n: u64) -> Option<String> {
    (n > 0).then(|| tf("{} lock(s) to what wasn't copied no longer held and were dropped.", &[&n.to_string()]))
}
