//! The faces of a placed adaptive component's forms, named so that a project element can stand on one and find it again, and
//! the component cut at an elevation: what a project asks of a mass family (Revit's mass family, loaded into a project) to put
//! its own elements on it. Every question names the placed component by its GUID; its family is evaluated as the component
//! stands now (its type's values and its own, its adaptive points) and the answer is in the project's coordinates, mm, the
//! placement applied once. The contract and the naming rule: [masses](../../../../docs/areas/massing.md#mass-families-faces-and-sections).
//!
//! A face is read from the mesh the form is drawn with, laid out as its builder lays it (`geometry::Laid`), so its points lie
//! on its form's triangles: a side is the strips of its form's grid along the piece of the profile that makes it, an end the
//! triangles of its cap. A face is its form's own, before voids cut it; a void and a form the family hides have none to stand
//! on.
use super::chain::{self, Source};
use super::frame::{EPS, fallback, project, unit};
use super::geometry::{self, End, Grid, Laid, Strip};
use super::{Curve, Definition, Evaluated, Evaluation, Frame, Mesh, Node, Operation, read, revolve, sweep};
use crate::family::Expr;
use crate::geom::{self, P2};
use crate::ids::Guid;
use crate::model::{Element, Model};
use crate::view3d::{P3, add, cross, mul, sub};
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A face of a form of a placed adaptive component: what a project element standing on it saves. In a file,
/// `{"instance": guid, "form": id, "face": name}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceRef {
    /// The component, a placed family instance, by its GUID.
    pub instance: Guid,
    /// The form, by its node's id in the component's family.
    pub form: String,
    /// The face, by the name its form's kind gives it.
    pub face: FaceId,
}

/// A face of a form, by the name the form's kind gives it: never a triangle's number or how finely the form is drawn, so a
/// name keeps finding its face as the family's values and points change. The words and the JSON are a normal family's form
/// faces' ([`crate::family::FormFace`], `family/faces.rs`), where they mean the same: `"start"`, `"end"`, `"all"`, a side
/// `{"side": id}` and an edge `{"edge": e}`; an adaptive side may say more in keys of its own (`between`, `profile`), and
/// `along` is a sweep's as there.
///
/// - An extrusion: `start`, its base, where its profile is drawn; `end`, its top, where it is carried to; a side for each piece
///   of the profile. An open profile extrudes to a surface of sides alone.
/// - A loft: `start`, at its first profile; `end`, at its last; a side for each piece of its first profile. Open profiles loft
///   to a surface of sides alone.
/// - A sweep: `start` and `end`, at its first section and its last, its path's two ends (a closed path has neither, nor has an
///   open section); a side for each piece of its section, or each edge of the profile loaded for it, and where its path is a
///   chain of several curves, one along each of them ([`Side::along`]).
/// - A swept blend: `start` and `end`, its first section and its last, and its sides as a sweep's, by its first profile.
/// - A patch: `all`, the surface itself.
/// - A revolve: turned part of the way round, `start` and `end`, at its first angle and its last (a closed profile's caps); all
///   the way round, neither; a side for each piece of its profile, but a piece along the axis turns into no face.
///
/// Read as a word or a map of the keys a side or an edge has ([`crate::lenient::KEYED`]): a file read kindly leaves out a key a
/// later version adds, and a command refuses a key it doesn't know.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaceId {
    /// The form's first end: an extrusion's base, a loft's first profile, a sweep's or a swept blend's first section, a
    /// revolve's first angle.
    Start,
    /// Its last end: an extrusion's top, a loft's last profile, a sweep's or a swept blend's last section, a revolve's
    /// last angle.
    End,
    /// A patch's one surface.
    All,
    /// A side made by a curve of the family ([`Side`]).
    Side(Side),
    /// A side made by an edge of a profile loaded into the family for a sweep ([`Edge`]).
    Edge(Edge),
}

/// A side made by a curve of the family, by the curve's node id: a line, a spline or a Bezier makes one side (a spline one
/// smooth side, however finely it is drawn); a polyline makes one side a segment, named by the two point nodes the segment runs
/// between, either way round. In a file `{"side": id}`, or `{"side": id, "between": [point, point]}` (a normal family's
/// profile line is a GUID: a polyline is the family's own).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Side {
    pub side: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[String; 2]>,
    /// On a sweep whose path is a chain of several curves, the curve of the path it runs along, by its node id (`"along"`, as
    /// a normal family's sweep has it): such a sweep's side is one face along each. A sweep along one curve has one face, named
    /// without it, and found named with that curve too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<String>,
}

/// A side made by an edge of a profile loaded into the family (`Definition::profiles`, a sweep's `profile`), whose points have
/// no ids: by its place among the profile's edges, from 0 through its loops in the order they are loaded, each from its first
/// point (its outline's first only when the outline is loaded first), as a normal family's profile line without a GUID is by
/// its place; a profile loaded again with other points may move them.
/// `profile`, the profile's name, is always written and a name without it finds the edge of whichever profile the sweep
/// carries; `along` as a [`Side`]'s. In a file `{"edge": e, "profile": name}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub edge: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<String>,
}

/// Every shape a face's name takes, for a message.
const SHAPES: &str = concat!(
    r#"a face is "start", "end", "all", {"side": id}, {"side": id, "between": [point, point]}, "#,
    r#"{"side": id, "along": path curve} or {"edge": e, "profile": name}, with "along" too"#
);

/// How a face's name is read: a word, or a map of the keys a side or an edge has ([`crate::lenient::KEYED`]), those of `Keys`
/// (a test holds the two to each other).
pub(super) const KEYS: &str = "bimcraft-keyed:side,between,along,edge,profile";

/// Every key a face's name may have.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keys {
    #[serde(default)]
    side: Option<String>,
    #[serde(default)]
    between: Option<[String; 2]>,
    #[serde(default)]
    along: Option<String>,
    #[serde(default)]
    edge: Option<usize>,
    #[serde(default)]
    profile: Option<String>,
}

struct Named;

impl<'de> Visitor<'de> for Named {
    type Value = FaceId;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SHAPES)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<FaceId, D::Error> {
        d.deserialize_any(self)
    }

    fn visit_str<E: serde::de::Error>(self, word: &str) -> Result<FaceId, E> {
        match word {
            "start" => Ok(FaceId::Start),
            "end" => Ok(FaceId::End),
            "all" => Ok(FaceId::All),
            _ => Err(E::custom(format!("{SHAPES}; got \"{}\"", shown(word)))),
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<FaceId, A::Error> {
        match Keys::deserialize(serde::de::value::MapAccessDeserializer::new(map))? {
            Keys { side: Some(side), between, along, edge: None, profile: None } => Ok(FaceId::Side(Side { side, between, along })),
            Keys { side: None, between: None, along, edge: Some(edge), profile } => Ok(FaceId::Edge(Edge { edge, profile, along })),
            _ => Err(A::Error::custom(SHAPES)),
        }
    }
}

impl<'de> Deserialize<'de> for FaceId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FaceId, D::Error> {
        d.deserialize_newtype_struct(KEYS, Named)
    }
}

impl Serialize for FaceId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            FaceId::Start => s.serialize_str("start"),
            FaceId::End => s.serialize_str("end"),
            FaceId::All => s.serialize_str("all"),
            FaceId::Side(side) => side.serialize(s),
            FaceId::Edge(edge) => edge.serialize(s),
        }
    }
}

impl FaceId {
    /// The path curve a sweep's side is named as running along, if any.
    fn along(&self) -> Option<&str> {
        match self {
            FaceId::Side(Side { along, .. }) | FaceId::Edge(Edge { along, .. }) => along.as_deref(),
            _ => None,
        }
    }

    /// This name running along path curve `along`: a side's or an edge's; anything else as it is.
    fn running(mut self, path: Option<&str>) -> FaceId {
        if let FaceId::Side(Side { along, .. }) | FaceId::Edge(Edge { along, .. }) = &mut self {
            *along = path.map(str::to_string);
        }
        self
    }
}

/// A point of a face, in the project, mm: where it is; the face's normal there, of unit length, out of the form's solid (on a
/// surface, toward the side its triangles face); and the way u runs there along the face, of unit length.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FacePoint {
    pub point: P3,
    pub normal: P3,
    pub along: P3,
}

/// A face where its component stands now: what it was asked by, its boundary, and its points by surface coordinates (u, v)
/// ([`Face::at`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub reference: FaceRef,
    /// Its boundary in the project, mm, each loop once round (its first point not repeated at its end): a side's one loop, or
    /// two where it goes all the way round (a side made by a whole closed profile, a side of a revolve turned all the way
    /// round), none where it goes all the way round both ways; an end's or a surface's outline.
    pub loops: Vec<Vec<P3>>,
    /// Where its points are, in the family's axes.
    shape: Shape,
    /// The component's axes in the project, and whether it is mirrored across their x.
    axes: Frame,
    mirrored: bool,
}

