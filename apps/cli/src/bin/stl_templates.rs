//! Release tooling only. Export the STL seed once per advertised printer/GUI, never per upload.
//! stl_templates <bambu|orca> <catalog> <vendor presets> <export executable> <output dir>
use goat_jobs::source;
use goat_packer::ams_calibration::cube_mesh;
use serde_json::Value;
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

fn main() -> goat_jobs::AppResult<()> {
    let argv: Vec<_> = std::env::args().skip(1).collect();
    if let [mode, catalog, bundle] = argv.as_slice()
        && mode == "--check"
    {
        return check_bundle(Path::new(catalog), Path::new(bundle));
    }
    let [kind, catalog, presets, exporter, output]: [String; 5] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: stl_templates <kind> <catalog> <presets> <exporter> <output>")?;
    if !matches!(kind.as_str(), "orca" | "bambu") {
        return Err("expected bambu or orca".into());
    }
    let index = goat_packer::orca_presets::PresetIndex::load(Path::new(&presets))?;
    let scratch = tempfile::tempdir()?;
    let stl = scratch.path().join("template.stl");
    let (vertices, faces) = cube_mesh(5., 5.);
    let mut cube = String::from("solid template\n");
    for face in faces {
        cube.push_str("facet normal 0 0 0\nouter loop\n");
        for index in face {
            let [x, y, z] = vertices[index];
            writeln!(&mut cube, "vertex {x} {y} {z}")?;
        }
        cube.push_str("endloop\nendfacet\n");
    }
    cube.push_str("endsolid template\n");
    fs::write(&stl, cube)?;
    fs::create_dir_all(&output)?;
    let export = |id: &str, printer| -> goat_jobs::AppResult<()> {
        let output = Path::new(&output).join(format!("{id}.3mf"));
        let work = tempfile::tempdir_in(scratch.path())?;
        source::export_with_index(
            &source::Args {
                stl: stl.clone(),
                presets: presets.clone().into(),
                orca: exporter.clone().into(),
                printer,
                output: output.clone(),
                work_dir: work.path().into(),
                edge_margin: 0.,
                gui_flavour: None,
                template: None,
            },
            &index,
            [5.; 3],
        )
        .map_err(|e| format!("{kind}/{id}: {e}"))?;
        // Catch an incompatible export dialect at build time, not on the first upload.
        source::from_template(
            &output,
            &fs::read(&stl)?,
            &stl,
            &work.path().join("check.3mf"),
            0.,
            None,
            None,
        )
        .map_err(|e| format!("{kind}/{id} template: {e}"))?;
        Ok(())
    };
    for entry in fs::read_dir(PathBuf::from(catalog))? {
        let path = entry?.path();
        if !path.extension().is_some_and(|x| x == "json") {
            continue;
        }
        let p: Value = serde_json::from_slice(&fs::read(path)?)?;
        if p["slicer_kind"] != kind && !p["slicers"][&kind].is_string() {
            continue;
        }
        let (Some(vendor), Some(machine)) = (p["vendor"].as_str(), p["orca_machine"].as_str())
        else {
            continue;
        };
        export(
            p["id"].as_str().ok_or("profile has no id")?,
            source::Printer::Catalog {
                vendor: vendor.into(),
                machine: machine.into(),
            },
        )?;
    }
    if kind == "orca" {
        export(
            "custom",
            source::Printer::Custom {
                width: 200.,
                depth: 200.,
                height: 200.,
            },
        )?;
    }
    Ok(())
}

/// Verify prebuilt data even when the offline exporter was never installed on this host.
fn check_bundle(catalog: &Path, bundle: &Path) -> goat_jobs::AppResult<()> {
    let check = |kind: &str, id: &str| -> goat_jobs::AppResult<()> {
        let path = bundle.join(kind).join(format!("{id}.3mf"));
        let settings = goat_packer::orca_project::project_settings(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if settings.get("printer_model").is_none() {
            return Err(format!("no printer_model in {}", path.display()).into());
        }
        goat_packer::embedded_mesh::load_object_mesh(&path)?;
        Ok(())
    };
    check("orca", "custom")?;
    for entry in fs::read_dir(catalog)? {
        let path = entry?.path();
        if !path.extension().is_some_and(|x| x == "json") {
            continue;
        }
        let profile: Value = serde_json::from_slice(&fs::read(path)?)?;
        if profile["vendor"].is_string() && profile["orca_machine"].is_string() {
            for kind in ["bambu", "orca"] {
                if profile["slicer_kind"] == kind || profile["slicers"][kind].is_string() {
                    check(kind, profile["id"].as_str().ok_or("missing id")?)?;
                }
            }
        }
    }
    Ok(())
}
