//! A session-only elevation. Sketch points and the camera are in true face millimetres.
//! A model change invalidates both the vector drawing and its matching snap geometry.

use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

use bimcraft_core::face::{Chart, FaceId};
use bimcraft_core::geom::P2;
use bimcraft_core::graphics::Detail;
use bimcraft_core::model::{Element, Guid, Id, Model};
use bimcraft_core::render::{self, Drawing, View};
use bimcraft_core::unrolled::{self, Unrolled};
use bimcraft_i18n::msg;
use egui::{Align2, Painter, PointerButton, Popup, Pos2, Rect, Sense, Stroke, Ui, Vec2, vec2};

use crate::canvas::{self, PICK, Place, click_modifiers, color, paint};
use crate::footer::menu_button;
use crate::lang::t;
use crate::style::canvas_pal;
use crate::{BimApp, DimMode, Sheet, Status, Tool};

/// Project element ids start at one. This camera never names an element.
pub(super) const CAMERA: Id = 0;
pub(super) const PICK_FACE: &str = msg!("Pick a curved wall side or a round column.");

pub(super) struct Elevation {
    pub(super) spec: Unrolled,
    validated: Weak<Model>,
    chart: Chart,
    pub(super) scale: f64,
    pub(super) detail: Detail,
    pub(super) pending: Vec<P2>,
    dimensions: Vec<Dimension>,
    cache: Option<Arc<Picture>>,
    under: Vec<Id>,
    cycle: usize,
}

struct Picture {
    source: Weak<Model>,
    skip: Option<Id>,
    scale: f64,
    detail: Detail,
    drawing: Drawing,
    facing: unrolled::Facing,
    segments: Arc<[(P2, P2)]>,
    bounds: [P2; 2],
}