impl Face {
    /// The face's point at surface coordinates `u` and `v`, each from 0 to 1. A side's u runs along the piece that makes it,
    /// the way its curve is drawn whichever way the profile's chain runs it (a loaded profile's edge, the way its loop is
    /// loaded), 0 at the piece's start and 1 at its end, by the profile's own parameter; its v from the form's
    /// start to its end (base to top, first profile to last, the path's start to its end, the start angle to the end one), or
    /// on a sweep along a path of several curves, from the start to the end of the one its side runs along, evenly over the
    /// rows the form is built of. An end's or a surface's u and v run across the box of its outline seen square
    /// to it, u along the family's X as it lies in the face: a place of the box that isn't on the face is refused.
    pub fn at(&self, u: f64, v: f64) -> Result<FacePoint, FaceError> {
        if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
            return Err(FaceError::Coordinates { u, v });
        }
        let (point, normal, along) = self.shape.at(u, v)?;
        let (axes, mirrored) = (&self.axes, self.mirrored);
        Ok(FacePoint {
            point: placed_point(axes, mirrored, point),
            normal: placed_vector(axes, mirrored, normal),
            along: placed_vector(axes, mirrored, along),
        })
    }
}

/// A component cut at an elevation: each piece of the cut, in the project's plan, mm.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Section {
    pub regions: Vec<Region>,
}

/// One piece of a section: its outline, counter-clockwise seen from above, and the holes in it, each clockwise.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Region {
    pub outer: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
}

/// Why a face or a section can't be had. Never a guess: a reference that no longer finds its face, or finds more than one,
/// says so.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum FaceError {
    /// No element of the project has this GUID.
    NoInstance { instance: Guid },
    /// The element with this GUID isn't a placed family instance.
    NotAComponent { instance: Guid },
    /// The component's family isn't an adaptive family.
    NotAdaptive { instance: Guid, family: String },
    /// The component, or the form asked of it, doesn't build where it stands now: why (its family isn't loaded or doesn't
    /// evaluate, its values give the form no shape, the family hides the form there, or, for a section, a void doesn't cut or
    /// the family draws forms or nested families of its own beside its adaptive forms, which a section doesn't cut yet). Its
    /// values or its family changing may build it again: what stands on it waits rather than lets go.
    Unbuilt { instance: Guid, reason: String },
    /// The form or the face isn't there: why (the family has no such form now, it is a void, which has no faces, or the form
    /// has no such face).
    Missing { reason: String },
    /// More than one face answers to the name: why, and the full names of those it could be.
    Ambiguous { reason: String, candidates: Vec<FaceId> },
    /// A surface coordinate isn't a number from 0 to 1.
    Coordinates { u: f64, v: f64 },
    /// The surface coordinates fall in the box of an end or a surface, off the face.
    Outside { u: f64, v: f64 },
    /// The elevation isn't a number within the model's range.
    Elevation { z: f64 },
    /// The form's mesh isn't laid out as its faces are read from it: a fault of this version, not of the reference.
    Layout { reason: String },
}

impl FaceError {
    /// Whether the reference finds no face now (its component, its form or its face gone).
    pub fn is_missing(&self) -> bool {
        matches!(self, FaceError::NoInstance { .. } | FaceError::Missing { .. })
    }
    /// Whether the reference finds more than one face.
    pub fn is_ambiguous(&self) -> bool {
        matches!(self, FaceError::Ambiguous { .. })
    }
}

impl fmt::Display for FaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FaceError::NoInstance { instance } => {
                write!(f, "No element has GUID {instance}: name a placed component of an adaptive family")
            }
            FaceError::NotAComponent { instance } => {
                write!(f, "Element {instance} is no placed family instance: name a component of an adaptive family")
            }
            FaceError::NotAdaptive { instance, family } => write!(
                f,
                "Component {instance} is of family `{}`, which isn't adaptive: faces are named on adaptive families' forms",
                shown(family)
            ),
            FaceError::Unbuilt { instance, reason } => write!(f, "Component {instance} doesn't build where it stands now: {reason}"),
            FaceError::Missing { reason } => write!(f, "The face is missing: {reason}"),
            FaceError::Ambiguous { reason, .. } => write!(f, "The face is ambiguous: {reason}"),
            FaceError::Coordinates { u, v } => {
                write!(f, "Surface coordinates ({u}, {v}) aren't numbers from 0 to 1: give u and v each from 0 to 1")
            }
            FaceError::Outside { u, v } => {
                write!(f, "Surface coordinates ({u}, {v}) fall off the face, in the box of its outline: give a place on the face")
            }
            FaceError::Elevation { z } => {
                write!(f, "Elevation {z} isn't a number within {} mm of the origin: give a finite elevation", crate::model::MAX_COORD)
            }
            FaceError::Layout { reason } => write!(f, "The form's faces can't be read from its mesh: {reason}"),
        }
    }
}

/// Text from outside for a message, cut at `most` characters: a name or a message may be anything.
fn clip(text: &str, most: usize) -> String {
    let mut s: String = text.chars().take(most).collect();
    if text.chars().count() > most {
        s.push('…');
    }
    s
}

/// A name for a message, cut at 64 characters.
fn shown(name: &str) -> String {
    clip(name, 64)
}

/// Face `r` where its component stands now: its boundary and its points ([`Face::at`]), in the project. Refused, saying why,
/// when the component, its form or its face is missing (a void has none), when the name could be more than one face, when the
/// component's family isn't adaptive, and when the form doesn't build where the component stands or the family hides it there
/// (only the form named need build).
pub fn face(model: &Model, r: &FaceRef) -> Result<Face, FaceError> {
    let placed = Placed::of(model, r.instance)?;
    let built = build(&placed, &r.form)?;
    let (shape, loops) = match built.find(&r.face)? {
        Found::End(end) => end_shape(built.mesh, end)?,
        Found::Side(side) => side_shape(&built, side)?,
    };
    let (axes, mirrored) = (placed.axes, placed.mirrored);
    let loops =
        tidy(loops).into_iter().map(|l| l.into_iter().map(|i| placed_point(&axes, mirrored, built.mesh.vertices[i])).collect()).collect();
    Ok(Face { reference: r.clone(), loops, shape, axes, mirrored })
}

/// The names of the faces form `form` of component `instance` has now, in order: its ends (`start` and `end`, or a patch's
/// `all`), then its sides as its profile runs.
pub fn faces(model: &Model, instance: Guid, form: &str) -> Result<Vec<FaceId>, FaceError> {
    let placed = Placed::of(model, instance)?;
    Ok(build(&placed, form)?.names())
}

/// Component `instance` cut at elevation `z` of the project: what stands on that elevation, just above it, so an elevation at
/// the component's base cuts its footprint and one at its very top cuts nothing; a corner within a millionth of a millimetre
/// of `z` is at it, so a level and a height that meet only to within rounding still do. Its visible solids, voids cut out of
/// them and those that overlap joined; surfaces have no area in plan and are left out. Refused when a form doesn't build where
/// the component stands or a void doesn't cut, since a section without it would be no section of the component, and so while
/// its family draws forms or nested families of its own beside its adaptive forms, which a section doesn't cut yet.
pub fn section(model: &Model, instance: Guid, z: f64) -> Result<Section, FaceError> {
    if !z.is_finite() || z.abs() > crate::model::MAX_COORD {
        return Err(FaceError::Elevation { z });
    }
    let placed = Placed::of(model, instance)?;
    placed.whole()?;
    let cuts: Vec<Vec<Vec<P2>>> = solids(&placed)?.iter().map(|tris| cut(tris, z)).filter(|loops| !loops.is_empty()).collect();
    let regions = match cuts.as_slice() {
        [] => Vec::new(),
        [one] => nested(one.clone()),
        _ => united(&cuts),
    };
    Ok(Section { regions })
}

/// A component as it stands: its GUID, its family's name and definition, whether the family draws forms or nested families of
/// its own beside that definition (as a project draws them, `Family::pieces_at`), the definition evaluated on its values and its
/// adaptive points in its own axes, and those axes in the project (mirrored across their x when it is).
struct Placed<'a> {
    instance: Guid,
    family: &'a str,
    definition: &'a Definition,
    beside: bool,
    evaluation: Evaluation,
    axes: Frame,
    mirrored: bool,
}

