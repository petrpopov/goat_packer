//! Support model stages B and S4 on generated data only: the branch graph of a cantilever
//! (tips under the arm, merging into trunks, roots on the bed), the realization (flange wider
//! than the roots, bands under the band rule), the exact thread-class walk, flavour switches,
//! the unsupported settings, the cache and determinism across thread counts.

use goat_packer::embedded_mesh::{ObjectMesh, Part};
use goat_packer::object_print::{Loops, Margins, Realization};
use goat_packer::support_model::bands::realization;
use goat_packer::support_model::cache::Ensemble;
use goat_packer::support_model::ensemble::{class_of, distinct, run_members, union};
use goat_packer::support_model::envelope::envelope;
use goat_packer::support_model::exceedance::{area_mm2, exceedance};
use goat_packer::support_model::flavour::Flavour;
use goat_packer::support_model::graph::branch_graph;
use goat_packer::support_model::merge::{MergeOrder, Overlap, ThreadClass};
use goat_packer::support_model::precision::Precision;
use goat_packer::support_model::predict::{PredictInput, predict};
use goat_packer::support_model::settings::{ProjectConfig, SupportSettings};
use goat_packer::support_model::tips::ArcFamily;
use goat_packer::support_model::{StageAInput, SupportError, stage_a};

const BOTH: [MergeOrder; 2] = [MergeOrder::Along, MergeOrder::Against];

const COMMON: &str = r#""layer_height": "0.28", "min_layer_height": ["0.08"],
    "slice_closing_radius": "0.049", "resolution": "0.03", "slicing_mode": "regular",
    "elefant_foot_compensation": "0.15", "nozzle_diameter": ["0.4"], "line_width": "0.42",
    "support_line_width": "0.42", "outer_wall_line_width": "0.42", "enable_support": "1",
    "support_type": "tree(auto)", "support_style": "default",
    "support_critical_regions_only": "1", "support_remove_small_overhang": "1",
    "tree_support_branch_angle": "45", "tree_support_branch_distance": "5",
    "tree_support_branch_diameter": "2", "tree_support_branch_diameter_angle": "5",
    "tree_support_branch_angle_organic": "40", "tree_support_branch_distance_organic": "1",
    "tree_support_branch_diameter_organic": "2", "tree_support_angle_slow": "25",
    "tree_support_tip_diameter": "0.8", "tree_support_top_rate": "30%",
    "support_object_xy_distance": "0.75", "support_on_build_plate_only": "1",
    "support_interface_top_layers": "3", "support_interface_bottom_layers": "3",
    "support_interface_spacing": "0.5", "support_base_pattern": "rectilinear",
    "support_base_pattern_spacing": "2.5", "min_feature_size": "25%",
    "tree_support_wall_count": "0", "support_threshold_angle": "30",
    "support_object_first_layer_gap": "0.75", "support_top_z_distance": "0.24",
    "support_bottom_z_distance": "0.24", "max_bridge_length": "10",
    "initial_layer_print_height": "0.25", "initial_layer_line_width": "0.5",
    "raft_first_layer_expansion": "2""#;

fn settings(extra: &str) -> SupportSettings {
    let json = format!("{{{COMMON}{extra}}}");
    SupportSettings::from_config(&ProjectConfig::from_json(&json).unwrap()).unwrap()
}

/// Axis-aligned box; triangles wound outward.
fn cuboid(min: [f64; 3], size: [f64; 3]) -> Part {
    let vertices = (0..8)
        .map(|bits| {
            [0, 1, 2].map(|axis| {
                min[axis]
                    + if bits >> axis & 1 == 1 {
                        size[axis]
                    } else {
                        0.0
                    }
            })
        })
        .collect();
    let triangles = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    Part {
        vertices,
        triangles,
        ..Part::default()
    }
}

/// A post with an arm: the arm's underside is a 24 mm cantilever 10 mm above the bed.
fn cantilever() -> ObjectMesh {
    let post = cuboid([0.0, 0.0, 0.0], [10.0, 10.0, 14.0]);
    let arm = cuboid([10.0, 0.0, 10.0], [24.0, 10.0, 4.0]);
    let mut merged = Part::default();
    for part in [post, arm] {
        let base = merged.vertices.len() as u32;
        merged.vertices.extend(part.vertices);
        merged
            .triangles
            .extend(part.triangles.iter().map(|t| t.map(|v| v + base)));
    }
    ObjectMesh::from_plate_parts(vec![merged]).unwrap()
}

