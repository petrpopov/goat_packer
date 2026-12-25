// Generates two public, IP-safe Snapmaker U1 demo 3MF files:
// 1. public/free/goat-demo-supports.3mf — heavily decimated, unpainted low-poly 3D goat with tree supports
// 2. public/free/schedule-sample.3mf    — pre-packed multi-copy plate from goat-tag.3mf for /schedule
import { stlSettings } from './src/compute/stlTemplate';
import { mount, collectFiles, dispatch } from './src/compute/wasi/filesystem';
import { runMain } from './src/compute/wasi/program';
import { LOCAL_PATHS as paths, localPackArgs } from './src/compute/packArgs';
import { unzipSync, zipSync, strToU8, strFromU8 } from 'fflate';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const DEFAULT_SOURCE_3MF =
  '/Volumes/T7/projects/fancyforia/goat_mini — Зефирка/3D/U1/PETG/PETG_single.3mf';
const BLENDER_BIN =
  process.env.BLENDER_BIN ?? '/Applications/Blender.app/Contents/MacOS/Blender';

const source3mf = process.argv[2] ?? DEFAULT_SOURCE_3MF;
const tmp = mkdtempSync(join(tmpdir(), 'goat-sample-supports-'));

try {
  const outJson = join(tmp, 'decimated.json');
  const pyScript = join(tmp, 'decimate.py');

  // Extract raw meshes from the production 3MF, apply component offsets,
  // strip all paint/color/metadata, and decimate in Blender to ~1,400 tris.
  writeFileSync(
    pyScript,
    `import bpy, bmesh, json, math, sys, zipfile, xml.etree.ElementTree as ET

src_path, out_path = sys.argv[-2], sys.argv[-1]
bpy.ops.wm.read_factory_settings(use_empty=True)

with zipfile.ZipFile(src_path) as z:
    model_root = ET.fromstring(z.read('3D/3dmodel.model'))
    ns = {
        'm': 'http://schemas.microsoft.com/3dmanufacturing/core/2015/02',
        'p': 'http://schemas.microsoft.com/3dmanufacturing/production/2015/06',
    }
    comp_info = {}
    for comp in model_root.findall('.//m:component', ns):
        oid = comp.attrib['objectid']
        path = comp.attrib.get('{http://schemas.microsoft.com/3dmanufacturing/production/2015/06}path', '').lstrip('/')
        vals = [float(x) for x in comp.attrib.get('transform', '1 0 0 0 1 0 0 0 1 0 0 0').split()]
        comp_info[oid] = (path, (vals[9], vals[10], vals[11]))

    meshes_by_path = {}
    for path, _ in comp_info.values():
        if path not in meshes_by_path:
            meshes_by_path[path] = ET.fromstring(z.read(path))

targets = {'1': 1300, '2': 120}
all_verts = []
all_faces = []
overhang_count = 0
non_manifold_total = 0

# First pass: compute global bounding box after component offsets so we can center X/Y and sit Z=0
raw_objs = []
min_x = min_y = min_z = float('inf')
max_x = max_y = max_z = float('-inf')

for oid, (path, (dx, dy, dz)) in sorted(comp_info.items()):
    obj_el = meshes_by_path[path].find(f".//m:object[@id='{oid}']", ns)
    verts = []
    for v in obj_el.findall('.//m:vertex', ns):
        x = float(v.attrib['x']) + dx
        y = float(v.attrib['y']) + dy
        z = float(v.attrib['z']) + dz
        min_x, max_x = min(min_x, x), max(max_x, x)
        min_y, max_y = min(min_y, y), max(max_y, y)
        min_z, max_z = min(min_z, z), max(max_z, z)
        verts.append((x, y, z))
    faces = [(int(t.attrib['v1']), int(t.attrib['v2']), int(t.attrib['v3']))
             for t in obj_el.findall('.//m:triangle', ns)]
    raw_objs.append((oid, verts, faces))

cx = (min_x + max_x) * 0.5
cy = (min_y + max_y) * 0.5

for oid, verts, faces in raw_objs:
    shifted = [(x - cx, y - cy, z - min_z) for (x, y, z) in verts]
    mesh = bpy.data.meshes.new(f'part_{oid}')
    mesh.from_pydata(shifted, [], faces)
    mesh.update()
    ob = bpy.data.objects.new(f'part_{oid}', mesh)
    bpy.context.collection.objects.link(ob)

    bpy.context.view_layer.objects.active = ob
    mod = ob.modifiers.new('Decimate', 'DECIMATE')
    mod.decimate_type = 'COLLAPSE'
    mod.ratio = targets.get(oid, 1200) / max(1, len(ob.data.polygons))
    bpy.ops.object.modifier_apply(modifier='Decimate')

    bm = bmesh.new()
    bm.from_mesh(ob.data)
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    bm.verts.ensure_lookup_table()
    bm.faces.ensure_lookup_table()

    non_manifold_total += sum(1 for e in bm.edges if not e.is_manifold)
    overhang_count += sum(1 for f in bm.faces if f.normal.z < -math.cos(math.radians(30)))

    v_offset = len(all_verts)
    for v in bm.verts:
        all_verts.append([round(v.co.x, 4), round(v.co.y, 4), round(v.co.z, 4)])
    for f in bm.faces:
        all_faces.append([v.index + v_offset for v in f.verts])
    bm.free()

# Re-seat Z_min >= 0 after decimation
z_min_after = min(v[2] for v in all_verts)
if z_min_after < 0:
    for v in all_verts:
        v[2] = round(v[2] - z_min_after, 4)

with open(out_path, 'w') as fp:
    json.dump({
        'vertices': all_verts,
        'faces': all_faces,
        'non_manifold_edges': non_manifold_total,
        'overhang_tris': overhang_count,
    }, fp)
`
  );

  execFileSync(
    BLENDER_BIN,
    ['--background', '--python', pyScript, '--', source3mf, outJson],
    { stdio: 'pipe' }
  );

  const decimated = JSON.parse(readFileSync(outJson, 'utf8'));
  const triCount = decimated.faces.length;
  assert.equal(decimated.non_manifold_edges, 0, 'Decimated mesh must be manifold');
  assert.ok(triCount >= 800 && triCount <= 2000, `Expected 800..2000 tris, got ${triCount}`);
  assert.ok(decimated.overhang_tris > 20, `Expected overhangs, got ${decimated.overhang_tris}`);

  const vertsXml = decimated.vertices
    .map(([x, y, z]) => `<vertex x="${x}" y="${y}" z="${z}"/>`)
    .join('');
  const facesXml = decimated.faces
    .map(([v1, v2, v3]) => `<triangle v1="${v1}" v2="${v2}" v3="${v3}"/>`)
    .join('');

  const files = unzipSync(readFileSync('../tests/fixtures/snap.3mf'));
  const change = (name, edit) => {
    files[name] = strToU8(edit(strFromU8(files[name])));
  };
  change('3D/Objects/mesh.model', (s) =>
    s.replace(
      /<vertices>[\s\S]*<\/triangles>/,
      `<vertices>${vertsXml}</vertices><triangles>${facesXml}</triangles>`
    )
  );
  change('3D/3dmodel.model', (s) =>
    s
      .replace('10 20 -3.70000005', '0 0 0')
      .replace('20 40 3.70000005', '135 135 0')
      .replace('BambuStudio-02.00.00.00', 'Snapmaker_Orca-2.4.0')
  );
  change('Metadata/model_settings.config', (s) =>
    s.replaceAll(/Fixture [12]/g, 'Goat Demo (Low-Poly)').replace('3.70000005', '0')
  );

  const catalog = JSON.parse(readFileSync('public/free/catalog.json', 'utf8'));
  const u1 = catalog.profiles.find((p) => p.id === 'snapmaker_u1');
  const supportSettings = {
    ...stlSettings(u1, catalog.packer.snapmaker_u1),
    enable_support: '1',
    support_type: 'tree(auto)',
    support_style: 'organic',
    support_threshold_angle: '30',
    support_on_build_plate_only: '1',
    support_critical_regions_only: '1',
    support_remove_small_overhang: '1',
    support_top_z_distance: '0.28',
    support_bottom_z_distance: '0.28',
    support_object_xy_distance: '0.75',
    support_interface_top_layers: '2',
    support_interface_bottom_layers: '3',
    support_interface_spacing: '0.6',
    support_line_width: '0.42',
    tree_support_branch_angle: '45',
    tree_support_branch_angle_organic: '45',
    tree_support_branch_diameter: '2',
    tree_support_branch_diameter_angle: '2',
    tree_support_branch_diameter_organic: '2',
    tree_support_branch_distance: '5',
    tree_support_branch_distance_organic: '5',
    tree_support_tip_diameter: '0.8',
    tree_support_top_rate: '30%',
    tree_support_wall_count: '1',
    tree_support_angle_slow: '25',
  };
  files['Metadata/project_settings.config'] = strToU8(JSON.stringify(supportSettings));

  const outSupports = zipSync(files, { level: 9, mtime: new Date(2026, 0, 1) });
  assert.ok(outSupports.length < 250 * 1024, `3MF too large: ${outSupports.length} bytes`);
  writeFileSync('public/free/goat-demo-supports.3mf', outSupports);
  console.log(
    `goat-demo-supports.3mf: ${decimated.vertices.length} verts, ${triCount} tris, ${decimated.overhang_tris} overhangs, ${outSupports.length} bytes`
  );

  // Also generate schedule-sample.3mf by packing goat-tag.3mf via single.wasm
  const form = new FormData();
  form.set('clearance', '0.7');
  form.set('layout', 'dense');
  const job = {
    module: new WebAssembly.Module(new Uint8Array(readFileSync('public/free/single.wasm'))),
    memory: new WebAssembly.Memory({ initial: 1024, maximum: 65536 }),
    args: localPackArgs(form),
    env: { RAYON_NUM_THREADS: '1', GOAT_LOG_FORMAT: 'json' },
    poolSize: 0,
    dirs: [paths.workDir, paths.cacheDir],
    files: {
      [paths.input]: new Uint8Array(readFileSync('public/free/goat-tag.3mf')),
      [paths.profile]: new TextEncoder().encode(JSON.stringify(catalog.packer.snapmaker_u1)),
    },
    collect: [paths.output, paths.report],
  };
  let code, outFiles;
  globalThis.postMessage = (m) => {
    if (m.kind === 'output' && m.text.startsWith('error:')) process.stderr.write(m.text);
    if (m.kind === 'trap') throw Error(m.error);
    if (m.kind === 'done') code = m.code;
    if (m.kind === 'files') outFiles = m.files;
  };
  mount(job);
  runMain(job, dispatch);
  collectFiles(job);
  assert.equal(code, 0, 'single.wasm failed generating schedule-sample.3mf');
  writeFileSync('public/free/schedule-sample.3mf', outFiles[paths.output]);
  const schedReport = JSON.parse(strFromU8(outFiles[paths.report]));
  console.log(
    `schedule-sample.3mf: ${schedReport.object_count} copies, ${outFiles[paths.output].length} bytes`
  );
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