impl<'a> Placed<'a> {
    fn of(model: &'a Model, instance: Guid) -> Result<Placed<'a>, FaceError> {
        let c = match model.elements.get(instance) {
            Some(Element::Component(c)) => c,
            Some(_) => return Err(FaceError::NotAComponent { instance }),
            None => return Err(FaceError::NoInstance { instance }),
        };
        let Some(family) = model.families.get(&c.family) else {
            return Err(FaceError::Unbuilt { instance, reason: format!("its family `{}` isn't loaded", shown(&c.family)) });
        };
        let Some(definition) = family.adaptive.as_ref() else {
            return Err(FaceError::NotAdaptive { instance, family: c.family.clone() });
        };
        let unbuilt = |reason: String| FaceError::Unbuilt { instance, reason: clip(&reason, 200) };
        let evaluation = model.component_adaptive_evaluation(c).map_err(unbuilt)?;
        let axes = model.component_axes(c).map_err(unbuilt)?;
        // A void of the family's own cuts only the family's own solids: with none, it draws nothing.
        let beside = family.forms.iter().any(|f| !f.void) || !family.nested_instances.is_empty();
        Ok(Placed { instance, family: &c.family, definition, beside, evaluation, axes, mirrored: c.mirrored })
    }

    fn unbuilt(&self, reason: String) -> FaceError {
        FaceError::Unbuilt { instance: self.instance, reason }
    }

    /// Form `form`, which has no shape where the component stands: why, as its evaluation says (or the placement's, when the
    /// component's points can't be placed at all).
    fn failed(&self, form: &str) -> FaceError {
        let said = |node: &str| self.evaluation.diagnostics.iter().find(|d| d.node == node && !d.warning);
        let why = said(form).or_else(|| said("")).map_or_else(|| "its evaluation gives it no shape".into(), |d| clip(&d.message, 200));
        self.unbuilt(format!("form `{}` doesn't build: {why}", shown(form)))
    }

    /// Whether a section of the component cuts every solid it draws: its family draws no forms or nested families of its own
    /// beside its adaptive forms, which a section doesn't cut yet, every form of it builds where it stands and every void
    /// cuts. Refused, saying which isn't so.
    fn whole(&self) -> Result<(), FaceError> {
        if self.beside {
            return Err(self.unbuilt(format!(
                "its family `{}` draws forms or nested families of its own beside its adaptive forms, and a section doesn't \
                 cut those yet",
                shown(self.family)
            )));
        }
        let ev = &self.evaluation;
        if let Some(n) = self.definition.nodes.iter().find(|n| n.is_form() && !matches!(ev.values.get(&n.id), Some(Evaluated::Form { .. })))
        {
            return Err(self.failed(&n.id));
        }
        match ev.diagnostics.iter().find(|d| d.code == "composition" && !d.warning) {
            Some(d) => Err(self.unbuilt(format!("void `{}` doesn't cut the solids: {}", shown(&d.node), clip(&d.message, 200)))),
            None => Ok(()),
        }
    }
}

/// A point of the family where a component on `axes` (mirrored if `mirrored`) has it in the project.
fn placed_point(axes: &Frame, mirrored: bool, p: P3) -> P3 {
    axes.point(if mirrored { [p[0], -p[1], p[2]] } else { p })
}

/// A direction of the family as such a component has it in the project: a normal out of a solid stays out of it, mirrored.
fn placed_vector(axes: &Frame, mirrored: bool, v: P3) -> P3 {
    axes.vector(if mirrored { [v[0], -v[1], v[2]] } else { v })
}

/// The kinds of form, by what their ends are called.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Extrusion,
    Loft,
    Sweep,
    Patch,
    Revolve,
}

impl Kind {
    /// What its two ends are called; a patch's one face is its first.
    fn ends(self) -> [FaceId; 2] {
        match self {
            Kind::Patch => [FaceId::All, FaceId::All],
            _ => [FaceId::Start, FaceId::End],
        }
    }
    fn called(self) -> &'static str {
        match self {
            Kind::Extrusion => "an extrusion",
            Kind::Loft => "a loft",
            Kind::Sweep => "a sweep",
            Kind::Patch => "a patch",
            Kind::Revolve => "a revolve",
        }
    }
    /// Why a form of this kind has no ends now.
    fn endless(self) -> &'static str {
        match self {
            Kind::Extrusion => "an open profile extrudes to a surface, which has no start or end",
            Kind::Loft => "open profiles loft to a surface, which has no start or end",
            Kind::Sweep => "a sweep along a closed path, or of an open section, has no start or end",
            Kind::Patch => "a patch is one surface",
            Kind::Revolve => "a revolve has a start and an end only when it turns a closed profile part of the way round",
        }
    }
}

/// What makes a side: a piece of a chain of the family's curves (its place in the chain, and for a polyline which of its
/// segments as it was drawn), or an edge of a loaded profile (its loop and its number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Chain { curve: usize, segment: Option<usize> },
    Loaded { ring: usize, edge: usize },
}

/// How a form's sides are named: by the curves of the chain its profile is joined from, each span of the joined curve by the
/// curve it comes from; or by a loaded profile's edges, numbered through its loops as loaded.
enum Namer<'a> {
    Chain {
        ids: &'a [String],
        nodes: Vec<Option<&'a Node>>,
        sources: Vec<Source>,
        /// One spline or Bezier: every span is its own.
        whole: bool,
    },
    Loaded {
        profile: &'a str,
        /// How many edges each of its loops has, as loaded.
        sizes: Vec<usize>,
    },
}

impl<'a> Namer<'a> {
    fn chain(ids: &'a [String], (curve, sources): (Curve, Vec<Source>), definition: &'a Definition) -> Namer<'a> {
        let nodes = ids.iter().map(|id| definition.nodes.iter().find(|n| &n.id == id)).collect();
        Namer::Chain { ids, nodes, sources, whole: curve.spline || curve.bezier }
    }

    fn loaded(profile: &'a str, rings: &[Vec<[f64; 2]>]) -> Namer<'a> {
        Namer::Loaded { profile, sizes: rings.iter().map(Vec::len).collect() }
    }

    /// What makes the side a strip of grid `grid` along span `span` of the profile is in.
    fn key(&self, grid: usize, span: usize) -> Option<Key> {
        match self {
            Namer::Chain { nodes, sources, whole, .. } => {
                let s = if *whole { Source { curve: 0, span: 0, reversed: false } } else { *sources.get(span)? };
                let polyline = matches!(nodes.get(s.curve)?, Some(Node { operation: Operation::Polyline { .. }, .. }));
                Some(Key::Chain { curve: s.curve, segment: polyline.then_some(s.span) })
            }
            Namer::Loaded { .. } => Some(Key::Loaded { ring: grid, edge: span }),
        }
    }

    /// Whether the chain runs the curve span `span` is on the other way from the way it was drawn (a loaded profile's loops
    /// are laid as loaded).
    fn reversed(&self, span: usize) -> bool {
        match self {
            Namer::Chain { sources, whole, .. } => !*whole && sources.get(span).is_some_and(|s| s.reversed),
            Namer::Loaded { .. } => false,
        }
    }

    /// The full name of the side `key` makes, along no curve of a path.
    fn name(&self, key: Key) -> FaceId {
        match (self, key) {
            (Namer::Chain { ids, nodes, .. }, Key::Chain { curve, segment }) => {
                let between = match (segment, nodes.get(curve).copied().flatten()) {
                    (Some(j), Some(Node { operation: Operation::Polyline { points, .. }, .. })) if !points.is_empty() => {
                        points.get(j).zip(points.get((j + 1) % points.len())).map(|(a, b)| [a.clone(), b.clone()])
                    }
                    _ => None,
                };
                FaceId::Side(Side { side: ids.get(curve).cloned().unwrap_or_default(), between, along: None })
            }
            (Namer::Loaded { profile, sizes }, Key::Loaded { ring, edge }) => {
                let place = sizes.iter().take(ring).sum::<usize>() + edge;
                FaceId::Edge(Edge { edge: place, profile: Some((*profile).to_string()), along: None })
            }
            _ => FaceId::All,
        }
    }

    /// Whether the side `key` makes answers to `name`, whatever path curve that names: a curve by its id, and by `between`
    /// when that is given (a polyline's segment either way round, a line by its own two points); a loaded profile's edge by its
    /// place, and by its profile when that is given.
    fn answers(&self, key: Key, name: &FaceId) -> bool {
        match (self, key, name) {
            (Namer::Chain { ids, nodes, .. }, Key::Chain { curve, .. }, FaceId::Side(asked)) => {
                if ids.get(curve) != Some(&asked.side) {
                    return false;
                }
                let Some([a, b]) = &asked.between else { return true };
                let ends = match (self.name(key), nodes.get(curve).copied().flatten()) {
                    (FaceId::Side(Side { between: Some(pair), .. }), _) => pair,
                    (_, Some(Node { operation: Operation::Line { a: from, b: to }, .. })) => [from.clone(), to.clone()],
                    _ => return false,
                };
                (&ends[0] == a && &ends[1] == b) || (&ends[0] == b && &ends[1] == a)
            }
            (Namer::Loaded { profile, .. }, Key::Loaded { .. }, FaceId::Edge(asked)) => {
                asked.profile.as_deref().is_none_or(|p| p == *profile)
                    && matches!(self.name(key), FaceId::Edge(Edge { edge, .. }) if edge == asked.edge)
            }
            _ => false,
        }
    }
}

