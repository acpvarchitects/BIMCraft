//! Reference planes, driving dimensions and forms for a new family document.
use super::*;
use bimcraft_core::family::{Cuts, DimKind, DimRef, DimView, FamilyDimension, HEIGHT, SILL, WIDTH, sketch::profile_lines};
use bimcraft_core::ids::Guid;
use bimcraft_core::model::Lock;

fn rectangle(corners: [[Expr; 2]; 4], from: Expr, to: Expr) -> Form {
    let mut sketch = profile_lines(&corners);
    for line in &mut sketch {
        line.guid = Guid::new();
    }
    Form { guid: Guid::new(), sketch, from, to, ..Form::default() }
}

fn block(x: [&str; 2], y: [&str; 2], z: [&str; 2]) -> Form {
    let expr = |s: &str| Expr::Formula(s.into());
    let corners = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
    rectangle(corners.map(|p| p.map(expr)), expr(z[0]), expr(z[1]))
}

pub(super) fn family(category: Category) -> Family {
    let length = |name: &str, value: f64| Parameter { name: name.into(), value: json!(value), ..Parameter::default() };
    if !category.hosted() {
        return Family {
            category,
            parameters: vec![length(WIDTH, 1000.), length("Depth", 600.), length(HEIGHT, 750.)],
            types: [("1000 x 600".into(), BTreeMap::new())].into(),
            forms: vec![block(["-Width / 2", "Width / 2"], ["-Depth / 2", "Depth / 2"], ["0", "Height"])],
            ..Family::default()
        };
    }
    let window = category == Category::Window;
    let height = if window { 1200. } else { 2100. };
    let wall_faces = ["-Wall Thickness / 2", "Wall Thickness / 2"];
    let mut family = Family {
        category,
        parameters: vec![length(WIDTH, 900.), length(HEIGHT, height), length(SILL, if window { 900. } else { 0. })],
        types: [("900".into(), BTreeMap::new())].into(),
        forms: vec![
            block(["-Width / 2", "-Width / 2 + 50"], wall_faces, ["0", "Height"]),
            block(["Width / 2 - 50", "Width / 2"], wall_faces, ["0", "Height"]),
            block(["-Width / 2 + 50", "Width / 2 - 50"], ["-20", "20"], ["0", "Height - 50"]),
        ],
        ..Family::default()
    };
    let mut plane = |name: &str, start, end, up| {
        let guid = Guid::new();
        family.planes.push(RefPlane {
            id: 0,
            guid,
            name: name.into(),
            start,
            end,
            up,
            pinned: false,
            reference: Default::default(),
            defines_origin: false,
            subcategory: None,
            level: false,
            pivot: None,
            turned: None,
        });
        DimRef::Plane(guid)
    };
    let left = plane(t("Left"), [-450., -1500., 0.], [-450., 1500., 0.], [0., 0., 1.]);
    let right = plane(t("Right"), [450., -1500., 0.], [450., 1500., 0.], [0., 0., 1.]);
    let head = plane(t("Head"), [-1500., 0., height], [1500., 0., height], [0., 1., 0.]);
    let floor = DimRef::Plane(REF_LEVEL);
    let bottom = if window {
        let sill = plane(t("Sill"), [-1500., 0., 0.], [1500., 0., 0.], [0., 1., 0.]);
        family.dimensions.push(alignment(floor, sill, [1300., 0., 0.]));
        sill
    } else {
        floor
    };
    family.dimensions.extend([
        FamilyDimension { label: Some(WIDTH.into()), ..dimension(DimView::Plan, vec![left, right], [0., -1300., 0.]) },
        FamilyDimension { equal: true, ..dimension(DimView::Plan, vec![left, DimRef::Plane(CENTER_LEFT_RIGHT), right], [0., -1600., 0.]) },
        FamilyDimension { label: Some(HEIGHT.into()), ..dimension(DimView::Front, vec![bottom, head], [-1700., 0., height / 2.]) },
    ]);

    // On Center (Front/Back) the profile rises from the sill and extrusion depth runs toward the interior wall face.
    let corners = [[-450., 0.], [450., 0.], [450., height], [-450., height]];
    // The wall curves away from the tangent at insertion. Give the cutter room to reach the face near either jamb.
    let mut void = rectangle(
        corners.map(|p| p.map(Expr::Number)),
        Expr::Formula("-Wall Thickness / 2 - 100".into()),
        Expr::Formula("Wall Thickness / 2 + 100".into()),
    );
    void.host = PlaneRef::Plane(CENTER_FRONT_BACK);
    void.void = true;
    void.cuts = Some(Cuts::Host);
    for (reference, line, at) in
        [(left, 3, [-450., 0., height / 2.]), (right, 1, [450., 0., height / 2.]), (bottom, 0, [0., 0., 0.]), (head, 2, [0., 0., height])]
    {
        family.dimensions.push(alignment(reference, DimRef::Sketch(void.guid, void.sketch[line].guid), at));
    }
    family.forms.push(void);
    family
}

fn dimension(view: DimView, refs: Vec<DimRef>, at: [f64; 3]) -> FamilyDimension {
    FamilyDimension {
        id: 0,
        guid: Guid::new(),
        pinned: false,
        view,
        refs,
        at,
        label: None,
        locked: Vec::new(),
        equal: false,
        alignment: false,
        kind: DimKind::Aligned,
    }
}

fn alignment(reference: DimRef, target: DimRef, at: [f64; 3]) -> FamilyDimension {
    FamilyDimension {
        locked: vec![Lock { segment: 0, length: 0. }],
        alignment: true,
        ..dimension(DimView::Front, vec![reference, target], at)
    }
}