fn model(flavour: Flavour) -> (goat_packer::support_model::StageA, SupportSettings) {
    let settings = settings("");
    let stage = stage_a(&StageAInput {
        mesh: &cantilever(),
        settings: &settings,
        flavour,
        bed: None,
    })
    .unwrap();
    (stage, settings)
}

#[test]
fn a_cantilever_gets_tips_trunks_and_a_flange_wider_than_its_roots() {
    let (stage, _) = model(Flavour::Orca242);
    let graph = branch_graph(&stage, ArcFamily::PerCall, ThreadClass::along(1));
    let tips: usize = graph
        .layers
        .iter()
        .map(|layer| layer.iter().filter(|n| n.parents.is_empty()).count())
        .sum();
    assert!(tips >= 10, "{tips} tips under a 24 mm arm");
    let roots = &graph.layers[0];
    assert!(
        !roots.is_empty() && roots.len() < tips,
        "tips merge into trunks"
    );
    // Every surviving node has a centre; a root's radius is the foot radius at most.
    assert!(graph.layers.iter().flatten().all(|n| n.centre.is_some()));
    let derived = &stage.derived;
    let widest = roots.iter().map(|n| n.real_radius(derived)).max().unwrap();
    assert!(widest <= derived.foot_radius + derived.grid.length(0.01));

    let print = realization(&stage, &graph, 0);
    let roots_area: f64 = roots
        .iter()
        .map(|n| {
            let r = derived.grid.mm(n.real_radius(derived) as f64);
            std::f64::consts::PI * r * r
        })
        .sum();
    assert!(
        area_mm2(&print.base) > roots_area,
        "the flange grows the base past the roots: {} vs {roots_area}",
        area_mm2(&print.base)
    );
    // The first layer is in band 0 as well; supports exist up to the roof.
    assert!(print.support.len() >= 5 && !print.support[0].is_empty());
    assert!(print.above_base[0].len() <= print.support[0].len() + 1);
    assert!(print.interface.iter().any(|band| !band.is_empty()));
}

#[test]
fn roots_stay_outside_the_object_and_the_flange_never_crosses_the_gap() {
    let (stage, _) = model(Flavour::Orca242);
    let graph = branch_graph(&stage, ArcFamily::PerCall, ThreadClass::along(1));
    let print = realization(&stage, &graph, 0);
    // The post stands at x, y in [-5, 5] (frame centred on the object's box, which is wider).
    // First-layer gap 0.75 mm to the first layer of the post: no base material inside it.
    let first = &stage.sections.area[0];
    let mask = goat_packer::polygon_ops::offset(
        first,
        stage.derived.grid.scaled(stage.derived.first_layer_gap_mm) * 0.99,
        goat_packer::polygon_ops::Join::Square,
    );
    let base = stage.derived.grid.rings(&print.base);
    let shifted: Vec<_> = base
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|p| {
                    let (dx, dy) = (
                        stage.derived.grid.scaled(stage.frame_shift[0]) as i32,
                        stage.derived.grid.scaled(stage.frame_shift[1]) as i32,
                    );
                    goat_packer::polygon_ops::IntPoint::new(p.x - dx, p.y - dy)
                })
                .collect()
        })
        .collect();
    let inside = goat_packer::polygon_ops::intersection(&shifted, &mask);
    assert!(
        stage
            .derived
            .grid
            .mm2(goat_packer::polygon_ops::area(&inside))
            < 1.0,
        "the base keeps the gap from the model's first layer"
    );
}

#[test]
fn flavour_switches_change_the_roots_and_the_bucket_rule() {
    let (orca, _) = model(Flavour::Orca242);
    let (snap, _) = model(Flavour::Snapmaker240);
    let flat = realization(
        &orca,
        &branch_graph(&orca, ArcFamily::PerCall, ThreadClass::along(1)),
        0,
    );
    let round = realization(
        &snap,
        &branch_graph(&snap, ArcFamily::PerCall, ThreadClass::along(1)),
        0,
    );
    // A flat foot slices to the full radius, a hemisphere to a hair less at mid-layer.
    assert!(area_mm2(&flat.base) >= area_mm2(&round.base) - 1e-6);
    // R pins the bucket rule: every thread count is one class (one member per overlap
    // reading); O walks the classes.
    let (r_stage, _) = model(Flavour::Orca250);
    let r_runs = run_members(&r_stage, &BOTH);
    assert!(
        r_runs
            .iter()
            .all(|run| run.class.1.is_none() || run.threads == 1)
    );
    assert_eq!(
        r_runs
            .iter()
            .filter(|run| run.order == MergeOrder::Along)
            .count(),
        Overlap::ALL.len()
    );
    let o_runs = run_members(&orca, &BOTH);
    assert!(o_runs.len() >= 2);
}

