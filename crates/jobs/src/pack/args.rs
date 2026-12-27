//! Command line of `colored_3mf_packer`.

use std::path::PathBuf;

use goat_packer::{
    ForeignGaps,
    colored_packer::{PrinterProfile, SLICER_KINDS},
    nozzle_clean::NozzleCleanSpec,
    pack::{DEFAULT_MEMBERS, Member},
    print_time::TimeCorrection,
    support_model::{flavour::Flavour, merge::MergeOrder, precision::Precision},
    tower_model::DEFAULT_TOWER_WIDTH_MM,
};

use crate::AppResult;
use crate::pack::gaps::{
    check_ladder, parse_foreign_gaps, parse_foreign_pair,
};

const DEFAULT_CLEARANCE_MM: f64 = 0.7;
/// The resolution ladder (`pack::ladder`): the coarse run, then finer ones. Research
/// 2026-11-03: 0.2 / 0.15 mm gained U1 +1 and A2L +3..4 copies, P1S stayed; the whole ladder
/// costs 3 / 3 / 10 s per foreign-gap rung on U1 / P1S / A2L (14 cores). Measured again
/// 2026-11-04 on the full pipeline (rotations 0/180, two rayon threads):
/// U1 55/56/56, P1S 45/46/46, A2L 79/77/78 at 0.25/0.2/0.15: the 0.15 mm level never added a
/// copy and was the slowest level (P1S 39 of 85 s of packing at two threads), so
/// it is opt-in (`--resolutions 0.25,0.2,0.15`).
pub(super) const DEFAULT_RESOLUTIONS_MM: [f64; 2] = [0.25, 0.2];
/// The ladder of `--precision fast`: the coarse level alone. 2026-11-13, fast drawing, fresh
/// cache, two threads: P1S / U1 / A2L packed 43 / 49 / 72 at 0.25 mm and the same at 0.2 mm,
/// whose level was 10 of 17 s of packing.
const FAST_RESOLUTIONS_MM: [f64; 1] = [0.25];
const DEFAULT_ATTEMPTS: usize = 16_000;
/// `--tower-width` bounds, mm: the owner printed 12-20 mm towers; much narrower leaves no
/// purge row inside the walls, much wider only costs plate room.
const TOWER_WIDTH_RANGE_MM: (f64, f64) = (5.0, 60.0);

/// 10 % margin on the corrected time: the AMS calibration is a lower bound and the per-change
/// cost varies about ±15 % with the interval between changes.
const DEFAULT_TIME_MARGIN_PCT: f64 = 10.0;
/// Upper bounds of the time options (a typo guard, not a physical limit).
const MAX_CHANGE_SECONDS: f64 = 600.0;
const MAX_TIME_MARGIN_PCT: f64 = 50.0;

/// Where the supports of a plate come from (`--support-source`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SupportSource {
    /// Live probes for enabled Tree Hybrid or Organic with an explicit interface filament; otherwise the model, with probes on refusal (raft, normal
    /// supports, ...; `SupportError::Unsupported`). The default since 2026-11-04: probes
    /// only see the thread class and platform of the machine that slices them, and the
    /// v0.6.x P1S plates they packed conflicted in every macOS slice.
    #[default]
    Auto,
    /// Probe slices of one object per rotation class (the slicer is called).
    Probe,
    /// Saved angle-specific observations if supplied, otherwise the model. Never slices.
    Offline,
    /// Always predict geometry, ignoring external measurements (no support slicer call).
    Model,
}

impl SupportSource {
    pub fn as_str(self) -> &'static str {
        match self {
            SupportSource::Auto => "auto",
            SupportSource::Probe => "probe",
            SupportSource::Model => "model",
            SupportSource::Offline => "offline",
        }
    }
}

/// Which packing methods a run uses (`--layout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Every method: the most copies, the edges filled off the lattice where that fits more
    /// (`Improve`, the sweeps).
    #[default]
    Dense,
    /// Regular layouts only (rows and lattices with their edge fill): what a person checks by
    /// eye and arranges by hand, and faster (`Improve` was a third of a U1 pack). U1 goat at
    /// 0.5 mm margins: 49 as a lattice against 51 dense.
    Grid,
}

impl Layout {
    pub fn members(self) -> &'static [Member] {
        match self {
            Layout::Dense => &DEFAULT_MEMBERS,
            Layout::Grid => &GRID_MEMBERS,
        }
    }
}

/// The regular members, in the portfolio's run order.
const GRID_MEMBERS: [Member; 4] = [Member::Rows, Member::Lattice, Member::DoubleLattice, Member::TwoBlock];