/// A side of a form: what makes it, its grid, the strips of the grid it covers, the least of the profile's parameter along
/// them, and the row lines it spans, first to last (a line past the last row the first again, round a closed path); on a sweep
/// along a chain of several curves, the curve of the path those rows run along (its place in the chain).
struct SideOf {
    key: Key,
    grid: usize,
    strips: Vec<usize>,
    low: f64,
    rows: (usize, usize),
    along: Option<usize>,
}

/// A form's sides' grids and its ends.
type Sides = (Vec<Grid>, [Option<End>; 2]);

/// A form laid out again as its builder lays it: its kind, its sides' grids and ends, how its sides are named, the curves of a
/// loft's later profiles, and a sweep's path: its curves' ids and, when it has several, the rows along each ([`runs`]).
struct Layout<'p> {
    kind: Kind,
    sides: Sides,
    namer: Namer<'p>,
    later: Vec<String>,
    path: &'p [String],
    runs: Vec<(usize, usize, usize)>,
}

/// A form of a placed component as its builder laid its mesh out, its faces named.
struct Built<'p> {
    form: &'p str,
    kind: Kind,
    mesh: &'p Mesh,
    grids: Vec<Grid>,
    ends: [Option<End>; 2],
    namer: Namer<'p>,
    later: Vec<String>,
    /// A sweep's path, by its curves' ids; none for another form.
    path: &'p [String],
    sides: Vec<SideOf>,
    /// What makes no face: a piece along a revolve's axis.
    faceless: Vec<Key>,
}

/// Which face of a built form a name finds.
enum Found<'b> {
    End(&'b End),
    Side(&'b SideOf),
}

/// Whether two of a triangle's corners are one vertex.
fn degenerate(t: [usize; 3]) -> bool {
    t[0] == t[1] || t[1] == t[2] || t[0] == t[2]
}

/// The two triangles of row `r`'s cell at strip `c` of `grid`, abc and acd: from its row's column to the next, up to the next
/// row's next column, back to the next row's column.
fn cell(grid: &Grid, r: usize, c: usize) -> [[usize; 3]; 2] {
    let (rows, columns) = (grid.rows.len(), grid.rows[0].len());
    let (r2, c2) = ((r + 1) % rows, (c + 1) % columns);
    let (a, b, cc, d) = (grid.rows[r][c], grid.rows[r][c2], grid.rows[r2][c2], grid.rows[r2][c]);
    [[a, b, cc], [a, cc, d]]
}

/// How many rows of cells a grid has: one fewer than its rows, unless they run round to the first.
fn row_cells(grid: &Grid) -> usize {
    if grid.around { grid.rows.len() } else { grid.rows.len().saturating_sub(1) }
}

/// Whether the layout `grids` and `ends` names only vertices and triangles of `mesh`, its grids of two rows or more of one
/// length, a strip for each cell across.
fn check_layout(mesh: &Mesh, grids: &[Grid], ends: &[Option<End>; 2]) -> Result<(), String> {
    let n = mesh.vertices.len();
    for g in grids {
        let columns = g.rows.first().map_or(0, Vec::len);
        let cells = if g.round { columns } else { columns.saturating_sub(1) };
        if g.rows.len() < 2 || columns < 2 || g.strips.len() != cells || (g.around && g.rows.len() < 3) {
            return Err("a side's grid has too few rows or columns, or not a strip for each cell".into());
        }
        if g.rows.iter().any(|r| r.len() != columns || r.iter().any(|i| *i >= n)) {
            return Err("a side's grid names a vertex the mesh hasn't".into());
        }
        if g.strips.iter().any(|s| !s.from.is_finite() || !s.to.is_finite() || (s.to - s.from).abs() < 1e-15) {
            return Err("a strip of a side has no length along the profile".into());
        }
    }
    for e in ends.iter().flatten() {
        if e.faces.is_empty() || e.faces.iter().any(|k| *k >= mesh.faces.len()) || e.rim.len() < 3 || e.rim.iter().any(|i| *i >= n) {
            return Err("an end names a triangle or a vertex the mesh hasn't".into());
        }
    }
    Ok(())
}

fn layout_error(reason: impl Into<String>) -> FaceError {
    FaceError::Layout { reason: reason.into() }
}

/// Form `node` of `placed` laid out again as its builder lays it, refused unless it is the mesh drawn (`mesh`). A sweep's
/// layout is read from how `sweep.rs` builds, without building it again ([`swept`]).
fn lay<'p>(placed: &'p Placed<'p>, node: &'p Node, mesh: &Mesh) -> Result<Layout<'p>, String> {
    let (ev, definition) = (&placed.evaluation, placed.definition);
    let values = &ev.parameters;
    let same = |laid: Laid| -> Result<Sides, String> {
        if laid.mesh == *mesh { Ok((laid.grids, laid.ends)) } else { Err("the form built again isn't the mesh drawn".into()) }
    };
    let layout = |kind: Kind, sides: Sides, namer: Namer<'p>| Layout { kind, sides, namer, later: Vec::new(), path: &[], runs: Vec::new() };
    Ok(match &node.operation {
        Operation::Patch { chain } => {
            let traced = chain::join_traced(chain.ids(), ev)?;
            let sides = same(geometry::patch_laid(&traced.0)?)?;
            layout(Kind::Patch, sides, Namer::chain(chain.ids(), traced, definition))
        }
        Operation::Extrude { chain, distance, direction } => {
            let traced = chain::join_traced(chain.ids(), ev)?;
            let sense = ev.senses.get(&node.id).copied();
            let sides = same(geometry::extrude_laid(&traced.0, read(distance, values)?, *direction, sense)?)?;
            layout(Kind::Extrusion, sides, Namer::chain(chain.ids(), traced, definition))
        }
        Operation::Loft { profiles } => {
            let traced = profiles.iter().map(|c| chain::join_traced(c.ids(), ev)).collect::<Result<Vec<_>, _>>()?;
            let curves: Vec<Curve> = traced.iter().map(|(c, _)| c.clone()).collect();
            let sides = same(geometry::loft_laid(&curves)?)?;
            let later = profiles.iter().skip(1).flat_map(|c| c.ids().iter().cloned()).collect();
            let (Some(first), Some(traced)) = (profiles.first(), traced.into_iter().next()) else {
                return Err("a loft has no profile".into());
            };
            Layout { kind: Kind::Loft, sides, namer: Namer::chain(first.ids(), traced, definition), later, path: &[], runs: Vec::new() }
        }
        Operation::Sweep { path, profile, section: None } => {
            let (c, spans) = chain::join_traced(path.ids(), ev)?;
            let stations = c.stations()?.len();
            let loaded = definition
                .profiles
                .iter()
                .find(|p| &p.name == profile)
                .ok_or_else(|| format!("profile `{}` isn't loaded into the family", shown(profile)))?;
            let mut l = layout(Kind::Sweep, swept(stations, c.closed, &loaded.rings), Namer::loaded(profile, &loaded.rings));
            (l.path, l.runs) = (path.ids(), runs(path.ids(), &spans, stations, c.closed)?);
            l
        }
        Operation::Sweep { path, section: Some(section), .. } => {
            let (c, spans) = chain::join_traced(path.ids(), ev)?;
            let traced = chain::join_traced(section.ids(), ev)?;
            let stations = c.stations()?;
            let drawn = sweep::section(&stations, c.closed, &traced.0.samples(), traced.0.closed)?;
            let sides = if traced.0.closed {
                swept(stations.len(), c.closed, &[drawn])
            } else {
                (vec![swept_open(stations.len(), c.closed, drawn.len())], [None, None])
            };
            let mut l = layout(Kind::Sweep, sides, Namer::chain(section.ids(), traced, definition));
            (l.path, l.runs) = (path.ids(), runs(path.ids(), &spans, stations.len(), c.closed)?);
            l
        }
        Operation::Revolve { profile, axis, start, end } => {
            let Some(Evaluated::Curve { curve: line }) = ev.values.get(axis) else {
                return Err(format!("`{}` is no line", shown(axis)));
            };
            let traced = chain::join_traced(profile.ids(), ev)?;
            let sides = same(revolve::revolve_laid(&traced.0, line, read(start, values)?, read(end, values)?)?)?;
            layout(Kind::Revolve, sides, Namer::chain(profile.ids(), traced, definition))
        }
        // Every kind that is no form, by name: a new kind of form doesn't compile until its faces are laid out above.
        Operation::Point { .. }
        | Operation::Line { .. }
        | Operation::Polyline { .. }
        | Operation::Bezier { .. }
        | Operation::Spline { .. }
        | Operation::Intersection { .. } => return Err("it is no form".into()),
    })
}

