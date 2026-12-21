//! Register a linked photo to a face using matching image pixels and face millimetres.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bimcraft_core::face::{Chart, FaceId};
use bimcraft_core::face_image::{Control, FaceImage, load};
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Guid, Id, MAX_COORD, Model};
use bimcraft_core::survey_area::photo_path;
use bimcraft_core::texture::Picture;
use bimcraft_i18n::msg;
use egui::{Align2, Color32, Context, FontId, Painter, Pos2, Stroke, TextureHandle, Ui, vec2};
use serde_json::json;

use crate::lang::t;
use crate::{BimApp, Sheet, Status, Tool};

pub(crate) const FACE_IMAGE: &str = msg!("Face Image");
pub(crate) const FACE_IMAGES: &str = msg!("Face Images");
pub(crate) const PICK_FACE: &str = msg!("Pick a face for the image.");
const PAIR_POINTS: &str = msg!("Pick a point on the photo, then the matching point on the face.");
const SAVE_FIRST: &str = msg!("Save the project before adding a face image.");
const IN_FOLDER: &str = msg!("Choose a photo in the project folder or a subfolder.");
const CHOOSE_PHOTO: &str = msg!("Choose Photo…");
const UNAVAILABLE: &str = msg!("Photo unavailable");
const HOST_UNAVAILABLE: &str = msg!("The host face is unavailable.");
const STALE: &str = msg!("The project changed while this window was open: Cancel, and open it again.");
const MAX_CONTROLS: usize = 4;

#[cfg(test)]
#[derive(Debug)]
pub(crate) struct ApplyHit {
    pub rect: egui::Rect,
    pub clip: egui::Rect,
    pub layer: egui::LayerId,
    pub enabled: bool,
}

#[derive(Default)]
pub(super) struct Draft {
    target: Option<(Guid, FaceId)>,
    edit: Option<(Guid, FaceImage)>,
    path: String,
    picture: Option<Picture>,
    texture: Option<TextureHandle>,
    chosen_from: Option<PathBuf>,
    controls: Vec<Control>,
    opacity: f64,
    pixel: Option<P2>,
    error: Option<&'static str>,
    identity: Arc<()>,
    #[cfg(test)]
    apply_hit: Option<ApplyHit>,
}

impl Draft {
    #[cfg(test)]
    pub(crate) fn apply_test_state(&self) -> (&[Control], Option<&ApplyHit>) {
        (&self.controls, self.apply_hit.as_ref())
    }

    fn edit(id: Guid, image: &FaceImage) -> Self {
        Self {
            target: Some((image.host, image.face)),
            edit: Some((id, image.clone())),
            path: image.path.clone(),
            picture: image.picture.clone(),
            controls: image.controls.clone(),
            opacity: image.opacity * 100.0,
            ..Self::default()
        }
    }

    fn preview(&mut self, ui: &mut Ui) {
        let Some(picture) = &self.picture else {
            if !self.path.is_empty() {
                ui.colored_label(crate::style::pal().error, t(UNAVAILABLE));
            }
            return;
        };
        let (w, h) = picture.size();
        if w == 0 || h == 0 {
            return;
        }
        let size = vec2(w as f32, h as f32);
        let texture = self.texture.get_or_insert_with(|| {
            let thumb = (size * (640.0 / size.x.max(size.y)).min(1.0)).round().max(vec2(1.0, 1.0));
            let (w, h) = (thumb.x as u32, thumb.y as u32);
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &picture.rgba(w, h));
            ui.ctx().load_texture("face-image-preview", image, egui::TextureOptions::LINEAR)
        });
        let shown = size * (ui.available_width() / size.x).min(210.0 / size.y);
        let pair = self.target.is_some() && self.controls.len() < MAX_CONTROLS;
        let sense = if pair { egui::Sense::click() } else { egui::Sense::hover() };
        let preview = ui.add(egui::Image::new((texture.id(), shown)).fit_to_exact_size(shown).sense(sense).alt_text(t("Image")));
        let rect = preview.rect;
        if pair
            && preview.clicked()
            && let Some(at) = preview.interact_pointer_pos()
        {
            self.pixel = Some(P2(
                f64::from(((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0)) * w as f64,
                f64::from(((at.y - rect.top()) / rect.height()).clamp(0.0, 1.0)) * h as f64,
            ));
            self.error = None;
        }
        let painter = ui.painter_at(rect);
        for (i, p) in self.controls.iter().map(|c| c.pixel).chain(self.pixel).enumerate() {
            let at = rect.min + vec2(rect.width() * (p.0 / w as f64) as f32, rect.height() * (p.1 / h as f64) as f32);
            marker(&painter, at, i + 1);
        }
    }

