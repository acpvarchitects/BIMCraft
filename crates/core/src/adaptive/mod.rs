//! Adaptive family definitions and instance placements. No graph UI: every relationship is explicit data.
//! Frames are right-handed; coordinates are millimetres, rotations degrees. Failed nodes retain valid upstream results.
mod blend;
#[cfg(test)]
pub(crate) mod blend_tests;
pub mod chain;
#[cfg(test)]
mod chain_tests;
mod conic;
pub use conic::Conic;
#[cfg(test)]
mod conic_tests;
mod draw;
#[cfg(test)]
mod draw_tests;
pub use draw::{Click, shape_outline};
mod edit;
#[cfg(test)]
mod edit_tests;
pub use edit::{Picked, REACH, gizmo_end};
pub mod divided;
#[cfg(test)]
mod divided_tests;
pub mod frame;
mod sample;
pub use sample::{four_point_panel, frame_panel_loft, frame_panel_sweep, frame_profile, nine_point_panel, six_point_panel};
mod geometry;
pub mod spline;
mod sweep;
pub use sweep::{LoadedProfile, section_profile};
#[cfg(test)]
mod curved_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod orients_tests;
#[cfg(test)]
mod placement_tests;
#[cfg(test)]
mod plane_tests;
#[cfg(test)]
mod revit_tests;
mod revolve;
#[cfg(test)]
mod revolve_tests;
#[cfg(test)]
mod section_tests;
#[cfg(test)]
mod smooth_tests;
#[cfg(test)]
mod spline_tests;
#[cfg(test)]
mod tests;

