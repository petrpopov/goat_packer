use super::*;
use crate::pack::test_support::test_job;
use goat_packer::{Rect, support_model::precision::Precision};
use std::{io::Write, path::Path};
use zip::{ZipWriter, write::SimpleFileOptions};

fn small_job(dir: &Path) -> Job {
    let mut job = test_job(dir);
    job.args.source_3mf = dir.join("one.3mf");
    let mut zip = ZipWriter::new(std::fs::File::create(&job.args.source_3mf).unwrap());
    zip.start_file(
        "Metadata/project_settings.config",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"{"layer_height":"0.2","nozzle_diameter":"0.4","enable_support":"0"}"#)
        .unwrap();
    zip.finish().unwrap();
    job.args.orientation = Orientation::Auto;
    job.args.support_source = SupportSource::Model;
    job.args.precision = Precision::Fast;
    // One long narrow part, a 24 x 12 mm bed. No tower, no slicer, no disk cache.
    for v in &mut job.mesh.parts[0].vertices {
        v[0] *= 2.;
        v[1] *= 0.4;
    }
    job.rules.printable_area = Rect::new(-7., 2., 17., 14.);
    job.args.rotations = vec![90.];
    job
}

#[test]
fn a_part_too_long_at_the_submitted_angle_fits_at_a_real_finalist() {
    let dir = tempfile::tempdir().unwrap();
    let job = small_job(dir.path());
    let mut job = job;
    job.rules.support_clip_mm = 2.;
    job.args.foreign_gaps.push(goat_packer::ForeignGaps {
        base_mm: 0.25,
        band_mm: 1.,
    });
    assert_eq!(
        crate::pack::stage_plan(&job),
        [
            Stage::Geometry,
            Stage::Orientation,
            Stage::Packing,
            Stage::Assembling,
            Stage::Writing
        ]
    );
    let found = search(&job).unwrap();
    assert_eq!(found.modelled.model_seconds, 0.);
    assert_eq!(
        found.variants.len(),
        1,
        "no support gap or clip edge trials"
    );
    assert_eq!(found.variants[0].foreign_band_mm, 1.);
    assert!(found.variants[0].clip_edge.is_none());
    assert!(
        found
            .modelled
            .plan
            .prints
            .iter()
            .all(|p| !p.has_support_material() && !p.body.is_empty())
    );
    let r = &found.report;
    assert_eq!(r.estimated.len(), 72);
    assert_eq!(r.screened.len(), 4);
    let estimate = |turn| {
        r.estimated
            .iter()
            .find(|t| t.turn_deg == turn)
            .unwrap()
            .count
    };
    assert_eq!(estimate(0.), 0);
    assert!(estimate(90.) > 0);
    assert_ne!(r.turn_deg, 0.);
    assert!(!found.outcome.placements.is_empty());
    assert_eq!(
        found.modelled.plan.prints[0].rotation_deg,
        (90. + r.turn_deg) % 360.
    );
    found
        .modelled
        .plan
        .validate(
            &job.args,
            &found.outcome.placements,
            found.outcome.tower_anchor,
        )
        .unwrap();
}

#[test]
fn old_orientation_reports_still_read_without_geometric_scores() {
    let old =
        r#"{"turn_deg":0,"screened":[],"packed":[{"turn_deg":0,"count":1}],"screen_seconds":0}"#;
    let report: OrientationReport = serde_json::from_str(old).unwrap();
    assert!(report.estimated.is_empty() && report.failures.is_empty());
}

#[test]
fn the_screen_stops_at_the_symmetry_of_the_classes() {
    assert_eq!(screen_turns(&[0.0, 180.0]).len(), 36);
    assert_eq!(screen_turns(&[0.0, 90.0, 180.0, 270.0]).len(), 18);
    assert_eq!(screen_turns(&[0.0]).len(), 72);
    assert_eq!(screen_turns(&[10.0, 190.0])[1], 5.0);
}

#[test]
fn turn_zero_is_always_packed_then_the_best_screened_turn() {
    let screened: Vec<TurnCount> = [(0.0, 49), (5.0, 52), (10.0, 52), (20.0, 50)]
        .into_iter()
        .map(|(turn_deg, count)| TurnCount { turn_deg, count })
        .collect();
    assert_eq!(finalists(&screened), vec![0.0, 5.0]);
    let flat: Vec<TurnCount> = [(0.0, 49), (5.0, 48)]
        .into_iter()
        .map(|(turn_deg, count)| TurnCount { turn_deg, count })
        .collect();
    assert_eq!(
        finalists(&flat),
        vec![0.0, 5.0],
        "a worse screen still gets its real pack"
    );
}

#[test]
fn a_flat_tie_can_add_one_challenger_without_losing_the_regular_winner() {
    let scores = |pairs: &[(f64, usize)]| {
        pairs
            .iter()
            .map(|&(turn_deg, count)| TurnCount { turn_deg, count })
            .collect::<Vec<_>>()
    };
    let screened = scores(&[(10., 8), (15., 8), (65., 7), (100., 8)]);
    let adjacent = scores(&[(10., 8), (15., 8), (65., 9), (100., 8)]);
    let peak = scores(&[(10., 6), (15., 6), (65., 9), (100., 8)]);
    assert_eq!(flat_challenger(&screened, &adjacent, 10.), Some(15.));
    assert_eq!(flat_challenger(&screened, &peak, 10.), Some(100.));
    assert_eq!(flat_challenger(&screened, &[], 10.), None);
    let distant = scores(&[(10., 8), (15., 6), (100., 8)]);
    assert_eq!(flat_challenger(&screened, &distant, 10.), None);
}

#[test]
fn object_support_override_controls_the_stage_plan_and_model() {
    let dir = tempfile::tempdir().unwrap();
    let job = small_job(dir.path());
    let mut zip = ZipWriter::new(std::fs::File::create(&job.args.source_3mf).unwrap());
    for (name, data) in [
        (
            "Metadata/project_settings.config",
            r#"{"layer_height":"0.2","nozzle_diameter":"0.4","enable_support":"0","support_type":"normal(auto)"}"#,
        ),
        (
            "3D/3dmodel.model",
            r#"<model><build><item objectid="7"/></build></model>"#,
        ),
        (
            "Metadata/model_settings.config",
            r#"<config><object id="7"><metadata key="enable_support" value="1"/></object></config>"#,
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    assert_eq!(crate::pack::stage_plan(&job)[0], Stage::Modelling);
    // Normal supports are not modelled. Must refuse, not publish a body-only plate.
    let error = search(&job).err().unwrap().to_string();
    assert!(error.contains("support_type"), "{error}");
}

#[test]
fn live_screen_checks_staggered_directions_but_only_within_the_period() {
    // A long diagonal contact can favour a triangular arrangement even when
    // neither the major axis nor the roof lines put that turn on the shortlist.
    assert_eq!(
        staggered_turns(vec![5., 60., 95., 140.], 180.),
        [5., 30., 60., 95., 120., 140., 150.]
    );
    assert_eq!(staggered_turns(vec![25., 45.], 90.), [25., 30., 45., 60.]);
}
