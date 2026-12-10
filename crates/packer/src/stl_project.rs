//! STL -> slicer project without a slicer (spec 2026-11-18-browser-compute-design, «STL -> 3MF
//! without a slicer»). A TEMPLATE project is a slicer export of a small cube for one (printer x
//! slicer); the slicer's full `project_settings.config` (presets + defaults compiled into the
//! slicer, which we cannot rebuild) does not depend on the mesh, so the template's mesh is swapped
//! for the user's and the mesh-dependent fields are rewritten the way the export writes them:
//! - the object model holds the vertices deduplicated in first-appearance order, each minus the
//!   bounding-box centre (Bambu Studio 02.09 export of `goat4_v2.stl`: 7810 unique vertices of
//!   15624 triangles, first vertex within 1.4e-6 mm; the slicer subtracts in f32);
//! - the component transform carries that centre, the build item stands the object on the bed
//!   (z = -min z) with the STL's own orientation (the slicer's `--arrange 1` also turned it);
//! - `model_settings.config`: names, face counts, the part matrix and `source_offset_*`.
//!
//! Templates hold slicer presets (AGPL): they are generated from the installed slicer and never
//! committed. The thumbnails stay the template cube's (open: GUIs regenerate them on slice).
use std::{fs, path::Path};

use crate::orca_project::{Error, rewrite_entries};

const MODEL_ENTRY: &str = "3D/3dmodel.model";
const MODEL_SETTINGS_ENTRY: &str = "Metadata/model_settings.config";

/// Triangles of a binary or ASCII STL as f32 vertices (the precision every STL stores).
pub fn stl_triangles(bytes: &[u8]) -> Result<Vec<[[f32; 3]; 3]>, Error> {
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes(bytes[80..84].try_into()?) as usize;
        if bytes.len() == 84 + count * 50 {
            let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
            return Ok((0..count)
                .map(|i| {
                    let base = 84 + i * 50 + 12;
                    std::array::from_fn(|k| std::array::from_fn(|axis| f(base + k * 12 + axis * 4)))
                })
                .collect());
        }
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "STL is neither binary nor ASCII")?;
    let mut vertices = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() == Some("vertex") {
            let mut vertex = [0f32; 3];
            for value in &mut vertex {
                *value = words
                    .next()
                    .ok_or("ASCII STL vertex with fewer than 3 numbers")?
                    .parse()?;
            }
            vertices.push(vertex);
        }
    }
    if vertices.is_empty() || vertices.len() % 3 != 0 {
        return Err("STL has no triangles".into());
    }
    Ok(vertices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect())
}

/// The indexed mesh the export writes, in the STL's coordinates.
struct Mesh {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    min: [f64; 3],
    max: [f64; 3],
}

impl Mesh {
    fn from_triangles(triangles: &[[[f32; 3]; 3]]) -> Self {
        let mut index = std::collections::HashMap::new();
        let mut vertices = Vec::new();
        let mut indexed = Vec::with_capacity(triangles.len());
        for triangle in triangles {
            indexed.push(triangle.map(|v| {
                *index.entry(v.map(f32::to_bits)).or_insert_with(|| {
                    vertices.push(v);
                    (vertices.len() - 1) as u32
                })
            }));
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for v in &vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(f64::from(v[axis]));
                max[axis] = max[axis].max(f64::from(v[axis]));
            }
        }
        Self {
            vertices,
            triangles: indexed,
            min,
            max,
        }
    }

    fn centre(&self) -> [f64; 3] {
        std::array::from_fn(|axis| (self.min[axis] + self.max[axis]) / 2.0)
    }

    fn size(&self) -> [f64; 3] {
        std::array::from_fn(|axis| self.max[axis] - self.min[axis])
    }
}

/// `%.9g` of an f32, as the export prints vertex coordinates and transforms.
fn g9(value: f32) -> String {
    g(f64::from(value), 9)
}