/// The rows of a sweep along a path of several curves `ids` that run along each (none along one curve): each curve in turn as
/// the path runs, its place among the ids and the row lines its spans (`spans`, what each span of the joined path comes from)
/// run between, first to last. A sweep's rows are its path's stations, each span of the path a row of cells, round to the
/// first again when `closed`.
fn runs(ids: &[String], spans: &[Source], stations: usize, closed: bool) -> Result<Vec<(usize, usize, usize)>, String> {
    if ids.len() < 2 {
        return Ok(Vec::new());
    }
    let cells = if closed { stations } else { stations.saturating_sub(1) };
    if spans.len() != cells {
        return Err("a sweep's path has other spans than its rows".into());
    }
    let mut out: Vec<(usize, usize, usize)> = Vec::new();
    for (r, s) in spans.iter().enumerate() {
        match out.last_mut() {
            Some(run) if run.0 == s.curve => run.2 = r + 1,
            _ => out.push((s.curve, r, r + 1)),
        }
    }
    Ok(out)
}

/// Whether end `end`'s triangles have only its outline's vertices, as a sweep's flat caps do.
fn rim_only(mesh: &Mesh, end: &End) -> bool {
    end.faces.iter().all(|k| mesh.faces.get(*k).is_some_and(|f| f.iter().all(|i| end.rim.contains(i))))
}

/// Form `form` of `placed`, laid out and its faces named.
fn build<'p>(placed: &'p Placed<'p>, form: &'p str) -> Result<Built<'p>, FaceError> {
    let ev = &placed.evaluation;
    let Some(node) = placed.definition.nodes.iter().find(|n| n.id == form) else {
        return Err(FaceError::Missing { reason: format!("the family has no form `{}` now", shown(form)) });
    };
    if !node.is_form() {
        return Err(FaceError::Missing {
            reason: format!("`{}` is a point or a curve of the family, not a form: name a form", shown(form)),
        });
    }
    if node.appearance.void {
        return Err(FaceError::Missing {
            reason: format!("form `{}` is a void: it cuts the family's solids and has no faces of its own", shown(form)),
        });
    }
    let Some(Evaluated::Form { mesh, appearance }) = ev.values.get(form) else {
        return Err(placed.failed(form));
    };
    // As a view leaves it out (`Evaluation::pieces`). Revit's hidden form has no faces in the project either (unverified).
    if appearance.visible == Some(Expr::Number(0.)) {
        return Err(placed.unbuilt(format!("form `{}` is hidden there: its Visible is off for the component's values", shown(form))));
    }
    let Layout { kind, sides: (grids, ends), namer, later, path, runs: parts } = lay(placed, node, mesh).map_err(layout_error)?;
    check_layout(mesh, &grids, &ends).map_err(layout_error)?;
    if kind == Kind::Sweep && !ends.iter().flatten().all(|e| rim_only(mesh, e)) {
        return Err(layout_error("a sweep's end isn't laid out as its builder lays it"));
    }
    // Each strip's side, one along each curve of a sweep's path of several; a strip with no triangle in any row (along a
    // revolve's axis) makes none.
    let mut sides: Vec<SideOf> = Vec::new();
    let mut faceless: Vec<Key> = Vec::new();
    for (g, grid) in grids.iter().enumerate() {
        let whole = [(None, 0, row_cells(grid))];
        let along: Vec<(Option<usize>, usize, usize)> = parts.iter().map(|(k, a, b)| (Some(*k), *a, *b)).collect();
        let along = if along.is_empty() { &whole[..] } else { &along[..] };
        if along.iter().any(|(_, a, b)| a >= b || *b > row_cells(grid)) {
            return Err(layout_error("a sweep's path runs along other rows than its grid has"));
        }
        for (c, strip) in grid.strips.iter().enumerate() {
            let key = namer.key(g, strip.span).ok_or_else(|| layout_error("a strip of a side lies along no piece of the profile"))?;
            for &(run, first, last) in along {
                if (first..last).all(|r| cell(grid, r, c).iter().all(|t| degenerate(*t))) {
                    faceless.push(key);
                    continue;
                }
                let low = strip.from.min(strip.to);
                match sides.iter_mut().find(|s| s.key == key && s.grid == g && s.along == run) {
                    Some(s) => {
                        s.strips.push(c);
                        s.low = s.low.min(low);
                    }
                    None => sides.push(SideOf { key, grid: g, strips: vec![c], low, rows: (first, last), along: run }),
                }
            }
        }
    }
    sides.sort_by(|a, b| a.grid.cmp(&b.grid).then(a.low.total_cmp(&b.low)).then(a.rows.0.cmp(&b.rows.0)));
    faceless.retain(|k| !sides.iter().any(|s| s.key == *k));
    Ok(Built { form, kind, mesh, grids, ends, namer, later, path, sides, faceless })
}

