use super::{cabinet, nested, run};
use crate::central::{Batch, Central};
use crate::cowork::{self, Delta};
use crate::engine::Session;
use crate::ids::Id;
use crate::model::{Element, Model};
use crate::nested_elements::DERIVATIONS;
use serde_json::{Value, json};

fn wire(delta: Delta) -> Delta {
    serde_json::from_slice(&serde_json::to_vec(&delta).unwrap()).unwrap()
}

#[test]
fn cowork_whole_then_move_and_delete_keeps_the_guest_in_step() {
    let (mut host, cabinet) = cabinet(true);
    let (part, _) = nested(&host.model).pop().unwrap();
    let guid = host.model.guid(part);
    let mut guest = cowork::apply(&Model::new("Guest"), &wire(cowork::whole(&host.model).unwrap())).unwrap();

    let before = host.model.clone();
    run(&mut host, "move", json!({"ids": [cabinet], "by": [30, 0]}));
    guest = cowork::apply(&guest, &wire(cowork::delta(&before, &host.model).unwrap())).expect("apply a move after joining");
    assert_eq!(guest.elements.get(guid), host.model.elements.get(guid));

    let before = host.model.clone();
    run(&mut host, "delete", json!({"ids": [cabinet]}));
    guest = cowork::apply(&guest, &wire(cowork::delta(&before, &host.model).unwrap())).expect("apply a deletion after joining");
    assert!(nested(&guest).is_empty());
    assert_eq!(guest.to_json().unwrap(), host.model.to_json().unwrap());
}

#[test]
fn clipboard_can_copy_and_paste_the_host_when_its_nested_part_is_selected_too() {
    let (mut session, host) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let clip = run(&mut session, "copy_to_clipboard", json!({"ids": [host, part]}));
    let pasted = run(&mut session, "paste", json!({"clipboard": clip["clipboard"], "view": 100000, "by": [1000, 0]}));
    let ids = pasted["ids"].as_array().unwrap();
    assert_eq!(ids.len(), 1, "one component pasted: {pasted}");
    let copy = ids[0].as_u64().unwrap();
    assert!(matches!(session.model.elements.get(copy), Some(Element::Component(_))));
    assert_eq!(session.model.nested_in(session.model.guid(copy)).len(), 1);
    assert_eq!(nested(&session.model).len(), 2);
}

#[test]
fn clipboard_refusal_for_a_nested_part_explains_its_host() {
    let (mut session, _) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let err = session.execute("copy_to_clipboard", &json!({"ids": [part]})).unwrap_err();
    assert!(err.contains("host") || err.contains("part of component"), "{err}");
}

#[test]
fn delete_accepts_a_host_and_its_nested_part_in_the_same_selection() {
    let (mut session, host) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let tag = run(&mut session, "tag", json!({"ids": [part]}))["ids"][0].as_u64().unwrap();
    run(&mut session, "delete", json!({"ids": [host, part]}));
    for id in [host, part, tag] {
        assert!(!session.model.elements.contains_key(id), "element {id} should be deleted");
    }
    run(&mut session, "undo", json!({}));
    for id in [host, part, tag] {
        assert!(session.model.elements.contains_key(id), "element {id} should be restored");
    }
}

#[test]
fn modify_refuses_a_derived_nested_edit_without_adding_an_undo_step() {
    let (mut session, _) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let previous = session.steps(false).len();
    let result = session.execute("modify", &json!({"id": part, "params": {"Note": "Loose handle"}}));
    assert_eq!((result.is_err(), session.steps(false).len()), (true, previous), "reply: {result:?}");
}

#[test]
fn copy_with_host_returns_only_ids_of_elements_that_exist() {
    let (mut session, host) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let reply = run(&mut session, "copy", json!({"ids": [host, part], "by": [1000, 0]}));
    let ids: Vec<Id> = serde_json::from_value(reply["ids"].clone()).unwrap();
    assert!(!ids.is_empty());
    for &id in &ids {
        assert!(session.model.elements.contains_key(id), "the copy reports missing element {id}: {reply}");
    }
    let copied_host = ids.into_iter().find(|&id| matches!(session.model.elements.get(id), Some(Element::Component(_)))).unwrap();
    assert_eq!(session.model.nested_in(session.model.guid(copied_host)).len(), 1);
}

fn different_project_handle() -> (Session, Id, Id) {
    let (mut session, _) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    // Older projects can retain an embedded Handle that differs from the same-named library family.
    let mut project_family = session.model.families["Handle"].clone();
    project_family.parameters[0].value = json!(90);
    project_family.ifc = Some(serde_json::from_value(json!({"class": "IFCBUILDINGELEMENTPART"})).unwrap());
    session.model_mut().families.insert("Handle".into(), project_family);
    let direct = run(&mut session, "component", json!({"family": "Handle", "type": "Lever", "at": [8000, 0]}))["id"].as_u64().unwrap();
    (session, part, direct)
}

#[test]
fn nested_element_parameters_use_values_bound_by_its_host() {
    let (session, nested, direct) = different_project_handle();
    let width = |id| crate::commands::element_json(&session.model, id)["values"]["W"].as_f64();
    assert_eq!(width(direct), Some(90.));
    assert_eq!(width(nested), Some(60.));
}