/// `%.{digits}g` (C printf) of a finite number; the export writes model_settings numbers at 17.
fn g(value: f64, digits: i32) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-5..digits).contains(&exponent) {
        return format!("{value:.*e}", (digits - 1) as usize);
    }
    let decimals = (digits - 1 - exponent).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// The object model with `mesh` (vertices relative to its centre) in place of the template's.
fn object_model(template: &str, mesh: &Mesh) -> Result<String, Error> {
    let start = template
        .find("<mesh>")
        .ok_or("template object model has no <mesh>")?
        + "<mesh>".len();
    let end = template
        .find("</mesh>")
        .ok_or("template object model has no </mesh>")?;
    let centre = mesh.centre();
    let mut body = String::with_capacity(mesh.vertices.len() * 64 + mesh.triangles.len() * 48);
    body.push_str("\n    <vertices>\n");
    for v in &mesh.vertices {
        let local: [f32; 3] = std::array::from_fn(|axis| v[axis] - centre[axis] as f32);
        body.push_str(&format!(
            "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
            g9(local[0]),
            g9(local[1]),
            g9(local[2])
        ));
    }
    body.push_str("    </vertices>\n    <triangles>\n");
    for t in &mesh.triangles {
        body.push_str(&format!(
            "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n",
            t[0], t[1], t[2]
        ));
    }
    body.push_str("    </triangles>\n   ");
    Ok(format!("{}{body}{}", &template[..start], &template[end..]))
}

/// Replaces the value of attribute `attr` inside every `<{tag} ...>` element.
fn set_attribute(xml: &str, tag: &str, attr: &str, value: &str) -> Result<String, Error> {
    edit_attribute(xml, tag, attr, value, true)
}

fn edit_attribute(xml:&str,tag:&str,attr:&str,value:&str,required:bool)->Result<String,Error>{
    let open = format!("<{tag} ");
    let key = format!(" {attr}=\"");
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    let mut found = false;
    while let Some(at) = rest.find(&open) {
        let element_end = at + rest[at..].find('>').ok_or("unterminated element")?;
        let Some(key_at) = rest[at..element_end].find(&key).map(|k| at + k + key.len()) else {
            out.push_str(&rest[..element_end]);
            rest = &rest[element_end..];
            continue;
        };
        let value_end = key_at + rest[key_at..].find('"').ok_or("unterminated attribute")?;
        out.push_str(&rest[..key_at]);
        out.push_str(value);
        rest = &rest[value_end..];
        found = true;
    }
    out.push_str(rest);
    if required && !found {
        return Err(format!("template has no <{tag} {attr}=…>").into());
    }
    Ok(out)
}

