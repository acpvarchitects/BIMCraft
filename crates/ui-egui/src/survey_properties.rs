//! Properties for an area or drawn item on a surveyed face.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Weak};

use bimcraft_core::decay::Decay;
use bimcraft_core::model::{Element, Guid, Id, Model};
use bimcraft_core::survey_area::parts::{self, Breakdown};
use bimcraft_core::survey_area::{MAX_NOTE, MAX_PHOTOS, SEVERITY, SurveyArea, SurveyKind, photo_path};
use egui::{Button, ComboBox, Context, Ui};
use serde_json::{Map, Value, json};

use crate::lang::{t, tf};
use crate::properties::{grid, link};
use crate::{BimApp, Status};

struct PartCoverage {
    breakdown: Breakdown,
    cut_reasons: Vec<Option<String>>,
}

struct SurveyPartCache {
    model: Weak<Model>,
    area: Id,
    coverage: Option<Result<PartCoverage, String>>,
}

fn part_quantity((value, unit): (f64, &str), precision: usize) -> String {
    let step = 10_f64.powi(-(precision as i32));
    if value > 0.0 && value < step { format!("<{step:.precision$} {unit}") } else { format!("{value:.precision$} {unit}") }
}

impl BimApp {
    pub(crate) fn survey_properties(&mut self, ui: &mut Ui, model: &Model, id: Id, area: &SurveyArea) {
        let mut fields = Map::new();
        let mut depth_parse_failed = false;
        let mut depth_pending = false;
        let element = model.guid(id);
        let (edit, delete) = ui.horizontal_wrapped(|ui| (ui.button(t("Edit Boundary")).clicked(), ui.button(t("Delete")).clicked())).inner;
        grid(ui, ("survey-properties", element), |ui| {
            if let SurveyKind::Crack(crack) = &area.kind {
                ui.label(t("Kind"));
                ui.label(t("Crack"));
                ui.end_row();
                let mut changes = Map::new();
                for (key, label, value, hint) in [
                    ("width_mm", t("Crack Width"), crack.width_mm.map(|mm| mm.to_string()), "mm"),
                    ("direction", t("Crack Direction"), crack.direction.clone(), ""),
                    ("evolution", t("Crack Evolution"), crack.evolution.clone(), ""),
                    ("observed_on", t("Observed On"), crack.observed_on.clone(), "YYYY-MM-DD"),
                ] {
                    let label = ui.label(label);
                    if let Some(typed) = self.field(ui, id, key, value.unwrap_or_default(), label.id, hint) {
                        let typed = typed.trim();
                        let v = if typed.is_empty() {
                            Value::Null
                        } else if key == "width_mm" {
                            typed.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite()).map_or_else(|| json!(typed), |v| json!(v))
                        } else {
                            json!(typed)
                        };
                        changes.insert(key.into(), v);
                    }
                    ui.end_row();
                }
                if !changes.is_empty() {
                    fields.insert("crack".into(), Value::Object(changes));
                }
            } else {
                self.survey_item_kind(ui, id, element, &area.kind, &mut fields);
            }
            self.survey_condition(ui, id, element, area.condition.as_ref(), &mut fields);

            let label = ui.label(t("Severity"));
            let severity = area.severity.map_or_else(|| t("None").to_string(), |n| n.to_string());
            ComboBox::from_id_salt(("survey-severity", element))
                .selected_text(severity)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    if ui.selectable_label(area.severity.is_none(), t("None")).clicked() && area.severity.is_some() {
                        fields.insert("severity".into(), Value::Null);
                    }
                    for n in SEVERITY {
                        if ui.selectable_label(area.severity == Some(n), n.to_string()).clicked() && area.severity != Some(n) {
                            fields.insert("severity".into(), json!(n));
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();

            let label = ui.label(t("Survey"));
            ComboBox::from_id_salt(("survey-campaign", element))
                .selected_text(area.survey.as_deref().unwrap_or(t("None")))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    if ui.selectable_label(area.survey.is_none(), t("None")).clicked() && area.survey.is_some() {
                        fields.insert("survey".into(), Value::Null);
                    }
                    for name in model.surveys.keys() {
                        let current = area.survey.as_ref() == Some(name);
                        if ui.selectable_label(current, name).clicked() && !current {
                            fields.insert("survey".into(), json!(name));
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();

            if !matches!(area.kind, SurveyKind::Crack(_)) {
                let label = ui.label(t("Depth"));
                let depth = area.depth.map_or_else(String::new, |d| model.field(d));
                let key = "survey-depth";
                if let Some(typed) = self.field(ui, id, key, depth.clone(), label.id, t("None")) {
                    if typed.trim().is_empty() {
                        fields.insert("depth".into(), Value::Null);
                    } else if let Some(depth) = model.units.parse(&typed) {
                        fields.insert("depth".into(), json!(depth));
                    } else {
                        depth_parse_failed = true;
                    }
                } else {
                    // The shared field editor retains its draft while it has focus.
                    let draft = ui.make_persistent_id(("field", id, key));
                    depth_pending = ui.data(|data| data.get_temp::<String>(draft)).is_some_and(|typed| typed != depth);
                }
                ui.end_row();
            }
            for (key, label, value) in
                [("description", t("Description"), &area.description), ("intervention", t("Intervention"), &area.intervention)]
            {
                let label = ui.label(label);
                if let Some(typed) = self.note_field(ui, id, key, value.clone(), label.id, MAX_NOTE) {
                    fields.insert(key.into(), json!(typed.replace('\r', "")));
                }
                ui.end_row();
            }
        });

        if let Some(photos) = self.survey_photos(ui, model, element, &area.photos) {
            fields.insert("photos".into(), json!(photos));
        }
        let edit_rejected = !fields.is_empty() && {
            fields.insert("id".into(), json!(id));
            self.run("survey_area", Value::Object(fields)).is_none()
        };
        if depth_parse_failed {
            self.status = Status { text: t("Enter a length in the project's units.").into(), error: true, folders: Vec::new() };
        }
        if edit {
            self.edit_face_sketch(id);
        } else if delete {
            self.delete_elements(vec![id]);
        }
        // Focus may move away on the press or the release. Hold the rejection through the release frame.
        let rejected_at = ui.make_persistent_id(("survey-edit-rejected", element));
        let frame = ui.ctx().cumulative_frame_nr();
        let until = frame.saturating_add(u64::from(ui.input(|input| input.pointer.primary_down())));
        let cut_blocked = ui.data_mut(|data| {
            let blocked = edit_rejected || depth_parse_failed || data.get_temp::<u64>(rejected_at).is_some_and(|until| until >= frame);
            if blocked {
                data.insert_temp(rejected_at, until);
            }
            blocked
        });
        let model = Arc::clone(&self.session.model);
        if let Some(Element::SurveyArea(area)) = model.elements.get(id) {
            self.survey_quantities(ui, &model, id, area);
            if let Some(part) = self.survey_part_breakdown(ui, &model, id, area)
                && !cut_blocked
            {
                if depth_pending {
                    self.status =
                        Status { text: t("Finish editing Depth before cutting a Part.").into(), error: true, folders: Vec::new() };
                } else {
                    self.run("cut_survey_part", json!({"id": id, "part": part}));
                }
            }
        }
    }

    fn survey_item_kind(&mut self, ui: &mut Ui, id: Id, element: Guid, kind: &SurveyKind, fields: &mut Map<String, Value>) {
        let draft = ui.make_persistent_id(("survey-new-item", element));
        let is_item = matches!(kind, SurveyKind::Item(_));
        let adding = !is_item && ui.data(|d| d.get_temp(draft).unwrap_or(false));
        let mut show_item = is_item || adding;
        let label = ui.label(t("Kind"));
        ComboBox::from_id_salt(("survey-kind", element))
            .selected_text(if show_item { t("Drawn Item") } else { t("Survey Area") })
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                if ui.selectable_label(!show_item, t("Survey Area")).clicked() {
                    show_item = false;
                    if is_item {
                        fields.insert("item".into(), Value::Null);
                    }
                }
                if ui.selectable_label(show_item, t("Drawn Item")).clicked() {
                    show_item = true;
                }
            })
            .response
            .labelled_by(label.id);
        ui.end_row();

        let mut pending = show_item && !is_item;
        if show_item {
            let category = match kind {
                SurveyKind::Area | SurveyKind::Crack(_) => String::new(),
                SurveyKind::Item(category) => category.clone(),
            };
            let label = ui.label(t("Item Category"));
            if let Some(typed) = self.field(ui, id, "survey-item", category, label.id, "") {
                let typed = typed.trim();
                fields.insert("item".into(), if typed.is_empty() { Value::Null } else { json!(typed) });
                pending = false;
            }
            ui.end_row();
        }
        ui.data_mut(|d| d.insert_temp(draft, pending));
    }

    fn survey_condition(&mut self, ui: &mut Ui, id: Id, element: Guid, condition: Option<&Decay>, fields: &mut Map<String, Value>) {
        let draft = ui.make_persistent_id(("survey-custom-condition", element));
        let is_custom = matches!(condition, Some(Decay::Custom(_)));
        let adding = !is_custom && ui.data(|d| d.get_temp(draft).unwrap_or(false));
        let mut show_custom = is_custom || adding;
        let label = ui.label(t("Condition"));
        let text = if show_custom { t("Custom") } else { condition.map_or(t("None"), Decay::label) };
        ComboBox::from_id_salt(("survey-condition", element))
            .selected_text(text)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                if ui.selectable_label(!show_custom && condition.is_none(), t("None")).clicked() {
                    show_custom = false;
                    if condition.is_some() {
                        fields.insert("condition".into(), Value::Null);
                    }
                }
                for decay in Decay::NAMED {
                    if ui.selectable_label(!show_custom && condition == Some(&decay), decay.label()).clicked() {
                        show_custom = false;
                        if condition != Some(&decay) {
                            fields.insert("condition".into(), json!(decay));
                        }
                    }
                }
                if ui.selectable_label(show_custom, t("Custom")).clicked() {
                    show_custom = true;
                }
            })
            .response
            .labelled_by(label.id);
        ui.end_row();