    pub(crate) fn markers(&self, model: &Model, painter: &Painter, project: impl Fn(&Chart, P2) -> Option<Pos2>) {
        if self.controls.is_empty() {
            return;
        }
        let Some(chart) = self.target.and_then(|(host, face)| model.face_chart(host, face)) else { return };
        for (i, c) in self.controls.iter().enumerate() {
            if let Some(at) = project(&chart, c.uv).filter(|p| p.is_finite() && painter.clip_rect().contains(*p)) {
                marker(painter, at, i + 1);
            }
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        egui::Grid::new("face-image-controls").show(ui, |ui| {
            let names =
                [msg!("Image X (px)"), msg!("Image Y (px)"), msg!("Face U (mm)"), msg!("Face V (mm)")].map(|label| ui.label(t(label)).id);
            ui.end_row();
            let mut remove = None;
            for (i, point) in self.controls.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    let fields = [&mut point.pixel.0, &mut point.pixel.1, &mut point.uv.0, &mut point.uv.1];
                    for (n, (value, label)) in fields.into_iter().zip(names).enumerate() {
                        let range = if n < 2 { 0.0..=MAX_COORD } else { -MAX_COORD..=MAX_COORD };
                        ui.add(egui::DragValue::new(value).speed(1.0).max_decimals(3).range(range)).labelled_by(label);
                    }
                    if ui.small_button(t("Remove Point")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                });
            }
            if let Some(i) = remove {
                self.controls.remove(i);
                self.error = None;
            }
        });
        if ui.add_enabled(self.controls.len() < MAX_CONTROLS, egui::Button::new(t("Add Point"))).clicked() {
            self.pixel = None;
            self.controls.push(Control { pixel: P2::default(), uv: P2::default() });
            self.error = None;
        }
    }
}

fn marker(painter: &Painter, at: Pos2, number: usize) {
    painter.circle(at, 7.0, Color32::BLACK, Stroke::new(1.0, Color32::WHITE));
    painter.text(at, Align2::CENTER_CENTER, number.to_string(), FontId::proportional(10.0), Color32::WHITE);
}

fn project_folder(path: &Path) -> &Path {
    path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."))
}

fn linked_photo(project: &Path, path: &Path) -> Result<(String, Picture), &'static str> {
    let folder = project_folder(project).canonicalize().map_err(|_| UNAVAILABLE)?;
    let path = path.canonicalize().map_err(|_| UNAVAILABLE)?;
    let relative = path.strip_prefix(folder).map_err(|_| IN_FOLDER)?;
    let parts =
        relative.iter().map(|part| part.to_str().filter(|part| !part.contains('\\'))).collect::<Option<Vec<_>>>().ok_or(IN_FOLDER)?;
    let link = parts.join("/");
    if !photo_path(&link) {
        return Err(IN_FOLDER);
    }
    let picture = load(project, &link).map_err(|_| UNAVAILABLE)?;
    Ok((link, picture))
}

/// Translate command or model-validation diagnostics at the UI boundary.
fn command_message(error: &str) -> &'static str {
    let detail = error.split_once(": ").map_or(error, |(_, detail)| detail);
    for (prefix, label) in [
        ("reference ", PAIR_POINTS),
        ("the perspective mapping ", PAIR_POINTS),
        ("a face image needs two to four reference pairs", PAIR_POINTS),
        ("`controls`:", PAIR_POINTS),
        ("cannot read photo ", UNAVAILABLE),
        ("the photo must be ", UNAVAILABLE),
        ("the photo changed ", UNAVAILABLE),
        ("it needs about ", UNAVAILABLE),
        ("it took more than ", UNAVAILABLE),
        ("the photo needs a relative path ", IN_FOLDER),
        ("`path` must be a relative path ", IN_FOLDER),
        ("save the project before adding a face image", SAVE_FIRST),
        ("the host has no such face", HOST_UNAVAILABLE),
        ("its host ", HOST_UNAVAILABLE),
    ] {
        if detail.starts_with(prefix) {
            return label;
        }
    }
    msg!("Error")
}

fn host_name(model: &Model, host: Guid, face: FaceId) -> String {
    model.elements.id(host).map_or_else(|| face.name(), |id| format!("#{id} · {}", face.name()))
}

impl BimApp {
    pub(crate) fn begin_face_image(&mut self) {
        if self.session.path.is_none() {
            self.status = Status { text: t(SAVE_FIRST).into(), error: true, folders: Vec::new() };
            return;
        }
        self.set_tool(Tool::FaceImage);
        self.face_image = Some(Draft { opacity: 50.0, ..Draft::default() });
        self.face_images_open = false;
    }