impl Built<'_> {
    /// Its faces' names, its ends first, then its sides as its profile runs.
    fn names(&self) -> Vec<FaceId> {
        let ends = self.kind.ends();
        let mut out: Vec<FaceId> = (0..2).filter(|k| self.ends[*k].is_some()).map(|k| ends[k].clone()).collect();
        out.extend(self.sides.iter().map(|s| self.name(s)));
        out
    }

    /// Side `s`'s full name: along the curve of the path it runs along, on a sweep along several.
    fn name(&self, s: &SideOf) -> FaceId {
        self.namer.name(s.key).running(s.along.and_then(|k| self.path.get(k)).map(String::as_str))
    }

    /// Whether side `s` runs along path curve `along`, when a name says one: the curve its rows run along, or on a sweep along
    /// one curve, that curve.
    fn runs_along(&self, s: &SideOf, along: Option<&str>) -> bool {
        match (along, s.along) {
            (None, _) => true,
            (Some(a), Some(k)) => self.path.get(k).is_some_and(|id| id == a),
            (Some(a), None) => matches!(self.path, [one] if one == a),
        }
    }

    fn missing(&self, why: String) -> FaceError {
        FaceError::Missing { reason: format!("form `{}`: {why}", shown(self.form)) }
    }

    /// The face `name` finds; missing, or ambiguous, saying why.
    fn find(&self, name: &FaceId) -> Result<Found<'_>, FaceError> {
        if !matches!(name, FaceId::Side(_) | FaceId::Edge(_)) {
            return self.find_end(name);
        }
        let named: Vec<&SideOf> = self.sides.iter().filter(|s| self.namer.answers(s.key, name)).collect();
        let found: Vec<&SideOf> = named.iter().copied().filter(|s| self.runs_along(s, name.along())).collect();
        match found.as_slice() {
            [one] => Ok(Found::Side(one)),
            [] if named.is_empty() => Err(self.missing(self.why_none(name))),
            [] => Err(self.missing(self.why_not_along(name.along().unwrap_or_default()))),
            many => Err(FaceError::Ambiguous {
                reason: format!(
                    "form `{}`: {} sides answer to {}; name one by its full name",
                    shown(self.form),
                    many.len(),
                    describe(name)
                ),
                candidates: many.iter().map(|s| self.name(s)).collect(),
            }),
        }
    }

    /// Why no side of those a name finds runs along path curve `along`.
    fn why_not_along(&self, along: &str) -> String {
        if self.path.is_empty() {
            return format!("`along` names a curve of a sweep's path, and {} has none: name the side without it", self.kind.called());
        }
        let path: Vec<String> = self.path.iter().take(8).map(|id| format!("`{}`", shown(id))).collect();
        format!("`{}` is no curve of its path now: it runs along {}", shown(along), path.join(", "))
    }

    fn find_end(&self, name: &FaceId) -> Result<Found<'_>, FaceError> {
        let ends = self.kind.ends();
        let k = if self.kind == Kind::Patch { (name == &FaceId::All).then_some(0) } else { (0..2).find(|k| &ends[*k] == name) };
        let Some(k) = k else {
            let names = if self.kind == Kind::Patch {
                "its one face is `all`".to_string()
            } else {
                format!("its ends are `{}` and `{}`", word(&ends[0]), word(&ends[1]))
            };
            return Err(self.missing(format!("{} has no `{}`: {names}", self.kind.called(), word(name))));
        };
        match &self.ends[k] {
            Some(end) => Ok(Found::End(end)),
            None => Err(self.missing(format!("it has no `{}` now: {}", word(name), self.kind.endless()))),
        }
    }

    /// Why no side answers to `name`, and what to name instead.
    fn why_none(&self, name: &FaceId) -> String {
        match (&self.namer, name) {
            (Namer::Chain { ids, nodes, .. }, FaceId::Side(asked)) => {
                let Some(k) = ids.iter().position(|id| *id == asked.side) else {
                    if self.later.contains(&asked.side) {
                        return format!(
                            "`{}` is in a later profile of the loft, whose sides are named by the curves of its first",
                            shown(&asked.side)
                        );
                    }
                    return format!("`{}` is no curve of its profile now", shown(&asked.side));
                };
                // Only the piece named, `between` and all: another segment of the same polyline may lie along the axis.
                if self.faceless.iter().any(|f| self.namer.answers(*f, name)) {
                    return format!("`{}` lies along the revolve's axis and turns into no face", shown(&asked.side));
                }
                match (nodes.get(k).copied().flatten(), &asked.between) {
                    (Some(Node { operation: Operation::Polyline { .. }, .. }), Some([a, b])) => {
                        format!("`{}` has no segment between `{}` and `{}` now", shown(&asked.side), shown(a), shown(b))
                    }
                    (Some(Node { operation: Operation::Line { a, b }, .. }), Some(_)) => {
                        format!("`{}` runs between `{}` and `{}`: name it alone, or by those two", shown(&asked.side), shown(a), shown(b))
                    }
                    (_, Some(_)) => format!("`{}` makes one side: name it without `between`", shown(&asked.side)),
                    _ => format!("`{}` makes no side of it now", shown(&asked.side)),
                }
            }
            (Namer::Loaded { profile, .. }, FaceId::Edge(Edge { profile: Some(asked), .. })) if asked != profile => {
                format!("it sweeps profile `{}`, not `{}`", shown(profile), shown(asked))
            }
            (Namer::Loaded { profile, sizes }, FaceId::Edge(asked)) => format!(
                "profile `{}` has {} edges, numbered from 0 through its loops as loaded: it has no edge {} now",
                shown(profile),
                sizes.iter().sum::<usize>(),
                asked.edge
            ),
            (Namer::Loaded { profile, .. }, _) => format!(
                "it sweeps the loaded profile `{}`, whose points have no ids: name a side by its edge's place (`{{\"edge\": e}}`)",
                shown(profile)
            ),
            (Namer::Chain { .. }, _) => {
                format!("{} of the family's curves: name a side by the curve that makes it (`{{\"side\": id}}`)", self.kind.called())
            }
        }
    }
}

fn word(name: &FaceId) -> &'static str {
    match name {
        FaceId::Start => "start",
        FaceId::End => "end",
        FaceId::All => "all",
        FaceId::Side(_) => "side",
        FaceId::Edge(_) => "edge",
    }
}

/// A side's or an edge's name, for a message.
fn describe(name: &FaceId) -> String {
    let along = |a: &Option<String>| a.as_deref().map(|a| format!(" along `{}`", shown(a))).unwrap_or_default();
    match name {
        FaceId::Side(Side { side, between: None, along: a }) => format!("`{}`{}", shown(side), along(a)),
        FaceId::Side(Side { side, between: Some([x, y]), along: a }) => {
            format!("`{}` between `{}` and `{}`{}", shown(side), shown(x), shown(y), along(a))
        }
        FaceId::Edge(Edge { edge, profile, along: a }) => {
            let of = profile.as_deref().map(|p| format!(" of profile `{}`", shown(p))).unwrap_or_default();
            format!("edge {edge}{of}{}", along(a))
        }
        other => format!("`{}`", word(other)),
    }
}

/// The grids `sweep::sweep` lays its sides out in, for a profile of loops `rings` along a path of `stations` stations (round to
/// the first when `closed`): each loop station by station, its points in turn, the outline (the loop of most area) turned
/// counter-clockwise and the holes clockwise as it turns them; and its ends, after an open path's one loop's sides, the start's
/// cap then the end's.
fn swept(stations: usize, closed: bool, rings: &[Vec<[f64; 2]>]) -> Sides {
    let loops: Vec<Vec<P2>> = rings.iter().map(|r| r.iter().map(|q| P2(q[0], q[1])).collect()).collect();
    let outer = (0..loops.len()).max_by(|a, b| geom::area(&loops[*a]).abs().total_cmp(&geom::area(&loops[*b]).abs()));
    let mut grids = Vec::with_capacity(loops.len());
    let mut base = 0;
    for (k, l) in loops.iter().enumerate() {
        let m = l.len().max(1);
        let reversed = (geom::area(l) > 0.) != (Some(k) == outer);
        let rows = (0..stations).map(|s| (0..m).map(|j| base + s * m + j).collect()).collect();
        let strips = (0..m)
            .map(|j| {
                if reversed {
                    // Turned round, column j is point m - 1 - j as loaded: the cell from it to the next runs back along the
                    // edge that ends at that point.
                    let edge = (2 * m - 2 - j) % m;
                    Strip { span: edge, from: (edge + 1) as f64 / m as f64, to: edge as f64 / m as f64 }
                } else {
                    Strip { span: j, from: j as f64 / m as f64, to: (j + 1) as f64 / m as f64 }
                }
            })
            .collect();
        grids.push(Grid { rows, round: true, around: closed, strips });
        base += m * stations;
    }
    let ends = match (closed, loops.as_slice(), grids.first()) {
        (false, [l], Some(g)) if stations >= 2 => {
            let m = l.len();
            let (sides, caps) = (2 * m * (stations - 1), m.saturating_sub(2));
            [
                Some(End { faces: (sides..sides + caps).collect(), rim: g.rows[0].clone() }),
                Some(End { faces: (sides + caps..sides + 2 * caps).collect(), rim: g.rows[stations - 1].clone() }),
            ]
        }
        _ => [None, None],
    };
    (grids, ends)
}

/// The grid `sweep::sweep_open` lays an open section of `points` points out in, along a path of `stations` stations.
fn swept_open(stations: usize, closed: bool, points: usize) -> Grid {
    Grid {
        rows: (0..stations).map(|s| (0..points).map(|j| s * points + j).collect()).collect(),
        round: false,
        around: closed,
        strips: geometry::even(points, false, 1),
    }
}

/// A strip of a side: its first column, the profile's parameter at that column and at the next, and in each row of cells its
/// two triangles as the mesh winds them (none where two corners are one vertex).
#[derive(Clone, Debug, PartialEq)]
struct Band {
    column: usize,
    from: f64,
    to: f64,
    tris: Vec<[Option<[usize; 3]>; 2]>,
}

/// Where a face's points are, in the family's axes.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    /// A side: the mesh's vertices, its grid's rows of `columns` columns, the row lines it spans (`first` to `last`, a line past
    /// the last row the first again), and its strips, from its piece's start along the profile (`t0`) to its end (`t1`);
    /// `flip` when the profile runs its curve the other way from the way it was drawn, so u still runs along the curve as drawn.
    Side {
        vertices: Vec<P3>,
        rows: Vec<Vec<usize>>,
        first: usize,
        last: usize,
        columns: usize,
        bands: Vec<Band>,
        t0: f64,
        t1: f64,
        flip: bool,
    },
    /// An end or a surface: its triangles as the mesh winds them, the frame of its plane (its normal, X the family's as it lies
    /// in the face) and the box of its outline in that frame.
    End { tris: Vec<[P3; 3]>, frame: Frame, lo: [f64; 2], hi: [f64; 2] },
}

/// Each triangle of `mesh` by its corners in order, as the mesh winds it.
fn wound(mesh: &Mesh) -> HashMap<[usize; 3], [usize; 3]> {
    mesh.faces
        .iter()
        .map(|f| {
            let mut k = *f;
            k.sort_unstable();
            (k, *f)
        })
        .collect()
}

