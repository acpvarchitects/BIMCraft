//! Properties and sketch options for linework drawn on a host face.

use bimcraft_core::face_linework::FaceLinework;
use bimcraft_core::graphics::Detail;
use bimcraft_core::model::{Id, Model};
use egui::{ComboBox, Sense, Ui, vec2};
use serde_json::{Map, Value, json};

use crate::BimApp;
use crate::lang::t;
use crate::properties::{grid, link};

/// The same palette controls are used in a Properties grid and in the sketch's Options Bar.
pub(crate) fn face_linework_options(
    ui: &mut Ui,
    model: &Model,
    style: &mut String,
    fill: &mut Option<String>,
    detail: &mut Detail,
    in_grid: bool,
) {
    // Keep a field together when a narrow canvas wraps the Options Bar onto two rows.
    let field = |ui: &mut Ui, text: &str, compact: f32| {
        if !in_grid {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let label = ui.painter().layout_no_wrap(text.into(), font, ui.visuals().text_color());
            if ui.available_size_before_wrap().x < label.size().x + ui.spacing().item_spacing.x + compact {
                ui.end_row();
            }
        }
        let label = ui.label(text);
        (label, if in_grid { ui.available_width() } else { compact })
    };
    let (label, width) = field(ui, t("Line Style"), 110.0);
    ComboBox::from_id_salt("face-linework-style")
        .selected_text(style.as_str())
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (name, sample) in &model.line_styles {
                if crate::linestyles::style_row(ui, model, Some(sample), style == name, name) {
                    style.clone_from(name);
                }
            }
        })
        .response
        .labelled_by(label.id);
    if in_grid {
        ui.end_row();
    }

    let (label, width) = field(ui, t("Fill Pattern"), 110.0);
    ComboBox::from_id_salt("face-linework-fill")
        .selected_text(fill.as_deref().unwrap_or(t("None")))
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            if ui.selectable_label(fill.is_none(), t("None")).clicked() {
                *fill = None;
            }
            for (name, sample) in &model.fill_patterns {
                let picked = ui.horizontal(|ui| {
                    let (rect, hit) = ui.allocate_exact_size(vec2(32.0, 14.0), Sense::click());
                    crate::fillpatterns::paint_pattern(ui, rect, Some(sample), ui.visuals().text_color());
                    ui.selectable_label(fill.as_ref() == Some(name), name).clicked() || hit.clicked()
                });
                if picked.inner {
                    *fill = Some(name.clone());
                }
            }
        })
        .response
        .labelled_by(label.id);
    if in_grid {
        ui.end_row();
    }

    let (label, width) = field(ui, t("Minimum Detail Level"), 75.0);
    ComboBox::from_id_salt("face-linework-detail")
        .selected_text(t(detail.name()))
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for value in Detail::ALL {
                ui.selectable_value(detail, value, t(value.name()));
            }
        })
        .response
        .labelled_by(label.id);
    if in_grid {
        ui.end_row();
    }
}