    fn edit_face_image(&mut self, id: Id) {
        let model = &self.session.model;
        let Some(Element::FaceImage(image)) = model.elements.get(id) else { return };
        let draft = Draft::edit(model.guid(id), image);
        let keep_unrolled = self.unrolled_face() == draft.target;
        if self.sheet == Sheet::Unrolled && !keep_unrolled {
            self.open_sheet(Sheet::View3D);
        }
        self.set_tool(Tool::FaceImage);
        self.face_image = Some(draft);
        self.face_images_open = false;
    }

    pub(crate) fn face_image_properties(&mut self, ui: &mut Ui, model: &Model, id: Id, image: &FaceImage) {
        ui.label(&image.path);
        ui.label(host_name(model, image.host, image.face));
        if image.picture.is_none() {
            ui.colored_label(crate::style::pal().error, t(UNAVAILABLE));
        }
        ui.horizontal(|ui| {
            if ui.button(t("Edit")).clicked() {
                self.edit_face_image(id);
            }
            if ui.button(t("Delete")).clicked() {
                self.delete_elements(vec![id]);
            }
        });
    }

    pub(crate) fn open_face_images(&mut self) {
        if self.tool == Tool::FaceImage {
            self.set_tool(Tool::Modify);
        }
        self.face_images_open = true;
    }

