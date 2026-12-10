//! Colour fills held in view templates (`Group::ColourFills`, `Graphics::resolved`): a template made from a view takes its
//! colour fills, a view that follows it is coloured as it says and keeps its own legend's place, changing the template
//! changes the view, the view's own scheme is refused while it follows, and unfollowing gives the view its own back; in a
//! file, and undone.

use serde_json::{Value, json};

use crate::decay::Decay;
use crate::engine::Session;
use crate::graphics::colour_fill::NOT_SET;
use crate::model::Id;
use crate::render::{self, Prim, Rgb};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

/// A wall with a metre square of crust on its exterior, and two elevations that see it.
fn surveyed() -> (Session, Id, Id, Id, Id) {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let crust = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]], "condition": "crust"}),
    ));
    let e1 = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, 3000]})));
    let e2 = first(&run(&mut s, "elevation", json!({"on": w, "at": [1500, 4000]})));
    (s, w, crust, e1, e2)
}

/// The colours element `id` is filled in, in section or elevation `view`'s drawing.
fn fills_of(s: &Session, view: Id, id: Option<Id>) -> Vec<Rgb> {
    let d = render::section(&s.model, view, render::section_fit(&s.model, view, 1200, 800));
    d.prims
        .iter()
        .zip(&d.owners)
        .filter(|(_, o)| **o == id)
        .flat_map(|(p, _)| p.paint())
        .filter_map(|p| match p {
            Prim::Fill { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

fn crust_colour() -> Rgb {
    let [r, g, b] = Decay::Crust.colour().unwrap();
    Rgb(r, g, b)
}

/// Where view `view`'s survey-area legend stands, as the colour fill in force says.
fn legend(s: &mut Session, view: Id) -> Value {
    run(s, "colour_fill", json!({"view": view}))["colour_fill"]["legend"].clone()
}

#[test]
fn a_template_made_from_a_view_holds_its_colour_fill_and_a_view_that_follows_it_is_coloured_by_it() {
    let (mut s, w, crust, e1, e2) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e1, "by": "condition", "legend": [0, 2800]}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(NOT_SET[0], NOT_SET[1], NOT_SET[2])], "not coloured yet");
    let t = run(&mut s, "template", json!({"name": "Survey", "from": e1, "controls": ["colour_fills"]}));
    assert_eq!(t["colour_fills"]["surveyarea"]["by"], "Condition", "{t}");
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![crust_colour()], "coloured as the template says");
    let r = run(&mut s, "colour_fill", json!({"view": e2}));
    assert_eq!(r["colour_fill"]["by"], "Condition", "{r}");
    assert_eq!(r["rows"][0]["value"], "Crust", "its legend lists what it draws: {r}");
    // A template that doesn't control colour fills leaves the view's own.
    run(&mut s, "template", json!({"name": "Plain", "from": e1, "controls": ["categories"]}));
    let e3 = first(&run(&mut s, "elevation", json!({"on": w, "at": [4500, 4000]})));
    run(&mut s, "graphics", json!({"view": e3, "template": "Plain"}));
    assert_eq!(fills_of(&s, e3, Some(crust)), vec![Rgb(NOT_SET[0], NOT_SET[1], NOT_SET[2])]);
}

#[test]
fn a_view_follows_its_templates_colour_fill_and_keeps_its_own_legend_place() {
    let (mut s, _, crust, e1, e2) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e1, "by": "condition", "legend": [0, 2800]}));
    run(&mut s, "template", json!({"name": "Survey", "from": e1, "controls": ["colour_fills"]}));
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    assert_eq!(legend(&mut s, e2), json!([0.0, 2800.0]), "the template's place until the view has its own");
    // The template changed: the view follows.
    run(&mut s, "template", json!({"name": "Survey", "colour_fill": {"colors": {"Crust": "#102030"}}}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(16, 32, 48)]);
    // The scheme is the template's: changing it in the view is refused, and says where to change it.
    for p in [
        json!({"view": e2, "by": "severity"}),
        json!({"view": e2, "colors": {"Crust": "#ffffff"}}),
        json!({"view": e2, "off": true}),
        json!({"view": e2, "legend": false}),
    ] {
        let err = s.execute("colour_fill", &p).unwrap_err();
        assert!(err.contains("Survey") && err.contains("template"), "{p}: {err}");
    }
    // Its legend's place is its own.
    run(&mut s, "colour_fill", json!({"view": e2, "legend": [500, 2500]}));
    assert_eq!(legend(&mut s, e2), json!([500.0, 2500.0]));
    assert_eq!(legend(&mut s, e1), json!([0.0, 2800.0]), "the template's source keeps its own");
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(16, 32, 48)], "moving the legend keeps the template's colours");
    // The template turns its legend off: off in the view too, whatever place the view keeps; on again, back at the view's.
    run(&mut s, "template", json!({"name": "Survey", "colour_fill": {"legend": false}}));
    assert_eq!(legend(&mut s, e2), Value::Null);
    run(&mut s, "template", json!({"name": "Survey", "colour_fill": {"legend": true}}));
    assert_eq!(legend(&mut s, e2), json!([500.0, 2500.0]));
    // The template's colour fill off: the view is drawn plain.
    run(&mut s, "template", json!({"name": "Survey", "colour_fill": {"off": true}}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(NOT_SET[0], NOT_SET[1], NOT_SET[2])]);
}

