//! From the source project to a packed plate: modelling, packing and ordering.

use std::time::Instant;

use goat_packer::{
    PackedPlacement, PrintPlacement,
    pack::{LevelReport, PackOutcome},
    plate_centre::plate_centre,
    progress::{self, LayoutSource, Stage},
};

use crate::AppResult;
use crate::pack::assembly::tower_rect;
use crate::pack::gaps::{GapVariant, choose, floor_warning, refine_rungs};
use crate::pack::pack_steps::{PackSteps, ladder, refine_by_level};
use crate::pack::job::Job;
use crate::pack::args::Orientation;
use crate::pack::model::{Modelled, model_plate};
use crate::pack::orientation::search;
use crate::pack::order::{BAMBU_OBSTACLE_MM, barriers, canonical_first, centre_out};
use crate::pack::plan::{MemberResult, PackPlan, PackState, PackSummary, STATE_VERSION};
use crate::pack::probe::time_probe;
use goat_packer::keepout::clip::first_copies_exist;
use goat_packer::support_model::flavour::Family;

/// Models the plate (probes, tower), packs it and orders the copies.
pub fn prepare_plate(job: &Job) -> AppResult<PackState> {
    // A single object that already overruns a time window fails before anything else costs time.
    let probe_sample = match job.window_s.filter(|_| job.args.verify) {
        Some(window_s) => Some(time_probe(job, window_s)?),
        None => None,
    };
    if let Some(warning) = floor_warning(job.args.foreign_gap_floor) {
        // A plain line, not a packing stage event: it comes before the probes, and a packing
        // event there would open the packing stage twice in the webapp's stage list.
        eprintln!("warning: {warning}");
    }
    let (modelled, outcome, variants, orientation) = match job.args.orientation {
        Orientation::Turn(_) => {
            let model = model_plate(job, &job.args.rotations)?;
            let (modelled, outcome, variants) = pack_variants(job, model, None)?;
            (modelled, outcome, variants, None)
        }
        Orientation::Auto | Orientation::Exhaustive => {
            let found = search(job)?;
            (found.modelled, found.outcome, found.variants, Some(found.report))
        }
    };
    assemble_state(job, modelled, outcome, variants, orientation, probe_sample)
}

pub(super) fn assemble_state(
    job: &Job,
    modelled: Modelled,
    outcome: PackOutcome,
    variants: Vec<GapVariant>,
    orientation: Option<super::orientation::OrientationReport>,
    probe_sample: Option<goat_packer::print_time::TimeSample>,
) -> AppResult<PackState> {
    // Centre-out time-window plate: the kept objects gather around the smallest heat zone's
    // centre (any prefix of a valid layout is valid, so the order is all it takes).
    let centre = if job.args.time.centre_out() {
        Some(plate_centre(&job.profile.heat_zones, job.profile.usable_bed()?))
    } else {
        None
    };
    let mut state = PackState {
        version: STATE_VERSION,
        plan: modelled.plan,
        placements: Vec::new(),
        tower_anchor: None,
        centre,
        probe_seconds: modelled.probe_seconds,
        probe_sample,
        summary: PackSummary {
            probes: modelled.summaries,
            model_seconds: modelled.model_seconds,
            support_source: modelled.source.to_owned(),
            ..PackSummary::default()
        },
    };
    state.summary.gap_variants = variants;
    state.summary.orientation = orientation;
    place(job, &mut state, outcome)?;
    Ok(state)
}

