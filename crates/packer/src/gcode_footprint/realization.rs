//! What the slicer printed as supports for one object of a sliced plate, as a
//! `Realization`: the input verification and calibration compare with the support model.

use std::collections::BTreeMap;

use geo::Polygon;
use rayon::prelude::*;

use crate::gcode_collisions::{KeptLine, object_lines};
use crate::geometry::{strip_polygon, union_exterior_loops};
use crate::object_print::{MemberId, Realization, layer_bands};

/// Bound temporary polygon buffers even in a large Rayon pool.
const MAX_PARALLEL_OBJECTS: usize = 4;

/// One object to read a realization of: its label in the sliced plate (`None` = the plate's
/// only object) and where its placement put the object's frame origin on the plate.
#[derive(Clone, Debug, PartialEq)]
pub struct SlicedObject {
    pub label: Option<String>,
    pub origin: (f64, f64),
}

/// What the slicer printed as supports for one object of a sliced plate (verification and
/// calibration compare it with the support model): the first-layer support as `base`, the
/// support of every printed layer per absolute `LAYER_BAND_MM` band under the band rule
/// (`layer_bands`; band 0 includes the base), and the interface part of each band.
/// `label` picks the object (`None` = the plate's only object).
///
/// The loops are in the object's plate-aligned frame for its rotation class: the slicer printed
/// the mesh already rotated, and supports are not rotation-equivariant, so nothing is rotated
/// back. Placing an `ObjectPrint` is a pure translation by `origin`, and undoing it is the
/// whole inverse.
pub fn realization_from_gcode(
    gcode: &[u8],
    label: Option<&str>,
    origin: (f64, f64),
    member: MemberId,
) -> Result<Realization, String> {
    let object = SlicedObject {
        label: label.map(str::to_owned),
        origin,
    };
    let mut realizations = realizations_from_gcode(gcode, &[object], member)?;
    Ok(realizations.remove(0))
}

/// `realization_from_gcode` for several objects of one plate, reading the G-code once.
pub fn realizations_from_gcode(
    gcode: &[u8],
    objects: &[SlicedObject],
    member: MemberId,
) -> Result<Vec<Realization>, String> {
    let (labels, lines) = object_lines(gcode);
    // Resolve in request order so an invalid label produces a predictable
    // error. The indexed parallel iterator preserves that same order.
    let indices = objects
        .iter()
        .map(|object| object_index(&labels, object.label.as_deref()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(objects
        .par_iter()
        .zip(indices)
        .with_min_len(objects.len().div_ceil(MAX_PARALLEL_OBJECTS).max(1))
        .map(|(object, index)| realization_of(&lines[index], object.origin, member))
        .collect())
}

/// Every object of a sliced plate with its label, each as its realization in plate
/// coordinates (origin 0): the offline campaign matches them to placements itself.
pub fn all_realizations_from_gcode(gcode: &[u8], member: MemberId) -> Vec<(String, Realization)> {
    let (labels, lines) = object_lines(gcode);
    let chunk = labels.len().div_ceil(MAX_PARALLEL_OBJECTS).max(1);
    labels
        .into_par_iter()
        .zip(lines)
        .with_min_len(chunk)
        .map(|(label, lines)| (label, realization_of(&lines, (0.0, 0.0), member)))
        .collect()
}

fn object_index(labels: &[String], label: Option<&str>) -> Result<usize, String> {
    match label {
        Some(label) => labels
            .iter()
            .position(|known| known == label)
            .ok_or_else(|| format!("the slice has no object labelled {label}")),
        None if labels.len() == 1 => Ok(0),
        None => Err(format!(
            "the slice holds {} labelled objects; name the one to read",
            labels.len()
        )),
    }
}

#[derive(Default)]
struct Band {
    all: Vec<Polygon>,
    first_layer: usize,
    interface: Vec<Polygon>,
}

/// The support lines of one object (and its first-layer body lines) moved into its frame
/// and unioned per kind. Only
/// exterior rings are kept: the gaps between support lines are no room for a neighbour (as in
/// the learned patch and the sample's bands). Empty bands keep their index, and the support and
/// interface lists have the same length.
fn realization_of(lines: &[KeptLine], origin: (f64, f64), member: MemberId) -> Realization {
    let mut base = Vec::new();
    let mut landing = Vec::new();
    let mut bands = BTreeMap::<usize, Band>::new();
    for line in lines {
        let (from, to) = (line.strip.from, line.strip.to);
        let polygon = strip_polygon(
            from.0 - origin.0,
            from.1 - origin.1,
            to.0 - origin.0,
            to.1 - origin.1,
            line.strip.width,
        );
        if !line.strip.support {
            if line.layer == 1 {
                landing.push(polygon);
            }
            continue;
        }
        if line.layer == 1 {
            base.push(polygon.clone());
        }
        // The band rule (design §4.1): a layer occupying (z_bottom, z] feeds every band it
        // overlaps with positive length; layer 0 is in band 0 as well as in the base.
        for band in layer_bands(line.z_bottom, line.z) {
            let bucket = bands.entry(band).or_default();
            if line.interface {
                bucket.interface.push(polygon.clone());
            }
            // The reader emits the layers in order, even when the first
            // layer spans several bands. Its lines form a prefix in each.
            if line.layer == 1 {
                debug_assert_eq!(bucket.first_layer, bucket.all.len());
                bucket.first_layer += 1;
            }
            bucket.all.push(polygon.clone());
        }
    }
    let count = bands.keys().next_back().map_or(0, |last| last + 1);
    let mut result = Realization {
        member,
        landing: union_exterior_loops(&landing),
        base: union_exterior_loops(&base),
        ..Default::default()
    };
    for index in 0..count {
        let band = bands.remove(&index).unwrap_or_default();
        let all = union_exterior_loops(&band.all);
        // Only a band containing the first layer needs a second union.
        // Interface strips are a subset, sometimes the entire band.
        result.above_base.push(if band.first_layer == 0 {
            all.clone()
        } else {
            union_exterior_loops(&band.all[band.first_layer..])
        });
        result
            .interface
            .push(if band.interface.len() == band.all.len() {
                all.clone()
            } else {
                union_exterior_loops(&band.interface)
            });
        result.support.push(all);
    }
    result
}
