import { strToU8, zipSync } from 'fflate';
import type { PrinterProfile } from '@/api/types';

// An original single-object shell. It contains no vendor preset, machine G-code
// or placeholder mesh to print. The native STL importer fills it inside WASI.
const ns =
  'requiredextensions="p" xmlns:BambuStudio="http://schemas.bambulab.com/package/2021" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"';
const identity = '1 0 0 0 1 0 0 0 1 0 0 0';
const rels = (target: string) =>
  '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="' +
  target +
  '" Id="model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>';
const rectangle = ([x, y, x1, y1]: number[]) => [x + 'x' + y, x1 + 'x' + y, x1 + 'x' + y1, x + 'x' + y1];

interface CatalogMachine {
  orca_machine?: string;
  printable_height?: number;
  printable_polygon?: [number, number][];
}
export function stlSettings(profile: PrinterProfile, source: CatalogMachine = {}) {
  const u1 = profile.id === 'snapmaker_u1';
  const heads = u1 ? 4 : 1;
  const machine =
    source.orca_machine ?? profile.name + (profile.id === 'snapmaker_u1' ? ' (0.4 nozzle)' : ' 0.4 nozzle');
  const standard: Record<string, string> = {
    snapmaker_u1: '0.20 Standard @Snapmaker U1 (0.4 nozzle)',
    bambu_p1s: '0.20mm Standard @BBL X1C',
    bambu_a2l: '0.20mm Standard @BBL A2L',
  };
  const height: Record<string, string> = { snapmaker_u1: '270.05', bambu_p1s: '250', bambu_a2l: '325' };
  const settings = {
    printable_height: source.printable_height ? String(source.printable_height) : height[profile.id],
    printer_technology: 'FFF',
    filament_diameter: ['1.75'],
    filament_diameter_map: ['0.4'],
    physical_extruder_map: ['0'],
    filament_is_mixed: ['0'],
    filament_extruder_compatibility: ['0'],
    filament_extruder_variant: ['Direct Drive Standard'],
    filament_map_mode: 'Auto For Flush',
    extruder_colour: Array(heads).fill('#FF9240'),
    extruder_type: ['Direct Drive'],
    default_filament_profile: ['Generic PLA'],
    default_print_profile: standard[profile.id],
    extruder_offset: Array(heads).fill(profile.id === 'bambu_p1s' ? '0x2' : '0x0'),
    name: 'project_settings',
    from: 'project',
    version: profile.slicerKind === 'bambu' ? '02.09.01.70' : '2.4.0',
    printer_settings_id: machine,
    printer_variant: '0.4',
    print_settings_id: standard[profile.id] ?? '0.20mm Standard',
    filament_settings_id: ['Generic PLA'],
    filament_ids: ['GFL99'],
    filament_vendor: ['Generic'],
    filament_map: ['1'],
    different_settings_to_system: ['', '', ''],
    inherits_group: ['', '', ''],
    wipe_tower_x: ['0'],
    wipe_tower_y: ['0'],
    printer_model: profile.name,
    printable_area: source.printable_polygon?.map(([x, y]) => x + 'x' + y) ?? rectangle(profile.printableArea),
    bed_exclude_area: profile.exclusionRectangles.flatMap(rectangle),
    enable_support: '0',
    enable_prime_tower: '0',
    filament_colour: ['#FF9240'],
    filament_type: ['PLA'],
    filament_density: ['1.24'],
    nozzle_diameter: Array(heads).fill('0.4'),
    initial_layer_print_height: '0.2',
    layer_height: '0.2',
    line_width: '0.42',
    initial_layer_line_width: '0.5',
    sparse_infill_density: '15%',
    brim_type: 'no_brim',
    skirt_loops: '0',
  };
  return settings;
}
export function stlTemplate(profile: PrinterProfile, source?: CatalogMachine) {
  const settings = stlSettings(profile, source);
  return zipSync(
    {
      '[Content_Types].xml': strToU8(
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>'
      ),
      '_rels/.rels': strToU8(rels('/3D/3dmodel.model')),
      '3D/_rels/3dmodel.model.rels': strToU8(rels('/3D/Objects/part.model')),
      '3D/Objects/part.model': strToU8(
        `<model unit="millimeter" ${ns}><metadata name="BambuStudio:3mfVersion">1</metadata><resources><object id="1" p:UUID="00010000-81cb-4c03-9d28-80fed5dfa1dc" type="model"><mesh></mesh></object></resources><build/></model>`
      ),
      '3D/3dmodel.model': strToU8(`<model unit="millimeter" xml:lang="en-US" ${ns}>
<metadata name="Application">OrcaSlicer-2.4.2</metadata><metadata name="BambuStudio:3mfVersion">1</metadata><metadata name="Description">Generated from STL by Goat Packer</metadata>
<resources><object id="2" type="model"><components><component objectid="1" p:path="/3D/Objects/part.model" transform="${identity}"/></components></object></resources>
<build p:UUID="4485e7db-4113-4f90-bd66-63ad76591516"><item objectid="2" transform="${identity}" printable="1"/></build></model>`),
      'Metadata/model_settings.config':
        strToU8(`<config><object id="2"><metadata key="name" value="model.stl"/><metadata key="extruder" value="1"/>
<part id="1" subtype="normal_part"><metadata key="name" value="model.stl"/><metadata key="source_file" value="model.stl"/>
<metadata key="matrix" value=""/><metadata key="source_offset_x" value="0"/><metadata key="source_offset_y" value="0"/><metadata key="source_offset_z" value="0"/></part></object>
<plate><metadata key="plater_id" value="1"/><metadata key="plater_name" value="Plate 1"/><metadata key="locked" value="false"/><metadata key="thumbnail_file" value="Metadata/plate_1.png"/><model_instance><metadata key="object_id" value="2"/><metadata key="instance_id" value="0"/><metadata key="identify_id" value="1"/></model_instance></plate>
<assemble><assemble_item object_id="2" instance_id="0" transform="${identity}" offset="0 0 0"/></assemble></config>`),
      'Metadata/project_settings.config': strToU8(JSON.stringify(settings)),
    },
    { mtime: new Date(2026, 0, 1) }
  );
}
