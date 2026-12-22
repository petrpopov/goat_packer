// A flat, original goat charm. No customer files, slicer credentials or machine G-code.
import { Shape, Path, ExtrudeGeometry } from 'three';
import { unzipSync, zipSync, strToU8, strFromU8 } from 'fflate';
import { readFileSync, writeFileSync } from 'node:fs';

const outline = new Shape();
outline.moveTo(-26, 5);
outline.lineTo(-30, 11);
outline.quadraticCurveTo(-25, 12, -22, 7);
outline.bezierCurveTo(-14, 11, -7, 5, 3, 10);
outline.lineTo(9, 18);
outline.quadraticCurveTo(4, 17, 1, 21);
outline.lineTo(10, 21);
outline.quadraticCurveTo(5, 28, -3, 26);
outline.quadraticCurveTo(8, 33, 15, 22);
outline.lineTo(19, 21);
outline.lineTo(27, 15);
outline.lineTo(26, 12);
outline.lineTo(22, 11);
outline.lineTo(19, 6);
outline.lineTo(18, 12);
outline.lineTo(14, 13);
outline.lineTo(10, -5);
outline.lineTo(9, -18);
outline.lineTo(5, -18);
outline.lineTo(4, -6);
outline.quadraticCurveTo(-6, -11, -15, -6);
outline.lineTo(-20, -11);
outline.lineTo(-19, -18);
outline.lineTo(-23, -18);
outline.lineTo(-26, -10);
outline.lineTo(-23, -4);
outline.lineTo(-26, 5);
for (const [x, y, r] of [
  [17, 17.5, 1.15],
  [-18, 3, 2.1],
]) {
  const hole = new Path();
  hole.absarc(x, y, r, 0, Math.PI * 2, false);
  outline.holes.push(hole);
}
const pos = new ExtrudeGeometry(outline, { depth: 3, bevelEnabled: false, curveSegments: 12 }).getAttribute('position');
const vertices = new Map(),
  faces = [];
for (let i = 0; i < pos.count; i += 3) {
  const refs = [0, 1, 2].map((j) => {
    const v =
      '<vertex x="' +
      pos.getX(i + j).toFixed(4) +
      '" y="' +
      pos.getY(i + j).toFixed(4) +
      '" z="' +
      pos.getZ(i + j) +
      '"/>';
    if (!vertices.has(v)) vertices.set(v, vertices.size);
    return vertices.get(v);
  });
  if (new Set(refs).size === 3)
    faces.push('<triangle v1="' + refs[0] + '" v2="' + refs[1] + '" v3="' + refs[2] + '"/>');
}
const files = unzipSync(readFileSync('../tests/fixtures/snap.3mf'));
function change(name, edit) {
  files[name] = strToU8(edit(strFromU8(files[name])));
}
change('3D/Objects/mesh.model', (s) =>
  s.replace(
    /<vertices>[\s\S]*<\/triangles>/,
    '<vertices>' + [...vertices.keys()].join('') + '</vertices><triangles>' + faces.join('') + '</triangles>'
  )
);
change('3D/3dmodel.model', (s) =>
  s
    .replace('10 20 -3.70000005', '0 0 -1.5')
    .replace('20 40 3.70000005', '135 135 1.5')
    .replace('BambuStudio-02.00.00.00', 'Snapmaker_Orca-2.4.0')
);
change('Metadata/model_settings.config', (s) => s.replaceAll(/Fixture [12]/g, 'Goat Tag').replace('3.70000005', '1.5'));
files['Metadata/project_settings.config'] = strToU8(
  JSON.stringify({
    printer_model: 'Snapmaker U1',
    printable_area: ['0.5x1', '270.5x1', '270.5x271', '0.5x271'],
    bed_exclude_area: [],
    enable_support: '0',
    enable_prime_tower: '0',
    filament_colour: ['#FF9240'],
    filament_type: ['PLA'],
    nozzle_diameter: ['0.4'],
    layer_height: '0.2',
    initial_layer_print_height: '0.2',
    line_width: '0.42',
    initial_layer_line_width: '0.5',
    sparse_infill_density: '15%',
    filament_density: ['1.24'],
    brim_type: 'no_brim',
    skirt_loops: '0',
    wipe_tower_x: ['235'],
    wipe_tower_y: ['150'],
  })
);
writeFileSync('public/free/goat-tag.3mf', zipSync(files, { mtime: new Date(2026, 0, 1) }));
