//! What is selected in a family's plan or elevation copied by a Ctrl+drag. Each copy is a new
//! element: a form with a new GUID and a new GUID for every line of its sketch, top and profiles (its formulas as they are),
//! a reference plane or line, a symbol, a connector and a nested instance (the same type) each with a new GUID, ids left
//! to be given. What a copy is drawn on is the copy of it where that is copied too, else what the original is drawn on. A
//! dimension is copied where every reference of it is copied, its references the copies: one selected, or one that holds a
//! constraint (a label, which keeps its parameter, a lock, EQ, Align's lock) among what is copied (a reporting parameter's
//! label isn't one, and a selected dimension's copy measures without it); one that reaches past the
//! copies isn't, so a lock to what isn't copied is dropped, as Revit drops it. Parameters aren't copied. A datum and a plane
//! that defines the origin, and what a pivot turns or is drawn on what it turns, aren't copied ([`CopyRefused`]). The copies are made where the originals are: a move
//! ([`Family::move_by`]) then puts them where they go.

use super::*;
use crate::family::nested::NestedInstance;

/// What a copy takes: the family's own reference planes and its reference lines by GUID, its forms, symbols, connectors and
/// nested instances by place, its dimensions selected by GUID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copying {
    pub planes: Vec<Guid>,
    pub lines: Vec<Guid>,
    pub model_lines: Vec<Guid>,
    pub forms: Vec<usize>,
    pub symbols: Vec<usize>,
    pub connectors: Vec<usize>,
    pub nested: Vec<usize>,
    pub dimensions: Vec<Guid>,
    /// Keep Host off: the work plane what is copied without what it is drawn on goes onto, staying where it is (none: Keep
    /// Host on, each copy drawn on what its original is). A reference or a model line lying in it, a form or a nested instance
    /// on a plane facing the same way; what can't stay where it is on it keeps its own.
    pub work_plane: Option<PlaneRef>,
}

/// Why a copy is refused, naming what isn't copied ([`Family::said`]).
#[derive(Clone, Debug, PartialEq)]
pub enum CopyRefused {
    /// A datum: Ref. Level and the two Center planes are the family's own, one each.
    Datum(Named),
    /// A plane that defines the origin, which one plane does in its direction.
    Origin(Named),
    /// A plane or a reference line that turns about a pivot, or a form or a line drawn on one: a pivot holds it to a
    /// point, which its copy would share.
    Pivot(Named),
}

/// The copies, made where the originals are, unpinned (FE-17), each list in the order of what it copies: to be added after the family's own.
/// `selected`, the dimensions among them copied because they were selected (the rest hold constraints among the copies);
/// `guids`, each original's GUID (an element's or a sketch line's) and its copy's.
#[derive(Clone, Debug, Default)]
pub struct Copies {
    pub planes: Vec<RefPlane>,
    pub lines: Vec<RefLine>,
    pub model_lines: Vec<super::super::ModelLine>,
    pub forms: Vec<Form>,
    pub symbols: Vec<Symbol>,
    pub connectors: Vec<Connector>,
    pub nested: Vec<NestedInstance>,
    pub dimensions: Vec<FamilyDimension>,
    /// The place in the family's dimensions of what each of `dimensions` copies.
    pub dimensions_of: Vec<usize>,
    pub selected: Vec<Guid>,
    pub guids: BTreeMap<Guid, Guid>,
}

impl Copies {
    /// What `host` names for a copy: the copy of it where it is copied, else itself.
    fn host(&self, host: PlaneRef) -> PlaneRef {
        match host {
            PlaneRef::Plane(g) => PlaneRef::Plane(self.guids.get(&g).copied().unwrap_or(g)),
            PlaneRef::Line(g, face) => PlaneRef::Line(self.guids.get(&g).copied().unwrap_or(g), face),
        }
    }

    /// A new GUID for `g`, remembered (a nil one stays nil: nothing names it).
    fn renew(&mut self, g: Guid) -> Guid {
        if g.is_nil() {
            return g;
        }
        let new = Guid::new();
        self.guids.insert(g, new);
        new
    }