        let mut pending = show_custom && !is_custom;
        if show_custom {
            let text = match condition {
                Some(Decay::Custom(text)) => text.clone(),
                _ => String::new(),
            };
            let label = ui.label(t("Custom Condition"));
            if let Some(typed) = self.field(ui, id, "survey-custom-condition", text, label.id, "") {
                let typed = typed.trim();
                fields.insert("condition".into(), if typed.is_empty() { Value::Null } else { json!({"custom": typed}) });
                pending = false;
            }
            ui.end_row();
        }
        ui.data_mut(|d| d.insert_temp(draft, pending));
    }

    fn survey_quantities(&mut self, ui: &mut Ui, model: &Model, id: Id, area: &SurveyArea) {
        let Some(values) = self.elements_json(model, &[id]).into_iter().next() else { return };
        ui.separator();
        grid(ui, ("survey-quantities", model.guid(id)), |ui| {
            ui.label(t("Host"));
            if let Some(host) = model.elements.id(area.host) {
                if link(ui, model, host) {
                    self.selection = vec![host];
                }
            } else {
                ui.label(t("None"));
            }
            ui.end_row();
            ui.label(t("Face"));
            ui.label(area.face.name());
            ui.end_row();
            if matches!(area.kind, SurveyKind::Crack(_)) {
                ui.label(t("Crack Length"));
                ui.label(values["length_m"].as_f64().map_or_else(|| "—".into(), |m| format!("{m} m")));
                ui.end_row();
                return;
            }
            for (key, label) in [("area", t("Gross Area")), ("cut", t("Openings Area")), ("net_area", t("Net Area"))] {
                if let Some(mm2) = values[key].as_f64() {
                    let (value, unit) = model.units.area(mm2);
                    ui.label(label);
                    ui.label(format!("{value:.2} {unit}"));
                    ui.end_row();
                }
            }
            if let Some(length) = values["perimeter"].as_f64() {
                ui.label(t("Perimeter"));
                ui.label(model.with_unit(length));
                ui.end_row();
            }
            if let Some(mm3) = values["volume"].as_f64() {
                let (value, unit) = model.units.volume(mm3);
                ui.label(t("Volume"));
                ui.label(format!("{value:.3} {unit}"));
                ui.end_row();
            }
        });
        if let Some(conflict) = values["conflict"].as_str() {
            ui.colored_label(crate::style::pal().error, conflict);
        }
    }

    fn survey_part_breakdown(&mut self, ui: &mut Ui, model: &Arc<Model>, id: Id, area: &SurveyArea) -> Option<Id> {
        if !area.kind.is_area() {
            return None;
        }
        let cache_id = ui.make_persistent_id("survey-part-breakdown");
        let previous = ui.data(|data| data.get_temp::<Arc<SurveyPartCache>>(cache_id));
        let cached = match previous {
            Some(cached) if cached.area == id && std::ptr::eq(cached.model.as_ptr(), Arc::as_ptr(model)) => cached,
            _ => {
                let coverage = (!model.parts_of(area.host).is_empty()).then(|| {
                    let breakdown = parts::measure(model, area)?;
                    let cut_reasons = breakdown.shares.iter().map(|share| parts::cut_reason(model, area, &breakdown, share.part)).collect();
                    Ok(PartCoverage { breakdown, cut_reasons })
                });
                let cached = Arc::new(SurveyPartCache { model: Arc::downgrade(model), area: id, coverage });
                ui.data_mut(|data| data.insert_temp(cache_id, Arc::clone(&cached)));
                cached
            }
        };
        let coverage = cached.coverage.as_ref()?;
        ui.separator();
        ui.strong(t("Part Breakdown"));
        let coverage = match coverage {
            Ok(coverage) => coverage,
            Err(reason) => {
                ui.label(t("Part breakdown is unavailable for this survey area."));
                ui.weak(t(reason));
                return None;
            }
        };
        let mut cut_part = None;
        for (share, reason) in coverage.breakdown.shares.iter().zip(&coverage.cut_reasons) {
            ui.push_id(share.part, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if link(ui, model, share.part) {
                        self.selection = vec![share.part];
                    }
                    ui.label(part_quantity(model.units.area(share.area_mm2), 2));
                    let button = ui.add_enabled(reason.is_none(), Button::new(t("Cut Part")).small());
                    let button = if let Some(reason) = reason {
                        button.on_disabled_hover_text(t(reason))
                    } else if area.depth.is_some() {
                        button.on_hover_text(t("Separate a piece to the survey depth."))
                    } else {
                        button.on_hover_text(t("Separate a piece through the full Part thickness."))
                    };
                    if button.clicked() {
                        cut_part = Some(share.part);
                    }
                });
                if let Some(volume) = share.volume_mm3 {
                    ui.weak(tf("Estimated Volume {}", &[&part_quantity(model.units.volume(volume), 3)]));
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Uncovered Area"));
            ui.label(part_quantity(model.units.area(coverage.breakdown.uncovered_mm2), 2));
        });
        cut_part
    }

    fn survey_photos(&mut self, ui: &mut Ui, model: &Model, element: Guid, photos: &[String]) -> Option<Vec<String>> {
        ui.separator();
        ui.label(t("Photos"));
        let mut remove = None;
        for (index, photo) in photos.iter().enumerate() {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button(t("Remove")).clicked() {
                        remove = Some(index);
                    }
                    ui.label(photo);
                });
            });
        }
        let can_add = self.session.path.is_some() && photos.len() < MAX_PHOTOS;
        let add = ui.add_enabled(can_add, Button::new(t("Add Photos…")));
        let add = if self.session.path.is_none() {
            add.on_disabled_hover_text(t("Save the project to add photo links."))
        } else if photos.len() >= MAX_PHOTOS {
            add.on_disabled_hover_text(tf("A survey area can link up to {} photos.", &[&MAX_PHOTOS.to_string()]))
        } else {
            add
        };
        if add.clicked() {
            self.choose_survey_photos(ui.ctx(), model.uid, element);
        }
        remove.map(|index| {
            let mut photos = photos.to_vec();
            photos.remove(index);
            photos
        })
    }

    fn choose_survey_photos(&mut self, ctx: &Context, project: u64, element: Guid) {
        let Some(file) = self.session.path.clone() else { return };
        let folder = project_folder(&file);
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(t("Add Photos…"))
            .set_directory(folder)
            .add_filter(t("Pictures"), &["jpg", "jpeg", "png", "webp", "heic", "tif", "tiff", "bmp", "gif", "avif"]);
        self.ask_files(ctx, dialog, move |app, picked| {
            let model = &app.session.model;
            if model.uid != project || app.session.path.as_ref() != Some(&file) {
                return;
            }
            let (Some(id), Some(Element::SurveyArea(area))) = (model.elements.id(element), model.elements.get(element)) else {
                return;
            };
            match survey_photo_paths(project_folder(&file), &area.photos, &picked) {
                Ok(photos) if photos != area.photos => {
                    app.run("survey_area", json!({"id": id, "photos": photos}));
                }
                Ok(_) => {}
                Err(text) => app.status = Status { text, error: true, folders: Vec::new() },
            }
        });
    }
}