#[test]
fn the_thread_classes_tile_every_thread_count_and_a_class_repeats_its_run() {
    let (stage, _) = model(Flavour::Orca242);
    let all = run_members(&stage, &BOTH);
    for (family, overlap) in [ArcFamily::Roof, ArcFamily::Base]
        .into_iter()
        .flat_map(|family| {
            stage
                .flavour
                .overlap_readings()
                .iter()
                .map(move |&overlap| (family, overlap))
        })
    {
        let runs: Vec<_> = all
            .iter()
            .filter(|run| {
                run.family == family && run.order == MergeOrder::Along && run.overlap == overlap
            })
            .collect();
        assert!(!runs.is_empty(), "{family:?} {overlap:?} has members");
        let mut covered = 1;
        for run in runs {
            assert_eq!(run.threads, covered, "no gap between classes: {family:?} {overlap:?}");
            match run.class.1 {
                Some(upper) => covered = upper + 1,
                None => covered = usize::MAX,
            }
            // Another thread count of the class gives the same realization.
            let mid = run
                .class
                .1
                .map_or(run.threads + 3, |upper| (run.threads + upper) / 2);
            let class = ThreadClass {
                overlap,
                ..ThreadClass::along(mid)
            };
            let graph = branch_graph(&stage, run.family, class);
            assert_eq!(class_of(&graph.merge_values, mid).1, run.class.1);
            if let Some(kept) = &run.graph {
                let mut placed = graph.layers.clone();
                placed.iter_mut().flatten().for_each(|node| node.area.clear());
                assert_eq!(kept.layers, placed);
            }
        }
        assert_eq!(covered, usize::MAX, "the last class is unbounded");
    }
}