/// Packs the modelled plan once per foreign-gap pair (the prints are shared, only the masks
/// change). Returns the winning plan with its outcome and every variant packed, for the
/// report.
pub fn pack_variants(
    job: &Job,
    mut model: Modelled,
    finalist: Option<(usize, usize, f64)>,
) -> AppResult<(Modelled, PackOutcome, Vec<GapVariant>)> {
    // Supports may cross the bed edge only where the layout has a first copy that the
    // slicer's clip is taken at (`keepout::clip`): pack once with supports inside, then once
    // per open edge, and keep the layout with the most copies (supports inside on ties).
    let mut variants = Vec::new();
    let mut best: Option<(usize, PackPlan, PackOutcome)> = None;
    // With no support material neither opening an edge nor changing its gap can help.
    // Keep the safer requested pair, as for a tied ladder; never discard body/tower rules.
    let supported = model.plan.prints.iter().any(|p| p.has_support_material());
    let configurations = if supported {
        clip_configurations(&model.plan.rules)
    } else {
        vec![[false; 4]]
    };
    let mut pairs = job.args.foreign_gaps.as_slice();
    if !supported
        && let Some(safest) = pairs.iter().max_by(|a, b| {
            a.band_mm.total_cmp(&b.band_mm).then(a.base_mm.total_cmp(&b.base_mm))
        })
    {
        pairs = std::slice::from_ref(safest);
    }
    let mut steps = PackSteps::new(configurations.len(), pairs.len(), ladder(&job.args));
    steps.finalist = finalist;
    for (configuration, sides) in configurations.into_iter().enumerate() {
        let mut plan = model.plan.clone();
        plan.rules.support_clip_sides = sides;
        let label = clip_label(&plan.rules);
        steps.configuration = configuration;
        let (mut found, mut outcomes): (Vec<_>, Vec<_>) =
            pack_foreign_pairs(job, &plan, &steps, pairs).into_iter().unzip();
        for (variant, outcome) in found.iter_mut().zip(&mut outcomes) {
            variant.clip_edge.clone_from(&label);
            let usable = outcome.as_ref().is_none_or(|outcome| first_copy_exists(&plan, outcome));
            if !usable {
                *outcome = None;
                variant.error = Some("no first copy that the bed clip is taken at".to_owned());
            }
        }
        if let Some(index) = choose(&found) {
            let chosen = &found[index];
            let count = chosen.count;
            if best.as_ref().is_none_or(|(held, ..)| count > *held) {
                let outcome = outcomes[index].take().expect("the chosen variant packed");
                best = Some((count, plan.with_foreign_gaps(chosen.foreign()), outcome));
            }
        }
        variants.extend(found);
    }
    let Some((count, plan, outcome)) = best else {
        let first = variants.iter().find_map(|v| v.error.clone());
        return Err(first.unwrap_or_else(|| "no gap variant to pack".to_owned()).into());
    };
    model.plan = plan;
    println!(
        "chosen gaps: foreign base {} mm, band {} mm: {} objects{}",
        model.plan.foreign_gaps.base_mm,
        model.plan.foreign_gaps.band_mm,
        count,
        clip_label(&model.plan.rules).map_or(String::new(), |edge| format!(" (supports may cross edge {edge})")),
    );
    Ok((model, outcome, variants))
}

const EDGE_NAMES: [&str; 4] = ["min_x", "min_y", "max_x", "max_y"];

/// The edge sets to pack with: supports inside (every edge closed), then each edge alone.
/// Without a clip (`support_clip_mm` 0) only the first, which is the former behaviour.
fn clip_configurations(rules: &goat_packer::PlateRules) -> Vec<[bool; 4]> {
    let mut configurations = vec![[false; 4]];
    if rules.support_clip_mm > 0.0 {
        configurations.extend((0..4).map(|edge| std::array::from_fn(|side| side == edge)));
    }
    configurations
}

/// The open edge of a rule set for the report: `None` when supports stay inside.
fn clip_label(rules: &goat_packer::PlateRules) -> Option<String> {
    if rules.support_clip_mm <= 0.0 {
        return None;
    }
    let open: Vec<&str> = EDGE_NAMES
        .iter()
        .zip(rules.support_clip_sides)
        .filter_map(|(name, open)| open.then_some(*name))
        .collect();
    match open.len() {
        0 => None,
        4 => Some("all".to_owned()),
        _ => Some(open.join("+")),
    }
}

