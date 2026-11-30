//! Time the production mesh operations with the Arris facade's dimensions.
#[path = "../../../harness/facade.rs"]
mod facade;

use bimcraft_core::family::Frame;
use bimcraft_core::family::kernel::{
    Budget, FormKernel, KernelError, Loops, MeshKernel, MeshSolid, Sections,
};
use bimcraft_core::geom::{P2, Region};
use facade::{Params, Times, params};
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_4, TAU};
use std::time::Instant;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn circle(centre: P2, radius: f64, start: f64) -> Vec<P2> {
    // The pinned family mesh uses 32 segments per turn.
    (0..32)
        .map(|i| {
            let angle = start + TAU * f64::from(i) / 32.0;
            P2(
                centre.0 + radius * angle.cos(),
                centre.1 + radius * angle.sin(),
            )
        })
        .collect()
}

fn profile(outer: Vec<P2>, holes: Vec<Vec<P2>>) -> Loops {
    Loops {
        regions: vec![Region { outer, holes }],
        curves: Vec::new(),
    }
}

fn panel(p: &Params) -> Result<([MeshSolid; 3], Times), KernelError> {
    let mut times = Times::default();
    let hole = P2(0.5 * p.w, 0.5 * p.t);
    let start = Instant::now();
    let outer = vec![
        P2(0., 0.),
        P2(p.w, 0.),
        P2(p.w, p.t),
        P2(p.t, p.t),
        P2(p.t, p.d),
        P2(0., p.d),
    ];
    let mut holes = Vec::new();
    if p.void == 2 {
        let mut inner = circle(hole, p.hole_r, 0.0);
        inner.reverse();
        holes.push(inner);
    }
    let mut slab = MeshKernel.extrude(&profile(outer, holes), &Frame::LEVEL, 0.0, p.h)?;
    times.extrude = start.elapsed();

    let start = Instant::now();
    let frame = Frame {
        origin: [0.25 * p.w, 0.5 * p.t, p.h],
        ..Frame::FRONT_BACK
    };
    let ring = profile(
        vec![
            P2(p.r_in, 0.),
            P2(p.r_out, 0.),
            P2(p.r_out, p.ring_h),
            P2(p.r_in, p.ring_h),
        ],
        vec![],
    );
    let ring = MeshKernel.revolve(&ring, [P2(0., 0.), P2(0., 1.)], &frame, 0.0, 360.0)?;
    times.revolve = start.elapsed();

    let start = Instant::now();
    let a = p.loft_a * 0.5;
    let loft = MeshKernel.loft(&Sections::Blend {
        base: vec![P2(a, a), P2(-a, a), P2(-a, -a), P2(a, -a)],
        top: circle(P2(0., 0.), p.loft_r, FRAC_PI_4),
        from: 0.0,
        to: 400.0,
        twist: 0,
        frame: Frame {
            origin: [0.75 * p.w, 0.5 * p.t, p.h],
            ..Frame::LEVEL
        },
    })?;
    times.loft = start.elapsed();

    if p.void == 1 {
        let start = Instant::now();
        let cutter = MeshKernel.extrude(
            &profile(circle(hole, p.hole_r, 0.0), vec![]),
            &Frame::LEVEL,
            -10.0,
            p.h + 10.0,
        )?;
        slab = MeshKernel.cut(&slab, &cutter, &mut Budget::default())?;
        times.boolean = start.elapsed();
    }
    Ok(([slab, ring, loft], times))
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [variant, count, threads] = args.as_slice() else {
        return Err("usage: mesh_panels <a|b|c> <panels> <threads>".into());
    };
    let void = match variant.as_str() {
        "a" => 0,
        "b" => 1,
        "c" => 2,
        _ => return Err("unknown facade variant".into()),
    };
    let n: usize = count.parse().map_err(|_| "invalid panel count")?;
    let threads: usize = threads.parse().map_err(|_| "invalid thread count")?;
    if n == 0 || threads == 0 {
        return Err("panel count and thread count must be positive".into());
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| e.to_string())?;
    pool.install(|| {
        let dimensions: Vec<_> = (0..n).map(|i| params(i, void)).collect();
        let start = Instant::now();
        // Hold all three bodies per panel until the timed build ends, as the Arris run does.
        let definitions: Vec<_> = dimensions.par_iter().map(panel).collect();
        let wall = start.elapsed();
        let mut times = Times::default();
        let mut triangles = 0;
        for result in definitions {
            let (bodies, measured) = result.map_err(|e| e.0)?;
            for body in bodies {
                if body.mesh.tris.is_empty() { return Err("panel operation returned an empty body".into()); }
                triangles += body.mesh.tris.len();
            }
            times += measured;
        }
        println!("PANELS variant={variant} n={n} threads={threads} build_ok={n} errors=0 build_wall_ms={:.0}", wall.as_secs_f64() * 1e3);
        times.report(void, n);
        println!("MESH triangles={triangles}");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(body: &MeshSolid) -> f64 {
        body.mesh
            .tris
            .iter()
            .map(|&[a, b, c]| {
                (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum::<f64>()
            .abs()
    }

    #[test]
    fn both_holes_remove_the_same_prism_and_preserve_the_other_forms() {
        for i in [0, 996, 9999] {
            let p = params(i, 0);
            let (plain, _) = panel(&p).unwrap();
            let slab = (p.w * p.t + (p.d - p.t) * p.t) * p.h;
            let circle_area_factor = 16.0 * (TAU / 32.0).sin();
            let hole = circle_area_factor * p.hole_r.powi(2) * p.h;
            let ring = circle_area_factor * (p.r_out.powi(2) - p.r_in.powi(2)) * p.ring_h;
            assert!((volume(&plain[0]) - slab).abs() < slab * 1e-7);
            assert!((volume(&plain[1]) - ring).abs() < ring * 1e-7);
            assert!(volume(&plain[2]) > 0.0);
            for variant in [1, 2] {
                let (cut, _) = panel(&params(i, variant)).unwrap();
                assert!((volume(&cut[0]) - (slab - hole)).abs() < slab * 1e-7);
                assert_eq!(cut[1], plain[1]);
                assert_eq!(cut[2], plain[2]);
            }
        }
    }
}