#[test]
fn tree_hybrid_reserves_the_whole_shelf_and_keeps_the_foot_out_of_upper_bands() {
    let mesh = cantilever();
    let cfg = settings(r#", "support_style": "tree_hybrid""#);
    let dir = tempfile::tempdir().unwrap();
    let input = PredictInput {
        mesh: &mesh,
        settings: &cfg,
        flavour: Flavour::Bambu0209,
        rotation_deg: 0.0,
        cache_dir: Some(dir.path()),
        orders: &BOTH,
        precision: Precision::Precise,
    };
    let cold = predict(&input).unwrap();
    assert!(!cold.cached && cold.ensemble.members.is_empty() && cold.ensemble.graphs == 0);
    let [r] = cold.ensemble.realizations.as_slice() else {
        panic!("one reach envelope")
    };
    // The box centre is x=17; x=10 in the input frame is well under the horizontal arm,
    // not in the supporting post (x=-17..-7). Demand material there, not just a nonempty box.
    let covers = |area: &Loops, x, y| goat_packer::point_in_footprint(area, x, y);
    for (x, y) in [(0., -3.), (6., 0.), (14., 3.)] {
        assert!(covers(&r.base, x, y));
        assert!(r.above_base[..4].iter().all(|band| covers(band, x, y)));
        assert!(r.interface.iter().any(|roof| covers(roof, x, y)));
    }
    assert!(
        r.above_base[5..].iter().all(Vec::is_empty),
        "no branches above the shelf"
    );
    assert!(area_mm2(&r.base) > area_mm2(&r.above_base[0]));
    assert!(r.interface[0].is_empty());

    let warm = predict(&PredictInput {
        precision: Precision::Fast,
        orders: &[],
        ..input
    })
    .unwrap();
    assert!(warm.cached && warm.ensemble == cold.ensemble);
    let turned = predict(&PredictInput {
        rotation_deg: 90.0,
        ..input
    })
    .unwrap();
    assert_ne!(turned.cache_key, cold.cache_key);
    let roof = &turned.ensemble.realizations[0].interface;
    assert!(roof.iter().any(|band| covers(band, 0., 12.)));
    assert!(!roof.iter().any(|band| covers(band, 12., 0.)));

    let mut wider = cfg.clone();
    wider.first_layer_expansion += 4.0;
    let wider = predict(&PredictInput {
        settings: &wider,
        ..input
    })
    .unwrap();
    let wide = &wider.ensemble.realizations[0];
    assert!(area_mm2(&wide.base) > area_mm2(&r.base));
    assert_eq!(
        wide.above_base, r.above_base,
        "the flange is first layer only"
    );
}

#[test]
fn tree_hybrid_does_not_invent_supports_or_bypass_other_refusals() {
    use goat_packer::support_model::settings::check_supported;
    let cfg = settings(r#", "support_style": "tree_hybrid""#);
    let mesh = ObjectMesh::from_plate_parts(vec![cuboid([0.; 3], [8., 8., 4.])]).unwrap();
    let input = PredictInput {
        mesh: &mesh,
        settings: &cfg,
        flavour: Flavour::Bambu0209,
        rotation_deg: 45.0,
        cache_dir: None,
        orders: &[],
        precision: Precision::Fast,
    };
    let solid = predict(&input).unwrap();
    let r = &solid.ensemble.realizations[0];
    assert!(r.base.is_empty() && r.support.iter().chain(&r.interface).all(Vec::is_empty));
    let mut variable = cfg.clone();
    variable.layer_ranges = vec![(1., 3., Some(0.16))];
    let error = predict(&PredictInput { settings: &variable, ..input }).unwrap_err();
    assert_eq!(error.setting(), Some("layer_height_profile"));
    for flavour in [Flavour::Bambu0208, Flavour::Orca250, Flavour::Snapmaker240] {
        assert_eq!(
            check_supported(&cfg, flavour).unwrap_err().setting(),
            Some("support_style")
        );
    }
    for (key, value) in [
        ("raft_layers", "1"),
        ("tree_support_branch_diameter", "0.000001"),
        ("support_on_build_plate_only", "0"),
        ("support_type", "tree(manual)"),
        ("support_style", "tree_slim"),
        ("independent_support_layer_height", "1"),
        ("support_filament", "2"),
    ] {
        let settings = settings(&format!(
            r#", "support_style": "tree_hybrid", "{key}": "{value}""#
        ));
        assert_eq!(
            predict(&PredictInput {
                settings: &settings,
                ..input
            })
            .unwrap_err()
            .setting(),
            Some(key)
        );
    }
}

#[test]
fn unsupported_settings_are_named_before_any_geometry() {
    let raft = settings(r#", "raft_layers": "2""#);
    let error = predict(&PredictInput {
        mesh: &cantilever(),
        settings: &raft,
        flavour: Flavour::Orca242,
        rotation_deg: 0.0,
        cache_dir: None,
        orders: &BOTH,
        precision: Precision::Precise,
    })
    .err();
    assert_eq!(
        error.as_ref().and_then(SupportError::setting),
        Some("raft_layers")
    );
}

#[test]
fn supports_off_in_the_project_predict_nothing_and_cache_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut off = settings("");
    off.enable_support = false;
    let prediction = predict(&PredictInput {
        mesh: &cantilever(),
        settings: &off,
        flavour: Flavour::Bambu0209,
        rotation_deg: 0.0,
        cache_dir: Some(dir.path()),
        orders: &BOTH,
        precision: Precision::Precise,
    })
    .unwrap();
    assert!(prediction.ensemble.members.is_empty() && prediction.runs == 0);
    assert_eq!(prediction.ensemble.realizations, vec![Realization::default()]);
    let members: Vec<&Realization> = prediction.ensemble.realizations.iter().collect();
    let grown = envelope(&members, Margins { first_layer_mm: 1.0, band_mm: 2.0 });
    assert!(grown.base.is_empty() && grown.above_base.is_empty());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing to cache");
}

#[test]
fn a_prediction_is_cached_and_the_envelope_grows_by_the_margins() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings("");
    let input = PredictInput {
        mesh: &cantilever(),
        settings: &settings,
        flavour: Flavour::Orca250,
        rotation_deg: 0.0,
        cache_dir: Some(dir.path()),
        orders: &BOTH,
        precision: Precision::Precise,
    };
    let first = predict(&input).unwrap();
    let second = predict(&input).unwrap();
    assert!(!first.cached && second.cached);
    assert_eq!(first.ensemble, second.ensemble);
    let members: Vec<&Realization> = first.ensemble.realizations.iter().collect();
    let plain = envelope(&members, Margins::default());
    let grown = envelope(
        &members,
        Margins {
            first_layer_mm: 1.0,
            band_mm: 2.0,
        },
    );
    assert!(area_mm2(&grown.base) > area_mm2(&plain.base) + 10.0);
    assert!(area_mm2(&grown.above_base[2]) > area_mm2(&plain.above_base[2]));
    // Another rotation is another key.
    let turned = predict(&PredictInput {
        rotation_deg: 90.0,
        ..input
    })
    .unwrap();
    assert!(!turned.cached && turned.cache_key != first.cache_key);
}

fn ensemble_of(threads: usize) -> Ensemble {
    let settings = settings("");
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        predict(&PredictInput {
            mesh: &cantilever(),
            settings: &settings,
            flavour: Flavour::Bambu0208,
            rotation_deg: 0.0,
            cache_dir: None,
            orders: &BOTH,
            precision: Precision::Precise,
        })
        .unwrap()
        .ensemble
    })
}

