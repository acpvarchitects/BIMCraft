//! Explicit relationships between project solids.
use super::*;

fn pair(command: &str, m: &Model, args: &Value) -> Result<(Id, Id), String> {
    only(command, args, &["target", "cutter"])?;
    let id = |key| element_id(command, m, args.get(key).ok_or_else(|| bad(command, format!("missing `{key}`")))?);
    let (wall, by) = (id("target")?, id("cutter")?);
    if m.wall(wall).is_none() || !matches!(m.elements.get(by), Some(Element::Component(_))) {
        return Err(bad(command, "the target must be a wall and the cutter a placed family instance"));
    }
    Ok((wall, by))
}

pub(super) fn cut(s: &mut Session, args: &Value) -> R {
    let cmd = "cut_geometry";
    let m = &s.model;
    let (target, by) = pair(cmd, m, args)?;
    let (Some(w), Some(Element::Component(c))) = (m.wall(target), m.elements.get(by)) else {
        return Err(bad(cmd, "missing wall or cutter"));
    };
    if w.panel_of.is_some() || m.types.wall.get(&w.type_name).is_some_and(|t| t.curtain.is_some()) {
        return Err(bad(cmd, "a curtain wall or one of its panel walls cannot be cut"));
    }
    let guid = m.guid(by);
    if w.void_cuts.contains(&guid) || m.hosted_voids(target).iter().any(|(id, _)| *id == by) {
        return Err(bad(cmd, format!("{} already cuts {}", m.shown(by), m.shown(target))));
    }
    if !m.families.get(&c.family).is_some_and(|f| f.cut_with_voids_when_loaded) {
        return Err(bad(cmd, format!("enable Cut with Voids When Loaded in family `{}`", c.family)));
    }
    let voids = m.placed_host_voids(c);
    if voids.is_empty() || !crate::view3d::takes_from_wall(m, target, &voids) {
        return Err(bad(cmd, format!("{} has no host-cutting void that removes material from {}", m.shown(by), m.shown(target))));
    }
    if let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(target) {
        w.void_cuts.push(guid);
    }
    Ok(json!({"id":target,"cutter":by}))
}

pub(super) fn uncut(s: &mut Session, args: &Value) -> R {
    let cmd = "uncut_geometry";
    let (target, by) = pair(cmd, &s.model, args)?;
    let guid = s.model.guid(by);
    if !s.model.wall(target).is_some_and(|w| w.void_cuts.contains(&guid)) {
        return Err(bad(cmd, "the cutter has no explicit cut on this wall"));
    }
    if let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(target) {
        w.void_cuts.retain(|g| *g != guid);
    }
    Ok(json!({"id":target,"cutter":by}))
}
