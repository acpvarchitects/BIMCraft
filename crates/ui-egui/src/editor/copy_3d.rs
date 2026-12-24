//! Ctrl and a drag in a family's {3D}, from a form, a nested instance or a connector the picture shows: the selection copied (that
//! element added to it), as in a plan or an elevation (`drag_move.rs`), along the view's work plane, where the Modify tools'
//! clicks land there (FE-24). Without Ctrl a drag there is the view's or a handle's, as before; Ctrl let go before the button moves
//! the selection instead. The points snap to what crossed the work plane when the drag began, never to the copies.
use super::modify::{PICK_REACH, Space, Traces};
use super::select_box::{How, Picked, still};
use super::*;
use bimcraft_core::family::Frame;
use bimcraft_core::family::views::Which;
use bimcraft_core::geom::P2;
use bimcraft_core::render::View;
use bimcraft_core::view3d::Camera;
use egui::{Pos2, Rect};

/// The work plane a drag in {3D} goes along, what crossed it as the drag began, and where on screen the button went down.
#[derive(Clone)]
pub(super) struct OnPlane {
    frame: Frame,
    traces: Traces,
    press: Pos2,
}

/// The point of work plane `frame`, in its axes, under pixel `px` of camera `cam`'s picture, or why there is none: within two
/// degrees of edge on, one would land far off along it.
pub(super) fn on_plane(cam: &Camera, frame: &Frame, px: (f64, f64)) -> Result<P2, &'static str> {
    let facing = {
        let (a, e) = (cam.azimuth.to_radians(), cam.elevation.to_radians());
        let back = [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()];
        (back[0] * frame.z[0] + back[1] * frame.z[1] + back[2] * frame.z[2]).abs()
    };
    if cam.lens.is_none() && facing < 2.0_f64.to_radians().sin() {
        return Err(msg!("The work plane is seen edge on from here: turn the view, or set another work plane."));
    }
    let Some(q) = cam.on(px, frame.origin, frame.z) else {
        // In perspective, over the plane's horizon: the plane isn't there.
        return Err(match cam.lens {
            Some(_) => msg!("The work plane doesn't reach there: click where the plane shows."),
            None => msg!("The work plane is seen edge on from here: turn the view, or set another work plane."),
        });
    };
    if !q.iter().all(|v| v.is_finite() && v.abs() <= bimcraft_core::model::MAX_COORD) {
        return Err(msg!("That point of the work plane is too far off: click nearer the family, or turn the view."));
    }
    Ok(Space::on_plane(frame).coords(q).0)
}

/// The view a move is read through in a plan: none in {3D}, whose camera reads it.
const NO_VIEW: View = View { scale: 1.0, cx: 0.0, cy: 0.0, width: 1, height: 1, angle: 0.0 };

impl FamilyEditor {
    /// The point of `on`'s plane under `p`, snapped to what crossed it as the drag began, `cam`'s picture filling `pane`; from
    /// `from`, square to it with Shift.
    fn plane_point(&self, on: &OnPlane, (cam, pane): (&Camera, Rect), p: Pos2, from: Option<P2>, shift: bool) -> Result<P2, &'static str> {
        let (kx, ky) = (f64::from(cam.width) / f64::from(pane.width()), f64::from(cam.height) / f64::from(pane.height()));
        let at = |p: Pos2| on_plane(cam, &on.frame, (f64::from(p.x - pane.min.x) * kx, f64::from(p.y - pane.min.y) * ky));
        let q = at(p)?;
        if let Some(from) = from.filter(|_| shift) {
            return Ok(from + super::drag_move::delta(from, q, true));
        }
        let reach = at(p + egui::vec2(PICK_REACH, 0.0)).map(|r| r.dist(q)).ok().filter(|r| r.is_finite()).unwrap_or(0.0);
        Ok(bimcraft_core::snap::on_traces(q, &on.traces, reach, &self.snaps))
    }

    /// A Ctrl+drag begun at `press` on `hit`: it is added to the selection, which the drag takes. Why it can't, if so: then
    /// nothing changes.
    pub(super) fn begin_copy_3d(&mut self, hit: Picked, (cam, pane): (&Camera, Rect), press: Pos2, pass: u64) -> Result<(), String> {
        let on = OnPlane { frame: self.work_frame_3d()?, traces: self.traces_3d(), press };
        let base = self.plane_point(&on, (cam, pane), press, None, false).map_err(|e| t(e).to_string())?;
        if !self.selection.contains(hit) {
            self.selection.apply(&[hit], How::Add);
        }
        let shown = self.taken_in_3d();
        let mut drag = self.move_drag((base, NO_VIEW, Which::Plan, pass), &shown, true, None);
        drag.on = Some(on);
        self.views.moving = Some(drag);
        self.views.still = true;
        Ok(())
    }

    /// One frame of a drag of the selection in {3D}, the pointer at `now`, `down` while the button is: the copies where it is with
    /// `copy` (Ctrl held), else the selection itself; let go, it stays as it is. Within a click's few points of the press it
    /// does nothing yet.
    pub(super) fn drag_copy_3d(
        &mut self,
        at: (&Camera, Rect),
        now: Option<Pos2>,
        copy: bool,
        shift: bool,
        down: bool,
    ) -> Result<(), String> {
        let Some((base, on)) = self.views.moving.as_ref().and_then(|d| Some((d.base, d.on.clone()?))) else { return Ok(()) };
        let mut done = Ok(());
        if let Some(p) = now {
            if !still(on.press, p) {
                self.views.still = false;
            }
            if !self.views.still {
                done = match self.plane_point(&on, at, p, Some(base), shift) {
                    Ok(q) => self.drag_move_to(Space::on_plane(&on.frame).vector(q - base), copy),
                    Err(e) => Err(t(e).to_string()),
                };
            }
        }
        if !down {
            done = done.and(self.settle_drag(copy));
            self.views.moving = None;
        }
        done
    }
}