#[test]
fn the_ensemble_is_identical_for_one_and_eight_threads_and_across_runs() {
    let one = ensemble_of(1);
    let eight = ensemble_of(8);
    assert_eq!(one, eight);
    assert_eq!(one, ensemble_of(3));
    assert!(!one.realizations.is_empty());
    assert!(one.members.len() >= one.realizations.len());
}

#[test]
fn every_distinct_graph_is_kept_exactly_once() {
    let (stage, _) = model(Flavour::Orca242);
    let runs = run_members(&stage, &BOTH);
    let unique = distinct(&runs);
    let mut hashes: Vec<u64> = runs.iter().map(|run| run.hash).collect();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(unique.len(), hashes.len());
    // Exactly the first member of each graph... or a later one kept it: one keeper each.
    let kept = runs.iter().filter(|run| run.graph.is_some()).count();
    assert_eq!(kept, hashes.len());
}

#[test]
fn loops_of_a_member_are_closed_millimetre_rings() {
    let (stage, _) = model(Flavour::Orca242);
    let graph = branch_graph(&stage, ArcFamily::PerCall, ThreadClass::along(1));
    let print = realization(&stage, &graph, 0);
    let all: Vec<&Loops> = std::iter::once(&print.base)
        .chain(print.support.iter())
        .collect();
    for loops in all {
        for ring in loops {
            assert!(ring.len() >= 4 && ring.first() == ring.last());
        }
    }
}

#[test]
fn the_drawn_union_covers_every_graph_drawn_alone() {
    for flavour in [Flavour::Orca242, Flavour::Bambu0209] {
        let (stage, _) = model(flavour);
        let runs = run_members(&stage, &BOTH);
        let united = union(&stage, &runs, Precision::Precise);
        let graphs = distinct(&runs);
        assert!(graphs.len() >= 2, "{flavour:?}: {} graphs", graphs.len());
        for (index, graph) in graphs.into_iter().enumerate() {
            let alone = realization(&stage, graph, 0);
            let kinds = std::iter::once(("base", &alone.base, &united.base))
                .chain(alone.support.iter().zip(&united.support).map(|(a, b)| ("support", a, b)))
                .chain(alone.above_base.iter().zip(&united.above_base).map(|(a, b)| ("above", a, b)))
                .chain(alone.interface.iter().zip(&united.interface).map(|(a, b)| ("interface", a, b)));
            for (kind, own, all) in kinds {
                // The union is not simplified and the flange is grown per root set, so the
                // slack is the notch closing's arcs and integer rounding.
                let outside = exceedance(own, all);
                assert!(outside.max_mm < 0.05, "{flavour:?} graph {index} {kind}: {outside:?}");
            }
            assert!(alone.support.len() <= united.support.len());
        }
    }
}

#[test]
fn a_first_layer_spanning_two_bands_is_omitted_from_both_above_base_unions() {
    use goat_packer::support_model::{
        bands::layers_to_realization, layers::Layer, tips::RoofPiece,
    };

    let (mut stage, _) = model(Flavour::Orca242);
    // Deliberately large layers exercise the band rule independently of a printer preset.
    stage.grid.layers = [(0.0, 2.25), (2.25, 4.0), (4.0, 5.0)]
        .map(|(bottom, top)| Layer {
            bottom,
            top,
            slice_z: (bottom + top) * 0.5,
        })
        .to_vec();
    let grid = stage.derived.grid;
    let roofs: Vec<_> = (0..3)
        .map(|layer| {
            let x = 20.0 + 5.0 * layer as f64;
            let ring = vec![
                grid.point(x, 0.0),
                grid.point(x + 1.0, 0.0),
                grid.point(x + 1.0, 1.0),
                grid.point(x, 1.0),
            ];
            RoofPiece {
                layer,
                interface: true,
                rings: vec![ring],
            }
        })
        .collect();
    let r = layers_to_realization(&stage, &[], &roofs, 0);
    assert_eq!(r.support.len(), 3);
    assert_eq!(r.interface, r.support);
    assert_eq!(r.support[0], r.base);
    assert!(r.above_base[0].is_empty());
    assert_eq!(r.support[1].len(), 2);
    assert_eq!(
        r.above_base[1],
        r.support[1]
            .iter()
            .filter(|p| !r.base.contains(p))
            .cloned()
            .collect::<Loops>()
    );
    assert_eq!(r.above_base[1].len(), 1);
    assert_eq!(r.above_base[2], r.support[2]);
    assert_eq!(r.support[2].len(), 1);
}
