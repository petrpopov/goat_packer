//! Validate inputs *before* admitting them to native code or a real slicer.
use crate::error::{Error, Result};
use goat_packer::{
    colored_packer::PrinterProfile,
    orca_presets::{exclusion_rects, parse_points, rect_from_points},
};
use quick_xml::{Reader, events::Event};
use serde_json::{Value as V, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{BufReader, Cursor, Read},
    path::Path,
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Catalog(BTreeMap<String, V>);
impl Catalog {
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        let mut profiles = BTreeMap::new();
        for entry in fs::read_dir(dir)? {
            let p = entry?.path();
            if p.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let v: V = serde_json::from_slice(&fs::read(&p)?)?;
            let profile: PrinterProfile = serde_json::from_value(v.clone())?;
            anyhow::ensure!(
                profiles.insert(profile.id, v).is_none(),
                "duplicate printer id in {}",
                p.display()
            );
        }
        anyhow::ensure!(
            !profiles.is_empty(),
            "empty printer catalog: {}",
            dir.display()
        );
        Ok(Self(profiles))
    }
    /// Free runs offline, without the native worker's pinned slicer and STL templates.
    /// Keep newer, packing-only profiles out of the native worker's catalog.
    pub fn for_browser(dir: &Path) -> anyhow::Result<Self> {
        let mut catalog = Self::load(dir)?;
        for (id, value) in Self::load(&dir.join("browser"))?.0 {
            anyhow::ensure!(
                !catalog.0.contains_key(&id),
                "duplicate browser profile: {id}"
            );
            catalog.0.insert(id, value);
        }
        let mut names = HashSet::new();
        for p in catalog.0.values() {
            let name = p["printer_name"].as_str().unwrap_or_default();
            anyhow::ensure!(
                !name.trim().is_empty() && names.insert(name.trim().to_lowercase()),
                "invalid or duplicate printer: {name}"
            );
        }
        Ok(catalog)
    }
    pub fn get(&self, id: &str) -> Result<V> {
        self.0
            .get(id)
            .cloned()
            .ok_or_else(|| Error::bad("Неизвестный профиль принтера"))
    }
    pub fn detect(&self, name: &str) -> Option<&str> {
        let name = name.trim().to_lowercase();
        for prefix in [false, true] {
            let mut found = self.0.iter().filter(|(_, v)| {
                let n = v["printer_name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase();
                if prefix {
                    name.starts_with(&(n + " "))
                } else {
                    name == n
                }
            });
            if let Some((id, _)) = found.next() {
                return found.next().is_none().then_some(id);
            }
        }
        None
    }
    pub fn web_bundle(&self) -> V {
        json!({ "profiles": self.list(), "packer": self.0 })
    }
    pub fn list(&self) -> Vec<V> {
        let mut v: Vec<_> = self.0.values().map(dto).collect();
        v.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        v
    }
}
pub fn select(v: &mut V, kind: &str) -> Result<()> {
    if !matches!(kind, "orca" | "bambu")
        || (v["slicer_kind"] != kind && !v["slicers"][kind].is_string())
    {
        return Err(Error::bad("Недоступный слайсер"));
    }
    if !v["slicers"][kind].is_null() {
        v["gui_flavour"] = v["slicers"][kind].clone()
    }
    if v["slicer_kind"] != kind {
        v["slicer_path"] = format!("/opt/slicers/{kind}/AppRun").into()
    }
    v["slicer_kind"] = kind.into();
    Ok(())
}
pub fn dto(v: &V) -> V {
    let a = &v["printable_area"];
    let dim = |i: usize| a[i + 2].as_f64().unwrap_or_default() - a[i].as_f64().unwrap_or_default();
    let name = v["printer_name"].as_str().unwrap_or_default();
    let k = v["slicer_kind"].as_str().unwrap_or_default();
    let mut kinds = vec![k];
    if let Some(opts) = v["slicers"].as_object() {
        kinds.extend(opts.keys().map(String::as_str).filter(|s| *s != k))
    }
    json!({"id":v["id"],"name":name,"packingOnly":v["source"]["qualified"] == false,"vendor":v["vendor_display"].as_str().or(v["vendor"].as_str()).unwrap_or(name.rsplit_once(' ').map_or(name,|s|s.0)),"slicerKind":k,"slicers":kinds.iter().map(|k|json!({"kind":k,"gui":v["slicers"][k].as_str().or(v["gui_flavour"].as_str()).unwrap_or("")})).collect::<Vec<_>>(),"printableArea":a,"bedWidthMm":dim(0),"bedDepthMm":dim(1),"edgeMarginMm":v["edge_margin_mm"],"plateOutline":v["plate_outline"],"exclusionRectangles":v.get("exclusion_rectangles").cloned().unwrap_or(json!([])),"supportsNozzleClean":v["nozzle_clean_gcode"].as_str().is_some_and(|s|!s.trim().is_empty()),"filamentChangeSeconds":v["filament_change_seconds"]})
}
pub fn stl(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".stl")
}
pub fn filename(s: &str) -> Result<String> {
    let s = s.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if s.chars().count() > 255
        || s.chars().any(char::is_control)
        || !(stl(s) || s.to_ascii_lowercase().ends_with(".3mf"))
    {
        return Err(Error::bad("Нужен файл .3mf или .stl"));
    }
    Ok(s.into())
}
pub fn inspect(c: &Catalog, name: &str, data: &[u8]) -> Result<V> {
    if stl(name) {
        goat_packer::stl_project::stl_size(data).map_err(Error::bad)?;
        return Ok(json!({"kind":"stl","printerModel":null,"profileId":null,"projectBed":null}));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|_| Error::bad("Некорректный архив 3MF"))?;
    let mut total = 0;
    let mut names = HashSet::new();
    let mut settings = None;
    let mut model = false;
    let until = Instant::now() + Duration::from_secs(30);
    if zip.len() > 10_000 {
        return Err(Error::big());
    }
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(Error::bad)?;
        let n = e.name().to_ascii_lowercase();
        if n.len() > 500
            || n.contains(['\\', ':'])
            || n.chars().any(char::is_control)
            || e.enclosed_name().is_none()
            || n.split('/').any(|s| matches!(s, "." | ".."))
            || e.is_symlink()
            || !names.insert(n.clone())
        {
            return Err(Error::bad("Недопустимый путь в архиве"));
        }
        let size = e.size();
        if size > 256 << 20 {
            return Err(Error::big());
        }
        total += size;
        if total > 1 << 30 || Instant::now() > until {
            return Err(Error::big());
        }
        if n == "metadata/project_settings.config" {
            if size > 8 << 20 {
                return Err(Error::big());
            }
            let mut b = Vec::new();
            e.by_ref().take((8 << 20) + 1).read_to_end(&mut b)?;
            if b.len() > 8 << 20 {
                return Err(Error::big());
            }
            let v: V = serde_json::from_slice(&b).map_err(Error::bad)?;
            if !v.is_object()
                || [
                    "post_process",
                    "post_process_script",
                    "post_processing_scripts",
                    "post_process_scripts",
                ]
                .iter()
                .any(|k| active(&v[k]))
            {
                return Err(Error::bad(
                    "Недопустимые настройки проекта или внешний post-processing script",
                ));
            }
            settings = Some(v)
        } else if n.ends_with(".model") || n.ends_with(".xml") {
            model |= n == "3d/3dmodel.model";
            let mut r = Reader::from_reader(BufReader::new(e.take(size + 1)));
            let mut b = Vec::new();
            let mut depth = 0u32;
            loop {
                match r.read_event_into(&mut b).map_err(Error::bad)? {
                    Event::DocType(_) => return Err(Error::bad("DTD в 3MF запрещён")),
                    Event::Start(_) => depth += 1,
                    Event::End(_) => depth = depth.saturating_sub(1),
                    Event::Eof => break,
                    _ => (),
                }
                if depth > 256 || Instant::now() > until || r.buffer_position() > size {
                    return Err(Error::bad("Слишком сложный XML"));
                }
                b.clear()
            }
        }
    }
    let v = settings.ok_or_else(|| Error::bad("В 3MF нет настроек проекта"))?;
    if !model {
        return Err(Error::bad("В 3MF нет модели"));
    }
    let printer = v["printer_model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if printer.is_some_and(|s| s.len() > 200) {
        return Err(Error::bad("Слишком длинное имя принтера"));
    }
    let id = printer.and_then(|m| c.detect(m));
    let bed=parse_points(&v["printable_area"]).and_then(|p|{let a=rect_from_points(&p)?;let h=&v["printable_height"];let h=h.get(0).unwrap_or(h);Some(json!({"printableArea":a,"exclusionRectangles":exclusion_rects(v.get("bed_exclude_area")),"printableHeight":h.as_f64().or_else(||h.as_str()?.parse().ok()).filter(|h|*h>0.)}))});
    Ok(
        json!({"kind":"3mf","printerModel":printer,"profileId":id,"projectBed":if id.is_none(){bed}else{None}}),
    )
}
fn active(v: &V) -> bool {
    match v {
        V::Null => false,
        V::String(s) => !s.trim().is_empty(),
        V::Array(a) => a.iter().any(active),
        _ => true,
    }
}