/// The turn of the whole plate (`--orientation`): every rotation class turned alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orientation {
    /// `--orientation DEG`: the classes of `--rotations`, each turned by this many degrees
    /// (already applied to `Args::rotations` by the parser).
    Turn(f64),
    /// `--orientation auto`: the packer searches the turn (`orientation`).
    Auto,
    /// `--orientation exhaustive`: screen every turn with its own fast support model.
    Exhaustive,
}

#[derive(Clone, Debug)]
pub struct Args {
    pub source_3mf: PathBuf,
    pub profile_path: PathBuf,
    pub output: PathBuf,
    pub work_dir: PathBuf,
    pub clearance: f64,
    /// The first (coarsest) resolution of the ladder: the one a layout is reported at when
    /// no finer level beats it.
    pub resolution: f64,
    /// `--resolutions` (`--resolution X` = just `X`): the raster resolutions the packer climbs,
    /// coarse to fine, mm.
    pub resolutions: Vec<f64>,
    pub(crate) explicit_resolutions: bool,
    pub attempts: usize,
    pub max_objects: usize,
    /// `--layout dense|grid`: which packing methods run (`Layout::members`).
    pub layout: Layout,
    /// Overrides the profile's edge margin (Snapmaker Orca's spiral lifting warns unless the
    /// gap is strictly above 3.5 mm, which a 3.5 margin hits exactly).
    pub edge_margin: Option<f64>,
    pub nozzle_clean: Option<NozzleCleanSpec>,
    pub time: TimeOptions,
    /// `--rotations`: the rotation classes (degrees about the frame centre, in `[0, 360)`) the
    /// layout may use; the first is class 0. Supports are predicted per class.
    pub rotations: Vec<f64>,
    /// `--orientation auto|exhaustive|DEG` (offline measured turn or 0): the turn of the whole plate. How a lattice meets
    /// the bed edges decides its count: U1 goat at 0.5 mm margins, classes 0/180 pack 49 as a
    /// lattice, 5/185 pack 52 (2026-11-17).
    pub orientation: Orientation,
    /// An explicit zero must override a measured turn just like any other angle.
    pub(crate) explicit_orientation: bool,
    /// `--prefer-regular N` (default 0): a regular layout ranks as N copies more than it has
    /// (`PackOptions::prefer_regular`).
    pub prefer_regular: usize,
    /// `--support-source`: `auto` (model or live measurements where needed),
    /// `offline` (matching saved observations or model), `model` (prediction
    /// only), or live `probe`.
    pub support_source: SupportSource,
    /// `--support-orders`: which readings of the slicers' merge order the support model runs
    /// (`along`, `against`); `None` = each build's own (`Flavour::default_orders`: `along`,
    /// both for Bambu Studio 02.09), the readings its margins were calibrated with.
    pub support_orders: Option<Vec<MergeOrder>>,
    /// `--precision precise|fast`: how the support model draws its ensemble
    /// (`support_model::precision`; `fast` only matters with the model as the source).
    pub precision: Precision,
    /// `--slicer-flavour NAME` (`bambu-02.08`, `bambu-02.09`, ...): predict the supports of
    /// this build only. Without it the build is the profile's (or a newer project's); an
    /// uncalibrated Bambu version predicts the newest calibrated one (warning).
    pub slicer_flavour: Option<String>,
    /// `--support-margins FIRST_LAYER:BAND` (mm): replaces the flavour's calibrated margins.
    pub support_margins: Option<(f64, f64)>,
    /// Native probe runs can export a calibrated copy of the one-object source.
    pub export_probes: Option<PathBuf>,
    /// Optional, explicitly provisioned library of measured Hybrid profiles. Read-only
    /// except when a native probe run explicitly exports its measurements.
    pub probe_library: Option<PathBuf>,
    /// `--cache-dir`: where the per-class support probes are kept between runs.
    pub cache_dir: Option<PathBuf>,
    /// Per-invocation cache telemetry, shared by this job's orientation/rung variants only.
    pub(crate) cache_missed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// `--verify` (or a time window, or `--finish-state`): slice the assembled plate and run
    /// the GUI, support and plate checks; a failure is learned once and repacked.
    pub verify: bool,
    /// `--support-overlap-mm`: how far the supports of different objects may overlap
    /// (`PackOptions::support_overlap_mm`); `None` = unlimited, the plain two-zone rule.
    pub support_overlap_mm: Option<f64>,
    /// `--foreign-gaps`: the (support base, support band) gaps to a neighbour's body, tried
    /// one pack each, floor first; none below `foreign_gap_floor`.
    pub foreign_gaps: Vec<ForeignGaps>,
    pub(crate) explicit_foreign_gaps: bool,
    /// `--foreign-gap-floor`: the least a rung may be. The default is the former fixed rule,
    /// what control full-plate slices passed with zero contacts; lowering it is explicit and
    /// warned about in the progress output and the report.
    pub foreign_gap_floor: ForeignGaps,
    /// `--keep-own-gap`: keep the project's support first-layer gap even when the user never
    /// changed it from the system preset (otherwise it is forced, see `own_gap`).
    pub keep_own_gap: bool,
    /// `--tower-width MM|keep`: the prime tower is forced to a plain rectangle this wide
    /// (`tower_model::force_tower_shape`, default 20 mm); `None` (`keep`) leaves the project's
    /// tower settings alone.
    pub tower_width: Option<f64>,
    pub(crate) explicit_tower_width: bool,
    /// `--finish-state PATH`: skip modelling and packing, verify the plate of a saved state.
    pub finish_state: Option<PathBuf>,
    /// `--slicer bambu|orca`: the slicer the user prints with, one of the profile's `slicers`
    /// (`PrinterProfile::for_slicer`): it picks the slicer binary and makes that slicer's GUI
    /// the explicit target flavour. `None` = the profile's own `slicer_kind`, and the target
    /// GUI comes from the project's `Application`.
    pub slicer: Option<String>,
}