/// Replaces the `value` of every `<metadata key="{key}" value="…"/>`.
fn set_metadata(xml: &str, key: &str, value: &str) -> Result<String, Error> {
    let marker = format!("key=\"{key}\" value=\"");
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    let mut found = false;
    while let Some(at) = rest.find(&marker) {
        let start = at + marker.len();
        let end = start
            + rest[start..]
                .find('"')
                .ok_or("unterminated metadata value")?;
        out.push_str(&rest[..start]);
        out.push_str(value);
        rest = &rest[end..];
        found = true;
    }
    out.push_str(rest);
    if !found {
        return Err(format!("template has no metadata {key}").into());
    }
    Ok(out)
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn translation(m: [f64; 3]) -> String {
    format!(
        "1 0 0 {} 0 1 0 {} 0 0 1 {} 0 0 0 1",
        g(m[0], 17),
        g(m[1], 17),
        g(m[2], 17)
    )
}

/// The size (x, y, z) of an STL's bounding box.
pub fn stl_size(bytes: &[u8]) -> Result<[f64; 3], Error> {
    Ok(Mesh::from_triangles(&stl_triangles(bytes)?).size())
}

/// Writes `output`: `template` with the STL `stl` (file name `name`) in place of its object.
/// Place it with `orca_project::place_build_item` afterwards, like a slicer export.
pub fn project_from_template(
    template: &Path,
    stl: &[u8],
    name: &str,
    output: &Path,
) -> Result<(), Error> {
    let mesh = Mesh::from_triangles(&stl_triangles(stl)?);
    let centre = mesh.centre();
    let name = xml_escape(name);
    let faces = mesh.triangles.len().to_string();
    fs::copy(template, output)?;
    let mut objects = 0;
    rewrite_entries(output, |entry, bytes| {
        Ok(
            if entry.starts_with("3D/Objects/") && entry.ends_with(".model") {
                objects += 1;
                object_model(&String::from_utf8(bytes)?, &mesh)?.into_bytes()
            } else if entry == MODEL_ENTRY {
                let xml = String::from_utf8(bytes)?;
                let [x, y, z] = centre.map(|v| g(v, 9));
                let xml = set_attribute(
                    &xml,
                    "component",
                    "transform",
                    &format!("1 0 0 0 1 0 0 0 1 {x} {y} {z}"),
                )?;
                // `0.0 - min` keeps a model already on the bed at "0", not "-0".
                let lift = g(0.0 - mesh.min[2], 9);
                set_attribute(
                    &xml,
                    "item",
                    "transform",
                    &format!("1 0 0 0 1 0 0 0 1 0 0 {lift}"),
                )?
                .into_bytes()
            } else if entry == MODEL_SETTINGS_ENTRY {
                let mut xml = String::from_utf8(bytes)?;
                xml = set_metadata(&xml, "name", &name)?;
                xml = set_metadata(&xml, "source_file", &name)?;
                xml = set_metadata(&xml, "matrix", &translation(centre))?;
                for (axis, key) in ["source_offset_x", "source_offset_y", "source_offset_z"]
                    .iter()
                    .enumerate()
                {
                    xml = set_metadata(&xml, key, &g(centre[axis], 17))?;
                }
                // Bambu exports include both counters. Orca 2.4.2 omits both: they are
                // bookkeeping, not geometry; update them where present, don't invent them.
                xml = edit_attribute(&xml, "metadata", "face_count", &faces, false)?;
                edit_attribute(&xml, "mesh_stat", "face_count", &faces, false)?.into_bytes()
            } else {
                bytes
            },
        )
    })?;
    if objects != 1 {
        return Err(format!("template holds {objects} object models, expected 1").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g9_prints_like_the_export() {
        assert_eq!(g9(-5.018_55), "-5.01854992");
        assert_eq!(g9(3.7), "3.70000005");
        assert_eq!(g9(13.786_220_6), "13.7862206");
        assert_eq!(g9(0.0), "0");
        assert_eq!(g9(120.0), "120");
        assert_eq!(g(35.879_400_730_133_06, 17), "35.879400730133057");
        assert_eq!(g(-41.382_338_851_690_29, 9), "-41.3823389");
    }

    #[test]
    fn mesh_is_indexed_in_first_appearance_order() {
        let a = [0.0, 0.0, 0.0];
        let b = [2.0, 0.0, 0.0];
        let c = [0.0, 4.0, 1.0];
        let d = [2.0, 4.0, 1.0];
        let mesh = Mesh::from_triangles(&[[a, b, c], [b, d, c]]);
        assert_eq!(mesh.vertices, vec![a, b, c, d]);
        assert_eq!(mesh.triangles, vec![[0, 1, 2], [1, 3, 2]]);
        assert_eq!(mesh.centre(), [1.0, 2.0, 0.5]);
    }

    #[test]
    fn metadata_and_attributes_are_replaced_everywhere() {
        let xml = r#"<o><metadata key="name" value="cube.stl"/><metadata face_count="12"/><part><metadata key="name" value="cube.stl"/><mesh_stat face_count="12" edges_fixed="0"/></part></o>"#;
        let xml = set_metadata(xml, "name", "goat.stl").unwrap();
        let xml = set_attribute(&xml, "metadata", "face_count", "99").unwrap();
        let xml = set_attribute(&xml, "mesh_stat", "face_count", "99").unwrap();
        assert_eq!(
            xml,
            r#"<o><metadata key="name" value="goat.stl"/><metadata face_count="99"/><part><metadata key="name" value="goat.stl"/><mesh_stat face_count="99" edges_fixed="0"/></part></o>"#
        );
    }
}