fn project_folder(file: &Path) -> &Path {
    file.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."))
}

fn survey_photo_paths(folder: &Path, existing: &[String], picked: &[PathBuf]) -> Result<Vec<String>, String> {
    let invalid = || t("Choose photos from the project folder or one of its subfolders.").to_string();
    let folder = folder.canonicalize().map_err(|_| invalid())?;
    let mut photos = existing.to_vec();
    for path in picked {
        if path.components().any(|part| part == Component::ParentDir) {
            return Err(invalid());
        }
        let path = path.canonicalize().map_err(|_| invalid())?;
        let relative = path.strip_prefix(&folder).ok().filter(|_| path.is_file()).ok_or_else(invalid)?;
        let parts = relative
            .iter()
            .map(|part| part.to_str().filter(|part| !part.contains('\\')))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?;
        let link = parts.join("/");
        if !photo_path(&link) {
            return Err(invalid());
        }
        if !photos.contains(&link) {
            photos.push(link);
        }
    }
    if photos.len() > MAX_PHOTOS {
        return Err(tf("A survey area can link up to {} photos.", &[&MAX_PHOTOS.to_string()]));
    }
    Ok(photos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bimcraft_core::engine::Session;
    use egui::{Key, Modifiers, accesskit::Role};
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    fn panel() -> (Harness<'static, BimApp>, Id) {
        let mut session = Session::new();
        let host = session.execute("wall", &json!({"points": [[0, 0], [6000, 0]], "height": 3000})).unwrap()["ids"][0].as_u64().unwrap();
        session.execute("survey", &json!({"name": "North elevation", "date": "2026-12-12"})).unwrap();
        let id = session
            .execute(
                "survey_area",
                &json!({
                    "host": host, "face": "exterior",
                    "outline": [[100, 100], [1000, 100], [1000, 1000], [100, 1000]],
                }),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let mut app = BimApp::new(session);
        app.selection = vec![id];
        let harness = Harness::builder().with_size([420.0, 960.0]).build_ui_state(
            |ui, app: &mut BimApp| {
                app.dialog_answered(ui.ctx());
                app.properties(ui);
            },
            app,
        );
        (harness, id)
    }

    fn area(model: &Model, id: Id) -> &SurveyArea {
        let Some(Element::SurveyArea(area)) = model.elements.get(id) else { panic!("survey area {id} is missing") };
        area
    }

    fn pick(h: &mut Harness<BimApp>, dropdown: &str, choice: &str) {
        h.get_by_role_and_label(Role::ComboBox, dropdown).click();
        h.run();
        h.get_by_label(choice).scroll_to_me();
        h.run();
        h.get_by_label(choice).click();
        h.run();
    }

    fn type_field(h: &mut Harness<BimApp>, role: Role, label: &str, text: &str) {
        h.get_by_role_and_label(role, label).focus();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_role_and_label(role, label).type_text(text);
        h.run();
    }

    fn add_photos(h: &mut Harness<BimApp>, picked: Vec<PathBuf>) {
        h.get_by_role_and_label(Role::Button, "Add Photos…").click();
        h.run();
        let send = crate::dialog::BEGUN.with(|b| b.borrow_mut().pop()).expect("the file picker");
        send.send(Some(picked)).unwrap();
        h.run();
    }

    #[test]
    fn survey_properties_accept_pasted_notes_and_delete_only_the_area() {
        let (mut h, id) = panel();
        let host = area(&h.state().session.model, id).host;
        for label in ["Description", "Intervention"] {
            h.get_by_role_and_label(Role::MultilineTextInput, label).focus();
            h.run();
            h.event(egui::Event::Paste("First line\r\nSecond line".into()));
            h.run();
            h.get_by_role_and_label(Role::Button, "Apply").click();
            h.run();
        }
        let current = area(&h.state().session.model, id);
        assert_eq!(current.description, "First line\nSecond line");
        assert_eq!(current.intervention, current.description);
        h.get_by_role_and_label(Role::Button, "Delete").click();
        h.run();
        let model = &h.state().session.model;
        assert!(model.elements.get(id).is_none());
        assert!(matches!(model.elements.get(host), Some(Element::Wall(_))));
    }

    #[test]
    fn survey_properties_and_relative_photos_round_trip() {
        let (mut h, id) = panel();
        assert!(h.get_by_role_and_label(Role::Button, "Add Photos…").accesskit_node().is_disabled());
        pick(&mut h, "Condition", "Crack");
        pick(&mut h, "Severity", "4");
        pick(&mut h, "Survey", "North elevation");
        type_field(&mut h, Role::TextInput, "Depth", "2 cm");
        h.key_press(Key::Enter);
        h.run();
        type_field(&mut h, Role::MultilineTextInput, "Description", "Visible from the courtyard");
        h.key_press(Key::Enter);
        h.get_by_role_and_label(Role::MultilineTextInput, "Description").type_text("Near the arch");
        h.run();
        h.get_by_role_and_label(Role::Button, "Apply").click();
        h.run();
        type_field(&mut h, Role::MultilineTextInput, "Intervention", "Monitor movement");
        // Moving focus to an earlier field must commit the multiline note too.
        h.get_by_role_and_label(Role::TextInput, "Depth").click();
        h.run();

        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("photos");
        std::fs::create_dir(&directory).unwrap();
        let photo = directory.join("north-01.jpg");
        std::fs::write(&photo, b"photo fixture").unwrap();
        h.state_mut().session.path = Some(temp.path().join("building.bimcraft"));
        h.run();
        add_photos(&mut h, vec![photo.clone(), photo]);
        let model = &h.state().session.model;
        let current = area(model, id);
        assert_eq!(current.condition, Some(Decay::Crack));
        assert_eq!(current.severity, Some(4));
        assert_eq!(current.survey.as_deref(), Some("North elevation"));
        assert_eq!(current.depth, Some(20.0));
        assert_eq!(current.description, "Visible from the courtyard\nNear the arch");
        assert_eq!(current.intervention, "Monitor movement");
        assert_eq!(current.photos, ["photos/north-01.jpg"]);
        let (opened, _) = Model::read(&model.to_json().unwrap()).unwrap();
        assert_eq!(area(&opened, id), current);

        h.get_by_role_and_label(Role::Button, "Remove").click();
        h.run();
        assert!(area(&h.state().session.model, id).photos.is_empty());
    }

    #[test]
    fn survey_properties_refuse_outside_photos_and_parent_paths_as_a_batch() {
        let (mut h, id) = panel();
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let inside = project.join("inside.jpg");
        let outside = temp.path().join("outside.jpg");
        for path in [&inside, &outside] {
            std::fs::write(path, b"photo fixture").unwrap();
        }
        h.state_mut().session.path = Some(project.join("building.bimcraft"));
        h.run();
        add_photos(&mut h, vec![inside, outside]);
        assert!(h.state().status.error);
        assert!(h.state().status.text.contains("project folder"));
        assert!(area(&h.state().session.model, id).photos.is_empty());
        assert!(survey_photo_paths(&project, &[], &[project.join("../project/inside.jpg")]).is_err());
    }

    #[test]
    fn survey_photo_limit_counts_distinct_relative_links() {
        let temp = tempfile::tempdir().unwrap();
        let photo = temp.path().join("new.jpg");
        std::fs::write(&photo, b"photo fixture").unwrap();
        let existing: Vec<_> = (1..MAX_PHOTOS).map(|i| format!("{i}.jpg")).collect();
        let full = survey_photo_paths(temp.path(), &existing, &[photo.clone(), photo]).unwrap();
        assert_eq!(full.len(), MAX_PHOTOS);
        let another = temp.path().join("another.jpg");
        std::fs::write(&another, b"photo fixture").unwrap();
        assert!(survey_photo_paths(temp.path(), &full, &[another]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn survey_photo_links_refuse_a_symlink_outside_the_project_folder() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let outside = temp.path().join("outside.jpg");
        std::fs::write(&outside, b"photo fixture").unwrap();
        let link = project.join("link.jpg");
        std::os::unix::fs::symlink(outside, &link).unwrap();
        assert!(survey_photo_paths(&project, &[], &[link]).is_err());
    }

    #[test]
    fn survey_properties_edit_drawn_items_and_custom_conditions() {
        let (mut h, id) = panel();
        pick(&mut h, "Kind", "Drawn Item");
        type_field(&mut h, Role::TextInput, "Item Category", "Decorative stone");
        h.key_press(Key::Enter);
        h.run();
        pick(&mut h, "Condition", "Custom");
        type_field(&mut h, Role::TextInput, "Custom Condition", "Pale tide mark");
        h.key_press(Key::Enter);
        h.run();
        let model = &h.state().session.model;
        let current = area(model, id);
        assert_eq!(current.kind, SurveyKind::Item("Decorative stone".into()));
        assert_eq!(current.condition, Some(Decay::Custom("Pale tide mark".into())));
        let (opened, _) = Model::read(&model.to_json().unwrap()).unwrap();
        assert_eq!(area(&opened, id), current);

        pick(&mut h, "Kind", "Survey Area");
        assert_eq!(area(&h.state().session.model, id).kind, SurveyKind::Area);
    }
}
