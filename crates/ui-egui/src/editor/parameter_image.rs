//! An embedded picture selected in Family Types or project Properties.
use crate::lang::t;
use bimcraft_core::texture::{MAX_BYTES, Picture};
use egui::{ColorImage, ComboBox, TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType};
use std::collections::BTreeMap;
use std::io::Read;

pub(crate) struct Selection {
    pub key: String,
    pub picture: Option<Picture>,
}

impl Selection {
    pub fn value(&self) -> serde_json::Value {
        if self.key.is_empty() { serde_json::Value::Null } else { serde_json::json!(self.key) }
    }
}

fn load(path: &std::path::Path) -> Result<Picture, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Picture::import(path.file_name().and_then(|s| s.to_str()).unwrap_or_default(), &bytes)
}

pub(crate) fn pick(
    ui: &mut Ui,
    owner: impl std::hash::Hash,
    label: &str,
    current: &str,
    project: &BTreeMap<String, Picture>,
    draft: &BTreeMap<String, Picture>,
) -> Option<Result<Selection, String>> {
    let id = ui.make_persistent_id(("family-parameter-image", owner, label));
    let selected = draft.get(current).or_else(|| project.get(current));
    let mut selection = None;
    ui.horizontal(|ui| {
        if let Some(picture) = selected
            && let Some((size, rgb)) = picture.thumbnail()
        {
            let texture_id = egui::Id::new(("parameter-picture-thumbnail", current));
            let handle = ui.ctx().data_mut(|data| data.get_temp::<TextureHandle>(texture_id)).unwrap_or_else(|| {
                let h = ui.ctx().load_texture(current, ColorImage::from_rgb(size, rgb), TextureOptions::LINEAR);
                ui.ctx().data_mut(|data| data.insert_temp(texture_id, h.clone()));
                h
            });
            ui.image((handle.id(), handle.size_vec2() * (30.0 / handle.size_vec2().max_elem().max(1.0))));
        }
        let r =
            ComboBox::from_id_salt(id).selected_text(selected.map_or_else(|| t("(none)"), Picture::name)).width(96.0).show_ui(ui, |ui| {
                if ui.selectable_label(current.is_empty(), t("(none)")).clicked() {
                    selection = Some(Ok(Selection { key: String::new(), picture: None }));
                }
                for (key, picture) in project.iter().chain(draft.iter().filter(|(k, _)| !project.contains_key(*k))) {
                    if ui.selectable_label(key == current, picture.name()).clicked() {
                        selection = Some(Ok(Selection { key: key.clone(), picture: None }));
                    }
                }
                if ui.button(t("Browse…")).clicked() {
                    let ctx = ui.ctx().clone();
                    let filter = t("Pictures").to_string();
                    std::thread::spawn(move || {
                        if let Some(path) = rfd::FileDialog::new().add_filter(filter, &["png", "jpg", "jpeg"]).pick_file() {
                            let result = load(&path);
                            ctx.data_mut(|data| data.insert_temp(id.with("file"), Some(result)));
                            ctx.request_repaint();
                        }
                    });
                }
            });
        r.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, label));
    });
    if let Some(result) = ui.ctx().data_mut(|data| data.remove_temp::<Option<Result<Picture, String>>>(id.with("file"))).flatten() {
        return Some(result.map(|picture| Selection { key: picture.id(), picture: Some(picture) }));
    }
    selection
}