/// Time-model options (spec 2026-10-26-time-model-and-window-design). Without
/// `--time-window-hours` they only shape the corrected time written to the report.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeOptions {
    pub window_hours: Option<f64>,
    pub ams_correction: bool,
    /// Overrides the profile's `filament_change_seconds`; setting it implies `ams_correction`.
    pub change_seconds: Option<f64>,
    pub margin_pct: f64,
    pub prep_min: f64,
    /// `--no-centre`: keep the corner sweep and the source tower position on a time-window
    /// plate (spec 2026-10-26-centre-out-zones-tower-design).
    pub no_centre: bool,
}

impl Default for TimeOptions {
    fn default() -> Self {
        Self {
            window_hours: None,
            ams_correction: false,
            change_seconds: None,
            margin_pct: DEFAULT_TIME_MARGIN_PCT,
            prep_min: 0.0,
            no_centre: false,
        }
    }
}

impl TimeOptions {
    /// Centre-out ordering, heat zones and the tower relocation apply only to time-window
    /// plates: a max-count plate keeps today's corner sweep, since a centre tower fragments the
    /// free space and could cost objects.
    pub fn centre_out(&self) -> bool {
        self.window_hours.is_some() && !self.no_centre
    }

    /// The effective correction. A profile without `filament_change_seconds` (tool changer)
    /// has nothing to correct, so the change term stays off even when asked for.
    pub fn correction(&self, profile: &PrinterProfile) -> TimeCorrection {
        let real_change_s = if self.ams_correction {
            self.change_seconds.or(profile.filament_change_seconds)
        } else {
            None
        };
        TimeCorrection {
            real_change_s,
            prep_s: self.prep_min * 60.0,
            margin: self.margin_pct / 100.0,
        }
    }
}


/// Parses a time option and rejects non-finite or out-of-range values up front: a NaN window
/// would compare false everywhere and silently disable the fit.
fn parse_time_value(
    option: &str,
    value: &str,
    min: f64,
    max: f64,
    min_exclusive: bool,
) -> AppResult<f64> {
    let parsed: f64 = value
        .parse()
        .map_err(|error| format!("invalid value for {option}: {value} ({error})"))?;
    let above_min = if min_exclusive { parsed > min } else { parsed >= min };
    if !parsed.is_finite() || !above_min || parsed > max {
        let low = if min_exclusive { "(" } else { "[" };
        return Err(format!("{option} must be in {low}{min}, {max}]; got {value}").into());
    }
    Ok(parsed)
}

/// `0,180` as degrees in `[0, 360)`: finite, distinct, at least one.
fn parse_rotations(text: &str) -> AppResult<Vec<f64>> {
    let mut rotations: Vec<f64> = Vec::new();
    for part in text.split(',') {
        let degrees: f64 = part
            .trim()
            .parse()
            .map_err(|error| format!("invalid rotation {part:?} in --rotations: {error}"))?;
        if !degrees.is_finite() {
            return Err(format!("--rotations must be finite; got {part:?}").into());
        }
        let degrees = degrees.rem_euclid(360.0);
        if rotations.contains(&degrees) {
            return Err(format!("--rotations lists {degrees} twice").into());
        }
        rotations.push(degrees);
    }
    Ok(rotations)
}