#[test]
fn component_schedule_uses_the_nested_occurrence_value() {
    let (mut session, nested, direct) = different_project_handle();
    let schedule = run(&mut session, "schedule", json!({"name": "Handle widths", "category": "component", "fields": ["Family", "W"]}));
    let elements = schedule["elements"].as_array().unwrap();
    let rows = schedule["rows"].as_array().unwrap();
    let width =
        |id| elements.iter().zip(rows).find(|(ids, _)| ids.as_array().unwrap().contains(&json!(id))).and_then(|(_, row)| row[1].as_f64());
    assert_eq!(width(direct), Some(90.));
    assert_eq!(width(nested), Some(60.));
}

#[test]
fn ifc_uses_the_host_binding_even_when_the_project_family_differs() {
    let (session, part, direct) = different_project_handle();
    let exchange = crate::ifc::export(&session.model);
    let file = crate::step::parse(exchange.as_bytes()).unwrap();
    let occurrence = |id| {
        let global = crate::step::V::Str(crate::ifc::compress(session.model.guid(id).as_u128()));
        file.entities.values().find(|e| e.args.first() == Some(&global)).unwrap()
    };
    assert_eq!(occurrence(direct).name, "IFCBUILDINGELEMENTPART");
    assert_eq!(occurrence(part).name, "IFCBUILDINGELEMENTPROXY");
    let imported = crate::import::ifc(exchange.as_bytes(), "Handle widths").unwrap().model;
    let element = imported.elements.get(session.model.guid(part)).unwrap();
    assert_eq!(element.params().and_then(|params| params.get("W")).and_then(Value::as_f64), Some(60.));
}

#[test]
fn a_pin_on_a_nested_occurrence_survives_project_reload() {
    let (mut session, _) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let guid = session.model.guid(part);
    // Older builds let a user pin the occurrence. A new pin belongs on the host instead.
    session.model_mut().pinned.insert(guid);
    assert!(session.model.is_pinned(part));
    let (reopened, _) = Model::read(&session.model.to_json().unwrap()).unwrap();
    let restored = reopened.elements.id(guid).unwrap();
    assert!(reopened.is_pinned(restored));
    session.model = reopened.into();
    run(&mut session, "unpin", json!({"ids": [restored]}));
    assert!(!session.model.is_pinned(restored));
}

#[test]
fn pin_the_host_instead_of_the_derived_part() {
    let (mut session, host) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let guid = session.model.guid(host);
    let steps = session.steps(false).len();
    let error = session.execute("pin", &json!({"ids": [part]})).unwrap_err();
    assert!(error.contains("host"), "{error}");
    assert_eq!(session.steps(false).len(), steps);
    run(&mut session, "pin", json!({"ids": [host]}));
    let (reopened, _) = Model::read(&session.model.to_json().unwrap()).unwrap();
    assert!(reopened.is_pinned(guid));
}

#[test]
fn unrelated_edits_do_not_rederive_nested_occurrences() {
    let (mut session, host) = cabinet(true);
    DERIVATIONS.set(0);
    run(&mut session, "wall", json!({"points": [[0, 8000], [3000, 8000]]}));
    assert_eq!(DERIVATIONS.replace(0), 0);
    run(&mut session, "move", json!({"ids": [host], "by": [50, 0]}));
    assert!(DERIVATIONS.replace(0) > 0);
}

#[test]
fn a_tag_survives_a_temporary_failure_to_rederive_its_nested_target() {
    let (mut session, _) = cabinet(true);
    let (part, _) = nested(&session.model).pop().unwrap();
    let target = session.model.guid(part);
    let tag = run(&mut session, "tag", json!({"ids": [part]}))["ids"][0].as_u64().unwrap();
    let tag = session.model.guid(tag);
    let model = session.model_mut();
    let family = model.families.get_mut("Cabinet").unwrap();
    let original = family.nested_instances[0].at[0].clone();
    // Simulate a failed calculation while the instance and its authored path are still present.
    family.nested_instances[0].at[0] = serde_json::from_value(json!("1 / 0")).unwrap();
    model.sync_nested();
    model.families.get_mut("Cabinet").unwrap().nested_instances[0].at[0] = original;
    model.sync_nested();

    assert!(matches!(model.elements.get(target), Some(Element::Nested(_))));
    assert!(matches!(model.elements.get(tag), Some(Element::Tag(t)) if t.host == target));
    model.check().unwrap();
}

#[test]
fn central_does_not_conflict_on_the_derived_part_of_independent_edits() {
    let (session, host) = cabinet(true);
    let host_guid = session.model.guid(host);
    let (part, before) = nested(&session.model).pop().unwrap();
    let part_guid = session.model.guid(part);
    let instance = before.path[0];
    let mut central = Central::new((*session.model).clone()).unwrap();
    let batch = |command: &str, params| Batch::Commands(vec![(command.into(), params)]);
    let family_edit = central
        .submit("Family editor", 0, batch("family", json!({"name": "Cabinet", "nested_instance": {"guid": instance, "at": [100, 100]}})))
        .unwrap();
    assert_eq!(family_edit.version, 1);
    assert!(!family_edit.touched.contains(&host_guid), "editing the definition does not move the cabinet occurrence");
    let place = central.submit("Model editor", 0, batch("move", json!({"ids": [host], "by": [30, 0]}))).unwrap();
    assert_eq!(place.version, 2);
    assert!(place.touched.contains(&host_guid));
    let head = central.head();
    let Some(Element::Nested(after)) = head.elements.get(part_guid) else { panic!("the shared handle survives both edits") };
    // The host is rotated 90 degrees. Both its +30 world x move and the child's +50 local y move survive.
    assert!((after.origin[0] - (before.origin[0] - 20.)).abs() < 1e-6, "{:?}", after.origin);
}