impl Elevation {
    /// An existing host can lose its curved side or change shape. Check once per model, even with the tab in the background.
    pub(super) fn available(&mut self, model: &Arc<Model>) -> bool {
        let current = Arc::downgrade(model);
        if !self.validated.ptr_eq(&current) {
            let Some(chart) = self.spec.chart(model) else { return false };
            if self.chart != chart {
                self.dimensions.clear();
                self.pending.clear();
                self.chart = chart;
            }
            self.validated = current;
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn dimension_points(&self) -> Vec<(P2, P2)> {
        self.dimensions.iter().map(|d| (d.a, d.b)).collect()
    }

    fn picture(&mut self, model: &Arc<Model>, skip: Option<Id>) -> Option<Arc<Picture>> {
        if let Some(pic) = &self.cache
            && pic.source.ptr_eq(&Arc::downgrade(model))
            && (pic.skip, pic.detail, pic.scale) == (skip, self.detail, self.scale)
        {
            return Some(Arc::clone(pic));
        }
        if !self.available(model) {
            return None;
        }
        let chart = &self.chart;
        let mut points = chart.outline.iter().flatten().map(|q| unrolled::developed_uv(chart, *q));
        let first = points.next()?;
        let bounds = points.fold([first; 2], |[a, b], p| [P2(a.0.min(p.0), a.1.min(p.1)), P2(b.0.max(p.0), b.1.max(p.1))]);
        let segments = unrolled::snap_segments(model, chart, skip, self.detail).into();
        let drawing = render::unrolled::draw(model, chart, self.scale, self.detail, skip);
        let pic = Arc::new(Picture {
            source: Arc::downgrade(model),
            skip,
            detail: self.detail,
            scale: self.scale,
            drawing,
            facing: unrolled::Facing::of(chart),
            segments,
            bounds,
        });
        self.cache = Some(Arc::clone(&pic));
        Some(pic)
    }
}

impl Picture {
    fn fit(&self, width: u32, height: u32) -> View {
        const HORIZONTAL_MARGIN: f64 = 154.0;
        const VERTICAL_MARGIN: f64 = 108.0;
        let [a, b] = self.bounds;
        let x = (f64::from(width) - HORIZONTAL_MARGIN).max(1.0) / (b.0 - a.0).max(1.0);
        let y = (f64::from(height) - VERTICAL_MARGIN).max(1.0) / (b.1 - a.1).max(1.0);
        View { width, height, scale: x.min(y), ..self.drawing.view }
    }
}

impl BimApp {
    pub(crate) fn unrolled_face(&self) -> Option<(Guid, FaceId)> {
        self.unrolled.as_ref().map(|u| u.spec.face())
    }

    pub(super) fn unrolled_owners(&mut self) -> BTreeSet<Id> {
        self.unrolled
            .as_mut()
            .and_then(|u| u.picture(&self.session.model, None))
            .map(|pic| pic.drawing.owners.iter().flatten().copied().collect())
            .unwrap_or_default()
    }

    pub(super) fn unroll_selection(&mut self) -> bool {
        let m = &self.session.model;
        let [id] = self.selection.as_slice() else { return false };
        let Some((guid, face)) = m.elements.get(id).and_then(crate::survey_face::support) else { return false };
        let Some(host) = m.elements.id(guid) else { return false };
        if Unrolled::new(m, guid, face).is_none() {
            return false;
        }
        self.open_unrolled(host, face);
        true
    }

    pub(crate) fn model_face_click(&mut self, picked: Option<(Id, FaceId)>) {
        if self.tool != Tool::Unroll {
            self.host_face_click(picked);
        } else if let Some((id, face)) = picked {
            self.open_unrolled(id, face);
        } else {
            self.status = Status { text: t(PICK_FACE).into(), error: true, folders: Vec::new() };
        }
    }

    pub(crate) fn open_unrolled(&mut self, host: Id, face: FaceId) {
        let m = &self.session.model;
        let Some((spec, chart)) = Unrolled::with_chart(m, m.guid(host), face) else {
            self.status = Status { text: t(PICK_FACE).into(), error: true, folders: Vec::new() };
            return;
        };
        if self.unrolled_face() != Some(spec.face()) {
            let g = self.graphics_shown();
            let scale = g.scale_n(m.units);
            let detail = if matches!(self.sheet, Sheet::Section(_)) { g.detail } else { Detail::Fine };
            self.unrolled = Some(Elevation {
                spec,
                validated: Arc::downgrade(m),
                chart,
                scale,
                detail,
                pending: Vec::new(),
                dimensions: Vec::new(),
                cache: None,
                under: Vec::new(),
                cycle: 0,
            });
            self.canvas.fit(CAMERA);
        }
        self.selection.clear();
        self.status = Status::default();
        self.set_tool(Tool::Modify);
        self.open_sheet(Sheet::Unrolled);
    }

    pub(crate) fn unrolled_controls(&mut self, ui: &mut Ui) {
        let Some(view) = &mut self.unrolled else { return };
        let units = self.session.model.units;
        let r = menu_button(ui, "Scale", &units.scale(view.scale), "Scale", None);
        Popup::menu(&r).show(|ui| {
            for &n in units.scales() {
                if ui.selectable_label(n == view.scale, units.scale(n)).clicked() {
                    view.scale = n;
                }
            }
        });
        let r = menu_button(ui, "Detail Level", view.detail.name(), "Detail Level", None);
        Popup::menu(&r).show(|ui| {
            for detail in Detail::ALL {
                if ui.selectable_label(detail == view.detail, t(detail.name())).clicked() {
                    view.detail = detail;
                }
            }
        });
        if self.sketch.is_some() {
            return;
        }
        if !view.dimensions.is_empty() && ui.button(t(msg!("Clear Dimensions"))).clicked() {
            view.dimensions.clear();
            view.pending.clear();
        }
        ui.separator();
        for (label, tool) in [
            (msg!("Face Linework"), Tool::FaceLinework),
            (msg!("Survey Area"), Tool::SurveyArea),
            (msg!("Measure"), Tool::Measure(None)),
            (msg!("Aligned"), Tool::Dimension(DimMode::Aligned, Vec::new())),
        ] {
            if ui.selectable_label(std::mem::discriminant(&self.tool) == std::mem::discriminant(&tool), t(label)).clicked() {
                self.set_tool(tool);
            }
        }
    }

    pub(super) fn unrolled_view(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::CLICK | Sense::DRAG);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, color(render::PAPER));
        let m = Arc::clone(&self.session.model);
        let skip = self.sketch.as_ref().and_then(|s| s.of.face_target()).and_then(|(_, _, id)| id);
        let Some(pic) = self.unrolled.as_mut().and_then(|v| v.picture(&m, skip)) else {
            canvas::tag(&painter, rect.center(), Align2::CENTER_CENTER, t("The host face is unavailable."));
            return;
        };
        let Some((view, local)) = self.canvas.navigate(ui, &response, rect, CAMERA, |w, h| pic.fit(w, h)) else { return };
        let d = &pic.drawing;
        let k = (view.scale / d.view.scale) as f32;
        let offset = view.px(d.view.mm((0.0, 0.0)));
        let place = Place { origin: rect.min + vec2(offset.0, offset.1), k, ..Place::at(rect.min) };
        let unproject = |(x, y): (f32, f32)| ((x - offset.0) / k, (y - offset.1) / k);
        let pick = |q| {
            let mut ids = d.pick_all(unproject(q), PICK / k);
            // Start with the stroke over a filled survey area, or the area over the host.
            ids.sort_by_key(|id| match m.elements.get(id) {
                Some(Element::FaceLinework(_)) => 0,
                Some(Element::SurveyArea(_)) => 1,
                _ => 2,
            });
            ids
        };
        let selecting = self.tool == Tool::Modify && self.sketch.is_none() && !self.passive;
        let tab = !self.passive
            && local.is_some()
            && (std::mem::take(&mut self.tab_cycle) | std::mem::take(&mut self.face_cycle) | ui.input(|i| i.key_pressed(egui::Key::Tab)));
        if tab {
            ui.ctx().memory_mut(|m| {
                if let Some(f) = m.focused() {
                    m.surrender_focus(f);
                }
            });
        }
        let under = if let Some(elevation) = self.unrolled.as_mut().filter(|_| !self.passive) {
            let found = local.filter(|_| selecting).map(pick).unwrap_or_default();
            if found != elevation.under {
                (elevation.under, elevation.cycle) = (found, 0);
            }
            if tab && selecting && !elevation.under.is_empty() {
                elevation.cycle = (elevation.cycle + 1) % elevation.under.len();
            }
            elevation.under.get(elevation.cycle).copied()
        } else {
            None
        };
        paint(&painter, place, d, &self.lit_selection(), under, self.thin, &[]);
        if !d.notes.is_empty() {
            let at = rect.left_top() + vec2(12.0, self.canvas.room * 0.5 + 6.0);
            canvas::tag(
                &painter,
                at,
                Align2::LEFT_TOP,
                t("Some face linework is too complex to show in full. Split the drawing or hide layers."),
            );
        }
        let screen = Screen { painter: &painter, rect, view, facing: pic.facing, model: &m };
        if let Some(elevation) = &self.unrolled {
            screen.extents(pic.bounds);
            for dimension in &elevation.dimensions {
                screen.dimension(*dimension);
            }
        }

        if self.tool == Tool::FaceImage
            && !self.passive
            && let Some(elevation) = &self.unrolled
        {
            let (host, face) = elevation.spec.face();
            if let Some(draft) = &self.face_image {
                draft.markers(&m, &painter, |target, uv| {
                    (target.element == host && target.face == face).then(|| screen.pos(unrolled::developed_uv(target, uv)))
                });
            }
            if self.picking_face_image()
                && let Some(at) = self.clicked_at(&response)
            {
                let developed = pic.facing.map(view.mm((at - rect.min).into()));
                let uv = unrolled::stored_uv(&elevation.chart, developed);
                let picked = m.elements.id(host).filter(|_| crate::survey_face::on_face(&elevation.chart, uv)).map(|id| (id, face));
                self.face_image_click(picked, Some(uv));
            }
        }

        let plane = self.unrolled_sketch_plane(rect, 1.0, view, Arc::clone(&pic.segments));
        if !self.sketch3d_grab(ui, &response, plane.clone()) {
            painter.extend(
                self.drag_box(ui, &response, rect, plane.as_ref(), |a, b, crossing| d.in_box(unproject(a), unproject(b), crossing)),
            );
        }
        let dragged = matches!(self.tool, Tool::Modify | Tool::PlaceFaceDxf(_))
            && response.drag_stopped_by(PointerButton::Primary)
            && !self.canvas.quick();
        let click = self.clicked_at(&response).filter(|_| !dragged);
        if let Some(plane) = plane {
            self.sketch3d(ui, &response, &painter, plane, click, None, tab);
        } else if matches!(self.tool, Tool::Measure(_) | Tool::Dimension(..)) && !self.passive {
            let cursor = click.map(|at| (at - rect.min).into()).or(local).map(|pos| pic.facing.map(view.mm(pos)));
            self.unrolled_ruler(&screen, &pic, cursor, click.is_some());
        } else if selecting && let Some(at) = click {
            let found = pick((at - rect.min).into());
            let index = self.unrolled.as_ref().filter(|e| e.under == found).map_or(0, |e| e.cycle);
            let chosen = found.get(index).copied();
            if response.double_clicked()
                && let Some(id) = chosen
                && m.elements.get(id).and_then(crate::survey_face::support).is_some()
            {
                self.edit_face_sketch(id);
            } else {
                let picked = self.group_picks(&m, chosen.as_slice(), true);
                self.pick_up(picked, click_modifiers(ui));
            }
        }
        self.context_menu(&response);
        self.nav_bar(ui, rect, CAMERA);
    }