/// `--resolutions a,b,c`: positive millimetres, at least one.
fn parse_resolutions(list: &str) -> AppResult<Vec<f64>> {
    let mut resolutions = Vec::new();
    for item in list.split(',') {
        let value: f64 = item.trim().parse()?;
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("--resolutions: {item} is not a positive resolution").into());
        }
        resolutions.push(value);
    }
    Ok(resolutions)
}

impl Args {
    /// A native job with the same defaults as the CLI. No string argv or process environment.
    pub fn new(source_3mf: PathBuf, profile_path: PathBuf, output: PathBuf) -> Self {
        let work_dir = output.with_extension("work");
        Self {
            source_3mf,
            profile_path,
            output,
            work_dir,
            clearance: DEFAULT_CLEARANCE_MM,
            attempts: DEFAULT_ATTEMPTS,
            resolution: DEFAULT_RESOLUTIONS_MM[0],
            resolutions: DEFAULT_RESOLUTIONS_MM.to_vec(),
            explicit_resolutions: false,
            max_objects: 0,
            layout: Layout::default(),
            edge_margin: None,
            nozzle_clean: None,
            time: TimeOptions::default(),
            rotations: vec![0.0, 180.0],
            orientation: Orientation::Turn(0.0),
            explicit_orientation: false,
            prefer_regular: 0,
            support_source: SupportSource::default(),
            support_orders: None,
            precision: Precision::default(),
            slicer_flavour: None,
            support_margins: None,
            export_probes: None,
            probe_library: None,
            cache_dir: None,
            cache_missed: Default::default(),
            verify: false,
            support_overlap_mm: None,
            foreign_gaps: vec![ForeignGaps::default()],
            explicit_foreign_gaps: false,
            foreign_gap_floor: ForeignGaps::default(),
            keep_own_gap: false,
            tower_width: Some(DEFAULT_TOWER_WIDTH_MM),
            explicit_tower_width: false,
            finish_state: None,
            slicer: None,
        }
    }
    pub fn set_precision(&mut self, precision: Precision) {
        self.precision = precision;
        self.resolutions = match precision { Precision::Precise => DEFAULT_RESOLUTIONS_MM.to_vec(), Precision::Fast => FAST_RESOLUTIONS_MM.to_vec() };
        self.resolution = self.resolutions[0];
    }
}

