use crate::{
    catalog::{self, Catalog},
    error::{Error, Result},
};
use goat_jobs::schedule::args::parse_hhmm;
use goat_packer::nozzle_clean::NozzleCleanSpec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Kind {
    Pack,
    Schedule,
    Calibration,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pack => "pack",
            Self::Schedule => "schedule",
            Self::Calibration => "calibration",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Bed {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    #[serde(default = "default_margin")]
    pub margin: f64,
}
fn default_margin() -> f64 {
    5.
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JobRequest {
    pub kind: Kind,
    pub file_id: Option<String>,
    pub pack_job_id: Option<String>,
    pub profile_id: String,
    pub custom_bed: Option<Bed>,
    pub layout: String,
    pub precision: String,
    pub auto_orient: bool,
    pub orientation_deg: Option<f64>,
    pub support_method: String,
    pub clearance: f64,
    pub attempts: u64,
    pub edge_margin: Option<f64>,
    pub nozzle_clean: String,
    pub tower_width: Option<f64>,
    pub support_overlap_mm: Option<f64>,
    pub time_window_hours: Option<f64>,
    pub time_margin_pct: Option<f64>,
    pub ams_correction: bool,
    pub change_seconds: Option<f64>,
    pub day_start: String,
    pub night_start: String,
    pub horizon_end: String,
    pub prep_min: u64,
    pub turnaround_min: u64,
    pub bench_mode: String,
    pub variant: String,
    pub slicer: Option<String>,
}
impl Default for JobRequest {
    fn default() -> Self {
        Self {
            kind: Kind::Pack,
            file_id: None,
            pack_job_id: None,
            profile_id: String::new(),
            custom_bed: None,
            layout: "dense".into(),
            precision: "precise".into(),
            auto_orient: false,
            orientation_deg: None,
            support_method: "auto".into(),
            clearance: 0.7,
            attempts: 16000,
            edge_margin: None,
            nozzle_clean: String::new(),
            tower_width: None,
            support_overlap_mm: None,
            time_window_hours: None,
            time_margin_pct: None,
            ams_correction: false,
            change_seconds: None,
            day_start: "10:00".into(),
            night_start: "23:00".into(),
            horizon_end: "34:00".into(),
            prep_min: 10,
            turnaround_min: 10,
            bench_mode: "model".into(),
            variant: "normal".into(),
            slicer: None,
        }
    }
}
impl JobRequest {
    pub fn validate(&self) -> Result<()> {
        let r = self;
        if r.file_id.is_some() == r.pack_job_id.is_some()
            || r.pack_job_id.is_some() && r.kind != Kind::Schedule
        {
            return Err(Error::bad("Укажите один подходящий источник"));
        }
        if !matches!(r.layout.as_str(), "dense" | "grid" | "search")
            || !matches!(r.support_method.as_str(), "auto" | "model" | "probe")
            || (r.auto_orient && r.orientation_deg.is_some())
            || !matches!(r.precision.as_str(), "fast" | "precise")
            || !matches!(r.variant.as_str(), "normal" | "perfectionist")
            || !matches!(r.bench_mode.as_str(), "model" | "adaptive" | "full")
            || !(1..=1_000_000).contains(&r.attempts)
        {
            return Err(Error::bad("Некорректный режим расчёта"));
        }
        for (v, min, max) in [
            (r.orientation_deg, -360., 360.),
            (Some(r.clearance), 0.05, 10.),
            (r.edge_margin, 0., 20.),
            (r.tower_width, 5., 60.),
            (r.support_overlap_mm, 0., 20.),
            (r.time_window_hours, 0.5, 240.),
            (r.time_margin_pct, 0., 50.),
            (r.change_seconds, 0., 600.),
        ] {
            if v.is_some_and(|x| !(min..=max).contains(&x)) {
                return Err(Error::bad("Значение вне допустимого диапазона"));
            }
        }
        if (r.auto_orient
            || r.orientation_deg.is_some()
            || r.support_method != "auto"
            || r.tower_width.is_some()
            || r.slicer.is_some()
            || r.custom_bed.is_some())
            && r.kind != Kind::Pack
        {
            return Err(Error::bad("Настройка доступна только для упаковки"));
        }
        if !r.nozzle_clean.is_empty() && r.nozzle_clean != "off" {
            NozzleCleanSpec::parse(&r.nozzle_clean).map_err(Error::bad)?;
        }
        let [d, n, h] = self.clocks()?;
        if d >= n || n >= h || r.turnaround_min > 600 || r.prep_min > 600 {
            return Err(Error::bad("Некорректное окно времени"));
        }
        if let Some(b) = &r.custom_bed {
            if !r.profile_id.is_empty()
                || [b.width, b.depth, b.height]
                    .iter()
                    .any(|x| !(50.0..=1000.).contains(x))
                || !(0.0..=30.).contains(&b.margin)
                || b.margin * 2. >= b.width.min(b.depth)
            {
                return Err(Error::bad("Некорректные размеры своего стола"));
            }
        } else if r.profile_id.is_empty() {
            return Err(Error::bad("Выберите принтер"));
        }
        Ok(())
    }
    pub fn clocks(&self) -> Result<[u64; 3]> {
        Ok([
            parse_hhmm(&self.day_start).map_err(Error::bad)?,
            parse_hhmm(&self.night_start).map_err(Error::bad)?,
            parse_hhmm(&self.horizon_end).map_err(Error::bad)?,
        ])
    }
    pub fn snapshot(&self, c: &Catalog, info: &Value) -> Result<Value> {
        self.validate()?;
        let stl = info["kind"] == "stl";
        if stl && self.kind != Kind::Pack || !stl && self.slicer.is_some() {
            return Err(Error::bad("Слайсер выбирается только для упаковки STL"));
        }
        let mut v = if let Some(b) = &self.custom_bed {
            if !info["profileId"].is_null() {
                return Err(Error::bad("Используйте распознанный профиль"));
            }
            let name = if stl {
                "Custom Printer"
            } else {
                info["printerModel"]
                    .as_str()
                    .ok_or_else(|| Error::bad("Не указан printer_model"))?
            };
            let k = if name.contains("Bambu Lab") {
                "bambu"
            } else {
                "orca"
            };
            let bed = &info["projectBed"];
            let mut a = [0., 0., b.width, b.depth];
            if let Some(rect) = bed["printableArea"].as_array() {
                let r: Vec<f64> = rect.iter().filter_map(Value::as_f64).collect();
                if bed["printableHeight"]
                    .as_f64()
                    .is_some_and(|h| (h - b.height).abs() > 0.5)
                    || r.len() != 4
                    || (r[2] - r[0] - b.width).abs() > 0.5
                    || (r[3] - r[1] - b.depth).abs() > 0.5
                {
                    return Err(Error::bad("Размеры стола отличаются от проекта"));
                }
                a.copy_from_slice(&r)
            }
            json!({"id":"custom","printer_name":name,"slicer_kind":k,"slicer_path":format!("/opt/slicers/{k}/AppRun"),"download_slug":"custom","blank_start_gcode_for_cli":false,"no_check_for_final_tower_probe":true,"printable_area":a,"printable_height":bed["printableHeight"].as_f64().unwrap_or(b.height),"edge_margin_mm":b.margin,"exclusion_rectangles":bed.get("exclusionRectangles").cloned().unwrap_or(json!([])),"purge_lines":[],"tower_marker_style":"wipe_tower","tower_line_width_mm":0.5})
        } else {
            if !stl && info["profileId"].as_str() != Some(&self.profile_id) {
                return Err(Error::bad("Принтер файла не соответствует профилю"));
            }
            c.get(&self.profile_id)?
        };
        if stl {
            let k = self
                .slicer
                .as_deref()
                .or(v["slicer_kind"].as_str())
                .unwrap_or_default()
                .to_owned();
            catalog::select(&mut v, &k)?;
            if self.custom_bed.is_none()
                && (v["vendor"].as_str().is_none() || v["orca_machine"].as_str().is_none())
            {
                return Err(Error::bad("Нет пресета для STL"));
            }
        }
        if (!self.nozzle_clean.is_empty()
            && self.nozzle_clean != "off"
            && v["nozzle_clean_gcode"].as_str().is_none())
            || ((self.ams_correction || self.kind == Kind::Calibration)
                && !v["filament_change_seconds"].is_number())
        {
            return Err(Error::bad("Принтер не поддерживает эту настройку"));
        }
        Ok(v)
    }
}
