//! `--benchmark`: a fixed workload of the job's own hot paths, run on this machine's threads
//! (`RAYON_NUM_THREADS`), so a browser (WASM) and a server worker (native) can be compared by
//! one number (spec 2026-11-18-browser-compute-design, «Honest comparison»). A job is i_overlay
//! offsets, unions and differences in rayon (the support model, ~75 % of a P1S job) and raster
//! packing (~25 %); the workload has both in that ratio, on synthetic shapes (no slicer
//! settings or models ship with it). A job does not scale with threads like a pure parallel
//! loop: U1 native 62.9 / 34.6 / 13.8 s at 1 / 2 / 8 threads (x1.82, x4.56) is Amdahl with ~10 %
//! serial work, P1S the same (x4.6 at 8); `SERIAL_TASKS` keeps that share here so the score
//! ranks a 16-thread browser against a 2-thread worker the way their jobs compare.
//! Prints one JSON line; deterministic work, only time varies.
use std::time::Instant;

use goat_packer::{
    Footprint, PackOptions, Point, Rect, pack_footprint,
    polygon_ops::{IntPoint, Join, Ring, difference, offset, union_many},
};
use rayon::prelude::*;

/// Grid units per mm for the synthetic rings (the support model's scale order).
const UNITS_PER_MM: f64 = 1000.0;
/// Geometry tasks run one after another (the job's serial share, see above).
const SERIAL_TASKS: usize = 11;
/// Independent geometry tasks (the support model's members x layers).
const GEOMETRY_TASKS: usize = 72;
/// Independent pack runs (the angle families and members).
const PACK_TASKS: usize = 24;

/// A star of `points` tips with radius between `inner` and `outer` mm, centred at `centre`.
fn star(centre: (f64, f64), inner: f64, outer: f64, points: usize, turn: f64) -> Vec<(f64, f64)> {
    (0..points * 2)
        .map(|i| {
            let radius = if i % 2 == 0 { outer } else { inner };
            let angle = turn + std::f64::consts::PI * i as f64 / points as f64;
            (
                centre.0 + radius * angle.cos(),
                centre.1 + radius * angle.sin(),
            )
        })
        .collect()
}

fn ring(points: &[(f64, f64)]) -> Ring {
    points
        .iter()
        .map(|&(x, y)| IntPoint::new((x * UNITS_PER_MM) as i32, (y * UNITS_PER_MM) as i32))
        .collect()
}

/// One support-model-like task: a cluster of branch sections grown, united, cut by a wall.
fn geometry_task(seed: usize) -> usize {
    let turn = seed as f64 * 0.37;
    let sections: Vec<Ring> = (0..24)
        .map(|i| {
            let angle = turn + i as f64 * 0.26;
            ring(&star(
                (20.0 * angle.cos(), 20.0 * angle.sin()),
                1.2,
                2.4,
                9,
                angle,
            ))
        })
        .collect();
    let mut region = union_many(&sections);
    for step in 0..6 {
        region = offset(&region, 0.35 * UNITS_PER_MM, Join::Round(5.0));
        let wall = ring(&star(
            (0.0, 0.0),
            12.0 + step as f64,
            15.0 + step as f64,
            40,
            turn,
        ));
        region = difference(&region, &[wall]);
    }
    region.iter().map(Vec::len).sum()
}

fn pack_task(seed: usize) -> usize {
    let mut outline: Vec<Point> = star((0.0, 0.0), 14.0, 22.0, 7, seed as f64 * 0.11)
        .into_iter()
        .map(|(x, y)| Point { x, y })
        .collect();
    outline.push(outline[0]);
    let footprint = Footprint {
        support_landing_loops: Vec::new(),
        layer_zones: Vec::new(),
        body_loops: vec![outline.clone()],
        bed_loops: None,
        loops: vec![outline],
        width: 0.0,
        height: 0.0,
        min_z: 0.0,
        max_z: 0.0,
        triangle_count: 0,
    };
    let options = PackOptions {
        bed: Rect::new(0.0, 0.0, 256.0, 256.0),
        body_bed: None,
        exclusions: Vec::new(),
        body_exclusions: Vec::new(),
        resolution: 0.25,
        resolutions: Vec::new(),
        clearance: 0.5,
        angle_step_deg: 30.0,
        attempts: 4,
        max_objects: 0,
        lock_orientation: false,
        support_overlap_mm: None,
        foreign_gaps: Default::default(),
        plate_rules: None,
        prefer_regular: 0,
    };
    pack_footprint(&footprint, &options).placements.len()
}

pub fn run() {
    let started = Instant::now();
    let serial: usize = (0..SERIAL_TASKS)
        .map(|i| geometry_task(GEOMETRY_TASKS + i))
        .sum();
    let vertices: usize = serial
        + (0..GEOMETRY_TASKS)
            .into_par_iter()
            .map(geometry_task)
            .sum::<usize>();
    let geometry_seconds = started.elapsed().as_secs_f64();
    let copies: usize = (0..PACK_TASKS).into_par_iter().map(pack_task).sum();
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{{\"event\":\"benchmark\",\"seconds\":{seconds:.3},\"geometry_seconds\":{geometry_seconds:.3},\"pack_seconds\":{:.3},\"threads\":{},\"check\":{}}}",
        seconds - geometry_seconds,
        rayon::current_num_threads(),
        vertices + copies
    );
}