    fn unrolled_ruler(&mut self, screen: &Screen<'_>, pic: &Picture, cursor: Option<P2>, click: bool) {
        let snaps = self.snaps_now();
        let Some(elevation) = &mut self.unrolled else { return };
        let q = cursor.map(|raw| {
            if let Some((p, kind)) = unrolled::snap(&pic.segments, raw, canvas::SNAP / screen.view.scale, &snaps) {
                let look = canvas::GuideLook::of(screen.painter, true);
                canvas::snap_mark(screen.painter, screen.pos(p), None, kind, canvas::Lock::Free, look, t(kind.name()).into());
                p
            } else {
                raw
            }
        });
        if click {
            self.snap_once = None;
        }
        match &mut self.tool {
            Tool::Measure(start) => {
                if let Some((a, b)) = start.zip(q).or(self.measured) {
                    screen.dimension(Dimension { a, b, at: a, mode: DimMode::Aligned });
                }
                if click && let Some(point) = q {
                    self.measured = start.take().map(|a| (a, point));
                    if self.measured.is_none() {
                        *start = Some(point);
                    }
                }
            }
            Tool::Dimension(mode, _) => {
                let Some(point) = q else { return };
                match *elevation.pending.as_slice() {
                    [a, b] => {
                        let dimension = Dimension { a, b, at: point, mode: *mode };
                        if screen.dimension(dimension) && click {
                            elevation.dimensions.push(dimension);
                            elevation.pending.clear();
                        }
                    }
                    [a] => {
                        // Auto chooses its projection at the third click. Accept any distinct second point.
                        let preview = if *mode == DimMode::Auto { DimMode::Aligned } else { *mode };
                        if screen.dimension(Dimension { a, b: point, at: point, mode: preview }) && click {
                            elevation.pending.push(point);
                        }
                    }
                    _ if click => elevation.pending.push(point),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
struct Dimension {
    a: P2,
    b: P2,
    at: P2,
    mode: DimMode,
}

struct Screen<'a> {
    painter: &'a Painter,
    model: &'a Model,
    rect: Rect,
    view: View,
    facing: unrolled::Facing,
}

impl Screen<'_> {
    fn pos(&self, uv: P2) -> Pos2 {
        let (x, y) = self.view.px(self.facing.map(uv));
        self.rect.min + vec2(x, y)
    }

    fn extents(&self, [lo, hi]: [P2; 2]) {
        let top = P2(lo.0, hi.1);
        let offset = 26.0 / self.view.scale;
        self.dimension(Dimension { a: top, b: hi, at: P2(lo.0, hi.1 + offset), mode: DimMode::Horizontal });
        let left = self.facing.map(lo).0.min(self.facing.map(hi).0);
        let bottom = self.facing.map(P2(left, lo.1));
        let at = self.facing.map(P2(left - offset, lo.1));
        self.dimension(Dimension { a: bottom, b: P2(bottom.0, hi.1), at, mode: DimMode::Vertical });
    }

    /// The number is computed in the face plane before transforming to floating-point screen pixels.
    fn dimension(&self, Dimension { a, b, at, mode }: Dimension) -> bool {
        let mode = if mode == DimMode::Auto {
            if (b.0 - a.0).abs() < 1e-6 || (at.1 - a.1) * (at.1 - b.1) < 0.0 { DimMode::Vertical } else { DimMode::Horizontal }
        } else {
            mode
        };
        let (x, y) = match mode {
            DimMode::Horizontal => (P2(a.0, at.1), P2(b.0, at.1)),
            DimMode::Vertical => (P2(at.0, a.1), P2(at.0, b.1)),
            _ => {
                let len = a.dist(b);
                if len < 1e-6 {
                    return false;
                }
                let n = P2(a.1 - b.1, b.0 - a.0) * len.recip();
                let offset = n * ((at.0 - a.0) * n.0 + (at.1 - a.1) * n.1);
                (a + offset, b + offset)
            }
        };
        let length = unrolled::distance(x, y);
        if length < 1e-6 {
            return false;
        }
        let (p, q) = (self.pos(x), self.pos(y));
        let u = (q - p).normalized();
        let n = Vec2::new(-u.y, u.x);
        let stroke = Stroke::new(1.0, canvas_pal().accent);
        self.painter.line_segment([p, q], stroke);
        for (start, end) in [(self.pos(a), p), (self.pos(b), q)] {
            let away = (end - start).normalized();
            if end.distance(start) > 4.0 {
                self.painter.line_segment([start + away * 3.0, end + away * 4.0], stroke);
            }
            self.painter.line_segment([end - (u - n) * 3.0, end + (u - n) * 3.0], stroke);
        }
        let center = p.lerp(q, 0.5);
        if self.rect.contains(center) {
            canvas::tag(self.painter, center, Align2::CENTER_CENTER, self.model.with_unit(length));
        }
        true
    }
}
