//! AMS filament-change calibration test generator (spec
//! `docs/superpowers/specs/2026-10-26-ams-calibration-and-supports-design.md`, section 5):
//!
//!   ams_calibration --template project.3mf --profile profiles/p1s.json \
//!     --variant normal|perfectionist --out-dir out/
//!
//! Writes `calib_A.3mf`, `calib_B.3mf`, `instructions.md` and `calibration.json` into
//! `--out-dir`, slicing both projects with the profile's production slicer (scratch files in
//! `<out-dir>/slicing/`). A slice whose change count differs from the requested one is an error:
//! it guards the `custom_gcode_per_layer.xml` format against slicer versions.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use goat_packer::{
    ams_calibration::{
        CalibrationProjects, Variant, bambu_filament_change_times, cube_footprint,
        instructions_markdown, plan_projects, read_template, write_calibration_3mf,
    },
    colored_packer::{
        PrinterProfile, apply_cli_settings_workarounds, load_printer_profile,
        parse_prime_tower_bounds,
    },
    scheduler::{parse_bambu_result, parse_orca_gcode},
};

type AppResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

pub struct Args {
    pub template: PathBuf,
    pub profile: PathBuf,
    pub variant: Variant,
    pub out_dir: PathBuf,
}

pub fn parse_args(mut args: impl Iterator<Item = String>) -> AppResult<Args> {
    let mut template = None;
    let mut profile = None;
    let mut variant = None;
    let mut out_dir = None;
    while let Some(option) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {option}"))?;
        match option.as_str() {
            "--template" => template = Some(PathBuf::from(value)),
            "--profile" => profile = Some(PathBuf::from(value)),
            "--variant" => variant = Some(Variant::parse(&value)?),
            "--out-dir" => out_dir = Some(PathBuf::from(value)),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    Ok(Args {
        template: template.ok_or("--template is required")?,
        profile: profile.ok_or("--profile is required")?,
        variant: variant.ok_or("--variant is required (normal|perfectionist)")?,
        out_dir: out_dir.ok_or("--out-dir is required")?,
    })
}

/// One sliced calibration project.
struct Slice {
    estimate_s: f64,
    changes: u64,
    gcode: Vec<u8>,
}

pub fn run(args: Args) -> AppResult<serde_json::Value> {
    generate(args, true)
}

/// Downloadable A/B projects with a model estimate for the web calculator. A programmed
/// change is not a measured change; the CLI verifier remains available for offline QA.
pub fn run_model(args: Args) -> AppResult<serde_json::Value> {
    generate(args, false)
}

fn generate(args: Args, verify: bool) -> AppResult<serde_json::Value> {
    let profile = load_printer_profile(&args.profile)?;
    let template = read_template(&args.template)?;
    let mut projects = plan_projects(&template, &profile, args.variant)?;

    let schedule = explicit_changes(&projects);
    if !verify {
        place_for_model(
            &mut projects,
            &template,
            &schedule,
            &profile,
            crate::target_build(&args.template, &profile),
        )?;
    }
    fs::create_dir_all(&args.out_dir)?;
    let calib_a = args.out_dir.join("calib_A.3mf");
    let calib_b = args.out_dir.join("calib_B.3mf");
    write_calibration_3mf(
        &calib_a,
        &template.project_settings,
        &projects.model,
        &projects.model_settings,
        None,
    )?;
    write_calibration_3mf(
        &calib_b,
        &template.project_settings,
        &projects.model,
        &projects.model_settings,
        Some(&projects.custom_gcode),
    )?;
    fs::write(
        args.out_dir.join("instructions.md"),
        instructions_markdown(&profile.printer_name, args.variant, &projects.plan),
    )?;

    let report = if verify {
        verified_report(&args, &profile, &template, &projects)?
    } else {
        use goat_packer::{
            embedded_mesh::load_object_mesh,
            first_layer::ProjectSettings,
            print_forecast::{ObjectTiming, PlateTiming},
        };
        let mesh = load_object_mesh(&calib_a)?;
        let settings =
            ProjectSettings::from_json(&serde_json::from_slice(&template.project_settings)?);
        let build = crate::target_build(&args.template, &profile);
        let estimate = |schedule| -> AppResult<u64> {
            let object = ObjectTiming::with_schedule(&mesh, &settings, schedule)?;
            Ok(
                PlateTiming::new(&settings, build, projects.settings.slicer_change_s)
                    .append(&object, [projects.centre.0, projects.centre.1])?
                    .slicer_total_seconds,
            )
        };
        let mut single = schedule.clone();
        single.used = vec![1];
        for l in &mut single.layers {
            l.changes = 0;
            l.filaments = vec![1];
        }
        serde_json::json!({"source":"model","variant":args.variant.name(),"changes_expected":projects.plan.change_z.len(),"changes_sliced":null,
            "estimate_a_s":estimate(&single)?,"estimate_b_s":estimate(&schedule)?,"slicer_change_s":projects.settings.slicer_change_s})
    };
    if !verify {
        use std::io::Write;
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .open(args.out_dir.join("instructions.md"))?,
            "\nОценки A и B получены по геометрии, без нарезки. Число смен в B задано в проекте, а не проверено в G-code. Указанная точность учитывает лишь округление показаний часов, не погрешность прогноза."
        )?;
    }
    fs::write(
        args.out_dir.join("calibration.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(report)
}

fn explicit_changes(p: &CalibrationProjects) -> goat_packer::tower_model::ToolSchedule {
    use goat_packer::tower_model::{LayerGrid, ToolLayer, ToolSchedule};
    let grid = LayerGrid {
        first_height: p.plan.first_layer_mm,
        height: p.plan.layer_height_mm,
        count: 1 + p.plan.layers_per_band * p.plan.change_z.len(),
    };
    ToolSchedule {
        used: vec![1, 2],
        layers: (0..grid.count)
            .map(|i| {
                let band = i.div_ceil(p.plan.layers_per_band);
                ToolLayer {
                    z_bottom: grid.bottom(i),
                    z_top: grid.top(i),
                    filaments: vec![1 + (band % 2) as u32],
                    changes: usize::from(i > 0 && (i - 1) % p.plan.layers_per_band == 0),
                }
            })
            .collect(),
    }
}

fn place_for_model(
    p: &mut CalibrationProjects,
    t: &goat_packer::ams_calibration::Template,
    schedule: &goat_packer::tower_model::ToolSchedule,
    profile: &PrinterProfile,
    build: goat_packer::first_layer::SlicerBuild,
) -> AppResult<()> {
    use goat_packer::{
        ams_calibration::{model_settings_xml, model_xml, place_cube},
        first_layer::ProjectSettings,
        tower_model::{TowerPlate, printed_anchor, printed_tower},
    };
    let settings = ProjectSettings::from_json(&serde_json::from_slice(&t.project_settings)?);
    if let Some(tower) = printed_tower(
        &settings,
        schedule,
        build,
        &TowerPlate {
            printable: profile.printable_bed(),
            object_height: p.plan.height_mm,
        },
    )? {
        let range = tower
            .anchor_range
            .ok_or("no space for the calibration tower")?;
        let (x, y) = printed_anchor(build, tower.source_anchor, range)
            .ok_or("calibration tower anchor outside usable bed")?;
        let bounds = tower.material_bounds();
        let (sx, sy) = tower.source_anchor;
        p.centre = place_cube(
            profile,
            Some(bounds.translated(x, y).union(bounds.translated(sx, sy))),
        )?;
        p.model = model_xml(&t.application, p.plan.height_mm, p.centre);
        p.model_settings = model_settings_xml(p.centre);
    }
    Ok(())
}

fn verified_report(
    args: &Args,
    profile: &PrinterProfile,
    template: &goat_packer::ams_calibration::Template,
    projects: &CalibrationProjects,
) -> AppResult<serde_json::Value> {
    let work_dir = args.out_dir.join("slicing");
    fs::create_dir_all(&work_dir)?;
    let cli_settings = cli_project_settings(&profile, &template.project_settings)?;
    let slice_a = slice(
        &profile,
        &projects,
        &cli_settings,
        None,
        &work_dir,
        "calib_A",
    )?;
    let slice_b = slice(
        &profile,
        &projects,
        &cli_settings,
        Some(&projects.custom_gcode),
        &work_dir,
        "calib_B",
    )?;
    check_tower_clear(&profile, &projects, &slice_b.gcode)?;

    let changes_expected = args.variant.changes() as u64;
    if slice_a.changes != 0 {
        return Err(format!(
            "calib_A sliced with {} filament changes, expected none (see {})",
            slice_a.changes,
            work_dir.display()
        )
        .into());
    }
    if slice_b.changes != changes_expected {
        return Err(format!(
            "calib_B sliced with {} filament changes, expected {changes_expected}: the slicer \
             did not apply Metadata/custom_gcode_per_layer.xml as written (see {})",
            slice_b.changes,
            work_dir.display()
        )
        .into());
    }
    Ok(serde_json::json!({
        "source": "slice",
        "variant": args.variant.name(),
        "changes_expected": changes_expected,
        "changes_sliced": slice_b.changes,
        "estimate_a_s": slice_a.estimate_s,
        "estimate_b_s": slice_b.estimate_s,
        "slicer_change_s": projects.settings.slicer_change_s,
    }))
}

/// Settings for the copy that is actually sliced: the downloadable projects keep the template
/// settings byte for byte, but the CLI copy gets the same workarounds as `colored_3mf_packer`'s
/// `prepare_cli_copy` (`apply_cli_settings_workarounds`): blanked start G-code on
/// `blank_start_gcode_for_cli` profiles (Orca/U1) and a `flush_volumes_matrix` resized to the
/// filament count. The start G-code is identical in A and B, so its time cancels out of the
/// measurement. Nothing to fix = the original bytes, untouched.
fn cli_project_settings(profile: &PrinterProfile, original: &[u8]) -> AppResult<Vec<u8>> {
    let mut settings: serde_json::Value = serde_json::from_slice(original)?;
    if !apply_cli_settings_workarounds(profile, &mut settings) {
        return Ok(original.to_vec());
    }
    Ok(serde_json::to_vec(&settings)?)
}

fn slice(
    profile: &PrinterProfile,
    projects: &CalibrationProjects,
    settings: &[u8],
    custom_gcode: Option<&str>,
    work_dir: &Path,
    label: &str,
) -> AppResult<Slice> {
    let input = work_dir.join(format!("{label}_cli.3mf"));
    write_calibration_3mf(
        &input,
        settings,
        &projects.model,
        &projects.model_settings,
        custom_gcode,
    )?;
    let output_dir = work_dir.join(format!("{label}_slice"));
    if output_dir.exists() {
        fs::remove_dir_all(&output_dir)?;
    }
    fs::create_dir_all(&output_dir)?;
    let mut command = goat_packer::slicer_cli::slice_command(
        Path::new(&profile.slicer_path),
        &[],
        &output_dir,
        &input,
    );
    let output = goat_packer::process_output::bounded_output(&mut command)?;
    let log_path = work_dir.join(format!("{label}_slice.log"));
    fs::write(&log_path, [&output.stdout[..], &output.stderr[..]].concat())?;
    if !output.status.success() {
        let rerun = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|part| part.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(format!(
            "{} slicing of {label} failed ({}); slicer report: {}; full log: {}; rerun manually: {rerun}",
            profile.printer_name,
            output.status,
            slicer_report_error(&output_dir).unwrap_or_else(|| "<no result.json>".to_owned()),
            log_path.display(),
        )
        .into());
    }
    let gcode_path = fs::read_dir(&output_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "gcode")
        })
        .ok_or_else(|| format!("{label}: slicer output did not contain G-code"))?;
    let gcode = fs::read(gcode_path)?;
    let (estimate_s, changes) = if profile.slicer_kind == "bambu" {
        let result = fs::read(output_dir.join("result.json"))?;
        (
            parse_bambu_result(&result)?.slicer_total_seconds as f64,
            bambu_filament_change_times(&result)?,
        )
    } else {
        // The change count comes from `print_time::orca_toolchange_count`, the same counter the
        // scheduler and the packer use, so a calibration and a correction agree on "a change".
        let estimate = parse_orca_gcode(&gcode, 1)?;
        (
            estimate.slicer_total_seconds as f64,
            estimate.filament_changes,
        )
    };
    Ok(Slice {
        estimate_s,
        changes,
        gcode,
    })
}

