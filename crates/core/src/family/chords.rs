//! How far a family curve may depart from its chord in a plan. A build runs synchronously;
//! nested forms inherit its tolerance. Independent draws and exports keep their own setting.

use std::cell::Cell;
use std::f64::consts::PI;

#[derive(Clone, Copy)]
enum Mode {
    Default,
    Measure(f64),
    Refine { tolerance: f64, corners: usize, triangles: usize },
}

thread_local! {
    static BUILD: Cell<Mode> = const { Cell::new(Mode::Default) };
}

fn with<T>(mode: Mode, build: impl FnOnce() -> T) -> (T, Mode) {
    struct Restore(Mode);
    impl Drop for Restore {
        fn drop(&mut self) {
            BUILD.set(self.0);
        }
    }
    let _restore = Restore(BUILD.replace(mode));
    (build(), BUILD.get())
}

/// World millimetres for half a pixel, rounded down to a power of two to keep nearby scales equal.
pub(crate) fn tolerance(scale: f64) -> Option<f64> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let band = (0.5 / scale).log2().floor();
    (band < 8.0).then(|| 2f64.powi(band.max(-4.0) as i32))
}

/// Build the usual mesh and measure the largest distance of any of its curves from a chord.
pub(crate) fn measure<T>(build: impl FnOnce() -> T) -> (T, f64) {
    let (value, mode) = with(Mode::Measure(0.0), build);
    let gap = match mode {
        Mode::Measure(gap) => gap,
        _ => 0.0,
    };
    (value, gap)
}

pub(crate) fn refine<T>(tolerance: f64, build: impl FnOnce() -> T) -> Option<T> {
    let (value, mode) = with(Mode::Refine { tolerance, corners: 0, triangles: 0 }, build);
    matches!(mode, Mode::Refine {corners, triangles, ..} if corners <= super::forms::MAX_RING && triangles <= super::MAX_BUILT)
        .then_some(value)
}

pub(super) fn steps(turn: f64, radius: f64) -> usize {
    let fraction = turn.abs() / 360.0;
    let usual = (fraction * super::SEGMENTS as f64 - 1e-9).ceil().max(1.0) as usize;
    match BUILD.get() {
        Mode::Measure(max) => {
            let gap = radius * (1.0 - (PI * fraction / usual as f64).cos());
            BUILD.set(Mode::Measure(max.max(gap)));
            usual
        }
        Mode::Refine { tolerance, corners, triangles } if radius > tolerance && radius.is_finite() => {
            // An arc with half-angle a strays r*(1-cos(a)) from its chord. Cap work even at extreme zoom.
            let full = (PI / (1.0 - tolerance / radius).acos()).min(2048.0);
            let steps = ((fraction * full).ceil() as usize).max(usual);
            let corners = corners.saturating_add(steps - usual);
            BUILD.set(Mode::Refine { tolerance, corners, triangles });
            if corners > super::forms::MAX_RING { usual } else { steps }
        }
        _ => usual,
    }
}

/// A refined mesh can reach an existing form or CSG limit; the view then uses its ordinary mesh.
pub(super) fn triangles(n: usize) -> Result<(), String> {
    if let Mode::Refine { tolerance, corners, triangles } = BUILD.get() {
        let triangles = triangles.saturating_add(n);
        BUILD.set(Mode::Refine { tolerance, corners, triangles });
        if triangles > super::MAX_BUILT || corners > super::forms::MAX_RING {
            return Err("the refined family exceeds the geometry budget".into());
        }
    }
    Ok(())
}

pub(super) fn refining() -> bool {
    matches!(BUILD.get(), Mode::Refine { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::Family;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn default_is_restored_after_refinement_and_invalid_scales_use_it() {
        for scale in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            assert!(tolerance(scale).is_none());
        }
        let ordinary = steps(360.0, 20000.0);
        assert_eq!(ordinary, 32);
        assert!(refine(0.5, || steps(360.0, 20000.0)).unwrap() > ordinary);
        assert_eq!(steps(360.0, 20000.0), ordinary);
        assert_eq!(tolerance(1.01), tolerance(1.99));
    }

    #[test]
    fn a_revolve_too_large_to_refine_keeps_its_default_mesh() {
        let f: Family = serde_json::from_value(json!({"types":{"One":{}},"forms":[{
            "circle":{"centre":[20000,0],"radius":4000},"axis":[[0,0],[0,1]],"to":360}]}))
        .unwrap();
        let values = f.values("One", &BTreeMap::new()).unwrap();
        let ordinary = f.pieces(&values).unwrap();
        assert!(!ordinary[0].tris.is_empty());
        let finer = refine(0.0625, || f.pieces(&values));
        assert!(finer.is_none_or(|p| p.is_err()));
        assert_eq!(f.pieces(&values).unwrap(), ordinary);
    }
}