/// Whether `outcome` has a first copy per class that the slicer's bed clip can be taken at.
fn first_copy_exists(plan: &PackPlan, outcome: &PackOutcome) -> bool {
    let order: Vec<(usize, f64, f64)> =
        outcome.placements.iter().map(|p| (p.print, p.x_mm, p.y_mm)).collect();
    first_copies_exist(&plan.prints, &order, plan.rules.printable_area, plan.rules.support_clip_mm)
}

/// One pack of `plan` per `--foreign-gaps` pair, in the order given, each with its wall time.
/// A pair that yields no valid layout is recorded with its error, not hidden. Every pair is
/// packed at the coarsest resolution first; only the pairs near the best climb the finer
/// levels (`gaps::REFINE_SLACK`).
fn pack_foreign_pairs(
    job: &Job,
    plan: &PackPlan,
    steps: &PackSteps,
    pairs: &[goat_packer::ForeignGaps],
) -> Vec<(GapVariant, Option<PackOutcome>)> {
    let mut packed = pack_coarse_pairs(job, plan, steps, pairs);
    let counts: Vec<Option<usize>> =
        packed.iter().map(|(v, o)| o.as_ref().map(|_| v.count)).collect();
    for (slot, rung) in refine_rungs(&counts).into_iter().enumerate() {
        let (variant, outcome) = &mut packed[rung];
        let Some(coarse) = outcome.take() else { continue };
        let started = Instant::now();
        let rung_plan = plan.with_foreign_gaps(variant.foreign());
        let refined = refine_by_level(&job.args, &rung_plan, coarse, |level, resolution_mm| {
            progress::stage_step(
                Stage::Packing,
                &format!(
                    "refining foreign gaps {}:{} at {resolution_mm} mm...",
                    variant.foreign_base_mm, variant.foreign_band_mm
                ),
                None,
                &steps.refine(rung, slot, level, resolution_mm, variant.foreign()),
            );
        });
        variant.wall_s += started.elapsed().as_secs_f64();
        variant.count = refined.placements.len();
        variant.levels = refined.levels.clone();
        eprintln!(
            "foreign gaps {}:{} refined -> {} objects ({})",
            variant.foreign_base_mm,
            variant.foreign_band_mm,
            variant.count,
            levels_line(&refined.levels),
        );
        *outcome = Some(refined);
    }
    packed
}

/// The coarse pass of `pack_foreign_pairs`.
fn pack_coarse_pairs(
    job: &Job,
    plan: &PackPlan,
    steps: &PackSteps,
    pairs: &[goat_packer::ForeignGaps],
) -> Vec<(GapVariant, Option<PackOutcome>)> {
    pairs.iter()
        .enumerate()
        .map(|(rung, &foreign)| {
            progress::stage_step(
                Stage::Packing,
                &format!(
                    "packing (foreign gaps base {} band {}; {} attempts)...",
                    foreign.base_mm, foreign.band_mm, job.args.attempts
                ),
                None,
                &steps.coarse(rung, job.args.resolution, foreign),
            );
            let started = Instant::now();
            let result = plan.with_foreign_gaps(foreign).pack_coarse(&job.args);
            let mut variant = GapVariant {
                foreign_base_mm: foreign.base_mm,
                foreign_band_mm: foreign.band_mm,
                count: 0,
                wall_s: started.elapsed().as_secs_f64(),
                error: None,
                levels: Vec::new(),
                clip_edge: None,
            };
            let outcome = match result {
                Ok(outcome) => {
                    variant.count = outcome.placements.len();
                    variant.levels = outcome.levels.clone();
                    Some(outcome)
                }
                Err(error) => {
                    variant.error = Some(error.to_string());
                    None
                }
            };
            eprintln!(
                "foreign gaps {}:{} -> {} objects in {:.1} s{}",
                foreign.base_mm,
                foreign.band_mm,
                variant.count,
                variant.wall_s,
                variant.error.as_deref().map_or(String::new(), |e| format!(" ({e})")),
            );
            (variant, outcome)
        })
        .collect()
}