    /// The copied witness for `r`. An implicit wall face stays with the host even if a copied form uses its GUID.
    pub(in crate::family) fn reference(&self, family: &Family, r: DimRef) -> Option<DimRef> {
        let m = |g: Guid| self.guids.get(&g).copied();
        Some(match r {
            DimRef::Plane(g) if family.host_face(g).is_some() => return None,
            DimRef::Plane(g) => DimRef::Plane(m(g)?),
            DimRef::Form(g, e) => DimRef::Form(m(g)?, e),
            DimRef::Sketch(f, l) => DimRef::Sketch(m(f)?, m(l)?),
            DimRef::Point(f, l, s) => DimRef::Point(m(f)?, m(l)?, s),
            DimRef::Line(g, face) => DimRef::Line(m(g)?, face),
            DimRef::LinePoint(g, s) => DimRef::LinePoint(m(g)?, s),
            DimRef::ModelLine(g) => DimRef::ModelLine(m(g)?),
            DimRef::ModelLinePoint(g, s) => DimRef::ModelLinePoint(m(g)?, s),
        })
    }
}

impl Copies {
    /// The copied forms' cutting lists (FE-16) as their copies' own, where `originals` are the family's forms and `taken`
    /// the places of those copied, in the order of `self.forms`. Both ends copied: the list names the copy. Only one: the
    /// reference is dropped, as an Align lock is. But a copy lands after the family's own forms, so the voids listed after
    /// the original, which cut it, would be listed before the copy and cut it no longer: each is named in the copy's `cut_by`
    /// (a copy of one listed after the copy cuts it by the order); a copy lands beside its original in the editor, where they
    /// are redundant, and [`Family::tidy_cutting`] takes them out. `uncut_by` is kept the same way.
    fn carry_cuts(&mut self, originals: &[Form], taken: &[usize]) {
        let taken: Vec<usize> = taken.iter().copied().filter(|i| originals.get(*i).is_some()).collect();
        let pos: BTreeMap<Guid, usize> =
            taken.iter().enumerate().filter(|(_, i)| !originals[**i].guid.is_nil()).map(|(k, i)| (originals[*i].guid, k)).collect();
        let copy_of = |g: &Guid| self.guids.get(g).copied().filter(|_| pos.contains_key(g));
        let mut carried = Vec::new();
        for (k, &i) in taken.iter().enumerate() {
            let f = &originals[i];
            // A copy of a void listed after the copy cuts it by the order, so naming it would be redundant.
            let redundant =
                |g: &Guid| originals.iter().any(|v| v.guid == *g && v.void && v.cuts().forms()) && pos.get(g).is_some_and(|p| *p > k);
            let mut by: Vec<Guid> = f.cut_by.iter().filter(|g| !redundant(g)).filter_map(copy_of).collect();
            let joined: Vec<Guid> = f.joined_by.iter().filter_map(copy_of).collect();
            // What it was told not to be cut by stays off the copy: a copy of a void listed after the copy (a copy of one before
            // it cuts nothing of it), and a void that isn't copied, which an editor that puts the copy beside the original
            // lists after it. Where a copy lands before such a void, [`Family::tidy_cutting`] takes the entry out.
            let uncut: Vec<Guid> =
                f.uncut_by.iter().filter(|g| pos.get(g).is_none_or(|p| *p > k)).map(|g| copy_of(g).unwrap_or(*g)).collect();
            if !f.void {
                for v in originals.iter().skip(i + 1).filter(|v| v.void && v.cuts().forms() && !v.guid.is_nil()) {
                    if f.uncut_by.contains(&v.guid) {
                        continue;
                    }
                    match pos.get(&v.guid) {
                        // Listed after the copy, it cuts it by the order.
                        Some(p) if *p > k => {}
                        Some(_) => by.extend(copy_of(&v.guid)),
                        None => by.push(v.guid),
                    }
                }
            }
            let mut seen = BTreeSet::new();
            by.retain(|g| seen.insert(*g));
            carried.push((by, uncut, joined));
        }
        for (c, (by, uncut, joined)) in self.forms.iter_mut().zip(carried) {
            (c.cut_by, c.uncut_by, c.joined_by) = (by, uncut, joined);
        }
    }
}