fn slicer_report_error(output_dir: &Path) -> Option<String> {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(output_dir.join("result.json")).ok()?).ok()?;
    let error = value.get("error_string")?.as_str()?.to_owned();
    (!error.is_empty()).then_some(error)
}

/// The cube was placed against a square estimate of the tower; the real tower depth only
/// exists after slicing, so make sure it did not grow into the cube.
fn check_tower_clear(
    profile: &PrinterProfile,
    projects: &CalibrationProjects,
    gcode: &[u8],
) -> AppResult<()> {
    let Some(tower) = parse_prime_tower_bounds(gcode, profile.tower_line_width_mm, 0.0) else {
        return Ok(());
    };
    let cube = cube_footprint(projects.centre);
    let tower = tower.keepout;
    if cube.min_x < tower.max_x
        && tower.min_x < cube.max_x
        && cube.min_y < tower.max_y
        && tower.min_y < cube.max_y
    {
        return Err(format!(
            "calib_B prime tower {tower:?} overlaps the calibration cube {cube:?}; move the tower \
             in the template project"
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_settings_resize_a_stale_flush_matrix_like_the_packer() {
        let profile = load_printer_profile(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/profiles/corner_bed.json"),
        )
        .unwrap();
        let original = serde_json::to_vec(&serde_json::json!({
            "filament_colour": ["#C6001A", "#CBC6B8"],
            "flush_volumes_matrix": ["0", "1", "2", "3", "0", "4", "5", "6", "0"],
        }))
        .unwrap();
        let settings: serde_json::Value =
            serde_json::from_slice(&cli_project_settings(&profile, &original).unwrap()).unwrap();
        assert_eq!(
            settings["flush_volumes_matrix"],
            serde_json::json!(["0", "1", "3", "0"])
        );
    }

    #[test]
    fn cli_settings_keep_the_original_bytes_when_nothing_needs_fixing() {
        let profile = load_printer_profile(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/profiles/corner_bed.json"),
        )
        .unwrap();
        let original = br##"{"flush_volumes_matrix":["0"],  "filament_colour":["#FFFFFF"]}"##;
        assert_eq!(
            cli_project_settings(&profile, original).unwrap(),
            original.to_vec()
        );
    }
}