/// Packs the plan, orders the copies (centre-out on window plates, then the canonical copy of
/// each class first) and records the outcome in `state`.
pub fn arrange(job: &Job, state: &mut PackState) -> AppResult<()> {
    let args = &job.args;
    progress::stage(
        Stage::Packing,
        &format!("packing ({} attempts)...", args.attempts),
        None,
        None,
    );
    let outcome = state.plan.pack(args)?;
    place(job, state, outcome)
}

/// Orders the copies of a packed `outcome` (centre-out on window plates, then the canonical
/// copy of each class first) and records it in `state`.
fn place(job: &Job, state: &mut PackState, outcome: PackOutcome) -> AppResult<()> {
    log_outcome(&outcome);
    let mut placements = outcome.placements.clone();
    if let Some(centre) = state.centre {
        centre_out(&state.plan.prints, &mut placements, centre);
    }
    let zones = state.plan.zones(outcome.tower_anchor)?;
    let near_edge_mm = match job.flavour.flavour.family() {
        Family::Bambu => BAMBU_OBSTACLE_MM,
        Family::Orca | Family::SnapmakerOrca => 0.0,
    };
    let canonical = canonical_first(
        &state.plan.prints,
        &barriers(&zones),
        &state.plan.rules,
        near_edge_mm,
        &mut placements,
    );
    state.summary.canonical = match canonical {
        Ok(canonical) => canonical,
        Err(reason) if state.plan.rules.support_clip_mm > 0.0 => {
            // The slicer clips the shared support at the first copy's edge, and this layout
            // has no first copy that clips for all of them: pack again with supports inside.
            eprintln!("supports across the bed edge dropped: {reason}");
            state.plan.rules.support_clip_mm = 0.0;
            let strict = state.plan.pack(&job.args)?;
            return place(job, state, strict);
        }
        Err(reason) => return Err(reason.into()),
    };
    state.summary.member = format!("{:?}", outcome.member);
    state.summary.resolution_mm = outcome.resolution_mm;
    state.summary.upper_bound = outcome.upper_bound;
    state.summary.class_bounds = outcome.class_bounds.clone();
    state.summary.levels = outcome.levels.clone();
    state.summary.member_counts = outcome
        .member_counts
        .iter()
        .map(|result| MemberResult {
            member: format!("{:?}", result.member),
            count: result.count,
        })
        .collect();
    state.placements = placements;
    state.tower_anchor = outcome.tower_anchor;
    Ok(())
}

/// `0.25 mm: 55 in 2.1 s, 0.2 mm: 56 in 2.4 s, ...` for the progress line.
fn levels_line(levels: &[LevelReport]) -> String {
    levels
        .iter()
        .map(|l| format!("{} mm: {} in {:.1} s", l.resolution_mm, l.count, l.wall_s))
        .collect::<Vec<_>>()
        .join(", ")
}

fn log_outcome(outcome: &PackOutcome) {
    let counts: Vec<String> = outcome
        .member_counts
        .iter()
        .map(|result| format!("{:?} {}", result.member, result.count))
        .collect();
    eprintln!(
        "packed {} objects with {:?} at {} mm ({}); upper bound {} (classes {:?}); levels: {}; \
         tower anchor {:?}",
        outcome.placements.len(),
        outcome.member,
        outcome.resolution_mm,
        counts.join(", "),
        outcome.upper_bound.map_or("n/a".to_owned(), |b| b.to_string()),
        outcome.class_bounds,
        levels_line(&outcome.levels),
        outcome.tower_anchor.map(|anchor| (anchor.x, anchor.y)),
    );
}

