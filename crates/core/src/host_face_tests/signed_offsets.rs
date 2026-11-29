use super::{EXTERIOR, INTERIOR, Session, Value, json, lined_door, plane};

const TARGET: &str = "11111111-cccc-4111-8111-111111111111";
const ORIGIN: &str = "11111111-cccc-4111-8111-222222222222";

fn check_offset(face: &str, drawn_y: f64, origin_y: f64, historical: bool, expectations: &[(i32, f64)]) {
    for reverse in [false, true] {
        let mut family = lined_door();
        let mut planes = vec![plane(TARGET, drawn_y)];
        if origin_y != 0.0 {
            let mut origin = plane(ORIGIN, origin_y);
            origin["defines_origin"] = json!(true);
            planes.push(origin);
        }
        if historical {
            let face_y = if face == EXTERIOR { 100.0 } else { -100.0 };
            planes.push(plane(face, face_y));
        }
        let mut refs = [json!({"plane":face}), json!({"plane":TARGET})];
        if reverse {
            refs.reverse();
        }
        family["ref_planes"] = Value::Array(planes);
        family["dimensions"] = json!([{"refs":refs, "view":"plan", "at":[0,0,0], "locked":[{"segment":0,"length":20}]}]);
        let mut session = Session::new();
        session.execute("family", &family).unwrap();
        for &(wall, expected_y) in expectations {
            let solved = session.execute("family", &json!({"name":"Lined Door","solve":"A","wall_thickness":wall})).unwrap();
            let target = solved["planes"].as_array().unwrap().iter().find(|p| p["guid"] == TARGET).unwrap();
            assert_eq!(target["start"][1].as_f64(), Some(expected_y), "face {face}, drawn {drawn_y}, wall {wall}, reversed {reverse}");
            assert_eq!(target["end"][1].as_f64(), Some(expected_y));
        }
    }
}

#[test]
fn a_lock_inside_exterior_stays_inside_a_thinner_wall() {
    check_offset(EXTERIOR, 80.0, 0.0, false, &[(200, 80.0), (100, 30.0), (300, 130.0)]);
}

#[test]
fn a_lock_outside_exterior_stays_outside_a_thicker_wall() {
    check_offset(EXTERIOR, 120.0, 0.0, false, &[(200, 120.0), (300, 170.0), (100, 70.0)]);
}

#[test]
fn a_lock_inside_interior_stays_inside_a_thinner_wall() {
    check_offset(INTERIOR, -80.0, 0.0, false, &[(200, -80.0), (100, -30.0), (300, -130.0)]);
}

#[test]
fn a_lock_outside_interior_follows_the_drawn_side_at_an_offset_origin() {
    check_offset(INTERIOR, 130.0, 250.0, false, &[(200, 130.0), (300, 80.0), (100, 180.0)]);
}

#[test]
fn a_lock_on_a_historical_explicit_plane_is_independent_of_wall_thickness() {
    for (face, target_y) in [(EXTERIOR, 80.0), (INTERIOR, -80.0)] {
        check_offset(face, target_y, 0.0, true, &[(200, target_y), (100, target_y), (300, target_y)]);
    }
}

#[test]
fn a_formula_drawn_form_keeps_its_offset_from_exterior() {
    let mut session = Session::new();
    let mut family = lined_door();
    family["parameters"].as_array_mut().unwrap().push(json!({"name":"Half Span","kind":"length","formula":"Wall Thickness / 2"}));
    family["forms"][0]["from"] = json!("20 - Half Span");
    family["forms"][0]["to"] = json!("60 - Half Span");
    family["dimensions"] = json!([{"refs":[{"plane":EXTERIOR},{"form":super::OUTER_LINING,"end":"start"}], "view":"plan",
        "at":[0,0,0],"locked":[{"segment":0,"length":20}]}]);
    session.execute("family", &family).unwrap();
    for (wall, expected) in [(200, -80.0), (300, -130.0), (100, -30.0)] {
        let solved = session.execute("family", &json!({"name":"Lined Door","solve":"A","wall_thickness":wall})).unwrap();
        assert_eq!(solved["forms"][0]["from"].as_f64(), Some(expected));
    }
}