    pub(crate) fn face_image_prompt(&self) -> &'static str {
        match self.face_image.as_ref() {
            Some(draft) if draft.path.is_empty() => CHOOSE_PHOTO,
            Some(draft) if draft.target.is_none() => PICK_FACE,
            _ => PAIR_POINTS,
        }
    }

    pub(crate) fn picking_face_image(&self) -> bool {
        !self.passive
            && self.tool == Tool::FaceImage
            && self.face_image.as_ref().is_some_and(|d| !d.path.is_empty() && (d.target.is_none() || d.pixel.is_some()))
    }

    pub(crate) fn face_image_click(&mut self, picked: Option<(Id, FaceId)>, uv: Option<P2>) {
        let Some(draft) = &mut self.face_image else { return };
        let picked = picked.map(|(id, face)| (self.session.model.guid(id), face));
        if draft.target.is_none() {
            draft.target = picked;
            draft.error = picked.is_none().then_some(PICK_FACE);
        } else if let Some(pixel) = draft.pixel {
            if let Some(uv) = uv.filter(|_| picked == draft.target && draft.controls.len() < MAX_CONTROLS) {
                draft.controls.push(Control { pixel, uv });
                draft.pixel = None;
                draft.error = None;
            } else {
                draft.error = Some(PAIR_POINTS);
            }
        }
    }

    fn choose_face_photo(&mut self, ctx: &Context) {
        let Some(draft) = &mut self.face_image else { return };
        let Some(project) = self.session.path.clone() else {
            draft.error = Some(SAVE_FIRST);
            return;
        };
        let identity = Arc::downgrade(&draft.identity);
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(t(CHOOSE_PHOTO))
            .set_directory(project_folder(&project))
            .add_filter(t("Images (PNG, JPEG)"), &["png", "jpg", "jpeg"]);
        self.ask_file(ctx, dialog, false, move |app, path: PathBuf| {
            if app.session.path.as_ref() != Some(&project) {
                return;
            }
            if let Some(draft) = app.face_image.as_mut().filter(|d| identity.ptr_eq(&Arc::downgrade(&d.identity))) {
                match linked_photo(&project, &path) {
                    Ok((link, picture)) => {
                        draft.path = link;
                        draft.picture = Some(picture);
                        draft.chosen_from = Some(project);
                        draft.texture = None;
                        draft.pixel = None;
                        draft.error = None;
                    }
                    Err(error) => draft.error = Some(error),
                }
            }
        });
    }

    pub(super) fn cancel_face_image(&mut self) {
        if let Some(draft) = &mut self.face_image
            && draft.pixel.take().is_some()
        {
            draft.error = None;
        } else {
            self.set_tool(Tool::Modify);
        }
    }

    fn apply_face_image(&mut self) {
        let Some(draft) = &mut self.face_image else { return };
        let Some((host, face)) = draft.target else { return };
        let model = &self.session.model;
        let mut params = json!({"controls": draft.controls, "opacity": draft.opacity / 100.0});
        if let Some((guid, original)) = &draft.edit {
            let id = model.elements.id(*guid);
            let current = id.and_then(|id| model.elements.get(id));
            if !matches!(current, Some(Element::FaceImage(image)) if image == original) {
                draft.error = Some(STALE);
                return;
            }
            params["id"] = json!(id);
        } else {
            params["host"] = json!(host);
            params["face"] = json!(face);
        }
        if let Some(project) = &draft.chosen_from {
            if self.session.path.as_ref() != Some(project) {
                draft.error = Some(STALE);
                return;
            }
            params["path"] = json!(draft.path);
        }
        match self.exec("face_image", &params) {
            Ok(out) => {
                self.set_tool(Tool::Modify);
                self.selection = out["id"].as_u64().into_iter().collect();
                self.status = Status::default();
                if out["conflict"].is_string() {
                    let label = if self.session.model.face_chart(host, face).is_none() { HOST_UNAVAILABLE } else { UNAVAILABLE };
                    self.status = Status { text: t(label).into(), error: true, folders: Vec::new() };
                }
            }
            Err(error) if self.group_conflict.is_some() && bimcraft_core::groups::is_conflict(&error) => {}
            Err(error) => {
                let label = command_message(&error);
                self.status = Status { text: t(label).into(), error: true, folders: Vec::new() };
                if let Some(draft) = &mut self.face_image {
                    draft.error = Some(label);
                }
            }
        }
    }

    pub(super) fn face_image_window(&mut self, ctx: &Context) {
        if self.face_images_open && !self.family_doc() {
            self.face_images_window(ctx);
        }
        if self.tool != Tool::FaceImage {
            self.face_image = None;
            return;
        }
        let Some(draft) = &mut self.face_image else { return };
        let mut open = true;
        let mut choose = false;
        let mut apply = false;
        let mut cancel = false;
        let room = ctx.content_rect();
        let width = (room.width() - 24.0).clamp(160.0, 460.0);
        let model = &self.session.model;
        egui::Window::new(t(FACE_IMAGE))
            .id(egui::Id::unique("face-image-registration"))
            .order(egui::Order::Foreground)
            .default_pos(egui::pos2(room.right() - width - 18.0, room.top() + 180.0))
            .default_width(width)
            .default_height((room.height() - 210.0).clamp(210.0, 520.0))
            .max_height((room.height() - 60.0).max(210.0))
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                // Keep Apply and Cancel available even when the preview and four pairs need scrolling.
                let footer = ui.spacing().interact_size.y + 2.0 * ui.spacing().item_spacing.y + 1.0;
                let height = (ui.available_height() - footer).max(0.0);
                egui::ScrollArea::both().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        choose = ui.button(t(CHOOSE_PHOTO)).clicked();
                        ui.label(&draft.path);
                    });
                    if let Some((host, face)) = draft.target {
                        ui.label(host_name(model, host, face));
                        ui.label(t(PAIR_POINTS));
                    } else if !draft.path.is_empty() {
                        ui.label(t(PICK_FACE));
                    }
                    draft.preview(ui);
                    if draft.target.is_some() {
                        ui.heading(t("Reference Points"));
                        draft.controls(ui);
                        let label = ui.label(t("Opacity (%)"));
                        ui.add(egui::Slider::new(&mut draft.opacity, 0.0..=100.0)).labelled_by(label.id);
                    }
                    if let Some(error) = draft.error {
                        ui.colored_label(crate::style::pal().error, t(error));
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let ready = !draft.path.is_empty() && draft.target.is_some() && draft.pixel.is_none() && draft.controls.len() >= 2;
                    let button = ui.add_enabled(ready, egui::Button::new(t("Apply")));
                    apply = button.clicked();
                    #[cfg(test)]
                    {
                        draft.apply_hit =
                            Some(ApplyHit { rect: button.rect, clip: ui.clip_rect(), layer: button.layer_id, enabled: button.enabled() });
                    }
                    cancel = ui.button(t("Cancel")).clicked();
                });
            });
        if cancel || !open {
            self.set_tool(Tool::Modify);
            self.status = Status::default();
        } else if choose {
            self.choose_face_photo(ctx);
        } else if apply {
            self.apply_face_image();
        }
    }

    fn face_images_window(&mut self, ctx: &Context) {
        let mut edit = None;
        let mut remove = None;
        let model = &self.session.model;
        egui::Window::new(t(FACE_IMAGES))
            .id(egui::Id::unique("face-image-list"))
            .order(egui::Order::Foreground)
            .default_width(430.0)
            .vscroll(true)
            .open(&mut self.face_images_open)
            .show(ctx, |ui| {
                let mut found = false;
                for (id, element) in model.elements.iter() {
                    let Element::FaceImage(image) = element else { continue };
                    found = true;
                    ui.push_id(*id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("#{id}  {}", image.path));
                            ui.label(host_name(model, image.host, image.face));
                            if image.picture.is_none() {
                                ui.colored_label(crate::style::pal().error, t(UNAVAILABLE));
                            }
                            if ui.button(t("Edit")).clicked() {
                                edit = Some(*id);
                            }
                            if ui.button(t("Delete")).clicked() {
                                remove = Some(*id);
                            }
                        });
                    });
                }
                if !found {
                    ui.label(t("None"));
                }
            });
        if let Some(id) = edit {
            self.edit_face_image(id);
        } else if let Some(id) = remove {
            self.delete_elements(vec![id]);
        }
    }
}