/// Side `side` of `built`: its shape, and its boundary as loops of vertices.
fn side_shape(built: &Built, side: &SideOf) -> Result<(Shape, Vec<Vec<usize>>), FaceError> {
    let grid = built.grids.get(side.grid).ok_or_else(|| layout_error("a side's grid is missing"))?;
    let wound = wound(built.mesh);
    let (columns, rows, (first, last)) = (grid.rows[0].len(), grid.rows.len(), side.rows);
    if last <= first || last > row_cells(grid) {
        return Err(layout_error("a side spans no rows of its grid"));
    }
    let mut bands = Vec::with_capacity(side.strips.len());
    for &c in &side.strips {
        let strip = grid.strips[c];
        let mut tris = Vec::with_capacity(row_cells(grid));
        for r in 0..row_cells(grid) {
            let mut pair = [None, None];
            for (slot, t) in pair.iter_mut().zip(cell(grid, r, c)) {
                if degenerate(t) {
                    continue;
                }
                let mut k = t;
                k.sort_unstable();
                *slot = Some(*wound.get(&k).ok_or_else(|| layout_error("a triangle of a side isn't in the form's mesh"))?);
            }
            tris.push(pair);
        }
        bands.push(Band { column: c, from: strip.from, to: strip.to, tris });
    }
    bands.sort_by(|a, b| a.from.min(a.to).total_cmp(&b.from.min(b.to)));
    let t0 = bands.iter().map(|b| b.from.min(b.to)).fold(f64::INFINITY, f64::min);
    let t1 = bands.iter().map(|b| b.from.max(b.to)).fold(f64::NEG_INFINITY, f64::max);
    if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
        return Err(layout_error("a side has no length along its profile"));
    }
    // Its column lines in turn along the profile, from its piece's start to its end.
    let mut lines: Vec<usize> = Vec::with_capacity(bands.len() + 1);
    for b in &bands {
        let next = (b.column + 1) % columns;
        let (low, high) = if b.from <= b.to { (b.column, next) } else { (next, b.column) };
        if lines.is_empty() {
            lines.push(low);
        }
        lines.push(high);
    }
    // Its row lines first to last, a line past the last row the first again.
    let along = |line: usize, cols: &[usize]| -> Vec<usize> { cols.iter().map(|c| grid.rows[line % rows][*c]).collect() };
    let up = |column: usize| -> Vec<usize> { (first..=last).map(|line| grid.rows[line % rows][column]).collect() };
    let (low, high) = (lines[0], lines[lines.len() - 1]);
    let whole = grid.round && side.strips.len() == grid.strips.len();
    let lines_up = last - first + 1;
    let loops = match (whole, last - first == rows) {
        // Along its first row, up its last line, back along its last row and down its first line.
        (false, false) => {
            let (rising, falling) = (up(high), up(low));
            let mut l = along(first, &lines);
            l.extend_from_slice(&rising[1..lines_up - 1]);
            l.extend(along(last, &lines).into_iter().rev());
            l.extend(falling[1..lines_up - 1].iter().rev());
            vec![l]
        }
        // Round the profile: its first row and its last.
        (true, false) => vec![along(first, &lines[..lines.len() - 1]), along(last, &lines[..lines.len() - 1])],
        // Round the rows: its first line and its last, each once round.
        (false, true) => {
            let round = |column: usize| -> Vec<usize> { (first..last).map(|line| grid.rows[line % rows][column]).collect() };
            vec![round(low), round(high)]
        }
        (true, true) => Vec::new(),
    };
    // Every strip of a side lies along the one curve that makes it.
    let flip = side.strips.first().is_some_and(|c| built.namer.reversed(grid.strips[*c].span));
    let shape = Shape::Side { vertices: built.mesh.vertices.clone(), rows: grid.rows.clone(), first, last, columns, bands, t0, t1, flip };
    Ok((shape, loops))
}

/// End `end` of a form's `mesh`: its shape, and its outline as a loop of vertices.
fn end_shape(mesh: &Mesh, end: &End) -> Result<(Shape, Vec<Vec<usize>>), FaceError> {
    let tris: Vec<[P3; 3]> = end.faces.iter().map(|k| mesh.faces[*k].map(|i| mesh.vertices[i])).collect();
    let normal = tris.iter().fold([0.; 3], |s, [a, b, c]| add(s, cross(sub(*b, *a), sub(*c, *a))));
    let frame =
        Frame::from_z(mesh.vertices[end.rim[0]], normal, [1., 0., 0.]).map_err(|e| layout_error(format!("an end has no plane: {e}")))?;
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for i in &end.rim {
        let q = frame.inverse_point(mesh.vertices[*i]);
        lo = [lo[0].min(q[0]), lo[1].min(q[1])];
        hi = [hi[0].max(q[0]), hi[1].max(q[1])];
    }
    if !(hi[0] - lo[0] > EPS && hi[1] - lo[1] > EPS) {
        return Err(layout_error("an end has no area"));
    }
    Ok((Shape::End { tris, frame, lo, hi }, vec![end.rim.clone()]))
}

/// Loops of vertices without one twice in a row (round to the first), and without loops of fewer than three.
fn tidy(loops: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    loops
        .into_iter()
        .filter_map(|l| {
            let mut out: Vec<usize> = Vec::with_capacity(l.len());
            for i in l {
                if out.last() != Some(&i) {
                    out.push(i);
                }
            }
            while out.len() > 1 && out.first() == out.last() {
                out.pop();
            }
            (out.len() >= 3).then_some(out)
        })
        .collect()
}

impl Shape {
    /// The point at (u, v), the normal there and the way u runs, in the family's axes.
    fn at(&self, u: f64, v: f64) -> Result<(P3, P3, P3), FaceError> {
        match self {
            Shape::Side { vertices, rows, first, last, columns, bands, t0, t1, flip } => {
                let fault = || layout_error("a side's cell has no triangle there");
                let t = if *flip { t1 - u * (t1 - t0) } else { t0 + u * (t1 - t0) };
                let band = bands
                    .iter()
                    .find(|b| (b.from.min(b.to) - 1e-12..=b.from.max(b.to) + 1e-12).contains(&t))
                    .or(bands.last())
                    .ok_or_else(fault)?;
                let s = ((t - band.from) / (band.to - band.from)).clamp(0., 1.);
                if rows.is_empty() || *columns == 0 || last <= first {
                    return Err(fault());
                }
                let q = *first as f64 + v * (last - first) as f64;
                let r = (q.floor() as usize).min(last - 1).max(*first);
                let w = (q - r as f64).clamp(0., 1.);
                let (r1, r2, c2) = (r % rows.len(), (r + 1) % rows.len(), (band.column + 1) % columns);
                let [a, b, c, d] = [rows[r1][band.column], rows[r1][c2], rows[r2][c2], rows[r2][band.column]].map(|i| vertices[i]);
                // As the mesh splits the cell: abc where s is at least w, acd where it is less.
                let upper = s >= w;
                let point = if upper {
                    add(add(mul(a, 1. - s), mul(b, s - w)), mul(c, w))
                } else {
                    add(add(mul(a, 1. - w), mul(c, s)), mul(d, w - s))
                };
                let ds = if upper { sub(b, a) } else { sub(c, d) };
                let pair = band.tris.get(r).ok_or_else(fault)?;
                let tri = if upper { pair[0].or(pair[1]) } else { pair[1].or(pair[0]) };
                let [x, y, z] = tri.ok_or_else(fault)?.map(|i| vertices[i]);
                let normal = unit(cross(sub(y, x), sub(z, x))).map_err(|_| fault())?;
                let way = mul(ds, (band.to - band.from).signum() * if *flip { -1. } else { 1. });
                let along = unit(project(way, normal)).unwrap_or_else(|_| fallback(normal));
                Ok((point, normal, along))
            }
            Shape::End { tris, frame, lo, hi } => {
                let target = P2(lo[0] + u * (hi[0] - lo[0]), lo[1] + v * (hi[1] - lo[1]));
                let flat = |p: P3| {
                    let q = frame.inverse_point(p);
                    P2(q[0], q[1])
                };
                for [a, b, c] in tris {
                    let (fa, fb, fc) = (flat(*a), flat(*b), flat(*c));
                    let whole = (fb - fa).cross(fc - fa);
                    if whole.abs() < 1e-12 {
                        continue;
                    }
                    let wb = (target - fa).cross(fc - fa) / whole;
                    let wc = (fb - fa).cross(target - fa) / whole;
                    let wa = 1. - wb - wc;
                    if wa < -1e-9 || wb < -1e-9 || wc < -1e-9 {
                        continue;
                    }
                    let Ok(normal) = unit(cross(sub(*b, *a), sub(*c, *a))) else { continue };
                    let point = add(add(mul(*a, wa), mul(*b, wb)), mul(*c, wc));
                    let along = unit(project(frame.x, normal)).unwrap_or_else(|_| fallback(normal));
                    return Ok((point, normal, along));
                }
                Err(FaceError::Outside { u, v })
            }
        }
    }
}