impl BimApp {
    pub(crate) fn face_linework_properties(&mut self, ui: &mut Ui, model: &Model, id: Id, item: &FaceLinework) {
        let (edit, record, delete) = ui
            .horizontal_wrapped(|ui| {
                (ui.button(t("Edit Sketch")).clicked(), ui.button(t("Record Stones")).clicked(), ui.button(t("Delete")).clicked())
            })
            .inner;
        if item.outside(model) {
            ui.colored_label(ui.visuals().warn_fg_color, t("Some linework lies outside the host face."));
        }

        let mut style = item.style.clone();
        let mut fill = item.fill.clone();
        let mut detail = item.detail;
        grid(ui, ("face-linework-properties", model.guid(id)), |ui| {
            ui.label(t("Host"));
            if let Some(host) = model.elements.id(item.host) {
                if link(ui, model, host) {
                    self.selection = vec![host];
                }
            } else {
                ui.label(t("None"));
            }
            ui.end_row();
            ui.label(t("Face"));
            ui.label(item.face.name());
            ui.end_row();
            face_linework_options(ui, model, &mut style, &mut fill, &mut detail, true);
        });

        let mut fields = Map::new();
        if style != item.style {
            fields.insert("style".into(), json!(style));
        }
        if fill != item.fill {
            fields.insert("fill".into(), json!(fill));
        }
        if detail != item.detail {
            fields.insert("detail".into(), json!(detail));
        }
        if !fields.is_empty() {
            fields.insert("id".into(), json!(id));
            self.run("face_linework", Value::Object(fields));
        }
        if edit {
            self.edit_face_sketch(id);
        } else if delete {
            self.delete_elements(vec![id]);
        } else if record
            && let Some(made) = self.run("survey_area", json!({"from_linework": id, "item": "Stone"}))
            && let Some(ids) = made["ids"].as_array()
        {
            self.selection = ids.iter().filter_map(Value::as_u64).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use bimcraft_core::model::Element;
    use bimcraft_core::survey_area::SurveyKind;
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    fn panel() -> (Harness<'static, BimApp>, Id, Id) {
        let mut session = Session::new();
        let host = session.execute("wall", &json!({"points": [[0, 0], [6000, 0]], "height": 3000})).unwrap()["ids"][0].as_u64().unwrap();
        let id = session
            .execute(
                "face_linework",
                &json!({
                    "host": host, "face": "exterior", "style": "Thin Lines", "detail": "coarse",
                    "curves": [{"points": [[100, 100], [1000, 100], [1000, 1000], [100, 1000]], "closed": true}],
                }),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let mut app = BimApp::new(session);
        app.selection = vec![id];
        let harness = Harness::builder().with_size([420.0, 960.0]).build_ui_state(|ui, app: &mut BimApp| app.properties(ui), app);
        (harness, id, host)
    }

    fn linework(model: &Model, id: Id) -> &FaceLinework {
        let Some(Element::FaceLinework(item)) = model.elements.get(id) else { panic!("face linework {id} is missing") };
        item
    }

    fn pick(h: &mut Harness<BimApp>, dropdown: &str, choice: &str) {
        h.get_by_role_and_label(Role::ComboBox, dropdown).click();
        h.run();
        h.get_by_label(choice).scroll_to_me();
        h.run();
        h.get_by_label(choice).click();
        h.run();
    }

    #[test]
    fn face_linework_properties_round_trip() {
        let (mut h, id, host) = panel();
        let curves = linework(&h.state().session.model, id).curves.clone();
        pick(&mut h, "Line Style", "Wide Lines");
        pick(&mut h, "Fill Pattern", "Diagonal Up");
        pick(&mut h, "Minimum Detail Level", "Medium");

        let item = linework(&h.state().session.model, id);
        assert_eq!(item.style, "Wide Lines");
        assert_eq!(item.fill.as_deref(), Some("Diagonal Up"));
        assert_eq!(item.detail, Detail::Medium);
        assert_eq!(item.curves, curves);
        let fill = h.get_by_role_and_label(Role::ComboBox, "Fill Pattern");
        assert_eq!(fill.value().as_deref(), Some("Diagonal Up"));

        pick(&mut h, "Fill Pattern", "None");
        assert_eq!(linework(&h.state().session.model, id).fill, None);
        h.get_by_role_and_label(Role::Button, "Delete").click();
        h.run();
        assert!(h.state().session.model.elements.get(id).is_none());
        assert!(matches!(h.state().session.model.elements.get(host), Some(Element::Wall(_))));
    }

    #[test]
    fn face_linework_properties_show_the_face_and_link_to_the_host_after_resize() {
        let (mut h, _, host) = panel();
        assert!(h.query_by_label("exterior").is_some());
        assert!(h.query_by_label("Some linework lies outside the host face.").is_none());
        h.state_mut().session.execute("modify", &json!({"id": host, "height": 500})).unwrap();
        h.run();
        assert!(h.query_by_label("Some linework lies outside the host face.").is_some());
        h.get_by_role_and_label(Role::Link, &format!("Wall {host}")).click();
        h.run();
        assert_eq!(h.state().selection, [host]);
    }

    #[test]
    fn record_stones_selects_the_survey_item_and_shows_its_properties() {
        let (mut h, id, host) = panel();
        let source = linework(&h.state().session.model, id).clone();
        h.get_by_role_and_label(Role::Button, "Record Stones").click();
        h.run();

        let &[stone] = h.state().selection.as_slice() else { panic!("expected one stone selected") };
        let model = &h.state().session.model;
        let Some(Element::SurveyArea(area)) = model.elements.get(stone) else { panic!("selection is not a survey item") };
        assert_eq!(area.kind, SurveyKind::Item("Stone".into()));
        assert_eq!(area.host, model.guid(host));
        assert_eq!(area.face, source.face);
        assert_eq!(linework(model, id), &source);
        assert!(h.query_by_label("Item Category").is_some());

        pick(&mut h, "Severity", "3");
        let Some(Element::SurveyArea(area)) = h.state().session.model.elements.get(stone) else { panic!("stone is missing") };
        assert_eq!(area.severity, Some(3));
    }

    #[test]
    fn record_stones_selects_all_items_from_separate_closed_loops() {
        let (mut h, id, _) = panel();
        h.state_mut()
            .session
            .execute(
                "face_linework",
                &json!({"id": id, "curves": [
                    {"points": [[100, 100], [1000, 100], [1000, 1000], [100, 1000]], "closed": true},
                    {"points": [[2100, 100], [3000, 100], [3000, 1000], [2100, 1000]], "closed": true}
                ]}),
            )
            .unwrap();
        h.run();
        let before = h.state().session.history().len();

        h.get_by_role_and_label(Role::Button, "Record Stones").click();
        h.run();

        let model = &h.state().session.model;
        let mut selected = h.state().selection.clone();
        selected.sort_unstable();
        assert_eq!(selected.len(), 2);
        assert_eq!(selected, model.rare("surveyarea"));
        assert_eq!(h.state().session.history().len(), before + 1);
    }

    #[test]
    fn record_stones_keeps_open_linework_selected_when_refused() {
        let (mut h, id, _) = panel();
        h.state_mut().session.execute("face_linework", &json!({"id": id, "curves": [{"start": [100, 100], "end": [1000, 100]}]})).unwrap();
        h.run();
        let before = h.state().session.history().len();

        h.get_by_role_and_label(Role::Button, "Record Stones").click();
        h.run();

        assert_eq!(h.state().selection, [id]);
        assert!(h.state().status.error);
        assert_eq!(h.state().session.history().len(), before);
        assert!(h.state().session.model.rare("surveyarea").is_empty());
    }
}
