use super::*;
use crate::pack::test_support::{test_job, test_plan};
use goat_packer::{
    Point, PrintPlacement, Rect,
    pack::improve::refit_layout,
    support_model::settings::{ProjectConfig, SupportSettings},
};

#[test]
fn search_follows_the_input_not_a_saved_angle_or_printer_name() {
    assert_eq!(turns(Some(27.)), vec![0., 33., 93.]);
    assert_eq!(turns(Some(-32.8)), vec![0., 93., 153.]);
    assert_eq!(turns(Some(120.)), vec![0., 120.]);
    assert_eq!(widths(20., false), vec![20.]);
    let options = widths(30., true);
    assert!(options.iter().any(|&v| v > 30.) && options.iter().any(|&v| v < 30.));
    assert_eq!(options[0], 30.);
}

#[test]
fn automatic_search_never_overrides_an_explicit_angle_or_width() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = test_job(dir.path());
    job.flavour.flavour = Flavour::Bambu0209;
    let s=SupportSettings::from_config(&ProjectConfig::from_json(
            r#"{"nozzle_diameter":"0.4","layer_height":"0.2","enable_support":"1","support_type":"tree(manual)","support_style":"tree_organic","support_on_build_plate_only":"1"}"#).unwrap()).unwrap();
    job.model_settings = std::sync::OnceLock::from(Ok(s));
    job.args.tower_width = Some(DEFAULT_TOWER_WIDTH_MM);
    job.args.support_source = SupportSource::Offline;
    assert!(eligible(&job));
    job.args.explicit_orientation = true;
    assert!(!eligible(&job));
    job.args.orientation = Orientation::Auto;
    assert!(eligible(&job));
    job.args.explicit_tower_width = true;
    assert!(!eligible(&job));
    job.args.explicit_tower_width = false;
    job.args.rotations.extend([90., 270.]);
    assert!(!eligible(&job));
    job.args.rotations.truncate(2);
    job.args.support_source = SupportSource::Model;
    assert!(!eligible(&job));
}

#[test]
fn asymmetric_feet_cannot_cross_the_edge_even_on_a_shifted_bed() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = test_job(dir.path());
    job.rules.printable_area = Rect::new(-15., 12., 45., 72.);
    let mut plan = test_plan(&job, 2);
    plan.prints[0].support_base = vec![vec![
        Point { x: 4., y: -1. },
        Point { x: 7., y: -1. },
        Point { x: 7., y: 1. },
        Point { x: 4., y: 1. },
        Point { x: 4., y: -1. },
    ]];
    let seed = [
        PrintPlacement {
            print: 1,
            x_mm: -9.75,
            y_mm: 30.,
        },
        PrintPlacement {
            print: 0,
            x_mm: 14.,
            y_mm: 30.,
        },
    ];
    let options = PackOptions {
        resolution: 0.1,
        ..plan.options(&job.args)
    };
    let got = refit_layout(&plan.prints, &plan.rules, None, &options, &seed, None).unwrap();
    assert_eq!(got.len(), 2);
    assert!(got[0].x_mm >= -8.);
    plan.validate(&job.args, &got, None).unwrap();
    let bad = [PrintPlacement {
        print: 1,
        x_mm: -90.,
        y_mm: 30.,
    }];
    assert!(refit_layout(&plan.prints, &plan.rules, None, &options, &bad, None).is_err());
}