pub fn parse_args_from(mut args: impl Iterator<Item = String>) -> AppResult<Args> {
    let mut source_3mf = None;
    let mut profile_path = None;
    let mut output = None;
    let mut work_dir = None;
    let mut job = Args::new(PathBuf::new(), PathBuf::new(), PathBuf::new());
    let mut resolutions = None;
    while let Some(option) = args.next() {
        // The valueless switches; every other option consumes the next argument.
        if option == "--ams-correction" {
            job.time.ams_correction = true;
            continue;
        }
        if option == "--keep-own-gap" {
            job.keep_own_gap = true;
            continue;
        }
        if option == "--no-centre" {
            job.time.no_centre = true;
            continue;
        }
        if option == "--verify" {
            job.verify = true;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {option}"))?;
        match option.as_str() {
            "--source" => source_3mf = Some(PathBuf::from(value)),
            "--profile" => profile_path = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            "--work-dir" => work_dir = Some(PathBuf::from(value)),
            "--clearance" => job.clearance = value.parse()?,
            "--resolution" => resolutions = Some(vec![value.parse()?]),
            "--resolutions" => resolutions = Some(parse_resolutions(&value)?),
            "--attempts" => job.attempts = value.parse()?,
            "--max-objects" => job.max_objects = value.parse()?,
            "--edge-margin" => job.edge_margin = Some(value.parse()?),
            "--tower-width" => {
                job.tower_width = parse_tower_width(&value)?;
                job.explicit_tower_width = true;
            }
            "--layout" => {
                job.layout = match value.as_str() {
                    // `search`: the name before 2026-11-17, still in saved webapp jobs.
                    "dense" | "search" => Layout::Dense,
                    "grid" => Layout::Grid,
                    other => return Err(format!("--layout must be dense or grid; got {other}").into()),
                }
            }
            "--rotations" => job.rotations = parse_rotations(&value)?,
            "--orientation" => {
                job.explicit_orientation = true;
                job.orientation = parse_orientation(&value)?;
            }
            "--prefer-regular" => {
                job.prefer_regular = value
                    .parse()
                    .map_err(|error| format!("--prefer-regular {value:?}: {error}"))?;
            }
            "--export-probes" => job.export_probes = Some(PathBuf::from(value)),
            "--probe-library" => job.probe_library = Some(PathBuf::from(value)),
            "--cache-dir" => job.cache_dir = Some(PathBuf::from(value)),
            "--support-orders" => job.support_orders = Some(parse_orders(&value)?),
            "--precision" => {
                job.precision = Precision::parse(&value)
                    .ok_or_else(|| format!("--precision must be precise or fast; got {value:?}"))?;
            }
            "--slicer-flavour" => {
                if Flavour::from_name(&value).is_none() {
                    return Err(format!("--slicer-flavour {value}: unknown slicer build").into());
                }
                job.slicer_flavour = Some(value);
            }
            "--support-margins" => job.support_margins = Some(parse_margins(&value)?),
            "--support-source" => {
                job.support_source = match value.as_str() {
                    "offline" => SupportSource::Offline,
                    "auto" => SupportSource::Auto,
                    "probe" => SupportSource::Probe,
                    "model" => SupportSource::Model,
                    other => return Err(format!("unknown support source: {other}").into()),
                }
            }
            "--nozzle-clean" => {
                job.nozzle_clean = Some(NozzleCleanSpec::parse(&value)?);
            }
            "--time-window-hours" => {
                job.time.window_hours =
                    Some(parse_time_value(&option, &value, 0.0, f64::INFINITY, true)?);
            }
            "--change-seconds" => {
                job.time.change_seconds =
                    Some(parse_time_value(&option, &value, 0.0, MAX_CHANGE_SECONDS, false)?);
                job.time.ams_correction = true;
            }
            "--time-margin-pct" => {
                job.time.margin_pct = parse_time_value(&option, &value, 0.0, MAX_TIME_MARGIN_PCT, false)?;
            }
            "--prep-min" => {
                job.time.prep_min = parse_time_value(&option, &value, 0.0, f64::INFINITY, false)?;
            }
            "--foreign-gap-floor" => job.foreign_gap_floor = parse_foreign_pair(&option, &value)?,
            "--foreign-gaps" => {
                job.foreign_gaps = parse_foreign_gaps(&value)?;
                job.explicit_foreign_gaps = true;
            }
            "--finish-state" => job.finish_state = Some(PathBuf::from(value)),
            "--slicer" => {
                if !SLICER_KINDS.contains(&value.as_str()) {
                    return Err(format!(
                        "--slicer {value}: expected one of {}",
                        SLICER_KINDS.join(", ")
                    )
                    .into());
                }
                job.slicer = Some(value);
            }
            "--support-overlap-mm" => {
                job.support_overlap_mm =
                    Some(parse_time_value(&option, &value, 0.0, f64::INFINITY, false)?);
            }
            _ => return Err(format!("unknown option: {option}").into()),
        }
    }
    check_ladder(&job.foreign_gaps, job.foreign_gap_floor)?;
    job.source_3mf = source_3mf.ok_or("--source is required")?;
    job.profile_path = profile_path.ok_or("--profile is required")?;
    job.output = output.ok_or("--output is required")?;
    job.work_dir = work_dir.unwrap_or_else(|| job.output.with_extension("work"));
    job.attempts = job.attempts.max(1);
    if let Orientation::Turn(turn) = job.orientation { job.rotations = turned_rotations(&job.rotations, turn)?; }
    job.set_precision(job.precision);
    if let Some(levels) = resolutions {
        job.explicit_resolutions = true;
        job.resolution = levels[0];
        job.resolutions = levels;
    }
    Ok(job)
}

/// Bounded search, exhaustive screening or a fixed turn in degrees.
fn parse_orientation(text: &str) -> AppResult<Orientation> {
    match text {
        "auto" => return Ok(Orientation::Auto),
        "exhaustive" => return Ok(Orientation::Exhaustive),
        _ => {}
    }
    let turn: f64 = text
        .parse()
        .map_err(|error| format!("--orientation expects auto, exhaustive or degrees; got {text:?}: {error}"))?;
    if !turn.is_finite() {
        return Err(format!("--orientation must be finite; got {text:?}").into());
    }
    Ok(Orientation::Turn(turn))
}

/// `rotations` each turned by `turn` degrees, in `[0, 360)`.
pub fn turned_rotations(rotations: &[f64], turn: f64) -> AppResult<Vec<f64>> {
    parse_rotations(
        &rotations
            .iter()
            .map(|r| (r + turn).to_string())
            .collect::<Vec<_>>()
            .join(","),
    )
}

/// `keep`, or a width in mm the owner's towers print at (they printed 12-20 mm).
pub(super) fn parse_tower_width(text: &str) -> AppResult<Option<f64>> {
    if text == "keep" {
        return Ok(None);
    }
    let width: f64 = text
        .parse()
        .map_err(|error| format!("--tower-width {text:?}: {error}"))?;
    if !(TOWER_WIDTH_RANGE_MM.0..=TOWER_WIDTH_RANGE_MM.1).contains(&width) {
        return Err(format!(
            "--tower-width {width} is outside {}..{} mm",
            TOWER_WIDTH_RANGE_MM.0, TOWER_WIDTH_RANGE_MM.1
        )
        .into());
    }
    Ok(Some(width))
}

/// `along,against`.
fn parse_orders(text: &str) -> AppResult<Vec<MergeOrder>> {
    let orders: Vec<MergeOrder> = text
        .split(',')
        .map(|name| match name.trim() {
            "along" => Ok(MergeOrder::Along),
            "against" => Ok(MergeOrder::Against),
            other => Err(format!("unknown merge order: {other} (along, against)")),
        })
        .collect::<Result<_, _>>()?;
    if orders.is_empty() {
        return Err("--support-orders needs at least one reading".into());
    }
    Ok(orders)
}

/// `FIRST_LAYER:BAND`, both in mm and not negative.
fn parse_margins(text: &str) -> AppResult<(f64, f64)> {
    let (first, band) = text
        .split_once(':')
        .ok_or("--support-margins expects FIRST_LAYER:BAND in mm")?;
    let parse = |part: &str| -> AppResult<f64> {
        let value: f64 = part.trim().parse()?;
        if !value.is_finite() || value < 0.0 {
            return Err(format!("invalid support margin {part}").into());
        }
        Ok(value)
    };
    Ok((parse(first)?, parse(band)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::test_support::test_profile;

    fn parse(list: &[&str]) -> AppResult<Args> {
        parse_args_from(list.iter().map(|item| (*item).to_owned()))
    }

    const REQUIRED: [&str; 6] = ["--source", "s.3mf", "--profile", "p.json", "--output", "o.3mf"];

    fn parse_with(extra: &[&str]) -> AppResult<Args> {
        let mut list = REQUIRED.to_vec();
        list.extend_from_slice(extra);
        parse(&list)
    }

    #[test]
    fn slicer_is_optional_and_one_of_the_runner_kinds() {
        assert_eq!(parse(&REQUIRED).unwrap().slicer, None);
        assert_eq!(parse_with(&["--slicer", "orca"]).unwrap().slicer.as_deref(), Some("orca"));
        assert_eq!(parse_with(&["--slicer", "bambu"]).unwrap().slicer.as_deref(), Some("bambu"));
        assert!(parse_with(&["--slicer", "prusa"]).is_err());
    }

    #[test]
    fn keep_own_gap_is_a_valueless_switch_off_by_default() {
        assert!(!parse(&REQUIRED).unwrap().keep_own_gap);
        assert!(parse_with(&["--keep-own-gap", "--attempts", "3"]).unwrap().keep_own_gap);
    }

    #[test]
    fn the_tower_is_forced_to_20_mm_unless_kept_or_given() {
        assert_eq!(parse(&REQUIRED).unwrap().tower_width, Some(20.0));
        assert_eq!(parse_with(&["--tower-width", "12.5"]).unwrap().tower_width, Some(12.5));
        assert_eq!(parse_with(&["--tower-width", "keep"]).unwrap().tower_width, None);
        assert!(parse_with(&["--tower-width", "2"]).is_err());
        assert!(parse_with(&["--tower-width", "wide"]).is_err());
    }

    #[test]
    fn time_options_default_to_no_window_and_no_correction() {
        let args = parse(&REQUIRED).unwrap();
        assert_eq!(args.time.window_hours, None);
        assert!(!args.time.ams_correction);
        assert_eq!(args.time.change_seconds, None);
        assert_eq!(args.time.margin_pct, 10.0);
        assert_eq!(args.time.prep_min, 0.0);
    }

    #[test]
    fn time_options_parse_including_valueless_ams_flag() {
        let args = parse_with(&[
            "--time-window-hours", "12", "--ams-correction", "--time-margin-pct", "15",
            "--prep-min", "5", "--clearance", "0.9",
        ])
        .unwrap();
        assert_eq!(args.time.window_hours, Some(12.0));
        assert!(args.time.ams_correction);
        assert_eq!(args.time.margin_pct, 15.0);
        assert_eq!(args.time.prep_min, 5.0);
        assert_eq!(args.clearance, 0.9);
    }

    #[test]
    fn support_overlap_defaults_to_unlimited_and_rejects_negatives() {
        assert_eq!(parse(&REQUIRED).unwrap().support_overlap_mm, None);
        assert_eq!(
            parse_with(&["--support-overlap-mm", "0"]).unwrap().support_overlap_mm,
            Some(0.0)
        );
        assert_eq!(
            parse_with(&["--support-overlap-mm", "1.5"]).unwrap().support_overlap_mm,
            Some(1.5)
        );
        for bad in ["-0.5", "NaN", "inf", "x"] {
            assert!(parse_with(&["--support-overlap-mm", bad]).is_err(), "{bad}");
        }
    }

    #[test]
    fn resolutions_default_to_the_ladder_and_a_single_resolution_replaces_it() {
        let defaults = parse(&REQUIRED).unwrap();
        assert_eq!(defaults.resolutions, vec![0.25, 0.2]);
        assert_eq!(defaults.resolution, 0.25);
        let single = parse_with(&["--resolution", "0.5"]).unwrap();
        assert_eq!((single.resolution, single.resolutions), (0.5, vec![0.5]));
        let list = parse_with(&["--resolutions", "0.3, 0.2"]).unwrap();
        assert_eq!((list.resolution, list.resolutions), (0.3, vec![0.3, 0.2]));
        assert!(parse_with(&["--resolutions", "0.3,0"]).is_err());
        assert!(parse_with(&["--resolutions", ""]).is_err());
        let fast = parse_with(&["--precision", "fast"]).unwrap();
        assert_eq!(fast.resolutions, vec![0.25]);
        let fast_ladder = parse_with(&["--precision", "fast", "--resolutions", "0.25,0.2"]).unwrap();
        assert_eq!(fast_ladder.resolutions, vec![0.25, 0.2]);
    }

    #[test]
    fn gap_flags_default_to_the_floor_alone() {
        let defaults = parse(&REQUIRED).unwrap();
        assert_eq!(defaults.foreign_gaps.len(), 1);
        assert_eq!(defaults.foreign_gaps[0], ForeignGaps::default());
        assert_eq!(defaults.foreign_gap_floor, ForeignGaps::default());
        let args = parse_with(&["--foreign-gaps", "0.5,0.1:0.7"]).unwrap();
        assert_eq!(
            args.foreign_gaps,
            vec![
                ForeignGaps { base_mm: 0.0, band_mm: 0.5 },
                ForeignGaps { base_mm: 0.1, band_mm: 0.7 }
            ]
        );
        assert!(parse_with(&["--foreign-gaps", "x"]).is_err());
        assert!(parse_with(&["--own-first-layer-gap", "1.2"]).is_err());
    }

    #[test]
    fn a_rung_below_the_floor_needs_the_floor_flag_in_either_order() {
        assert!(parse_with(&["--foreign-gaps", "0:0.25,0:0.5"]).is_err());
        for order in [
            ["--foreign-gaps", "0:0.25,0:0.5", "--foreign-gap-floor", "0:0.25"],
            ["--foreign-gap-floor", "0:0.25", "--foreign-gaps", "0:0.25,0:0.5"],
        ] {
            let args = parse_with(&order).unwrap();
            assert_eq!(args.foreign_gap_floor, ForeignGaps { base_mm: 0.0, band_mm: 0.25 });
            assert_eq!(args.foreign_gaps.len(), 2);
        }
        assert!(parse_with(&["--foreign-gap-floor", "-1"]).is_err());
    }

    #[test]
    fn verify_rotations_and_cache_flags_parse() {
        let defaults = parse(&REQUIRED).unwrap();
        assert!(!defaults.verify);
        assert_eq!(defaults.finish_state, None);
        assert_eq!(defaults.rotations, vec![0.0, 180.0]);
        assert_eq!(defaults.cache_dir, None);
        assert!(parse_with(&["--verify"]).unwrap().verify);
        // The switches that did nothing are gone.
        for gone in [&["--no-final-slice"][..], &["--seed", "1"], &["--candidates", "1"], &["--stall", "0"], &["--angle-step", "2"]] {
            assert!(parse_with(gone).is_err(), "{gone:?}");
        }
        assert_eq!(
            parse_with(&["--finish-state", "out.state.json"]).unwrap().finish_state,
            Some(PathBuf::from("out.state.json"))
        );
        assert_eq!(parse_with(&["--rotations", "0, 90,-90"]).unwrap().rotations, vec![0.0, 90.0, 270.0]);
        assert_eq!(
            parse_with(&["--cache-dir", "c"]).unwrap().cache_dir,
            Some(PathBuf::from("c"))
        );
        for bad in ["", "0,0", "0,360", "x", "NaN"] {
            assert!(parse_with(&["--rotations", bad]).is_err(), "{bad:?}");
        }
        assert!(parse_with(&["--sample-objects", "3"]).is_err());
    }

    #[test]
    fn the_layout_picks_every_method_or_the_regular_ones() {
        assert_eq!(parse(&REQUIRED).unwrap().layout, Layout::Dense);
        assert_eq!(parse_with(&["--layout", "search"]).unwrap().layout, Layout::Dense);
        let grid = parse_with(&["--layout", "grid"]).unwrap().layout;
        assert_eq!(grid, Layout::Grid);
        assert!(grid.members().iter().all(|m| m.is_regular()));
        assert!(Layout::Dense.members().contains(&Member::Improve));
        assert!(parse_with(&["--layout", "x"]).is_err());
    }

    #[test]
    fn a_plate_turn_turns_every_class_and_auto_keeps_them() {
        let defaults = parse(&REQUIRED).unwrap();
        assert_eq!(defaults.orientation, Orientation::Turn(0.0));
        assert_eq!(defaults.prefer_regular, 0);
        let turned = parse_with(&["--orientation", "-5"]).unwrap();
        assert_eq!(turned.rotations, vec![355.0, 175.0]);
        let auto = parse_with(&["--orientation", "auto", "--rotations", "10,190"]).unwrap();
        assert_eq!(auto.orientation, Orientation::Auto);
        assert_eq!(auto.rotations, vec![10.0, 190.0]);
        let all = parse_with(&["--orientation", "exhaustive"]).unwrap();
        assert_eq!(all.orientation, Orientation::Exhaustive);
        assert_eq!(all.rotations, defaults.rotations);
        assert_eq!(parse_with(&["--prefer-regular", "2"]).unwrap().prefer_regular, 2);
        for bad in ["", "x", "inf"] {
            assert!(parse_with(&["--orientation", bad]).is_err(), "{bad:?}");
        }
        assert!(parse_with(&["--prefer-regular", "-1"]).is_err());
    }

    #[test]
    fn centre_out_only_with_a_window_and_without_no_centre() {
        assert!(!parse(&REQUIRED).unwrap().time.centre_out());
        assert!(!parse_with(&["--no-centre"]).unwrap().time.centre_out());
        assert!(parse_with(&["--time-window-hours", "12"]).unwrap().time.centre_out());
        let opted_out = parse_with(&["--no-centre", "--time-window-hours", "12"]).unwrap();
        assert!(opted_out.time.no_centre);
        assert!(!opted_out.time.centre_out());
    }

    #[test]
    fn change_seconds_implies_ams_correction() {
        let args = parse_with(&["--change-seconds", "80"]).unwrap();
        assert!(args.time.ams_correction);
        assert_eq!(args.time.change_seconds, Some(80.0));
    }

    #[test]
    fn time_options_reject_out_of_range_values() {
        for bad in [
            &["--time-window-hours", "0"][..],
            &["--time-window-hours", "-1"],
            &["--time-window-hours", "NaN"],
            &["--change-seconds", "-1"],
            &["--change-seconds", "601"],
            &["--time-margin-pct", "-1"],
            &["--time-margin-pct", "51"],
            &["--prep-min", "-1"],
        ] {
            assert!(parse_with(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn time_correction_uses_profile_or_override_only_when_enabled() {
        let mut profile = test_profile();
        profile.filament_change_seconds = Some(95.0);
        let off = parse(&REQUIRED).unwrap().time;
        assert_eq!(off.correction(&profile).real_change_s, None);
        let on = parse_with(&["--ams-correction", "--prep-min", "2"]).unwrap().time;
        let correction = on.correction(&profile);
        assert_eq!(correction.real_change_s, Some(95.0));
        assert_eq!(correction.prep_s, 120.0);
        assert!((correction.margin - 0.1).abs() < 1e-12);
        let overridden = parse_with(&["--change-seconds", "70"]).unwrap().time;
        assert_eq!(overridden.correction(&profile).real_change_s, Some(70.0));
        // A tool changer has no profile value: correction silently stays off.
        assert_eq!(on.correction(&test_profile()).real_change_s, None);
    }
}
