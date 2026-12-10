use crate::{
    embedded_mesh::{ObjectMesh, PartKind},
    mesh_section::{SectionOptions, chain::chain_loops, object_section, plane::triangle_segment},
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default)]
pub(super) struct Section {
    pub area: f64,
    pub perimeter: f64,
    pub contours: usize,
}
impl Section {
    fn add(&mut self, ring: impl Iterator<Item = [f64; 2]>, width: f64) {
        let mut ring = ring;
        let Some(first) = ring.next() else { return };
        let mut last = first;
        let (mut length, mut area) = (0., 0.);
        for p in ring.chain(std::iter::once(first)) {
            area += last[0] * p[1] - p[0] * last[1];
            length += (last[0] - p[0]).hypot(last[1] - p[1]);
            last = p;
        }
        self.area += area / 2.;
        self.perimeter += length;
        self.contours += usize::from(area.abs() >= width * width / 2.);
    }
}
/// Sweep crossing facets once instead of intersecting every face on every plane. Chaining
/// the live segments distinguishes islands (and holes) that require separate tool moves;
/// subdivision of a flat facet does not change the estimate. Peak storage is one section.
pub(super) fn measure_sections(mesh: &ObjectMesh, planes: &[f64], width: f64) -> Vec<Section> {
    let mut solids = mesh
        .parts
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Normal | PartKind::Negative));
    if let Some(part) = solids.next()
        && part.kind == PartKind::Normal
        && solids.next().is_none()
    {
        let mut starts = vec![Vec::new(); planes.len() + 1];
        let mut ends = starts.clone();
        for (i, t) in part.triangles.iter().enumerate() {
            if i % 1024 == 0 {
                crate::execution::checkpoint();
            }
            let z = t.map(|ix| part.vertices[ix as usize][2]);
            let a = planes.partition_point(|p| *p <= z[0].min(z[1]).min(z[2]));
            let b = planes.partition_point(|p| *p <= z[0].max(z[1]).max(z[2]));
            if a < b {
                starts[a].push(i);
                ends[b].push(i);
            }
        }
        let mut live = BTreeSet::new();
        return planes
            .iter()
            .enumerate()
            .map(|(i, &z)| {
                crate::execution::checkpoint();
                for t in &ends[i] {
                    live.remove(t);
                }
                live.extend(starts[i].iter().copied());
                let lines = live
                    .iter()
                    .filter_map(|&t| triangle_segment(part, &part.triangles[t], z))
                    .collect::<Vec<_>>();
                let mut stats = Section::default();
                for ring in chain_loops(&lines) {
                    stats.add(ring.into_iter(), width);
                }
                stats.area = stats.area.abs();
                stats
            })
            .collect();
    }
    planes
        .iter()
        .map(|&z| {
            crate::execution::checkpoint();
            let mut stats = Section::default();
            for ring in object_section(mesh, z, &SectionOptions::EXACT) {
                stats.add(ring.into_iter().map(|p| [p.x, p.y]), width);
            }
            stats.area = stats.area.abs();
            stats
        })
        .collect()
}
