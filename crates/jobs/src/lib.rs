//! File-oriented printing operations shared by the CLI and the web worker.
//! All inputs and scratch paths belong to the caller; no operation changes the process cwd.
pub type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub mod pack;
pub mod schedule;
pub mod calibration;
pub mod source;

fn target_build(path:&std::path::Path,profile:&goat_packer::colored_packer::PrinterProfile)->goat_packer::first_layer::SlicerBuild {
    use goat_packer::{first_layer::SlicerBuild,project_application::project_application,support_model::flavour::Flavour};
    let application=project_application(path);
    let fallback=profile.gui_flavour.as_ref().map(ToString::to_string).unwrap_or_else(|| if profile.slicer_kind=="bambu" {Flavour::NEWEST_BAMBU.name()}else{Flavour::Orca242.name()}.to_owned());
    application.as_deref().and_then(SlicerBuild::from_name).or_else(||SlicerBuild::from_name(&fallback)).unwrap_or(SlicerBuild::Orca24)
}