use crate::family::{Expr, Piece, PlaneRef, Planes, Val};
use crate::view3d::{P3, add, cross, dot, mul, sub};
pub use chain::{Chain, Gap, Group, JOIN_TOL};
pub use frame::Frame;
use frame::{EPS, norm, unit};
pub use geometry::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_NODES: usize = 1024;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    #[serde(default)]
    pub offset: [Expr; 3],
    #[serde(default)]
    pub rotation: [Expr; 3],
}
impl Transform {
    fn apply(&self, frame: Frame, values: &BTreeMap<String, Val>) -> Result<Frame, String> {
        frame.transformed(read3(&self.offset, values)?, read3(&self.rotation, values)?)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}
impl Axis {
    fn of(self, frame: Frame) -> P3 {
        match self {
            Self::X => frame.x,
            Self::Y => frame.y,
            Self::Z => frame.z,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plane {
    #[default]
    Xy,
    Xz,
    Yz,
}
/// Where a point or a line is drawn: one of the family's planes (`Family::planes`, the three datums among them, or a face of one
/// of its reference lines), or one of a point's three planes (Revit's work plane, its Placement Plane). A family's planes are
/// the family's, not the definition's, so working out where one is takes them ([`Planes`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkPlane {
    Plane(PlaneRef),
    Point { point: String, plane: Plane },
}
impl Default for WorkPlane {
    /// Ref. Level, as Revit's template begins.
    fn default() -> Self {
        WorkPlane::Plane(PlaneRef::Plane(crate::family::REF_LEVEL))
    }
}
impl WorkPlane {
    /// Its axes, as `evaluation` has the points and `planes` the family's planes, its Z square to it; none for a point that did
    /// not evaluate, or a plane the family has not.
    pub fn frame(&self, evaluation: &Evaluation, planes: Planes) -> Option<Frame> {
        match self {
            WorkPlane::Plane(r) => planes.frame(r).ok().map(Frame::from),
            WorkPlane::Point { point, plane } => match evaluation.values.get(point.as_str()) {
                Some(Evaluated::Point { frame }) => Some(plane_of(*frame, *plane)),
                _ => None,
            },
        }
    }
}
impl From<crate::family::Frame> for Frame {
    /// A family plane's axes as an adaptive frame: the same origin and axes.
    fn from(f: crate::family::Frame) -> Frame {
        Frame { origin: f.origin, x: f.x, y: f.y, z: f.z }
    }
}
/// Plane `plane` of a point at `f`, as a frame whose XY it is: XZ is (X, Z, -Y), YZ is (Y, Z, X).
pub fn plane_of(f: Frame, plane: Plane) -> Frame {
    match plane {
        Plane::Xy => f,
        Plane::Xz => Frame { x: f.x, y: f.z, z: mul(f.y, -1.), ..f },
        Plane::Yz => Frame { x: f.y, y: f.z, z: f.x, ..f },
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    InterpolateNormals,
    #[default]
    ProjectInterpolatedNormals,
    WorldVertical,
    ProjectWorldZ,
}
/// Where a point on a line is, as Revit's Measurement Type gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measurement {
    /// The line's own parameter: mm along a straight line, mm of the straight distances between its points along a spline, 0 to
    /// the number of segments along a polyline, 0..1 on a Bezier.
    NonNormalizedCurveParameter,
    /// That parameter as a fraction, 0..1.
    #[default]
    #[serde(alias = "parameter")]
    NormalizedCurveParameter,
    /// mm along the line.
    #[serde(alias = "distance")]
    SegmentLength,
    /// The fraction of the line's length, 0..1.
    #[serde(alias = "normalized_length")]
    NormalizedSegmentLength,
    /// mm in a straight line from the end it is measured from.
    ChordLength,
    /// Degrees round an arc or a circle; none of this family's lines is one, so it is refused.
    Angle,
}
/// How an adaptive point's axes are taken once the family is placed: Revit's Orients to, as it was measured in Revit 2025
/// (docs/adaptive-revit-parity.md §1.4). The host is what the point was placed on; with none, the project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrientsTo {
    /// The instance's axes: one direction for the whole instance. Revit's default.
    #[default]
    Instance,
    /// Z the instance's, X from the host's.
    InstanceZThenHost,
    /// The host's axes at the point.
    Host,
    /// The host's axes, flipped when the points are placed winding against the family's.
    HostAndLoopSystem,
    /// The project's axes.
    Global,
    /// Z straight up, X from the host's.
    GlobalZThenHost,
    /// Z the host's, X the instance's laid on the host's XY (else its Y). Not Revit's: a panel's points square to the surface
    /// under each, their X and Y turned as the panel is.
    HostZThenInstance,
    /// Z the host's, X the project's east laid on the host's XY (else its north). Not Revit's.
    HostZThenGlobal,
    /// Z the host's, Y up the host's XY (straight up laid on it), so X is level; on a level host, the host's axes. Not Revit's:
    /// a facade panel's points square to it, their X along it level and their Y up it.
    HostZThenUp,
}
/// A point made adaptive in a file from before Orients to kept the frame it was placed on: the host's.
fn host_orients() -> OrientsTo {
    OrientsTo::Host
}
/// The datums an adaptive point was drawn on before the family had reference planes, the definition's own then: now the
/// family's datum planes, whose frames are the ones these had (Ref. Level the family's xy; Center (Front/Back) x along +x,
/// y up, normal -y; Center (Left/Right) x along +y, y up, normal +x).
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OldDatum {
    Level,
    FrontBack,
    LeftRight,
}
/// A World point's work plane as a file gives it: a plane (`{"plane": guid}`, `{"line": guid, "face": …}`), or a datum's name
/// from before the family had planes.
#[derive(Deserialize)]
#[serde(untagged)]
enum PlaneIn {
    Plane(PlaneRef),
    Datum(OldDatum),
}
fn plane_or_datum<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PlaneRef>, D::Error> {
    use crate::family::{CENTER_FRONT_BACK, CENTER_LEFT_RIGHT, REF_LEVEL};
    Ok(Option::<PlaneIn>::deserialize(d)?.map(|p| match p {
        PlaneIn::Plane(r) => r,
        PlaneIn::Datum(OldDatum::Level) => PlaneRef::Plane(REF_LEVEL),
        PlaneIn::Datum(OldDatum::FrontBack) => PlaneRef::Plane(CENTER_FRONT_BACK),
        PlaneIn::Datum(OldDatum::LeftRight) => PlaneRef::Plane(CENTER_LEFT_RIGHT),
    }))
}
/// What a shape handle may be dragged along: Revit's Constrained, a plane or an axis of the point's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Constrained {
    #[default]
    None,
    PlaneYz,
    PlaneZx,
    PlaneXy,
    AxisX,
    AxisY,
    AxisZ,
}
/// When a point's number or planes show: Revit's Never, When Selected, Always.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    Never,
    WhenSelected,
    Always,
}
/// Revit's Point: a reference point, or an adaptive one clicked when placing (placement) or dragged after (shape handle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointType {
    Reference,
    Placement,
    ShapeHandle,
}
/// What a point shows, its own settings or Revit's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointLook {
    /// Show Placement Number: Always by default on a placement point, Never on any other.
    pub number: Show,
    /// Show Reference Planes: Always by default on an adaptive point, Never on a reference point.
    pub planes: Show,
    /// Visible: whether the point shows when the family is in a project; No by default.
    pub visible: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveLocation {
    #[serde(default)]
    pub measurement: Measurement,
    pub value: Expr,
    #[serde(default)]
    pub from_end: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Host {
    World {
        #[serde(default)]
        frame: Frame,
        /// The family's plane it was drawn on, its Work Plane (none from before work planes): `{"plane": guid}` or
        /// `{"line": guid, "face": …}`, as a form's `host`. Before the family had reference planes, a point named one of three
        /// datums of the definition's own, `"datum": "level" | "front_back" | "left_right"`, which reads as the family's datum
        /// plane of the same frame (`plane_or_datum`).
        #[serde(default, alias = "datum", deserialize_with = "plane_or_datum", skip_serializing_if = "Option::is_none")]
        plane: Option<PlaneRef>,
    },
    /// A placement point: clicked `number`th when the family is placed; `frame` is where the family has it.
    Adaptive {
        number: u32,
        #[serde(default)]
        frame: Frame,
        #[serde(default = "host_orients")]
        orients: OrientsTo,
    },
    /// A shape handle point: not clicked when placing, where the family has it in the instance's axes until it is dragged.
    Handle {
        #[serde(default)]
        frame: Frame,
        #[serde(default)]
        orients: OrientsTo,
        #[serde(default)]
        constrained: Constrained,
    },
    Frame {
        point: String,
    },
    Plane {
        point: String,
        #[serde(default)]
        plane: Plane,
    },
    Curve {
        curve: String,
        location: CurveLocation,
        #[serde(default)]
        orientation: Orientation,
    },
    Face {
        form: String,
        topology: String,
        face: usize,
        barycentric: [Expr; 3],
    },
    Edge {
        form: String,
        topology: String,
        edge: usize,
        parameter: Expr,
    },
    Vertex {
        form: String,
        topology: String,
        vertex: usize,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Point {
        host: Host,
        #[serde(default)]
        transform: Transform,
    },
    Line {
        a: String,
        b: String,
    },
    Polyline {
        points: Vec<String>,
        #[serde(default)]
        closed: bool,
    },
    Bezier {
        points: [String; 4],
    },
    /// A smooth curve through its points in turn, as Revit's Spline Through Points ([`spline`]); closed, round to the first.
    Spline {
        points: Vec<String>,
        #[serde(default)]
        closed: bool,
    },
    /// A circle about point `centre`, in plane `plane` of it, as Revit's Circle ([`conic`]).
    Circle {
        centre: String,
        #[serde(default)]
        plane: Plane,
        radius: Expr,
    },
    /// An arc from point `start` through point `through` to point `end`, as Revit's Center-ends Arc leaves one.
    Arc {
        start: String,
        through: String,
        end: String,
    },
    /// An ellipse about point `centre`, in plane `plane` of it, as Revit's Ellipse: `radii` mm along its two axes, the first
    /// turned `rotation` degrees from the plane's X.
    Ellipse {
        centre: String,
        #[serde(default)]
        plane: Plane,
        radii: [Expr; 2],
        #[serde(default)]
        rotation: Expr,
    },
    Intersection {
        a: String,
        #[serde(default)]
        axis_a: Axis,
        b: String,
        #[serde(default)]
        axis_b: Axis,
        #[serde(default)]
        forward_only: bool,
    },
    /// The surface a closed chain of curves spans: one curve, or several that meet end to end ([`Chain`]).
    Patch {
        chain: Chain,
    },
    /// A chain of curves carried `distance` mm: closed, a solid; open, a surface.
    Extrude {
        chain: Chain,
        distance: Expr,
        #[serde(default)]
        direction: Option<P3>,
    },
    Loft {
        profiles: Vec<Chain>,
    },
    /// A profile carried along the chain `path` (the rail), as Revit's Sweep: square to the path, its Y the path's up (the Z of
    /// the points it runs through), mitred where the path turns. The profile is one of the two: `profile`, one loaded into the
    /// family by its name ([`Definition::profiles`]), or `section`, a chain of curves drawn in the family square to the path
    /// (closed, a solid; open, a surface), read where it is drawn. A file from before sections has `profile` only.
    Sweep {
        path: Chain,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        profile: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<Chain>,
    },
    /// Two or more closed chains of curves (`sections`) drawn in the family square to the open chain `path` (the rail), the
    /// form blending from each to the next along it, as Revit's Swept Blend ([`blend`]): each read where it is drawn, as a
    /// sweep reads its section, and taken in the order they stand along the rail, whatever order they are listed in; both
    /// ends capped, a solid.
    SweptBlend {
        path: Chain,
        sections: Vec<Chain>,
    },
    /// A chain of curves (`profile`) turned about a straight line of the family (`axis`: a line, or an open polyline of two
    /// points), as Revit's Revolve: from `start` to `end` degrees, right-handed about the axis run from its first point to its
    /// second, 0 where the profile is drawn; all the way round by default. Closed, a solid; open, a surface, or a solid when both
    /// its ends lie on the axis and it turns all the way round ([`revolve`]).
    Revolve {
        profile: Chain,
        axis: String,
        #[serde(default = "revolve::no_turn")]
        start: Expr,
        #[serde(default = "revolve::whole_turn")]
        end: Expr,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    #[serde(default)]
    pub void: bool,
    #[serde(default)]
    pub material: String,
    /// A form: whether it shows (a formula; none, it shows). A point: Revit's Visible, whether it shows in a project.
    #[serde(default)]
    pub visible: Option<Expr>,
    /// A point's Show Placement Number; none, Revit's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_number: Option<Show>,
    /// A point's Show Reference Planes; none, Revit's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_planes: Option<Show>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub operation: Operation,
    #[serde(default)]
    pub appearance: Appearance,
}
impl Node {
    pub fn dependencies(&self) -> Vec<&str> {
        match &self.operation {
            Operation::Point { host, .. } => match host {
                Host::World { .. } | Host::Adaptive { .. } | Host::Handle { .. } => vec![],
                Host::Frame { point } | Host::Plane { point, .. } => vec![point],
                Host::Curve { curve, .. } => vec![curve],
                Host::Face { form, .. } | Host::Edge { form, .. } | Host::Vertex { form, .. } => vec![form],
            },
            Operation::Line { a, b } | Operation::Intersection { a, b, .. } => vec![a, b],
            Operation::Polyline { points, .. } | Operation::Spline { points, .. } => points.iter().map(String::as_str).collect(),
            Operation::Bezier { points } => points.iter().map(String::as_str).collect(),
            Operation::Circle { centre, .. } | Operation::Ellipse { centre, .. } => vec![centre],
            Operation::Arc { start, through, end } => vec![start, through, end],
            Operation::Patch { chain } | Operation::Extrude { chain, .. } => chain.ids().iter().map(String::as_str).collect(),
            Operation::Sweep { path, section, .. } => {
                path.ids().iter().chain(section.iter().flat_map(|s| s.ids())).map(String::as_str).collect()
            }
            Operation::SweptBlend { path, sections } => {
                path.ids().iter().chain(sections.iter().flat_map(|s| s.ids())).map(String::as_str).collect()
            }
            Operation::Loft { profiles } => profiles.iter().flat_map(|c| c.ids()).map(String::as_str).collect(),
            Operation::Revolve { profile, axis, .. } => {
                profile.ids().iter().map(String::as_str).chain(std::iter::once(axis.as_str())).collect()
            }
        }
    }
    /// Whether it is a curve a form can be made of and a point hosted on: a line, a polyline, a spline, a Bezier, a circle, an
    /// arc or an ellipse.
    pub fn is_curve(&self) -> bool {
        matches!(
            self.operation,
            Operation::Line { .. }
                | Operation::Polyline { .. }
                | Operation::Bezier { .. }
                | Operation::Spline { .. }
                | Operation::Circle { .. }
                | Operation::Arc { .. }
                | Operation::Ellipse { .. }
        )
    }
    pub fn is_form(&self) -> bool {
        matches!(
            self.operation,
            Operation::Patch { .. }
                | Operation::Extrude { .. }
                | Operation::Loft { .. }
                | Operation::Sweep { .. }
                | Operation::SweptBlend { .. }
                | Operation::Revolve { .. }
        )
    }
    /// What this point shows, its own settings or Revit's defaults for its type.
    pub fn look(&self) -> PointLook {
        let (placement, adaptive) = match &self.operation {
            Operation::Point { host: Host::Adaptive { .. }, .. } => (true, true),
            Operation::Point { host: Host::Handle { .. }, .. } => (false, true),
            _ => (false, false),
        };
        let a = &self.appearance;
        PointLook {
            number: a.show_number.unwrap_or(if placement { Show::Always } else { Show::Never }),
            planes: a.show_planes.unwrap_or(if adaptive { Show::Always } else { Show::Never }),
            visible: matches!(a.visible, Some(Expr::Number(n)) if n != 0.),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    #[serde(default, deserialize_with = "numbered")]
    pub frames: BTreeMap<u32, Frame>,
    /// Human-readable context provenance only; never substitutes for the captured frames.
    #[serde(default)]
    pub context: String,
    /// Persistent source references of a captured context snapshot (not live constraints).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "numbered")]
    pub bindings: BTreeMap<u32, ContextHost>,
    /// The shape handles dragged in this instance, by the point's id; the others stay where the family has them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub handles: BTreeMap<String, Frame>,
    /// What each point stands on in the project, by its number: it stands where that puts it, and follows it
    /// ([`divided::keep`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "numbered")]
    pub hosts: BTreeMap<u32, divided::PointHost>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextHost {
    pub component: crate::model::Guid,
    pub host: Host,
}
// Element's internally tagged serde representation buffers map keys as strings.
// Read those explicitly so modify/open and direct JSON deserialization agree.
fn numbered<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<BTreeMap<u32, T>, D::Error> {
    let values = BTreeMap::<String, T>::deserialize(deserializer)?;
    values.into_iter().map(|(key, value)| key.parse::<u32>().map(|n| (n, value)).map_err(serde::de::Error::custom)).collect()
}
impl Placement {
    /// Its frames, given in the project, in the axes of a component standing on `root` (mirrored or not); the rest kept.
    pub fn into_local(&self, root: Frame, mirrored: bool) -> Result<Self, String> {
        let frames = self.frames.iter().map(|(n, f)| f.into_local(root, mirrored).map(|f| (*n, f))).collect::<Result<_, String>>()?;
        let handles =
            self.handles.iter().map(|(id, f)| f.into_local(root, mirrored).map(|f| (id.clone(), f))).collect::<Result<_, String>>()?;
        Ok(Self { frames, handles, ..self.clone() })
    }
    pub fn check(&self) -> Result<(), String> {
        for (number, frame) in &self.frames {
            if *number == 0 {
                return Err("Placement numbers start at 1".into());
            }
            frame.checked().map_err(|e| format!("placement {number}: {e}"))?;
        }
        if self.handles.len() > MAX_NODES {
            return Err(format!("A placement has at most {MAX_NODES} shape handles"));
        }
        if self.hosts.len() > MAX_NODES || self.hosts.contains_key(&0) {
            return Err(format!("A placement's points on hosts are numbered from 1, at most {MAX_NODES} of them"));
        }
        for (id, frame) in &self.handles {
            frame.checked().map_err(|e| format!("shape handle `{id}`: {e}"))?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// Editable test placement: what a component placed without frames of its own stands on (`Component::adaptive` None);
    /// one with frames of its own never reads it.
    #[serde(default)]
    pub preview: Placement,
    /// The profiles loaded into the family, for its sweeps (Revit's loaded profile families), each by its name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<LoadedProfile>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub node: String,
    pub code: String,
    pub message: String,
    pub path: Vec<String>,
    pub warning: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub controls: Vec<Frame>,
    pub closed: bool,
    pub bezier: bool,
    /// Smooth through its controls ([`spline`]) rather than straight from one to the next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spline: bool,
    /// A circle, an arc or an ellipse ([`Conic`]): its controls are its ends, or, closed, its four quarters, for the up along it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conic: Option<Conic>,
}
impl Curve {
    /// `conic` as a curve; a closed one's controls its quarters, each with the axes of `frames`' first, an open one's `frames`.
    fn of_conic(conic: Conic, frames: &[Frame], closed: bool) -> Curve {
        let controls = match frames.first() {
            Some(f) if closed => (0..4).map(|k| Frame { origin: conic.point(k as f64 / 4.), ..*f }).collect(),
            _ => frames.to_vec(),
        };
        Curve { controls, closed, bezier: false, spline: false, conic: Some(conic) }
    }
    /// Whether it bends between its controls: a Bezier, a spline, a circle, an arc or an ellipse, not a line or a polyline.
    pub fn bends(&self) -> bool {
        self.bezier || self.spline || self.conic.is_some()
    }
    /// How many spans it has between its controls: a polyline's or a spline's segments (a Bezier, a circle, an arc and an ellipse
    /// are one).
    fn spans(&self) -> usize {
        if self.bezier || self.conic.is_some() { 1 } else { spline::spans(self.controls.len(), self.closed) }
    }
    fn origins(&self) -> Vec<P3> {
        self.controls.iter().map(|f| f.origin).collect()
    }
    /// It fitted, to read many places along it: a spline is worked out from all its points, once.
    pub(crate) fn walk(&self) -> Walk<'_> {
        Walk { curve: self, spline: self.spline.then(|| spline::Spline::through(&self.origins(), self.closed)) }
    }
    pub fn point(&self, t: f64) -> P3 {
        self.walk().point(t)
    }
    fn tangent(&self, t: f64) -> Result<P3, String> {
        self.walk().tangent(t)
    }
    /// The parameters it is drawn and built with a point at, from 0 to 1 (a closed one's 1 its first point again).
    pub(crate) fn marks(&self) -> Vec<f64> {
        let even = |n: usize| (0..=n).map(|i| i as f64 / n as f64).collect();
        match &self.conic {
            Some(c) => even(c.steps()),
            None if self.bezier => even(64),
            None if self.spline => spline::Spline::through(&self.origins(), self.closed).marks(spline::steps(self.spans(), self.closed)),
            None => even(self.spans().max(1)),
        }
    }
    /// The parameter a fraction `f` of the way along piece `piece` of it as it is drawn ([`Curve::samples`]).
    fn drawn_at(marks: &[f64], piece: usize, f: f64) -> f64 {
        match (marks.get(piece), marks.get(piece + 1)) {
            (Some(a), Some(b)) => a + (b - a) * f,
            _ => 1.,
        }
    }
    /// Where a sweep's profile stands along it, and the up there: a polyline's controls and their Z; any other curve's
    /// points as they are drawn, the up turned from one control's Z to the next's.
    fn stations(&self) -> Result<Vec<(P3, P3)>, String> {
        if !self.bends() {
            return Ok(self.controls.iter().map(|f| (f.origin, f.z)).collect());
        }
        let mut marks = self.marks();
        if self.closed {
            marks.pop();
        }
        let walk = self.walk();
        marks.into_iter().map(|t| Ok((walk.point(t), walk.normals(t)?.0))).collect()
    }
    /// Its two ends and the ways it leaves them, for Tab's chain of lines ([`crate::chain`]); none for a closed one, which has no
    /// free ends.
    pub fn chain_ends(&self) -> Option<crate::chain::ChainEnds<P3>> {
        let least = if self.bezier { 4 } else { 2 };
        if self.closed || self.controls.len() < least {
            return None;
        }
        let (a, b) = (self.point(0.), self.point(1.));
        if norm(sub(b, a)) <= crate::chain::CHAIN_JOIN_TOL {
            return None;
        }
        Some(crate::chain::ChainEnds { a, b, ta: self.tangent(0.).ok()?, tb: mul(self.tangent(1.).ok()?, -1.), closed: false })
    }
    fn normals(&self, t: f64) -> Result<(P3, P3, bool), String> {
        self.walk().normals(t)
    }
    pub fn samples(&self) -> Vec<P3> {
        if let Some(c) = &self.conic {
            let n = c.steps();
            (0..if self.closed { n } else { n + 1 }).map(|i| c.point(i as f64 / n as f64)).collect()
        } else if self.bezier {
            (0..=64).map(|i| self.point(i as f64 / 64.)).collect()
        } else if self.spline {
            spline::samples(&self.origins(), self.closed)
        } else {
            self.origins()
        }
    }
    /// How far from its start `value`, a length along it or a fraction of its `total`, is, as `location` measures it.
    fn along(&self, value: f64, total: f64, location: &CurveLocation) -> Result<f64, String> {
        let distance = if location.measurement == Measurement::NormalizedSegmentLength {
            if !(0. ..=1.).contains(&value) {
                return Err("Normalized arc length must be between 0 and 1".into());
            }
            value * total
        } else {
            value
        };
        if !(0. ..=total).contains(&distance) {
            return Err(format!("Distance {distance} mm is outside curve length {total} mm"));
        }
        Ok(if location.from_end { total - distance } else { distance })
    }
    fn parameter(&self, location: &CurveLocation, values: &BTreeMap<String, Val>) -> Result<f64, String> {
        let value = read(&location.value, values)?;
        let flip = |t: f64| if location.from_end { 1. - t } else { t };
        match location.measurement {
            Measurement::NormalizedCurveParameter => {
                if !(0. ..=1.).contains(&value) {
                    return Err("Normalized curve parameter must be between 0 and 1".into());
                }
                return Ok(flip(value));
            }
            Measurement::NonNormalizedCurveParameter => {
                // A straight line's parameter runs along it in mm, a spline's over the distances between its points in mm, a
                // polyline's over its segments, a Bezier's 0..1, and a circle's, an arc's or an ellipse's the radians turned.
                let domain = if let Some(c) = &self.conic {
                    c.sweep
                } else if self.bezier {
                    1.
                } else if self.spline {
                    spline::Spline::through(&self.origins(), self.closed).total()
                } else if self.controls.len() == 2 && !self.closed {
                    norm(sub(self.controls[1].origin, self.controls[0].origin))
                } else if self.closed {
                    self.controls.len() as f64
                } else {
                    (self.controls.len() - 1) as f64
                };
                if !(0. ..=domain).contains(&value) || domain < EPS {
                    return Err(format!("Curve parameter must be between 0 and {domain}"));
                }
                return Ok(flip(value / domain));
            }
            Measurement::ChordLength => {
                if value < 0. {
                    return Err("A chord length is not negative".into());
                }
                // The first place, from the end measured from, that far away in a straight line.
                let walk = self.walk();
                let start = walk.point(flip(0.));
                let chord = |t: f64| norm(sub(walk.point(flip(t)), start));
                const STEPS: usize = 1024;
                let mut previous = 0.;
                for i in 1..=STEPS {
                    let t = i as f64 / STEPS as f64;
                    if chord(t) >= value - 1e-9 {
                        let (mut lo, mut hi) = (previous, t);
                        for _ in 0..60 {
                            let mid = 0.5 * (lo + hi);
                            if chord(mid) >= value { hi = mid } else { lo = mid }
                        }
                        return Ok(flip(hi));
                    }
                    previous = t;
                }
                return Err(format!("No place on the line is {value} mm from its end in a straight line"));
            }
            Measurement::Angle => {
                let Some(c) = self.conic.as_ref().filter(|c| c.radius().is_some()) else {
                    return Err("An angle places a point on an arc or a circle, and this line is neither".into());
                };
                let turn = c.sweep.to_degrees();
                if !(0. ..=turn + 1e-9).contains(&value) {
                    return Err(format!("An angle on this curve is between 0 and {turn} degrees"));
                }
                return Ok(flip((value / turn).min(1.)));
            }
            Measurement::SegmentLength | Measurement::NormalizedSegmentLength => {}
        }
        // Where it is measured, along a fine polyline: a straight line and a polyline from corner to corner.
        let even = |n: usize| (0..=n).map(|i| i as f64 / n as f64).collect::<Vec<f64>>();
        let marks = if let Some(c) = &self.conic {
            // Round a circle or an arc the parameter runs as the length does; an ellipse is measured along a fine polyline.
            if let Some(r) = c.radius() {
                let total = r * c.sweep;
                return self.along(value, total, location).map(|d| (d / total).clamp(0., 1.));
            }
            even(2048)
        } else if self.bezier {
            even(256)
        } else if self.spline {
            spline::Spline::through(&self.origins(), self.closed).marks(32)
        } else {
            even(self.spans().max(1))
        };
        let n = marks.len() - 1;
        let walk = self.walk();
        let mut lengths = vec![0.];
        for i in 1..=n {
            lengths.push(lengths[i - 1] + norm(sub(walk.point(marks[i]), walk.point(marks[i - 1]))));
        }
        let total = lengths[n];
        if total < EPS {
            return Err("Curve length is zero".into());
        }
        let distance = self.along(value, total, location)?;
        let i = (1..=n).find(|i| lengths[*i] >= distance).unwrap_or(n);
        let span = lengths[i] - lengths[i - 1];
        Ok(Self::drawn_at(&marks, i - 1, if span < EPS { 0. } else { (distance - lengths[i - 1]) / span }))
    }
}
/// A curve being read at one place after another ([`Curve::walk`]).
pub(crate) struct Walk<'a> {
    curve: &'a Curve,
    spline: Option<spline::Spline>,
}
impl Walk<'_> {
    /// The span parameter `t` (0..1 over the whole curve) falls in, and how far along it.
    fn locate(&self, t: f64) -> (usize, f64) {
        if let Some(s) = &self.spline {
            return s.locate(t);
        }
        let segments = self.curve.spans().max(1);
        let q = (t.clamp(0., 1.) * segments as f64).min(segments as f64);
        let index = (q.floor() as usize).min(segments - 1);
        (index, q - index as f64)
    }
    pub(crate) fn point(&self, t: f64) -> P3 {
        let c = self.curve;
        if let Some(conic) = &c.conic {
            return conic.point(t);
        }
        if let Some(s) = &self.spline {
            return s.at(t).0;
        }
        let p = &c.controls;
        if c.bezier {
            let u = 1. - t;
            return add(
                add(mul(p[0].origin, u * u * u), mul(p[1].origin, 3. * u * u * t)),
                add(mul(p[2].origin, 3. * u * t * t), mul(p[3].origin, t * t * t)),
            );
        }
        let (i, f) = self.locate(t);
        add(mul(p[i].origin, 1. - f), mul(p[(i + 1) % p.len()].origin, f))
    }
    fn tangent(&self, t: f64) -> Result<P3, String> {
        let c = self.curve;
        if let Some(conic) = &c.conic {
            return unit(conic.tangent(t));
        }
        if let Some(s) = &self.spline {
            return unit(s.at(t).1);
        }
        let p = &c.controls;
        if c.bezier {
            let u = 1. - t;
            return unit(add(
                add(mul(sub(p[1].origin, p[0].origin), 3. * u * u), mul(sub(p[2].origin, p[1].origin), 6. * u * t)),
                mul(sub(p[3].origin, p[2].origin), 3. * t * t),
            ));
        }
        let (i, _) = self.locate(t);
        unit(sub(p[(i + 1) % p.len()].origin, p[i].origin))
    }
    /// The up along it at `t`, turned from one control's Z to the next's; the X between theirs; and whether the two ups were
    /// opposite, so that it had to be chosen.
    fn normals(&self, t: f64) -> Result<(P3, P3, bool), String> {
        let c = self.curve;
        let (a, b, f) = if c.bezier {
            (c.controls[0], c.controls[3], t)
        } else {
            let (i, f) = if self.spline.is_some() {
                self.locate(t)
            } else {
                let n = if c.closed { c.controls.len() } else { c.controls.len() - 1 };
                let q = t * n as f64;
                let i = (q.floor() as usize).min(n - 1);
                (i, q - i as f64)
            };
            (c.controls[i], c.controls[(i + 1) % c.controls.len()], f)
        };
        let (z, fallback) = frame::interpolate_normal(a.z, b.z, f)?;
        Ok((z, add(mul(a.x, 1. - f), mul(b.x, f)), fallback))
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Evaluated {
    Point { frame: Frame },
    Curve { curve: Curve },
    Form { mesh: Mesh, appearance: Appearance },
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Evaluation {
    /// Fully resolved type and instance parameters, sufficient for exact standalone replay.
    #[serde(with = "replay_parameters")]
    pub parameters: BTreeMap<String, Val>,
    pub values: BTreeMap<String, Evaluated>,
    pub order: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub placement: Placement,
    /// The instance's own axes: the rotation that best takes the family's placement points onto the placed ones, and where
    /// that puts the family's origin. Revit's "instance" in Orients to.
    #[serde(default)]
    pub instance: Frame,
    /// The project's axes in the placement's: what Global and Host Z then Global orient to. A family's own in the family; a
    /// component's turned back by its own turn (and mirrored with it), since its placement is held in its own axes: its angle,
    /// less the turn of a link that brought it in (`Model::component_project`).
    #[serde(default)]
    pub project: Frame,
    /// Which way the family's placement points wind and which way the placed ones do (each a Newell normal); none when there
    /// are fewer than three or they are in a line.
    #[serde(skip)]
    winding: Option<(P3, P3)>,
    /// Each extrusion's side of its profile's loop where the family has its points, by its node: true when it goes the way
    /// they wind (`geometry::sense`). Placed anywhere, it keeps that side: clicked the other way round, a panel turns over.
    #[serde(skip)]
    senses: BTreeMap<String, bool>,
}
// A replay carries no family parameter declarations. Distinguish a price from text containing the same decimal.
mod replay_parameters {
    use super::*;
    use crate::family::Currency;

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Saved<T> {
        Price { currency: Currency },
        Other(T),
    }

    pub(super) fn serialize<S: serde::Serializer>(values: &BTreeMap<String, Val>, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(values.iter().map(|(name, val)| {
            let saved = match val {
                Val::Currency(price) => Saved::Price { currency: *price },
                _ => Saved::Other(val),
            };
            (name, saved)
        }))
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Val>, D::Error> {
        let values = BTreeMap::<String, Saved<Val>>::deserialize(d)?;
        Ok(values
            .into_iter()
            .map(|(name, saved)| {
                let val = match saved {
                    Saved::Price { currency } => Val::Currency(currency),
                    Saved::Other(value) => value,
                };
                (name, val)
            })
            .collect())
    }
}

impl Evaluation {
    pub fn replay(&self, definition: &Definition) -> Evaluation {
        definition.evaluate_in(&self.parameters, &self.placement, self.project)
    }
    pub fn host_frame(&self, host: &Host) -> Result<Frame, String> {
        match host {
            Host::Frame { point: id } => point(self, id),
            Host::Face { form, topology, face, barycentric } => {
                mesh(self, form, topology)?.face_frame(*face, read3(barycentric, &self.parameters)?)
            }
            Host::Edge { form, topology, edge, parameter } => {
                mesh(self, form, topology)?.edge_frame(*edge, read(parameter, &self.parameters)?)
            }
            Host::Vertex { form, topology, vertex } => mesh(self, form, topology)?.vertex_frame(*vertex),
            _ => Err("Context capture requires an evaluated point or mesh subelement reference".into()),
        }
    }
    pub fn failed(&self) -> bool {
        self.diagnostics.iter().any(|d| !d.warning)
    }
    pub fn pieces(&self) -> Vec<Piece> {
        self.compose().0
    }
    fn compose(&self) -> (Vec<Piece>, Vec<Diagnostic>) {
        let mut out = Vec::<Piece>::new();
        let mut diagnostics = Vec::new();
        let mut meter = crate::csg::Meter::default();
        for id in &self.order {
            if let Some(Evaluated::Form { mesh, appearance }) = self.values.get(id) {
                if appearance.visible == Some(Expr::Number(0.)) {
                    continue;
                }
                if appearance.void {
                    if !mesh.closed {
                        diagnostics.push(Diagnostic {
                            node: id.clone(),
                            code: "composition".into(),
                            message: "A void requires a closed solid".into(),
                            path: vec![id.clone()],
                            warning: false,
                        });
                        continue;
                    }
                    // Commit each void atomically: preserve all preceding solids when subtraction fails.
                    let cuts = out
                        .iter()
                        .map(|piece| crate::csg::subtract(&piece.tris, &mesh.triangles(), &mut meter))
                        .collect::<Result<Vec<_>, _>>();
                    match cuts {
                        Ok(cuts) => {
                            for (piece, cut) in out.iter_mut().zip(cuts) {
                                // A mesh's, all one face (GEO-2b).
                                (piece.faces, piece.keys) = (vec![0; cut.len()], vec![crate::family::FormFace::All]);
                                piece.tris = cut;
                            }
                        }
                        Err(message) => diagnostics.push(Diagnostic {
                            node: id.clone(),
                            code: "composition".into(),
                            message,
                            path: vec![id.clone()],
                            warning: false,
                        }),
                    }
                } else {
                    out.push(mesh.piece(appearance.material.clone()));
                }
            }
        }
        (out, diagnostics)
    }
}
pub fn read(expr: &Expr, values: &BTreeMap<String, Val>) -> Result<f64, String> {
    let n = match expr {
        Expr::Number(n) => *n,
        Expr::Formula(s) if s.chars().count() > crate::family::MAX_FORMULA => {
            return Err("Adaptive formula exceeds the formula length budget".into());
        }
        Expr::Formula(s) => crate::family::eval(s, &mut |key| match values.get(key) {
            Some(Val::Number(n)) => Ok(*n),
            Some(Val::Currency(n)) => Ok(n.number()),
            _ => Err(format!("Unknown numeric parameter `{key}`")),
        })?,
    };
    if !n.is_finite() || n.abs() > 1e9 { Err("Expression result is non-finite or out of range".into()) } else { Ok(n) }
}
fn read3(expr: &[Expr; 3], values: &BTreeMap<String, Val>) -> Result<P3, String> {
    Ok([read(&expr[0], values)?, read(&expr[1], values)?, read(&expr[2], values)?])
}
impl Definition {
    /// Each point drawn on one of the family's planes, and that plane: its Work Plane.
    pub fn work_plane_refs(&self) -> Vec<(&str, PlaneRef)> {
        self.nodes
            .iter()
            .filter_map(|n| match &n.operation {
                Operation::Point { host: Host::World { plane: Some(r), .. }, .. } => Some((n.id.as_str(), *r)),
                _ => None,
            })
            .collect()
    }
    /// The points drawn on the family's plane or reference line `guid`.
    pub fn drawn_on(&self, guid: crate::ids::Guid) -> Vec<&str> {
        self.work_plane_refs().into_iter().filter(|(_, r)| r.guid() == guid).map(|(id, _)| id).collect()
    }
    /// Each family plane a point is drawn on, given to `f`, which may name another (a plane given a new GUID).
    pub fn work_planes_mut(&mut self, f: &mut dyn FnMut(&mut PlaneRef)) {
        for n in &mut self.nodes {
            if let Operation::Point { host: Host::World { plane: Some(r), .. }, .. } = &mut n.operation {
                f(r);
            }
        }
    }
    /// Each expression of it, given to `f`: a point's offset and rotation, where it is along a line or an edge and on a face,
    /// an extrusion's distance, a circle's or an ellipse's radii, and whether an element shows. These are where Associate Family Parameter ties a value to a
    /// family parameter, by naming it in a formula.
    pub fn exprs_mut(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        for n in &mut self.nodes {
            match &mut n.operation {
                Operation::Point { host, transform } => {
                    transform.offset.iter_mut().chain(&mut transform.rotation).for_each(&mut *f);
                    match host {
                        Host::Curve { location, .. } => f(&mut location.value),
                        Host::Face { barycentric, .. } => barycentric.iter_mut().for_each(&mut *f),
                        Host::Edge { parameter, .. } => f(parameter),
                        _ => {}
                    }
                }
                Operation::Extrude { distance, .. } => f(distance),
                Operation::Circle { radius, .. } => f(radius),
                Operation::Ellipse { radii, rotation, .. } => {
                    radii.iter_mut().for_each(&mut *f);
                    f(rotation);
                }
                Operation::Revolve { start, end, .. } => {
                    f(start);
                    f(end);
                }
                _ => {}
            }
            n.appearance.visible.iter_mut().for_each(&mut *f);
        }
    }
    /// Each expression of it, as [`Definition::exprs_mut`] gives them, with the id of the element that holds it.
    pub fn exprs(&self) -> Vec<(&str, &Expr)> {
        let mut out = Vec::new();
        for n in &self.nodes {
            let id = n.id.as_str();
            match &n.operation {
                Operation::Point { host, transform } => {
                    out.extend(transform.offset.iter().chain(&transform.rotation).map(|e| (id, e)));
                    match host {
                        Host::Curve { location, .. } => out.push((id, &location.value)),
                        Host::Face { barycentric, .. } => out.extend(barycentric.iter().map(|e| (id, e))),
                        Host::Edge { parameter, .. } => out.push((id, parameter)),
                        _ => {}
                    }
                }
                Operation::Extrude { distance, .. } => out.push((id, distance)),
                Operation::Circle { radius, .. } => out.push((id, radius)),
                Operation::Ellipse { radii, rotation, .. } => out.extend(radii.iter().chain([rotation]).map(|e| (id, e))),
                Operation::Revolve { start, end, .. } => out.extend([(id, start), (id, end)]),
                _ => {}
            }
            out.extend(n.appearance.visible.iter().map(|e| (id, e)));
        }
        out
    }
    /// Family parameter `old` named `new` wherever it names it: its formulas (`renamed` gives a formula's new text) and, when
    /// `old` is a material parameter (`material`), the forms made of it.
    pub fn rename_parameter(&mut self, old: &str, new: &str, material: bool, renamed: &dyn Fn(&str) -> String) {
        self.exprs_mut(&mut |e| {
            if let Expr::Formula(text) = e {
                *text = renamed(text);
            }
        });
        if material {
            for n in self.nodes.iter_mut().filter(|n| n.appearance.material == old) {
                n.appearance.material = new.to_string();
            }
        }
    }
    /// `placement` with a frame for every adaptive point: its own, else the one the point has in this definition.
    pub fn completed(&self, placement: &Placement) -> Placement {
        let mut out = placement.clone();
        for node in &self.nodes {
            if let Operation::Point { host: Host::Adaptive { number, frame, .. }, .. } = &node.operation {
                out.frames.entry(*number).or_insert(*frame);
            }
        }
        out
    }
    /// The placement points, in number order: where the family has each, and where `placement` puts it.
    fn placed(&self, placement: &Placement) -> Vec<(Frame, Frame)> {
        let mut points: Vec<(u32, Frame)> = self
            .nodes
            .iter()
            .filter_map(|n| match &n.operation {
                Operation::Point { host: Host::Adaptive { number, frame, .. }, .. } => Some((*number, *frame)),
                _ => None,
            })
            .collect();
        points.sort_by_key(|p| p.0);
        points.into_iter().map(|(n, f)| (f, placement.frames.get(&n).copied().unwrap_or(f))).collect()
    }
    pub fn check(&self) -> Result<(), String> {
        if self.nodes.len() > MAX_NODES {
            return Err(format!("Adaptive family exceeds {MAX_NODES} nodes"));
        }
        self.preview.check()?;
        let mut ids = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        for node in &self.nodes {
            if node.id.is_empty() || node.id.len() > 128 || !ids.insert(node.id.as_str()) {
                return Err(format!("Adaptive node ID `{}` is empty, too long or duplicated", node.id));
            }
            match &node.operation {
                Operation::Point { host: Host::Adaptive { number, frame, .. }, .. } => {
                    if *number == 0 || !numbers.insert(*number) {
                        return Err("Adaptive numbers must be unique and start at 1".into());
                    }
                    frame.checked()?;
                }
                Operation::Point { host: Host::Handle { frame, .. }, .. } => {
                    frame.checked()?;
                }
                _ => {}
            }
        }
        for node in &self.nodes {
            let chains: Vec<&Chain> = match &node.operation {
                Operation::Patch { chain } | Operation::Extrude { chain, .. } => vec![chain],
                Operation::Sweep { path, section, .. } => std::iter::once(path).chain(section).collect(),
                Operation::SweptBlend { path, sections } => std::iter::once(path).chain(sections).collect(),
                Operation::Loft { profiles } => profiles.iter().collect(),
                Operation::Revolve { profile, .. } => vec![profile],
                _ => vec![],
            };
            for chain in chains {
                let ids = chain.ids();
                if ids.is_empty() || ids.len() > MAX_NODES || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
                    return Err(format!(
                        "Form `{}` names no curve, more than {MAX_NODES}, or one twice in a chain: name each curve it is made of once",
                        node.id
                    ));
                }
            }
            if let Operation::Revolve { profile, axis, .. } = &node.operation
                && profile.ids().contains(axis)
            {
                return Err(format!(
                    "Revolve `{}` has curve `{axis}` as both profile and axis: draw the axis apart from the profile",
                    node.id
                ));
            }
            // A swept blend's sections, two or more (how many it may have at most is checked when it is made and built, as a
            // loft's profiles are), each of curves of its own, none of them the rail's.
            if let Operation::SweptBlend { path, sections } = &node.operation {
                if sections.len() < 2 {
                    return Err(format!(
                        "Swept blend `{}` has {} section{}: give it two or more, each a closed loop drawn square to its rail",
                        node.id,
                        sections.len(),
                        if sections.len() == 1 { "" } else { "s" }
                    ));
                }
                let rail: BTreeSet<&String> = path.ids().iter().collect();
                let mut seen = BTreeSet::new();
                for id in sections.iter().flat_map(|s| s.ids()) {
                    if rail.contains(id) {
                        return Err(format!(
                            "Swept blend `{}` has curve `{id}` as both rail and section: draw the sections apart from the rail",
                            node.id
                        ));
                    }
                    if !seen.insert(id) {
                        return Err(format!(
                            "Swept blend `{}` has curve `{id}` in two sections: give each section curves of its own",
                            node.id
                        ));
                    }
                }
            }
            for dependency in node.dependencies() {
                if !ids.contains(dependency) {
                    return Err(format!("Node `{}` references missing `{dependency}`", node.id));
                }
            }
        }
        if self.profiles.len() > sweep::MAX_PROFILES {
            return Err(format!("A family has at most {} loaded profiles", sweep::MAX_PROFILES));
        }
        let mut names = BTreeSet::new();
        for p in &self.profiles {
            p.check()?;
            if !names.insert(p.name.as_str()) {
                return Err(format!("Two profiles loaded into the family are named `{}`: give each its own name", p.name));
            }
        }
        for node in &self.nodes {
            let Operation::Sweep { path, profile, section } = &node.operation else { continue };
            match section {
                Some(_) if !profile.is_empty() => {
                    return Err(format!(
                        "Sweep `{}` carries loaded profile `{profile}` and a section drawn in the family: give it one of the two",
                        node.id
                    ));
                }
                Some(section) => {
                    if let Some(both) = section.ids().iter().find(|id| path.ids().contains(id)) {
                        return Err(format!(
                            "Sweep `{}` has curve `{both}` as both rail and section: draw the section apart from the rail",
                            node.id
                        ));
                    }
                }
                None if profile.is_empty() => {
                    return Err(format!(
                        "Sweep `{}` has no profile: give it `profile`, one loaded into the family, or `section`, curves drawn \
                         in the family square to its path",
                        node.id
                    ));
                }
                None if !names.contains(profile.as_str()) => {
                    return Err(format!(
                        "Sweep `{}` carries profile `{profile}`, which isn't loaded into the family: load it first",
                        node.id
                    ));
                }
                None => {}
            }
        }
        fn visit<'a>(
            id: &'a str,
            nodes: &BTreeMap<&str, &'a Node>,
            path: &mut Vec<&'a str>,
            done: &mut BTreeSet<&'a str>,
        ) -> Result<(), String> {
            if done.contains(id) {
                return Ok(());
            }
            if path.len() >= 128 {
                return Err("Adaptive dependency depth exceeds 128".into());
            }
            if path.contains(&id) {
                return Err(format!("Adaptive dependency cycle: {} -> {id}", path.join(" -> ")));
            }
            path.push(id);
            if let Some(node) = nodes.get(id) {
                for dependency in node.dependencies() {
                    visit(dependency, nodes, path, done)?;
                }
            }
            path.pop();
            done.insert(id);
            Ok(())
        }
        let nodes = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut done = BTreeSet::new();
        for node in &self.nodes {
            visit(&node.id, &nodes, &mut Vec::new(), &mut done)?;
        }
        Ok(())
    }
    pub fn evaluate(&self, values: &BTreeMap<String, Val>, placement: &Placement) -> Evaluation {
        self.evaluate_in(values, placement, Frame::default())
    }
    /// As [`Definition::evaluate`], for a placement held in axes turned from the project's: `project` is the project's axes in
    /// the placement's ([`Evaluation::project`]).
    pub fn evaluate_in(&self, values: &BTreeMap<String, Val>, placement: &Placement, project: Frame) -> Evaluation {
        let mut report = Evaluation { placement: placement.clone(), parameters: values.clone(), project, ..Evaluation::default() };
        if let Err(message) =
            placement.check().and_then(|_| if self.nodes.len() > MAX_NODES { Err("Adaptive node budget exceeded".into()) } else { Ok(()) })
        {
            report.diagnostics.push(Diagnostic { node: String::new(), code: "definition".into(), message, path: vec![], warning: false });
            return report;
        }
        self.begin(&mut report);
        report.senses = self.senses(values);
        let nodes = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut failed = BTreeSet::new();
        for node in &self.nodes {
            evaluate_node(&node.id, &nodes, &self.profiles, values, placement, &mut report, &mut failed, &mut Vec::new());
        }
        report.diagnostics.extend(report.compose().1);
        report
    }
    /// Whether a point of it takes the project's X and Y (Global (xyz), Host (z) then Global (xy), as `oriented` has them): what
    /// it builds then turns in a component's own axes as the component's angle does, which turns the project's back in them.
    /// The other choices take at most the project's Z, which is up in any component's axes.
    pub fn reads_global_xy(&self) -> bool {
        self.nodes.iter().any(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { orients, .. } | Host::Handle { orients, .. }, .. } => {
                matches!(orients, OrientsTo::Global | OrientsTo::HostZThenGlobal)
            }
            _ => false,
        })
    }
    /// The instance's axes and the windings of an evaluation of its placement, before any node.
    fn begin(&self, report: &mut Evaluation) {
        let placed = self.placed(&report.placement);
        let from: Vec<P3> = placed.iter().map(|p| p.0.origin).collect();
        let to: Vec<P3> = placed.iter().map(|p| p.1.origin).collect();
        report.instance = frame::best_fit(&from, &to);
        report.winding = match (frame::newell(&from), frame::newell(&to)) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        };
    }
    /// Each extrusion that takes its direction from its profile, and which side of its profile's loop it goes where the family
    /// has its points: only its profile and what that needs are evaluated there.
    fn senses(&self, values: &BTreeMap<String, Val>) -> BTreeMap<String, bool> {
        let extrusions: Vec<(&str, &Chain)> = self
            .nodes
            .iter()
            .filter_map(|n| match &n.operation {
                Operation::Extrude { chain, direction: None, .. } => Some((n.id.as_str(), chain)),
                _ => None,
            })
            .collect();
        if extrusions.is_empty() {
            return BTreeMap::new();
        }
        let own = Placement::default();
        let mut report = Evaluation { placement: own.clone(), parameters: values.clone(), ..Evaluation::default() };
        self.begin(&mut report);
        let nodes = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut failed = BTreeSet::new();
        extrusions
            .into_iter()
            .filter_map(|(id, chain)| {
                for curve in chain.ids() {
                    evaluate_node(curve, &nodes, &self.profiles, values, &own, &mut report, &mut failed, &mut Vec::new());
                }
                Some((id.to_string(), geometry::sense(&chain::join(chain.ids(), &report).ok()?.samples())?))
            })
            .collect()
    }
}
#[allow(clippy::too_many_arguments)]
fn evaluate_node<'a>(
    id: &'a str,
    nodes: &BTreeMap<&str, &'a Node>,
    profiles: &[LoadedProfile],
    parameters: &BTreeMap<String, Val>,
    placement: &Placement,
    report: &mut Evaluation,
    failed: &mut BTreeSet<&'a str>,
    path: &mut Vec<String>,
) {
    if report.values.contains_key(id) || failed.contains(id) {
        return;
    }
    if path.len() >= 128 || path.iter().any(|p| p == id) || !nodes.contains_key(id) {
        failed.insert(id);
        report.diagnostics.push(Diagnostic {
            node: id.into(),
            code: "dependency".into(),
            message: if path.len() >= 128 {
                "Adaptive dependency depth exceeds 128".into()
            } else if nodes.contains_key(id) {
                "Dependency cycle".into()
            } else {
                format!("Missing dependency `{id}`")
            },
            path: path.clone(),
            warning: false,
        });
        return;
    }
    let Some(node) = nodes.get(id) else { return };
    path.push(id.to_string());
    for dependency in node.dependencies() {
        evaluate_node(dependency, nodes, profiles, parameters, placement, report, failed, path);
    }
    if let Some(blocker) = node.dependencies().into_iter().find(|id| failed.contains(id)) {
        failed.insert(id);
        report.diagnostics.push(Diagnostic {
            node: id.into(),
            code: "blocked".into(),
            message: format!("Blocked by `{blocker}`"),
            path: path.clone(),
            warning: false,
        });
        path.pop();
        return;
    }
    let warning_start = report.diagnostics.len();
    match evaluate_operation(node, profiles, parameters, placement, report) {
        Ok(value) => {
            report.values.insert(id.into(), value);
            report.order.push(id.into());
        }
        Err(message) => {
            failed.insert(id);
            report.diagnostics.truncate(warning_start);
            report.diagnostics.push(Diagnostic { node: id.into(), code: "evaluation".into(), message, path: path.clone(), warning: false });
        }
    }
    path.pop();
}
fn point(report: &Evaluation, id: &str) -> Result<Frame, String> {
    match report.values.get(id) {
        Some(Evaluated::Point { frame }) => Ok(*frame),
        _ => Err(format!("`{id}` is not an evaluated point")),
    }
}
fn curve(report: &Evaluation, id: &str) -> Result<Curve, String> {
    match report.values.get(id) {
        Some(Evaluated::Curve { curve }) => Ok(curve.clone()),
        _ => Err(format!("`{id}` is not an evaluated curve")),
    }
}
fn mesh<'a>(report: &'a Evaluation, id: &str, topology: &str) -> Result<&'a Mesh, String> {
    match report.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) if mesh.topology() == topology => Ok(mesh),
        Some(Evaluated::Form { .. }) => Err(format!("`{id}` topology changed; select its subelement again")),
        _ => Err(format!("`{id}` is not an evaluated form")),
    }
}
fn warn(report: &mut Evaluation, node: &Node, message: &str) {
    report.diagnostics.push(Diagnostic {
        node: node.id.clone(),
        code: "orientation_fallback".into(),
        message: message.into(),
        path: vec![node.id.clone()],
        warning: true,
    });
}
/// An adaptive point's frame at `at` (where it was placed, with its host's axes), as `orients` takes its axes. `family` is
/// where the family has it, with its own axes there.
fn oriented(orients: OrientsTo, family: Frame, at: Frame, report: &Evaluation) -> Result<Frame, String> {
    let (i, project) = (report.instance, report.project);
    let up = project.z;
    let x_of = |z: P3| if norm(frame::project(at.x, z)) < EPS { at.y } else { at.x };
    match orients {
        OrientsTo::Instance => Ok(Frame { origin: at.origin, x: i.vector(family.x), y: i.vector(family.y), z: i.vector(family.z) }),
        OrientsTo::InstanceZThenHost => {
            let z = i.vector(family.z);
            Frame::from_z(at.origin, z, x_of(z))
        }
        OrientsTo::Host => Ok(at),
        OrientsTo::HostAndLoopSystem => {
            // Flipped (Z reversed, X and Y swapped, still right-handed) when the placed points wind, seen along the host's Z,
            // the other way from the family's seen along the point's own.
            let against = report.winding.is_some_and(|(f, p)| dot(f, family.z) * dot(p, at.z) < 0.);
            Ok(if against { Frame { x: at.y, y: at.x, z: mul(at.z, -1.), ..at } } else { at })
        }
        OrientsTo::Global => Ok(Frame { origin: at.origin, ..project }),
        OrientsTo::GlobalZThenHost => Frame::from_z(at.origin, up, x_of(up)),
        OrientsTo::HostZThenInstance => {
            let x = i.vector(family.x);
            let x = if norm(frame::project(x, at.z)) < EPS { i.vector(family.y) } else { x };
            Frame::from_z(at.origin, at.z, x)
        }
        OrientsTo::HostZThenGlobal => {
            let east = project.x;
            Frame::from_z(at.origin, at.z, if norm(frame::project(east, at.z)) < EPS { project.y } else { east })
        }
        OrientsTo::HostZThenUp => {
            // Y up the host's plane, X level along it: X = Y × Z.
            let y = frame::project(up, at.z);
            if norm(y) < EPS { Ok(at) } else { Frame::from_z(at.origin, at.z, cross(y, at.z)) }
        }
    }
}
/// A form `make` builds with its sections' circles, arcs and ellipses drawn whole; past the geometry budget, with the number of
/// their pieces halved once, then twice ([`conic::MOST_HALVED`]).
fn within_budget(mut make: impl FnMut(u32) -> Result<Mesh, String>) -> Result<Mesh, String> {
    for halved in 0..conic::MOST_HALVED {
        match make(halved) {
            Err(e) if e.starts_with(geometry::BUDGET) => {}
            made => return made,
        }
    }
    make(conic::MOST_HALVED)
}