impl Family {
    /// [`Family::copies`], for copies then moved `by` (the family's axes, mm) for `values`: a dimension holding a constraint
    /// (a label, a lock, EQ, Align's lock) between what is copied and what isn't comes along too, measuring from the copies to
    /// what isn't copied, where it still holds once the copies are moved; one that wouldn't is dropped and counted, so moving
    /// the copies never pulls what isn't copied after them. A selected one that wouldn't is copied measuring without its
    /// constraints (an Align lock, which is only a lock, not at all). The copies, and how many constraints were dropped.
    pub fn copies_by(&self, copying: &Copying, values: &BTreeMap<String, Val>, by: P3) -> Result<(Copies, usize), CopyRefused> {
        let mut out = self.copies(copying)?;
        let inner = out.dimensions.len();
        let reporting = |l: &str| self.reporting(l);
        // Measured where the type has them, as the move of the copies does; one that can't be solved, as drawn.
        let flexed = self.flexed(values).ok();
        let seen: &Family = flexed.as_deref().unwrap_or(self);
        let mut dropped = 0;
        for (k, d) in self.dimensions.iter().enumerate() {
            if out.dimensions_of.contains(&k) {
                continue;
            }
            let selected = copying.dimensions.contains(&d.guid);
            let constrains = d.constrains(&reporting);
            if !(selected || constrains) {
                continue;
            }
            let mapped: Vec<Option<DimRef>> = d.refs.iter().map(|r| out.reference(self, *r)).collect();
            if mapped.iter().all(Option::is_none) {
                continue;
            }
            let (copy, gone) = seen.held_past(d, &mapped, selected, values, by);
            dropped += gone;
            let Some(copy) = copy else { continue };
            if selected {
                out.selected.push(copy.guid);
            }
            out.dimensions.push(copy);
            out.dimensions_of.push(k);
        }
        dropped += self.ease(&mut out, inner, values);
        Ok((out, dropped))
    }

    /// This family with the copies in `out` in it, where they were copied.
    fn with_copies(&self, out: &Copies) -> Family {
        let mut with = self.clone();
        with.planes.extend(out.planes.iter().cloned());
        with.lines.extend(out.lines.iter().cloned());
        with.model_lines.extend(out.model_lines.iter().cloned());
        with.forms.extend(out.forms.iter().cloned());
        with.dimensions.extend(out.dimensions.iter().cloned());
        with
    }

