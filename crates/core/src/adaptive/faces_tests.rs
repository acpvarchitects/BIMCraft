//! Faces of placed adaptive components' forms and their sections ([`super::faces`]): the names a project saves, what they find
//! as the family and the project change, and what they refuse.
use super::faces::{CurvePiece, FaceError, FaceId, FaceRef, LoadedEdge, Piece};
use crate::ids::Guid;
use serde_json::json;

fn curve(id: &str) -> FaceId {
    FaceId::Side(Piece::Curve(CurvePiece { curve: id.into(), between: None }))
}

fn segment(id: &str, a: &str, b: &str) -> FaceId {
    FaceId::Side(Piece::Curve(CurvePiece { curve: id.into(), between: Some([a.into(), b.into()]) }))
}

#[test]
fn a_face_reference_is_saved_as_the_instance_the_form_and_the_faces_name() {
    let instance = Guid::new();
    let cases = [
        (FaceId::Base, json!("base")),
        (FaceId::Top, json!("top")),
        (FaceId::Start, json!("start")),
        (FaceId::End, json!("end")),
        (FaceId::Surface, json!("surface")),
        (curve("line2"), json!({"side": {"curve": "line2"}})),
        (segment("poly1", "point2", "point3"), json!({"side": {"curve": "poly1", "between": ["point2", "point3"]}})),
        (
            FaceId::Side(Piece::Loaded(LoadedEdge { profile: "IPE 100".into(), ring: 0, edge: 3 })),
            json!({"side": {"profile": "IPE 100", "ring": 0, "edge": 3}}),
        ),
    ];
    for (face, saved) in cases {
        let r = FaceRef { instance, form: "loft1".into(), face: face.clone() };
        let written = serde_json::to_value(&r).unwrap();
        assert_eq!(written, json!({"instance": instance.to_string(), "form": "loft1", "face": saved}));
        let read: FaceRef = serde_json::from_value(written).unwrap();
        assert_eq!(read, r);
    }
}

#[test]
fn a_misspelt_face_name_is_refused_when_read() {
    let instance = Guid::new().to_string();
    for bad in [
        json!({"instance": instance, "form": "f", "face": "bottom"}),
        json!({"instance": instance, "form": "f", "face": {"side": {"curve": "l", "betwen": ["a", "b"]}}}),
        json!({"instance": instance, "form": "f", "face": {"side": {"curve": "l", "between": ["a"]}}}),
        json!({"instance": instance, "form": "f", "face": {"side": {"profile": "P", "ring": -1, "edge": 0}}}),
        json!({"instance": instance, "form": "f", "face": "base", "extra": 1}),
    ] {
        assert!(serde_json::from_value::<FaceRef>(bad.clone()).is_err(), "{bad} was read");
    }
}

#[test]
fn errors_say_plainly_whether_a_face_is_missing_or_ambiguous() {
    let missing = FaceError::Missing { reason: "form `loft1` is gone".into() };
    assert!(missing.is_missing() && !missing.is_ambiguous());
    assert_eq!(missing.to_string(), "The face is missing: form `loft1` is gone");
    let ambiguous = FaceError::Ambiguous { reason: "two".into(), candidates: vec![curve("a")] };
    assert!(ambiguous.is_ambiguous() && !ambiguous.is_missing());
    assert_eq!(serde_json::to_value(&missing).unwrap(), json!({"error": "missing", "reason": "form `loft1` is gone"}));
}