fn evaluate_operation(
    node: &Node,
    profiles: &[LoadedProfile],
    values: &BTreeMap<String, Val>,
    placement: &Placement,
    report: &mut Evaluation,
) -> Result<Evaluated, String> {
    let mut form = None;
    let result = match &node.operation {
        Operation::Point { host, transform } => {
            let base = match host {
                Host::World { frame, .. } => frame.checked()?,
                Host::Adaptive { number, frame, orients } => {
                    let at = placement.frames.get(number).copied().unwrap_or(*frame).checked()?;
                    oriented(*orients, *frame, at, report)?
                }
                Host::Handle { frame, orients, .. } => {
                    let i = report.instance;
                    let at = match placement.handles.get(&node.id) {
                        Some(f) => *f,
                        None => Frame { origin: i.point(frame.origin), x: i.vector(frame.x), y: i.vector(frame.y), z: i.vector(frame.z) },
                    };
                    oriented(*orients, *frame, at.checked()?, report)?
                }
                Host::Frame { point: id } => point(report, id)?,
                Host::Plane { point: id, plane } => plane_of(point(report, id)?, *plane),
                Host::Curve { curve: id, location, orientation } => {
                    let c = curve(report, id)?;
                    let t = c.parameter(location, values)?;
                    let origin = c.point(t);
                    let tangent = c.tangent(t)?;
                    let (normal, x_hint, antipodes) = c.normals(t)?;
                    if antipodes {
                        warn(report, node, "Opposite endpoint normals use a deterministic great-circle interpolation");
                    }
                    match orientation {
                        Orientation::InterpolateNormals => {
                            if norm(frame::project(x_hint, normal)) < EPS {
                                warn(
                                    report,
                                    node,
                                    "Endpoint X hints degenerate after projection; deterministic perpendicular fallback used",
                                );
                            }
                            Frame::from_z(origin, normal, x_hint)?
                        }
                        Orientation::ProjectInterpolatedNormals | Orientation::ProjectWorldZ => {
                            let (f, used) = Frame::from_tangent(
                                origin,
                                tangent,
                                if *orientation == Orientation::ProjectWorldZ { [0., 0., 1.] } else { normal },
                            )?;
                            if used {
                                warn(report, node, "Normal parallel to curve tangent; deterministic perpendicular fallback used");
                            }
                            f
                        }
                        Orientation::WorldVertical => {
                            if norm(frame::project(tangent, [0., 0., 1.])) < EPS {
                                warn(
                                    report,
                                    node,
                                    "Vertical tangent has no horizontal direction; deterministic perpendicular fallback used",
                                );
                            }
                            Frame::from_z(origin, [0., 0., 1.], tangent)?
                        }
                    }
                }
                Host::Face { form, topology, face, barycentric } => {
                    mesh(report, form, topology)?.face_frame(*face, read3(barycentric, values)?)?
                }
                Host::Edge { form, topology, edge, parameter } => {
                    mesh(report, form, topology)?.edge_frame(*edge, read(parameter, values)?)?
                }
                Host::Vertex { form, topology, vertex } => mesh(report, form, topology)?.vertex_frame(*vertex)?,
            };
            Evaluated::Point { frame: transform.apply(base, values)? }
        }
        Operation::Line { a, b } => {
            let controls = vec![point(report, a)?, point(report, b)?];
            if norm(sub(controls[1].origin, controls[0].origin)) < EPS {
                return Err("Line endpoints coincide".into());
            }
            Evaluated::Curve { curve: Curve { controls, closed: false, bezier: false, spline: false, conic: None } }
        }
        Operation::Polyline { points, closed } | Operation::Spline { points, closed } => {
            let spline = matches!(node.operation, Operation::Spline { .. });
            let what = if spline { "Spline" } else { "Polyline" };
            if points.len() < 2 || points.len() > spline::MAX_POINTS {
                return Err(format!("{what} needs 2 to 256 point references"));
            }
            let controls = points.iter().map(|id| point(report, id)).collect::<Result<Vec<_>, _>>()?;
            for pair in controls.windows(2) {
                if norm(sub(pair[1].origin, pair[0].origin)) < EPS {
                    return Err(format!("{what} has a zero-length segment"));
                }
            }
            if *closed && controls.len() < 3 {
                return Err(format!("A closed {} needs at least three points", what.to_lowercase()));
            }
            let closed = *closed;
            if closed && norm(sub(controls[0].origin, controls[controls.len() - 1].origin)) < EPS {
                return Err(format!("Closed {} repeats its first point", what.to_lowercase()));
            }
            Evaluated::Curve { curve: Curve { controls, closed, bezier: false, spline, conic: None } }
        }
        Operation::Bezier { points } => Evaluated::Curve {
            curve: Curve {
                controls: points.iter().map(|id| point(report, id)).collect::<Result<Vec<_>, _>>()?,
                closed: false,
                bezier: true,
                spline: false,
                conic: None,
            },
        },
        Operation::Circle { centre, plane, radius } => {
            let f = plane_of(point(report, centre)?, *plane);
            let r = read(radius, values)?;
            Evaluated::Curve { curve: Curve::of_conic(Conic::round(&f, [r, r], 0.)?, &[f], true) }
        }
        Operation::Ellipse { centre, plane, radii: [a, b], rotation } => {
            let f = plane_of(point(report, centre)?, *plane);
            let conic = Conic::round(&f, [read(a, values)?, read(b, values)?], read(rotation, values)?)?;
            Evaluated::Curve { curve: Curve::of_conic(conic, &[f], true) }
        }
        Operation::Arc { start, through, end } => {
            let (a, m, b) = (point(report, start)?, point(report, through)?, point(report, end)?);
            Evaluated::Curve { curve: Curve::of_conic(Conic::through(a.origin, m.origin, b.origin)?, &[a, b], false) }
        }
        Operation::Intersection { a, axis_a, b, axis_b, forward_only } => {
            let a = point(report, a)?;
            let b = point(report, b)?;
            let u = axis_a.of(a);
            let v = axis_b.of(b);
            let w = sub(a.origin, b.origin);
            let uv = dot(u, v);
            let denominator = 1. - uv * uv;
            if denominator.abs() < EPS {
                return Err("Directions are parallel or coincident; no unique intersection".into());
            }
            let s = (uv * dot(v, w) - dot(u, w)) / denominator;
            let t = (dot(v, w) - uv * dot(u, w)) / denominator;
            let pa = add(a.origin, mul(u, s));
            let pb = add(b.origin, mul(v, t));
            if norm(sub(pa, pb)) > 1e-5 {
                return Err(format!("Directions are skew (separation {} mm)", norm(sub(pa, pb))));
            }
            if *forward_only && (s < 0. || t < 0.) {
                return Err("Intersection is behind a ray origin".into());
            }
            Evaluated::Point { frame: Frame { origin: mul(add(pa, pb), 0.5), ..a } }
        }
        Operation::Patch { chain } => {
            form = Some(geometry::patch(&chain::join(chain.ids(), report)?)?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::Extrude { chain, distance, direction } => {
            let sense = report.senses.get(&node.id).copied();
            let profile = chain::join(chain.ids(), report)?;
            if node.appearance.void && !profile.closed {
                return Err(
                    "An open chain extrudes to a surface, and a void must be a closed solid: close the curves, or make it solid".into()
                );
            }
            form = Some(geometry::extrude(&profile, read(distance, values)?, *direction, sense)?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::Loft { profiles } => {
            if profiles.len() > geometry::MAX_LOFT_PROFILES {
                return Err(geometry::too_many_profiles(profiles.len()));
            }
            let curves = profiles.iter().map(|c| chain::join(c.ids(), report)).collect::<Result<Vec<_>, _>>()?;
            form = Some(geometry::loft(&curves)?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::Sweep { path, profile, section: None } => {
            let c = chain::join(path.ids(), report)?;
            let loaded =
                profiles.iter().find(|p| &p.name == profile).ok_or_else(|| format!("Profile `{profile}` isn't loaded into the family"))?;
            form = Some(sweep::sweep(&c.stations()?, c.closed, &loaded.rings)?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::Sweep { path, profile, section: Some(section) } => {
            if !profile.is_empty() {
                return Err("A sweep carries a loaded profile or a section drawn in the family, one of the two".into());
            }
            let c = chain::join(path.ids(), report)?;
            let mut s = chain::join(section.ids(), report)?;
            if node.appearance.void && !s.closed {
                return Err(
                    "An open section sweeps to a surface, and a void must be a closed solid: close the section, or make it solid".into()
                );
            }
            let stations = c.stations()?;
            form = Some(within_budget(|halved| {
                if halved > 0 {
                    s = chain::join_coarser(section.ids(), report, halved)?;
                }
                let drawn = sweep::section(&stations, c.closed, &s.samples(), s.closed)?;
                if s.closed { sweep::sweep(&stations, c.closed, &[drawn]) } else { sweep::sweep_open(&stations, c.closed, &drawn) }
            })?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::SweptBlend { path, sections } => {
            if !(2..=blend::MAX_SECTIONS).contains(&sections.len()) {
                return Err(blend::section_count(sections.len()));
            }
            let c = chain::join(path.ids(), report)?;
            if c.closed {
                return Err(
                    "A swept blend runs along an open rail, and this one closes: draw the rail as a line, or lines that don't close".into(),
                );
            }
            let stations = c.stations()?;
            form = Some(within_budget(|halved| {
                let mut drawn = Vec::with_capacity(sections.len());
                for section in sections {
                    let first = section.ids().first().cloned().unwrap_or_default();
                    let s = chain::join_coarser(section.ids(), report, halved)?;
                    if !s.closed {
                        return Err(format!("The section of `{first}` is open: a swept blend's sections are closed loops, so close it"));
                    }
                    drawn.push((first, s.samples()));
                }
                blend::swept_blend(&stations, &drawn)
            })?);
            Evaluated::Point { frame: Frame::default() }
        }
        Operation::Revolve { profile, axis, start, end } => {
            let line = match report.values.get(axis) {
                Some(Evaluated::Curve { curve }) => curve.clone(),
                _ => {
                    return Err(format!(
                        "`{axis}` is not a line: a revolve turns about a straight line, a line or a polyline of two points"
                    ));
                }
            };
            let p = chain::join(profile.ids(), report)?;
            let mesh = revolve::revolve(&p, &line, read(start, values)?, read(end, values)?)?;
            if node.appearance.void && !mesh.closed {
                return Err(
                    "A void must be a closed solid: revolve a closed profile, or an open one whose two ends lie on the axis all the way round"
                        .into(),
                );
            }
            form = Some(mesh);
            Evaluated::Point { frame: Frame::default() }
        }
    };
    if let Some(mesh) = form {
        let existing: usize = report
            .values
            .values()
            .map(|v| match v {
                Evaluated::Form { mesh, .. } => mesh.faces.len(),
                _ => 0,
            })
            .sum();
        if existing + mesh.faces.len() > crate::family::MAX_BUILT {
            return Err("Adaptive evaluation exceeds the triangle budget".into());
        }

        let mut appearance = node.appearance.clone();
        if let Some(expr) = &appearance.visible {
            appearance.visible = Some(Expr::Number(read(expr, values)?));
        }
        if let Some(Val::Text(material)) = values.get(&appearance.material) {
            appearance.material = material.clone();
        }
        return Ok(Evaluated::Form { mesh, appearance });
    }
    Ok(result)
}