    /// The constraints in `out` from its `inner`th on, those to what isn't copied, let go where the family can't be solved with
    /// all of them: a plane copied along itself would be held twice, by its label and by EQ. They are taken in the family's order,
    /// each kept if every type that is solved without it is solved with it, else what of it can be; a selected one stays, measuring
    /// alone. How many went.
    fn ease(&self, out: &mut Copies, inner: usize, values: &BTreeMap<String, Val>) -> usize {
        if out.dimensions.len() <= inner {
            return 0;
        }
        let mut with = self.with_copies(out);
        let first = self.dimensions.len() + inner;
        let held = with.dimensions.split_off(first);
        let types = self.types.keys().filter_map(|t| self.values(t, &BTreeMap::new()).ok());
        let mut types: Vec<BTreeMap<String, Val>> = std::iter::once(values.clone()).chain(types).collect();
        types.retain(|v| with.solve(v).is_ok());
        let solved = |f: &Family| types.iter().all(|v| f.solve(v).is_ok());
        with.dimensions.extend(held.iter().cloned());
        if solved(&with) {
            return 0;
        }
        with.dimensions.truncate(first);
        let mut dropped = 0;
        let mut gone = Vec::new();
        for (i, d) in held.into_iter().enumerate() {
            with.dimensions.push(d);
            if solved(&with) {
                continue;
            }
            // Then what of it can be: the label (with the lock beside it) or EQ, and each lock by itself.
            let Some(d) = with.dimensions.pop() else { continue };
            let k = inner + i;
            if d.alignment {
                dropped += 1;
                gone.push(k);
                continue;
            }
            let mut holds = |t: &FamilyDimension| {
                with.dimensions.push(t.clone());
                let held = solved(&with);
                with.dimensions.pop();
                held
            };
            let mut kept = FamilyDimension { label: None, locked: Vec::new(), equal: false, ..d.clone() };
            if d.label.is_some() || d.equal {
                let locked = if d.label.is_some() { d.locked.clone() } else { Vec::new() };
                let whole = FamilyDimension { label: d.label.clone(), locked, equal: d.equal, ..d.clone() };
                if holds(&whole) { kept = whole } else { dropped += 1 }
            }
            for l in d.locked.iter().filter(|_| d.label.is_none()) {
                let mut more = kept.clone();
                more.locked.push(*l);
                if holds(&more) { kept = more } else { dropped += 1 }
            }
            if out.selected.contains(&d.guid) || kept.constrains(&|_| false) {
                with.dimensions.push(kept.clone());
                out.dimensions[k] = kept;
            } else {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let d = out.dimensions.remove(k);
            out.selected.retain(|g| *g != d.guid);
            if k < out.dimensions_of.len() {
                out.dimensions_of.remove(k);
            }
        }
        dropped
    }

    /// Constraint `d`, or a dimension `selected`, between what is copied (`mapped`, each of its references on a copy: that copy's)
    /// and what isn't, once the copies are moved `by`: the one that goes on the copies, with what of it still holds, if any does
    /// (or it is selected); and how many of its constraints don't. `self` is the family as measured.
    fn held_past(
        &self,
        d: &FamilyDimension,
        mapped: &[Option<DimRef>],
        selected: bool,
        values: &BTreeMap<String, Val>,
        by: P3,
    ) -> (Option<FamilyDimension>, usize) {
        let reporting = |l: &str| self.reporting(l);
        // Held by a copy: a constraint of the whole of it (a label, EQ, Align's lock), or a lock on a segment that ends at one.
        let whole = d.equal || d.alignment || d.label.as_deref().is_some_and(|l| !reporting(l));
        let ends_at_copy = |i: usize| [i, i + 1].iter().any(|k| mapped.get(*k).is_some_and(Option::is_some));
        if !selected && !whole && !d.locked.iter().any(|l| ends_at_copy(l.segment)) {
            return (None, 0);
        }
        let mut dropped = 0;
        let mut copy = FamilyDimension {
            id: 0,
            pinned: false,
            guid: Guid::new(),
            refs: d.refs.iter().zip(mapped).map(|(r, m)| m.unwrap_or(*r)).collect(),
            label: d.label.clone().filter(|l| !reporting(l)),
            ..d.clone()
        };
        // A lock between two references that aren't copied stays the original's own.
        if !selected {
            copy.locked.retain(|l| ends_at_copy(l.segment));
        }
        if whole && !self.holds_moved(&FamilyDimension { locked: Vec::new(), ..d.clone() }, mapped, values, by) {
            dropped += 1;
            if !selected || d.alignment {
                return (None, dropped);
            }
            (copy.label, copy.locked, copy.equal) = (None, Vec::new(), false);
        }
        // Each lock by itself: one between two copies holds whatever becomes of the next.
        let had = copy.locked.len();
        copy.locked.retain(|l| {
            let alone = FamilyDimension { label: None, equal: false, alignment: false, locked: vec![*l], ..d.clone() };
            self.holds_moved(&alone, mapped, values, by)
        });
        dropped += had - copy.locked.len();
        ((selected || copy.constrains(&reporting)).then_some(copy), dropped)
    }

    /// The constraints `outside` between what `out` copies (each reference to it already the copy's) and what stays in this
    /// family, brought along in `out` where they hold as the family stands now and still do once the copies are moved `by`; how
    /// many aren't, one to something the family no longer has among them.
    pub(in crate::family) fn bring_outside(
        &self,
        out: &mut Copies,
        outside: &[(FamilyDimension, Vec<bool>)],
        values: &BTreeMap<String, Val>,
        by: P3,
    ) -> usize {
        if outside.is_empty() {
            return 0;
        }
        // The family with the copies in it where they were copied: what the constraints are measured in.
        let with = self.with_copies(out);
        let inner = out.dimensions.len();
        let flexed = with.flexed(values).ok();
        let seen: &Family = flexed.as_deref().unwrap_or(&with);
        let mut dropped = 0;
        for (d, copied) in outside {
            let there = Family { dimensions: vec![d.clone()], ..with.clone() }.dangling_dimensions().is_empty();
            if !there || !seen.holds_as_it_stands(d, values) {
                dropped += 1;
                continue;
            }
            let mut d = d.clone();
            // A reporting parameter's label reads the length, it doesn't give it.
            if let Some(l) = d.label.as_deref().filter(|l| !self.reporting(l)) {
                if !self.holds_label(l, d.kind) {
                    dropped += 1;
                    continue;
                }
                d.follow_label(values);
            }
            let mapped: Vec<Option<DimRef>> = d.refs.iter().zip(copied).map(|(r, c)| c.then_some(*r)).collect();
            let (copy, gone) = seen.held_past(&d, &mapped, false, values, by);
            dropped += gone;
            out.dimensions.extend(copy);
        }
        dropped + self.ease(out, inner, values)
    }

    /// Whether what dimension `d` holds is so in the family as it stands: what it is locked to may have moved since `d` was
    /// copied. An angle's is left to the solver.
    fn holds_as_it_stands(&self, d: &FamilyDimension, values: &BTreeMap<String, Val>) -> bool {
        if !d.kind.is_aligned() {
            return true;
        }
        let Ok((_, at)) = self.stations(d, values) else { return false };
        let lengths: Vec<f64> = at.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-3;
        // A label holds the length its parameter has now, whatever it was when a lock was put on it too; one the family no longer
        // has holds nothing.
        let label = d.label.as_ref().filter(|l| !self.reporting(l));
        (label.is_some() || d.locked.iter().all(|l| lengths.get(l.segment).is_some_and(|v| near(*v, l.length))))
            && (!d.alignment || lengths.iter().all(|v| near(*v, 0.0)))
            && (!d.equal || lengths.iter().all(|v| near(*v, lengths[0])))
            && label.is_none_or(|l| matches!(values.get(l), Some(Val::Number(n)) if lengths.iter().all(|x| near(*x, *n))))
    }

    /// Whether dimension `d`'s constraints still hold once the references `moved` says (those of what is copied, by their
    /// copies) are moved `by`, the rest staying: a shift turns nothing, so an angle holds; an aligned one's locked, labelled
    /// and Align-locked segments keep their lengths, and an equal one's stay equal.
    fn holds_moved(&self, d: &FamilyDimension, moved: &[Option<DimRef>], values: &BTreeMap<String, Val>, by: P3) -> bool {
        if !d.kind.is_aligned() {
            return true;
        }
        let Ok((way, at)) = self.stations(d, values) else { return false };
        let shift = dot(way, by);
        let after: Vec<f64> = at.iter().zip(moved).map(|(s, m)| if m.is_some() { s + shift } else { *s }).collect();
        let length = |v: &[f64], i: usize| (v[i + 1] - v[i]).abs();
        let segments = at.len().saturating_sub(1);
        const SLACK: f64 = 1e-3;
        let kept = |i: usize| (length(&at, i) - length(&after, i)).abs() <= SLACK;
        let labelled = d.label.as_ref().is_some_and(|l| !self.reporting(l));
        let fixed = |i: usize| labelled || d.alignment || d.is_locked(i);
        if !(0..segments).filter(|i| fixed(*i)).all(kept) {
            return false;
        }
        !d.equal || (0..segments).all(|i| (length(&after, i) - length(&after, 0)).abs() <= SLACK)
    }

    /// The copies in `out` drawn on what isn't copied, drawn on `wp` instead where they can stay where they are on it (Keep Host
    /// off): a reference or a model line lying in it; a form's sketch (not a sweep's or a revolve's) or a nested instance's
    /// place on a plane parallel to it and facing the same way, taken into its axes.
    fn onto_work_plane(&self, out: &mut Copies, wp: PlaneRef) {
        let Ok(to) = self.frame(&wp) else { return };
        let copied: BTreeSet<Guid> = out.guids.values().copied().collect();
        let outside = |h: &PlaneRef| match h {
            PlaneRef::Plane(g) | PlaneRef::Line(g, _) => !copied.contains(g),
        };
        let lies = |p: P3| to.local(p).1.abs() <= TOL;
        for l in out.lines.iter_mut().filter(|l| outside(&l.host) && l.host != wp) {
            if lies(l.start) && lies(l.end) {
                l.host = wp;
            }
        }
        for l in out.model_lines.iter_mut().filter(|l| outside(&l.host) && l.host != wp) {
            if lies(l.start) && lies(l.end) {
                l.host = wp;
            }
        }
        // The same way up: a plane facing the other way would mirror what is drawn on it.
        let parallel = |from: &Frame| {
            let rows = crate::family::reexpress(from, &to)?;
            (rows.1 > 0.0 && rows.0[0][0] * rows.0[1][1] - rows.0[0][1] * rows.0[1][0] > 0.0).then_some(rows)
        };
        for f in out.forms.iter_mut().filter(|f| outside(&f.host) && f.host != wp && f.mesh.is_empty()) {
            if f.revolves() || f.kind().swept() {
                continue;
            }
            let Some(([rx, ry], _, d)) = self.frame(&f.host).ok().as_ref().and_then(parallel) else { continue };
            let affine = crate::family::affine;
            let map = |q: &[Expr; 2]| [affine(rx[0], &q[0], rx[1], &q[1], rx[2]), affine(ry[0], &q[0], ry[1], &q[1], ry[2])];
            f.sketch.iter_mut().for_each(|l| l.map_points(map, false));
            f.top.iter_mut().for_each(|l| l.map_points(map, false));
            let depth = |t: &Expr| affine(1.0, t, 0.0, &Expr::Number(0.0), d);
            (f.from, f.to) = (depth(&f.from), depth(&f.to));
            f.host = wp;
        }
        for n in out.nested.iter_mut().filter(|n| outside(&n.host) && n.host != wp) {
            let Some(([rx, ry], _, d)) = self.frame(&n.host).ok().as_ref().and_then(parallel) else { continue };
            // Turned in the new plane as its x is turned from the old one's.
            if (rx[0] - ry[1]).abs() > 1e-9 || (rx[1] + ry[0]).abs() > 1e-9 {
                continue;
            }
            let affine = crate::family::affine;
            let turn = ry[0].atan2(rx[0]).to_degrees();
            n.at = [affine(rx[0], &n.at[0], rx[1], &n.at[1], rx[2]), affine(ry[0], &n.at[0], ry[1], &n.at[1], ry[2])];
            n.offset = affine(1.0, &n.offset, 0.0, &Expr::Number(0.0), d);
            n.angle = affine(1.0, &n.angle, 0.0, &Expr::Number(0.0), turn);
            n.host = wp;
        }
    }

    /// The copies of what `copying` takes, made where the originals are; or why not.
    pub fn copies(&self, copying: &Copying) -> Result<Copies, CopyRefused> {
        let mut out = Copies::default();
        // In the family's order, so a line drawn on a line copied finds its host's copy made already.
        for p in self.planes.iter().filter(|p| copying.planes.contains(&p.guid)) {
            let said = Named::Plane(p.guid);
            if p.datum() {
                return Err(CopyRefused::Datum(said));
            }
            if p.defines_origin {
                return Err(CopyRefused::Origin(said));
            }
            if p.pivot.is_some() {
                return Err(CopyRefused::Pivot(said));
            }
        }
        if let Some(g) = copying.planes.iter().find(|g| !self.planes.iter().any(|p| p.guid == **g)) {
            // A datum the family doesn't list (a file of 17's): still a datum.
            return Err(CopyRefused::Datum(Named::Plane(*g)));
        }
        // What a pivot turns, and what is drawn on it, turns with it: its copy would turn about the same point.
        let turns = |host: &PlaneRef| match host {
            PlaneRef::Plane(h) => self.planes.iter().any(|p| p.guid == *h && p.pivot.is_some()),
            PlaneRef::Line(h, _) => self.lines.iter().any(|l| l.guid == *h && l.pivot.is_some()),
        };
        for l in self.lines.iter().filter(|l| copying.lines.contains(&l.guid)) {
            if l.pivot.is_some() || turns(&l.host) {
                return Err(CopyRefused::Pivot(Named::Line(l.guid)));
            }
        }
        for l in self.model_lines.iter().filter(|l| copying.model_lines.contains(&l.guid)) {
            if turns(&l.host) {
                return Err(CopyRefused::Pivot(Named::ModelLine(l.guid)));
            }
        }
        for &i in &copying.forms {
            if self.forms.get(i).is_some_and(|f| turns(&f.host)) {
                return Err(CopyRefused::Pivot(Named::Form(i)));
            }
        }
        for p in self.planes.iter().filter(|p| copying.planes.contains(&p.guid)) {
            let mut c = p.clone();
            c.id = 0;
            c.guid = out.renew(p.guid);
            c.pinned = false;
            // A name and a named reference (Left through Top) are one plane's: the copy has neither, as Revit's.
            c.name.clear();
            if c.reference.named() {
                c.reference = Reference::Weak;
            }
            out.planes.push(c);
        }
        for l in self.lines.iter().filter(|l| copying.lines.contains(&l.guid)) {
            let mut c = l.clone();
            c.id = 0;
            c.guid = out.renew(l.guid);
            c.pinned = false;
            c.host = out.host(l.host);
            if c.reference.named() {
                c.reference = Reference::Weak;
            }
            out.lines.push(c);
        }
        for l in self.model_lines.iter().filter(|l| copying.model_lines.contains(&l.guid)) {
            let mut c = l.clone();
            c.id = 0;
            c.guid = out.renew(l.guid);
            c.pinned = false;
            c.host = out.host(l.host);
            out.model_lines.push(c);
        }
        for &i in &copying.forms {
            let Some(f) = self.forms.get(i) else { continue };
            let mut c = f.clone();
            c.id = 0;
            c.guid = out.renew(f.guid);
            c.pinned = false;
            c.host = out.host(f.host);
            for l in c.all_lines_mut() {
                l.id = 0;
                l.guid = out.renew(l.guid);
            }
            out.forms.push(c);
        }
        out.carry_cuts(&self.forms, &copying.forms);
        for &i in &copying.symbols {
            let Some(s) = self.symbols.get(i) else { continue };
            out.symbols.push(Symbol { id: 0, pinned: false, guid: if s.guid.is_nil() { s.guid } else { Guid::new() }, ..s.clone() });
        }
        for &i in &copying.connectors {
            let Some(c) = self.connectors.get(i) else { continue };
            out.connectors.push(Connector { id: 0, pinned: false, guid: if c.guid.is_nil() { c.guid } else { Guid::new() }, ..c.clone() });
        }
        for &i in &copying.nested {
            let Some(n) = self.nested_instances.get(i) else { continue };
            let host = out.host(n.host);
            out.nested.push(NestedInstance {
                id: 0,
                pinned: false,
                guid: if n.guid.is_nil() { n.guid } else { Guid::new() },
                host,
                ..n.clone()
            });
        }
        if let Some(wp) = copying.work_plane {
            self.onto_work_plane(&mut out, wp);
        }
        let reporting = |l: &str| self.reporting(l);
        for (k, d) in self.dimensions.iter().enumerate() {
            let selected = copying.dimensions.contains(&d.guid);
            if !(selected || d.constrains(&reporting)) {
                continue;
            }
            let Some(refs) = d.refs.iter().map(|r| out.reference(self, *r)).collect::<Option<Vec<_>>>() else { continue };
            let guid = Guid::new();
            if selected {
                out.selected.push(guid);
            }
            // A reporting parameter is what one dimension measures: the copy measures without it.
            let label = d.label.clone().filter(|l| !reporting(l));
            out.dimensions.push(FamilyDimension { id: 0, pinned: false, guid, refs, label, ..d.clone() });
            out.dimensions_of.push(k);
        }
        Ok(out)
    }
}
