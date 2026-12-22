//! The only adapter between HTTP jobs and goat-jobs. No argv, stdout parsing, global
//! environment mutation, or packer executable; the blocking pool owns the job for its lifetime.
use crate::{
    catalog::stl,
    request::{JobRequest, Kind},
};
use chrono::Utc;
use goat_jobs::{calibration, pack, schedule, source};
use goat_packer::{
    colored_packer::PrinterProfile, execution::Execution, nozzle_clean::NozzleCleanSpec,
    support_model::precision::Precision,
};
use serde_json::{Value as V, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::{Duration, Instant},
};
#[derive(Default, Clone)]
pub struct Live(Arc<Mutex<Activity>>);
#[derive(Default)]
struct Activity {
    stage: V,
    layout: V,
    planned: V,
    phase: String,
    percent: u64,
    log: String,
}
impl Live {
    pub fn event(&self, v: V) {
        let mut a = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match v["event"].as_str() {
            Some("layout") => a.layout = v,
            Some("plan") => a.planned = v["stages"].clone(),
            Some("stage") => {
                let id = &v["stage"];
                let now = Utc::now().timestamp_millis();
                if a.stage["id"] != *id {
                    let mut hist = a.stage["history"].as_array().cloned().unwrap_or_default();
                    if let Some(last) = hist.last_mut() {
                        last["endedAtMs"] = now.into()
                    }
                    let n = 1 + hist.iter().filter(|s| s["id"] == *id).count();
                    hist.push(json!({"id":id,"startedAtMs":now,"endedAtMs":null,"attempt":n}));
                    let mut seen = a.stage["visited"].as_array().cloned().unwrap_or_default();
                    if !seen.contains(id) {
                        seen.push(id.clone())
                    }
                    a.stage = json!({"id":id,"startedAtMs":now,"attempt":n,"visited":seen,"history":hist,"planned":a.planned});
                }
                a.stage["expectedSeconds"] = v["expected_s"].clone();
                a.stage["objects"] = v["objects"].clone();
                a.stage["stepDetail"] = v["detail"].clone();
                a.stage["detail"] = v["message"].clone();
                a.stage["label"] = v["message"].clone();
                a.phase = match id.as_str() {
                    Some("estimating") => "estimating",
                    Some("scheduling") => "optimizing",
                    Some("modelling" | "probe_slice") => "probe",
                    Some("assembling") => "assembling",
                    Some("writing") => "writing",
                    Some("packing" | "geometry" | "orientation") => "packing",
                    Some("repacking") => "repacking",
                    _ => "slicing",
                }
                .into();
                let pos = a
                    .planned
                    .as_array()
                    .and_then(|p| p.iter().position(|v| v == id).map(|i| (i, p.len())));
                if let Some((i, len)) = pos {
                    let d = &v["detail"];
                    let f = d["step"].as_f64().unwrap_or(0.)
                        / d["steps"].as_f64().unwrap_or(1.).max(1.);
                    a.percent = a.percent.max(((i as f64 + f) * 95. / len as f64) as u64)
                }
                if a.log.len() < 1 << 20 {
                    a.log.push_str(v["message"].as_str().unwrap_or(""));
                    a.log.push('\n')
                }
            }
            _ => {}
        }
    }
    pub fn status(&self) -> V {
        let a = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut stage = a.stage.clone();
        if let Some(t) = stage["startedAtMs"].as_i64() {
            stage["elapsedSeconds"] = ((Utc::now().timestamp_millis() - t).max(0) / 1000).into()
        }
        json!({"stage":stage,"layout":a.layout,"phase":a.phase,"progressPercent":a.percent,"phaseMessage":stage["detail"]})
    }
}
pub struct Task {
    pub request: JobRequest,
    pub profile: V,
    /// A production worker may invoke only the image's fixed socket client, never a desktop binary.
    pub sandboxed: bool,
    pub original: String,
    pub dir: PathBuf,
    pub cache: Option<PathBuf>,
}
pub fn artifacts(k: Kind) -> &'static [(&'static str, &'static str, bool)] {
    match k {
        Kind::Pack => &[
            ("packed.3mf", "packed.3mf", false),
            ("verification.json", "packed.verification.json", true),
            ("placements.json", "work/placements.json", true),
            ("log.txt", "log.txt", true),
        ],
        Kind::Schedule => &[
            ("schedule.csv", "schedule.csv", false),
            ("schedule.xlsx", "schedule.xlsx", false),
            ("plates.3mf", "plates.3mf", false),
            ("report.json", "report.json", true),
            ("log.txt", "log.txt", true),
        ],
        Kind::Calibration => &[
            ("calib_A.3mf", "out/calib_A.3mf", false),
            ("calib_B.3mf", "out/calib_B.3mf", false),
            ("instructions.md", "out/instructions.md", false),
            ("calibration.json", "out/calibration.json", false),
            ("log.txt", "log.txt", true),
        ],
    }
}
pub fn download_name(original: &str, name: &str) -> String {
    let stem = Path::new(original)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    // A long Cyrillic display name may fit the database and still exceed the 255-byte
    // filename limit on the machine saving the artifact. Never cut the suffix or a UTF-8 scalar.
    let mut end = stem.len().min(255usize.saturating_sub(1 + name.len()));
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}-{name}", &stem[..end])
}
pub fn input(dir: &Path, original: &str) -> PathBuf {
    dir.join(if stl(original) {
        "input.stl"
    } else {
        "input.3mf"
    })
}
impl Task {
    pub fn run(
        self,
        live: &Live,
        cancelled: Arc<AtomicBool>,
        threads: usize,
        timeout: Duration,
    ) -> anyhow::Result<V> {
        let sink = live.clone();
        let mut profile: PrinterProfile = serde_json::from_value(self.profile.clone())?;
        let program = if self.request.kind == Kind::Pack
            && matches!(profile.slicer_kind.as_str(), "bambu" | "orca")
        {
            // Profiles are trusted catalog snapshots, never a path from the uploaded project.
            if self.sandboxed {
                profile.slicer_path = format!("/opt/slicers/{}/AppRun", profile.slicer_kind);
            } else if let Ok(path) = std::env::var(format!(
                "GOAT_{}_SLICER",
                profile.slicer_kind.to_ascii_uppercase()
            )) {
                profile.slicer_path = path;
            }
            Some(PathBuf::from(&profile.slicer_path))
        } else {
            None
        };
        let cx = Execution {
            on_event: Arc::new(move |v| sink.event(v)),
            cancelled,
            deadline: Instant::now() + timeout,
            directory: self.dir.clone(),
            slicer_program: program,
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build_scoped(
                    |thread| cx.enter(|| thread.run()),
                    |pool| pool.install(|| self.execute(&profile)),
                )
        }));
        fs::write(
            self.dir.join("log.txt"),
            &live.0.lock().unwrap_or_else(|e| e.into_inner()).log,
        )?;
        match result {
            Ok(Ok(result)) => result.map_err(anyhow::Error::from_boxed),
            Ok(Err(e)) => Err(e.into()),
            Err(e) if e.is::<goat_packer::execution::JobStopped>() => {
                anyhow::bail!("Задача остановлена")
            }
            Err(_) => anyhow::bail!("Ошибка вычисления"),
        }
    }
    fn execute(&self, p: &PrinterProfile) -> goat_jobs::AppResult<V> {
        goat_packer::execution::checkpoint();
        let d = &self.dir;
        let r = &self.request;
        let path = d.join("profile.json");
        fs::write(&path, serde_json::to_vec(p)?)?;
        let project = d.join("input.3mf");
        if stl(&self.original) {
            let templates = std::env::var_os("GOAT_STL_TEMPLATES")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/opt/goat/templates"));
            let template = templates.join(&p.slicer_kind).join(format!("{}.3mf", p.id));
            if !template.is_file() {
                return Err(format!(
                    "Не установлен STL-шаблон для {} ({})",
                    p.printer_name, p.slicer_kind
                )
                .into());
            }
            source::from_template(
                &template,
                &fs::read(d.join("input.stl"))?,
                Path::new(&self.original),
                &project,
                p.edge_margin_mm,
                p.gui_flavour.as_ref().and_then(|f| {
                    goat_packer::support_model::flavour::Flavour::from_name(&f.to_string())
                }),
                r.custom_bed.as_ref().map(|b| [b.width, b.depth, b.height]),
            )?;
        }
        match r.kind {
            Kind::Pack => {
                let mut a = pack::Args::new(project, path, d.join("packed.3mf"));
                a.support_source = match r.support_method.as_str() {
                    "probe" => pack::args::SupportSource::Probe,
                    "model" => pack::args::SupportSource::Model,
                    _ => pack::args::SupportSource::Auto,
                };
                a.verify = r.support_method == "probe";
                a.work_dir = d.join("work");
                a.layout = if r.layout == "grid" {
                    pack::Layout::Grid
                } else {
                    pack::Layout::Dense
                };
                if r.auto_orient {
                    a.orientation = pack::args::Orientation::Auto;
                } else if let Some(turn) = r.orientation_deg {
                    a.rotations = pack::args::turned_rotations(&a.rotations, turn)
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    a.orientation = pack::args::Orientation::Turn(turn);
                }
                a.clearance = r.clearance;
                a.attempts = r.attempts as usize;
                a.edge_margin = r.edge_margin;
                a.support_overlap_mm = r.support_overlap_mm;
                if let Some(w) = r.tower_width {
                    a.tower_width = Some(w)
                }
                a.set_precision(if r.precision == "fast" {
                    Precision::Fast
                } else {
                    Precision::Precise
                });
                a.cache_dir = self.cache.clone();
                a.time.window_hours = r.time_window_hours;
                a.time.ams_correction = r.ams_correction;
                a.time.change_seconds = r.change_seconds.filter(|_| r.ams_correction);
                if let Some(v) = r.time_margin_pct {
                    a.time.margin_pct = v
                }
                if !r.nozzle_clean.is_empty() && r.nozzle_clean != "off" {
                    a.nozzle_clean = Some(NozzleCleanSpec::parse(&r.nozzle_clean)?)
                }
                let o = pack::run(a)?;
                Ok(
                    json!({"objectCount":o.object_count,"profileId":p.id,"clearanceMm":r.clearance,"supportsDetected":o.supports_detected,"supportSource":o.support_source,"supportModel":o.probes.iter().find_map(|p|p.model.as_deref()),"supportOverlapMm":o.support_overlap_mm,"targetSlicer":o.target_slicer,"precision":o.precision,"orientationDeg":o.orientation.as_ref().map(|s| s.turn_deg),"tower":o.tower.map(|t|json!({"anchorXMm":t.anchor.x,"anchorYMm":t.anchor.y,"widthMm":t.size[0],"depthMm":t.size[1]})),"time":o.time.map(|t|json!({"source":t.source,"windowHours":t.window_hours,"marginPct":t.margin_pct,"realChangeSeconds":t.real_change_s,"chosenCount":t.chosen_count,"fullCount":t.samples.iter().map(|s|s.count).max().unwrap_or(t.chosen_count),"correctedSeconds":t.corrected_s}))}),
                )
            }
            Kind::Calibration => {
                let v = calibration::run_model(calibration::Args {
                    template: project,
                    profile: path,
                    variant: goat_packer::ams_calibration::Variant::parse(&r.variant)?,
                    out_dir: d.join("out"),
                })?;
                Ok(
                    json!({"profileId":p.id,"source":v["source"],"variant":v["variant"],"changesExpected":v["changes_expected"],"changesSliced":v["changes_sliced"],"estimateASeconds":v["estimate_a_s"],"estimateBSeconds":v["estimate_b_s"],"slicerChangeSeconds":v["slicer_change_s"],"instructions":fs::read_to_string(d.join("out/instructions.md"))?}),
                )
            }
            Kind::Schedule => {
                let [day_start, night_start, horizon_end] = r.clocks()?;
                let o = schedule::run(
                    schedule::Args {
                        printers: vec![schedule::PrinterInput {
                            profile: p.clone(),
                            source: project,
                            preparation_minutes: r.prep_min,
                            preparation_sweep_minutes: vec![r.prep_min],
                            plates_output: Some(d.join("plates.3mf")),
                            change_seconds: r.change_seconds.filter(|_| r.ams_correction),
                        }],
                        output_schedule: d.join("schedule.csv"),
                        output_report: Some(d.join("report.json")),
                        turnaround_minutes: r.turnaround_min,
                        day_start,
                        night_start,
                        horizon_end,
                        bench_mode: schedule::BenchMode::Model,
                        reuse_benchmarks: false,
                        ams_correction: r.ams_correction,
                    },
                    Some(d),
                )?;
                let s = &o
                    .printers
                    .first()
                    .ok_or("Пустое расписание")?
                    .variable_batch_schedule;
                let mut sizes = BTreeSet::new();
                let mut plates = vec![];
                let mut jobs = vec![];
                let mut book = rust_xlsxwriter::Workbook::new();
                let sheet = book.add_worksheet();
                for (col, k) in [
                    "№",
                    "Начало",
                    "Конец",
                    "Моделей",
                    "Всего моделей",
                    "Пластик, г",
                ]
                .into_iter()
                .enumerate()
                {
                    sheet.write_string(0, col as u16, k)?;
                }
                for (i, j) in s.jobs.iter().enumerate() {
                    let start = schedule::clock_label(j.start_seconds);
                    let end = schedule::clock_label(j.end_seconds);
                    if sizes.insert(j.batch_size) {
                        plates.push(json!({"label":format!("{} pcs @ {start}",j.batch_size),"objectCount":j.batch_size}))
                    }
                    jobs.push(json!({"sequence":j.sequence,"batchSize":j.batch_size,"startClock":start,"endClock":end,"startSeconds":j.start_seconds,"endSeconds":j.end_seconds,"slicerSeconds":j.slicer_seconds,"preparationSeconds":j.preparation_seconds,"filamentGrams":j.filament_grams,"cumulativeObjects":j.cumulative_objects,"overnight":j.overnight}));
                    let row = (i + 1) as u32;
                    sheet
                        .write_number(row, 0, j.sequence as f64)?
                        .write_string(row, 1, &start)?
                        .write_string(row, 2, &end)?
                        .write_number(row, 3, j.batch_size as f64)?
                        .write_number(row, 4, j.cumulative_objects as f64)?
                        .write_number(row, 5, j.filament_grams)?;
                }
                book.save(d.join("schedule.xlsx"))?;
                Ok(
                    json!({"source":"model","printer":s.printer,"jobs":jobs,"plates":plates,"totalObjects":s.total_objects,"totalFilamentGrams":s.total_filament_grams,"completionClock":schedule::clock_label(s.completion_seconds)}),
                )
            }
        }
    }
}