/// Tells the webapp which layout is being built: the first class's silhouette and first-layer
/// support once, and every copy as the placement it is (class rotation about its origin).
pub fn show_layout(state: &PackState, source: LayoutSource) {
    let plan: &PackPlan = &state.plan;
    let outline = plan.prints.first().map(|print| print.preview_outline());
    let placements: Vec<PackedPlacement> = state
        .placements
        .iter()
        .map(|placement: &PrintPlacement| PackedPlacement {
            x_mm: placement.x_mm,
            y_mm: placement.y_mm,
            angle_deg: plan.prints[placement.print].rotation_deg,
        })
        .collect();
    progress::layout(
        source,
        &outline.unwrap_or_default(),
        &placements,
        plan.rules.printable_area,
        &[],
        tower_rect(plan, state.tower_anchor),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::test_support::{test_job, test_plan, test_state};
    use crate::pack::args::Layout;
    use goat_packer::ForeignGaps;

    #[test]
    fn arranging_records_the_layout_the_canonical_copies_and_the_members() {
        let dir = tempfile::tempdir().unwrap();
        let job = test_job(dir.path());
        let mut state = test_state(test_plan(&job, 2));
        arrange(&job, &mut state).unwrap();
        assert!(state.placements.len() >= 25);
        assert!(!state.summary.member.is_empty() && !state.summary.member_counts.is_empty());
        // One canonical copy per class in use, and it stands first among its class.
        for canonical in &state.summary.canonical {
            let class = state.placements[canonical.index].print;
            assert_eq!(state.plan.prints[class].rotation_deg, canonical.rotation_deg);
            assert!(state.placements[..canonical.index].iter().all(|p| p.print != class));
        }
        assert_eq!(state.tower_anchor, None);
    }

    /// Squares of 10 mm with a first-layer support patch 2 mm wider on every side: a foreign
    /// base gap of g keeps neighbours g further apart than a bare touch.
    fn supported_plan(job: &Job) -> PackPlan {
        let mut plan = test_plan(job, 1);
        let ring = |h: f64| {
            let p = |x, y| goat_packer::Point { x, y };
            vec![vec![p(-h, -h), p(h, -h), p(h, h), p(-h, h), p(-h, -h)]]
        };
        plan.prints[0].support_base = ring(7.0);
        plan
    }

    #[test]
    fn every_foreign_pair_is_packed_and_the_best_count_wins_with_the_safer_tie() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = test_job(dir.path());
        job.args.foreign_gaps = vec![
            ForeignGaps { base_mm: 6.0, band_mm: 1.0 },
            ForeignGaps { base_mm: 0.0, band_mm: 0.5 },
            ForeignGaps { base_mm: 0.0, band_mm: 0.25 },
        ];
        let steps = PackSteps::new(1, job.args.foreign_gaps.len(), ladder(&job.args));
        let packed = pack_foreign_pairs(&job, &supported_plan(&job), &steps, &job.args.foreign_gaps);
        let counts: Vec<usize> = packed.iter().map(|(variant, _)| variant.count).collect();
        assert!(counts[0] < counts[1], "a 6 mm base gap costs copies: {counts:?}");
        // No band supports here: the band gap does not matter, so the two loose rungs tie and
        // the larger band gap wins.
        assert_eq!(counts[1], counts[2]);
        let variants: Vec<GapVariant> = packed.into_iter().map(|(variant, _)| variant).collect();
        assert_eq!(choose(&variants), Some(1));
        assert!(variants.iter().all(|v| v.error.is_none() && v.wall_s >= 0.0));
    }

    #[test]
    fn climbing_the_ladder_level_by_level_equals_one_pack_over_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = test_job(dir.path());
        job.args.resolutions = vec![job.args.resolution, job.args.resolution * 0.8, job.args.resolution * 0.6];
        let plan = supported_plan(&job);
        let whole = plan.pack(&job.args).unwrap();
        let mut announced = Vec::new();
        let coarse = plan.pack_coarse(&job.args).unwrap();
        let stepped = refine_by_level(&job.args, &plan, coarse, |level, resolution| announced.push((level, resolution)));
        let resolutions = |outcome: &PackOutcome| outcome.levels.iter().map(|l| l.resolution_mm).collect::<Vec<_>>();
        assert_eq!(resolutions(&stepped), resolutions(&whole));
        assert_eq!(stepped.placements.len(), whole.placements.len());
        assert_eq!(stepped.resolution_mm, whole.resolution_mm);
        let at = |outcome: &PackOutcome| outcome.placements.iter().map(|p| (p.x_mm, p.y_mm)).collect::<Vec<_>>();
        assert_eq!(at(&stepped), at(&whole), "the same layout, not just the same count");
        // A ladder that stops at its bound announces fewer levels; it never announces the coarse one.
        assert!(announced.len() <= 2 && announced.iter().all(|(level, _)| *level >= 1), "{announced:?}");
    }

    #[test]
    fn precomputed_worker_levels_equal_the_serial_ladder_including_ties() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = test_job(dir.path());
        job.args.resolutions = vec![0.5, 0.4, 0.3];
        let plan = supported_plan(&job);
        for layout in [Layout::Dense, Layout::Grid] {
            job.args.layout = layout;
            let whole = plan.pack(&job.args).unwrap();
            let mut independent: Vec<_> = (0..3)
                .rev()
                .map(|level| plan.independent_level(&job.args, level).unwrap())
                .collect();
            let mut result = independent.pop().unwrap();
            while let Some(fine) = independent.pop() {
                result = goat_packer::pack::ladder::merge_level(result, fine);
            }
            assert_eq!(
                serde_json::to_value(&result).unwrap(),
                serde_json::to_value(&whole).unwrap()
            );
            let report = |o: &PackOutcome| {
                o.levels
                    .iter()
                    .map(|l| (l.resolution_mm, l.count, l.member))
                    .collect::<Vec<_>>()
            };
            assert_eq!(report(&result), report(&whole));
            assert!(plan.independent_level(&job.args, 3).is_err());
        }
    }

    #[test]
    fn the_chosen_variant_is_what_the_plan_remembers() {
        let dir = tempfile::tempdir().unwrap();
        let job = test_job(dir.path());
        let plan = supported_plan(&job).with_foreign_gaps(ForeignGaps { base_mm: 0.25, band_mm: 0.75 });
        let mut state = test_state(plan);
        arrange(&job, &mut state).unwrap();
        assert_eq!(state.plan.foreign_gaps, ForeignGaps { base_mm: 0.25, band_mm: 0.75 });
        // The layout was packed under those gaps and passes the exact check under them.
        state.plan.validate(&job.args, &state.placements, state.tower_anchor).unwrap();
    }

    #[test]
    fn a_grid_layout_publishes_a_regular_layout() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = test_job(dir.path());
        job.args.layout = Layout::Grid;
        let mut state = test_state(supported_plan(&job));
        arrange(&job, &mut state).unwrap();
        let regular = ["Rows", "Lattice", "DoubleLattice", "TwoBlock"];
        assert!(regular.contains(&state.summary.member.as_str()), "{}", state.summary.member);
        assert!(state.summary.member_counts.iter().all(|m| regular.contains(&m.member.as_str())));
    }

    #[test]
    fn a_window_plate_is_ordered_from_the_centre_out() {
        let dir = tempfile::tempdir().unwrap();
        let job = test_job(dir.path());
        let mut state = test_state(test_plan(&job, 1));
        state.centre = Some((30.0, 30.0));
        arrange(&job, &mut state).unwrap();
        let distance = |p: &PrintPlacement| (p.x_mm - 30.0).hypot(p.y_mm - 30.0);
        // The first copy of the class is the canonical one and may be swapped in; the rest
        // follow the centre-out order.
        let rest: Vec<f64> = state.placements[1..].iter().map(distance).collect();
        assert!(rest.windows(2).all(|pair| pair[0] <= pair[1] + 1e-9), "{rest:?}");
    }
}