/// How near, mm, two points of a section are one.
const SAME: f64 = 1e-6;

/// A point of a section as a key: to the millionth of a millimetre.
fn key(p: P2) -> (i64, i64) {
    ((p.0 / SAME).round() as i64, (p.1 / SAME).round() as i64)
}

/// The solids of `placed` in the project, as `Evaluation::pieces` draws them: each visible form that is a closed solid, voids
/// cut out of it, as triangles.
fn solids(placed: &Placed) -> Result<Vec<Vec<[P3; 3]>>, FaceError> {
    let ev = &placed.evaluation;
    // A piece for each visible form that isn't a void, in order: whether each is a solid.
    let mut closed = Vec::new();
    for id in &ev.order {
        if let Some(Evaluated::Form { mesh, appearance }) = ev.values.get(id) {
            if appearance.visible == Some(Expr::Number(0.)) || appearance.void {
                continue;
            }
            closed.push(mesh.closed);
        }
    }
    let pieces = ev.pieces();
    if pieces.len() != closed.len() {
        return Err(layout_error("the component's forms and the pieces they draw don't pair up"));
    }
    let (axes, mirrored) = (&placed.axes, placed.mirrored);
    Ok(pieces
        .into_iter()
        .zip(closed)
        .filter(|(_, closed)| *closed)
        .map(|(p, _)| p.tris.iter().map(|t| t.map(|q| placed_point(axes, mirrored, q))).collect())
        .collect())
}

/// Where triangles `tris` cross elevation `z`, as loops: what lies just above it, a corner at `z` counting as below. A corner
/// within [`SAME`] of `z` is at it: a level and a height that meet only to within rounding (2438.4 + 2590.8 is a hair over
/// 5029.2) meet. A crossing is kept however short unless its two ends are one point of the section ([`key`]): one a hair from
/// a corner a hair off `z` is what joins its neighbours there, and a loop broken there closes nowhere.
fn cut(tris: &[[P3; 3]], z: f64) -> Vec<Vec<P2>> {
    let height = |p: P3| if (p[2] - z).abs() <= SAME { z } else { p[2] };
    let mut segments: Vec<(P2, P2)> = Vec::new();
    for t in tris {
        let above = t.map(|p| height(p) > z);
        if above.iter().all(|a| *a) || !above.iter().any(|a| *a) {
            continue;
        }
        let mut ends = Vec::with_capacity(2);
        for k in 0..3 {
            let k2 = (k + 1) % 3;
            if above[k] != above[k2] {
                // From the corner below to the one above, the same whichever triangle the edge is seen from.
                let (lo, hi) = if above[k] { (t[k2], t[k]) } else { (t[k], t[k2]) };
                let f = (z - height(lo)) / (height(hi) - height(lo));
                ends.push(P2(lo[0] + f * (hi[0] - lo[0]), lo[1] + f * (hi[1] - lo[1])));
            }
        }
        if let [a, b] = ends.as_slice()
            && key(*a) != key(*b)
        {
            segments.push((*a, *b));
        }
    }
    joined(&segments, false)
}

/// Segments joined end to end into closed loops: either way round each, or, `directed`, each from its first end to its second.
/// A run that doesn't close is left out.
fn joined(segments: &[(P2, P2)], directed: bool) -> Vec<Vec<P2>> {
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, (a, b)) in segments.iter().enumerate() {
        at.entry(key(*a)).or_default().push(i);
        if !directed {
            at.entry(key(*b)).or_default().push(i);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut loops = Vec::new();
    for first in 0..segments.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let (start, mut here) = segments[first];
        let mut ring = vec![start];
        let mut closes = false;
        for _ in 0..segments.len() {
            if key(here) == key(start) {
                closes = true;
                break;
            }
            ring.push(here);
            let Some(next) = at.get(&key(here)).and_then(|list| list.iter().copied().find(|i| !used[*i])) else { break };
            used[next] = true;
            let (a, b) = segments[next];
            here = if directed || key(a) == key(here) { b } else { a };
        }
        if closes {
            let ring = simplified(&ring);
            if ring.len() >= 3 && geom::area(&ring).abs() > SAME {
                loops.push(ring);
            }
        }
    }
    loops
}

/// A loop without the points that lie on the straight line between their neighbours.
fn simplified(ring: &[P2]) -> Vec<P2> {
    let straight = |a: P2, b: P2, c: P2| {
        let base = c - a;
        let l = base.length();
        if l < SAME {
            return b.dist(a) < SAME;
        }
        base.cross(b - a).abs() / l < SAME && (b - a).dot(base) >= 0. && (c - b).dot(base) >= 0.
    };
    let mut out: Vec<P2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if out.last().is_some_and(|q| q.dist(p) < SAME) {
            continue;
        }
        out.push(p);
        while out.len() >= 3 && straight(out[out.len() - 3], out[out.len() - 2], out[out.len() - 1]) {
            out.remove(out.len() - 2);
        }
    }
    while out.len() >= 3 {
        let n = out.len();
        if out[0].dist(out[n - 1]) < SAME || straight(out[n - 2], out[n - 1], out[0]) {
            out.pop();
        } else if straight(out[n - 1], out[0], out[1]) {
            out.remove(0);
        } else {
            break;
        }
    }
    out
}

/// Loops that don't cross, as regions: a loop inside an even number of the others an outline, counter-clockwise; one inside an
/// odd number a hole, clockwise, of the smallest outline round it.
fn nested(loops: Vec<Vec<P2>>) -> Vec<Region> {
    let inside = |i: usize, j: usize| i != j && loops[i].first().is_some_and(|p| geom::contains(&loops[j], *p));
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|j| inside(i, *j)).count()).collect();
    let mut regions: Vec<(usize, Region)> = Vec::new();
    for (i, l) in loops.iter().enumerate() {
        if depth[i].is_multiple_of(2) {
            let mut outer = l.clone();
            if geom::area(&outer) < 0. {
                outer.reverse();
            }
            regions.push((i, Region { outer, holes: Vec::new() }));
        }
    }
    for (i, l) in loops.iter().enumerate() {
        if depth[i] % 2 == 1 {
            let parent = regions
                .iter_mut()
                .filter(|(j, _)| depth[*j] + 1 == depth[i] && inside(i, *j))
                .min_by(|a, b| geom::area(&a.1.outer).total_cmp(&geom::area(&b.1.outer)));
            if let Some((_, region)) = parent {
                let mut hole = l.clone();
                if geom::area(&hole) > 0. {
                    hole.reverse();
                }
                region.holes.push(hole);
            }
        }
    }
    regions.into_iter().map(|(_, r)| r).collect()
}

/// Two points just either side of the middle of edge `a`–`b`: on its left, then on its right.
fn beside(a: P2, b: P2) -> Option<[P2; 2]> {
    let d = b - a;
    let l = d.length();
    if l < SAME {
        return None;
    }
    let step = 1e-2 * l.min(1.);
    let off = P2(-d.1 / l * step, d.0 / l * step);
    let middle = P2((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    Some([middle + off, middle - off])
}

/// The regions the solids' cuts (`cuts`, each solid's loops) cover together: where they overlap, joined, and a hole kept
/// where nothing covers it.
fn united(cuts: &[Vec<Vec<P2>>]) -> Vec<Region> {
    let segments: Vec<(P2, P2)> = cuts.iter().flatten().flat_map(|l| (0..l.len()).map(move |k| (l[k], l[(k + 1) % l.len()]))).collect();
    let covered = |p: P2| cuts.iter().any(|loops| loops.iter().filter(|l| geom::contains(l, p)).count() % 2 == 1);
    // The edges of the plan the loops make, each once (every one is on a face or a piece's outline): those with some solid on
    // one side and none on the other are the border of what they cover together, each turned to have the covered side on its
    // left.
    let mut seen: HashSet<((i64, i64), (i64, i64))> = HashSet::new();
    let mut border: Vec<(P2, P2)> = Vec::new();
    for face in geom::faces(&segments, SAME) {
        for k in 0..face.len() {
            let (a, b) = (face[k], face[(k + 1) % face.len()]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb || !seen.insert(if ka < kb { (ka, kb) } else { (kb, ka) }) {
                continue;
            }
            let Some([left, right]) = beside(a, b) else { continue };
            match (covered(left), covered(right)) {
                (true, false) => border.push((a, b)),
                (false, true) => border.push((b, a)),
                _ => {}
            }
        }
    }
    nested(joined(&border, true))
}
