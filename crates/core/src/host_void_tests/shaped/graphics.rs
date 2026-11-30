//! Shaped family cuts in a drawing of the wall and in the placement tool.
use super::*;

#[test]
fn a_placement_ghost_draws_the_window_frame_and_symbol_above_a_raised_cutter_sill() {
    for bottom in [0, 100] {
        let mut s = Session::new();
        run(
            &mut s,
            "family",
            json!({"name":"Raised Cutter","category":"window","types":{"T":{}},
                "parameters":[{"name":"Width","value":900},{"name":"Height","value":1200},{"name":"Sill Height","value":900}],
                "forms":[{"profile":[[-450,-20],[-400,-20],[-400,20],[-450,20]],"from":0,"to":1200},
                         {"host":{"plane":crate::family::CENTER_FRONT_BACK},"void":true,"cuts":"host",
                          "from":"-Wall Thickness / 2","to":"Wall Thickness / 2","sketch":rect(450,bottom,1200)}],
                "symbols":[{"line":[[-450,20],[450,20]]}]}),
        );
        let (_, window) = wall_with(&mut s, 300.0, "Raised Cutter");
        let placed = plan(&mut s, 1200);
        assert_eq!(placed.pick(VIEW.px(P2(3000.0, 0.0)), 0.0), Some(window), "window cuts and is pickable after placement");

        let element = &s.model.elements[&window];
        assert_eq!(s.model.opening_pieces(element).len(), 1, "the family has a drawable solid frame");
        let preview_id = s.model.next_id;
        let preview = render::sketch(&s.model, VIEW, preview_id, element);
        assert!(preview.owners.iter().all(|owner| *owner == Some(preview_id)), "the preview belongs to the pending placement");
        assert!(preview.owners.contains(&Some(preview_id)), "the placement ghost is empty with a cutter bottom of {bottom} mm");
        let has_symbol = preview.prims.iter().any(|p| match p {
            Prim::Line { pts, .. } if pts.len() == 2 => {
                let a = VIEW.mm(pts[0]);
                let b = VIEW.mm(pts[1]);
                (a.dist(P2(2550.0, 20.0)) < 1.0 && b.dist(P2(3450.0, 20.0)) < 1.0)
                    || (a.dist(P2(3450.0, 20.0)) < 1.0 && b.dist(P2(2550.0, 20.0)) < 1.0)
            }
            _ => false,
        });
        assert!(has_symbol, "the 900 mm family symbol is drawn at cutter bottom {bottom}");
    }
}

#[test]
fn a_through_cutter_interrupts_both_curved_wall_outline_strokes_in_plan() {
    let (mut s, straight, straight_window) = width_splay_with("window", &[("-300", 150, "300", 150)]);
    run(&mut s, "delete", json!({"ids":[straight, straight_window]}));
    run(&mut s, "wall", json!({"points":[[-7000,10000],[13000,10000]],"arc":180,"type":"Test 300","height":3000}));
    let uncut = pixels(&plan(&mut s, 1200));
    assert_ne!(uncut(3000.0, -154.0), render::PAPER, "outer face ink at the opening center before the cut");
    run(&mut s, "window", json!({"at":[3000,0],"family":"Width Splay"}));
    let cut = pixels(&plan(&mut s, 1200));
    assert_eq!(cut(3000.0, 0.0), render::PAPER, "the wall fill is cut through at its center");
    assert_eq!(cut(3500.0, 15.0), POCHE, "wall material beyond the right jamb stays drawn");
    for side in [-1.0, 1.0] {
        let face_ink: Vec<_> = (146..=154).map(|y| side * f64::from(y)).filter(|&y| uncut(3000.0, y) == render::Rgb(25, 25, 25)).collect();
        assert!(!face_ink.is_empty(), "the original wall has a dark stroke at face {side}");
        assert!(face_ink.iter().all(|&y| cut(3000.0, y) == render::PAPER), "face {side} retains a stroke at the through opening");
    }
    assert_eq!(cut(3000.0, -154.0), render::PAPER, "the outer face ink should also break");
}
