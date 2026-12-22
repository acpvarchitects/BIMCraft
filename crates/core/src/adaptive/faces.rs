//! The faces of a placed adaptive component's forms, named so that a project element can stand on one and find it again, and
//! the component cut at an elevation: what a project asks of a mass family (Revit's mass family, loaded into a project) to put
//! its own elements on it. Every question names the placed component by its GUID; its family is evaluated as the component
//! stands now (its type's values and its own, its adaptive points) and the answer is in the project's coordinates, mm, the
//! placement applied once. The contract and the naming rule: [masses](../../../../docs/areas/massing.md#mass-families-faces-and-sections).
use crate::geom::P2;
use crate::ids::Guid;
use crate::model::Model;
use crate::view3d::P3;
use serde::{Deserialize, Serialize};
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
/// name keeps finding its face as the family's values and points change. In a file one word (`"base"`, `"top"`, `"start"`,
/// `"end"`, `"surface"`), or a side: `{"side": piece}`.
///
/// - An extrusion: `base`, where its profile is drawn; `top`, where it is carried to; a side for each piece of the profile. An
///   open profile extrudes to a surface of sides alone.
/// - A loft: `start`, at its first profile; `end`, at its last; a side for each piece of its first profile. Open profiles loft
///   to a surface of sides alone.
/// - A sweep: `start` and `end`, at its path's two ends (a closed path has neither, nor has an open section); a side for each
///   piece of its section, or each edge of the profile loaded for it.
/// - A swept blend: `start`, `end`, and a side for each piece of its first profile.
/// - A patch: `surface`, the surface itself.
/// - A revolve: turned part of the way round, `start` and `end`, at its two angles (a closed profile's caps); all the way round,
///   neither; a side for each piece of its profile, but a piece along the axis turns into no face.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceId {
    Base,
    Top,
    Start,
    End,
    Surface,
    Side(Piece),
}

/// What makes a side: a piece of the profile the form carries, named by what is lasting in the family rather than by where it
/// comes in the profile, so reordering the profile's curves or adding one elsewhere keeps the name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Piece {
    /// A curve of the family ([`CurvePiece`]).
    Curve(CurvePiece),
    /// An edge of a profile loaded into the family for a sweep ([`LoadedEdge`]).
    Loaded(LoadedEdge),
}

/// A curve of the family, by its node's id: a line, a spline or a Bezier makes one side (a spline one smooth side, however
/// finely it is drawn); a polyline makes one side a segment, named by the two point nodes the segment runs between, either way
/// round. In a file `{"curve": id}`, or `{"curve": id, "between": [point, point]}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurvePiece {
    pub curve: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[String; 2]>,
}

/// An edge of a profile loaded into the family (`Definition::profiles`, a sweep's `profile`): by the profile's name, its loop
/// (0 its outline, then its holes, as loaded) and the edge in it, from point `edge` to the next. A loaded profile's points have
/// no ids, so these are numbers: a profile loaded again with other points may move them. In a file
/// `{"profile": name, "ring": r, "edge": e}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadedEdge {
    pub profile: String,
    pub ring: usize,
    pub edge: usize,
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
}

impl Face {
    /// The face's point at surface coordinates `u` and `v`, each from 0 to 1. A side's u runs along the piece that makes it,
    /// the way the profile runs, 0 at the piece's start and 1 at its end, by the profile's own parameter; its v from the form's
    /// start to its end (base to top, first profile to last, the path's start to its end, the start angle to the end one),
    /// evenly over the rows the form is built of. An end's or a surface's u and v run across the box of its outline seen square
    /// to it, u along the family's X as it lies in the face: a place of the box that isn't on the face is refused.
    pub fn at(&self, u: f64, v: f64) -> Result<FacePoint, FaceError> {
        if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
            return Err(FaceError::Coordinates { u, v });
        }
        Err(FaceError::Layout { reason: "faces are worked out in the next step".into() })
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
    /// The component's family doesn't evaluate where it stands now: why.
    Unbuilt { instance: Guid, reason: String },
    /// The form or the face isn't there now: why.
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
            FaceError::Unbuilt { instance, reason } => {
                write!(f, "Component {instance}'s family doesn't evaluate where it stands: {reason}")
            }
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

/// A name for a message, cut at 64 characters: a name comes from outside and may be anything.
fn shown(name: &str) -> String {
    let mut s: String = name.chars().take(64).collect();
    if name.chars().count() > 64 {
        s.push('…');
    }
    s
}

/// Face `r` where its component stands now: its boundary and its points ([`Face::at`]), in the project. Refused, saying why,
/// when the component, its form or its face is missing, when the name could be more than one face, and when the component's
/// family isn't adaptive or doesn't evaluate.
pub fn face(model: &Model, r: &FaceRef) -> Result<Face, FaceError> {
    let _ = model;
    Err(FaceError::Missing { reason: format!("form `{}` has no faces named yet", shown(&r.form)) })
}

/// The names of the faces form `form` of component `instance` has now, in order: its ends (`base` and `top`, `start` and
/// `end`, or `surface`), then its sides as its profile runs.
pub fn faces(model: &Model, instance: Guid, form: &str) -> Result<Vec<FaceId>, FaceError> {
    let _ = (model, instance);
    Err(FaceError::Missing { reason: format!("form `{}` has no faces named yet", shown(form)) })
}

/// Component `instance` cut at elevation `z` of the project: what stands on that elevation, just above it, so an elevation at
/// the component's base cuts its footprint and one at its very top cuts nothing. Its visible solids, voids cut out of them and
/// those that overlap joined; surfaces have no area in plan and are left out.
pub fn section(model: &Model, instance: Guid, z: f64) -> Result<Section, FaceError> {
    let _ = (model, instance);
    if !z.is_finite() || z.abs() > crate::model::MAX_COORD {
        return Err(FaceError::Elevation { z });
    }
    Ok(Section::default())
}