#[test]
fn a_view_that_stops_following_has_its_own_colour_fill_again() {
    let (mut s, _, crust, e1, e2) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e1, "by": "condition"}));
    run(&mut s, "colour_fill", json!({"view": e2, "by": "severity"}));
    run(&mut s, "template", json!({"name": "Survey", "from": e1, "controls": ["colour_fills"]}));
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e2}))["colour_fill"]["by"], "Condition");
    run(&mut s, "graphics", json!({"view": e2, "template": null}));
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e2}))["colour_fill"]["by"], "Severity", "its own again");
    // Its own to change now.
    run(&mut s, "colour_fill", json!({"view": e2, "off": true}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(NOT_SET[0], NOT_SET[1], NOT_SET[2])]);
    // Deleting a template its views follow leaves them their own.
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    run(&mut s, "template", json!({"name": "Survey", "delete": true}));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![Rgb(NOT_SET[0], NOT_SET[1], NOT_SET[2])]);
    // A view with no fill of its own that places its legend while it follows takes the template's fill as its own, to hold
    // the place: when it stops following it stays coloured as it was.
    run(&mut s, "colour_fill", json!({"view": e1, "legend": [0, 2800]}));
    run(&mut s, "template", json!({"name": "Survey", "from": e1, "controls": ["colour_fills"]}));
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    run(&mut s, "colour_fill", json!({"view": e2, "legend": [500, 2500]}));
    run(&mut s, "graphics", json!({"view": e2, "template": null}));
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e2}))["colour_fill"]["by"], "Condition", "the template's, kept");
    assert_eq!(legend(&mut s, e2), json!([500.0, 2500.0]));
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![crust_colour()]);
}

#[test]
fn a_templates_colour_fill_rides_in_a_file_is_undone_and_is_refused_what_makes_no_sense() {
    let (mut s, _, crust, e1, e2) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e1, "by": "condition", "legend": [0, 2800]}));
    run(&mut s, "template", json!({"name": "Survey", "from": e1, "controls": ["colour_fills"]}));
    run(&mut s, "graphics", json!({"view": e2, "template": "Survey"}));
    run(&mut s, "colour_fill", json!({"view": e2, "legend": [500, 2500]}));
    let text = s.model.to_json().unwrap();
    let (back, left_out) = crate::model::Model::read(&text).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(back, *s.model);
    // Undone: the template's change, then the view's following.
    run(&mut s, "template", json!({"name": "Survey", "colour_fill": {"by": "severity"}}));
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e2}))["colour_fill"]["by"], "Severity");
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e2}))["colour_fill"]["by"], "Condition");
    assert_eq!(fills_of(&s, e2, Some(crust)), vec![crust_colour()]);
    for bad in [
        json!({"name": "Survey", "colour_fill": {"by": "Nothing it has"}}),
        json!({"name": "Survey", "colour_fill": {"category": "dimension", "by": "Type"}}),
        json!({"name": "Survey", "colour_fill": {"colors": {"Crust": "red"}}}),
        json!({"name": "Survey", "colour_fill": "condition"}),
        json!({"name": "Survey", "colour_fill": {"typo": 1}}),
    ] {
        let before = s.model.clone();
        assert!(s.execute("template", &bad).is_err(), "{bad}");
        assert_eq!(s.model, before, "{bad}");
    }
    // The view's own scheme can't be changed behind the template's back with `modify` either.
    let own = json!({"surveyarea": {"by": "Severity"}});
    assert!(s.execute("modify", &json!({"id": e2, "graphics": {"colour_fills": own}})).is_err());
}
