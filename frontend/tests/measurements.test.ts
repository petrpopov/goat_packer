import { expect, test } from 'bun:test';
import { localPackArgs, LOCAL_PATHS } from '../src/compute/packArgs';
import { parseMeasurements, isMeasurementKey } from '../src/compute/measurements';

const shape = [
  [
    { x: 0, y: 0 },
    { x: 1, y: 0 },
    { x: 0, y: 1 },
    { x: 0, y: 0 },
  ],
];
const example = {
  identity: 'ac'.repeat(32),
  version: 1,
  classes: [0, 180].map((rotation_deg) => ({
    rotation_deg,
    producer: 'BambuStudio 02.09.02.65',
    runs: 3,
    saturated: true,
    base: shape,
    above_base: [shape],
    landing: shape,
    interface: [[]],
    growth_mm2: [1, 0, 0],
  })),
};

test('a calibration is indexed by the source identity, never an uploaded path', () => {
  const name = 'hybrid-' + example.identity + '.json';
  const single = parseMeasurements(JSON.stringify(example));
  expect(Object.keys(single)).toEqual([name]);
  expect(isMeasurementKey(name)).toBe(true);
  expect(isMeasurementKey('/cache/' + name)).toBe(false);
  expect(JSON.parse(new TextDecoder().decode(single[name]))).toEqual(example);
  const two = [example, { ...example, identity: 'bb'.repeat(32) }];
  expect(Object.keys(parseMeasurements(JSON.stringify(two)))).toHaveLength(2);
  for (const bad of [
    [],
    [example, example],
    null,
    { ...example, identity: '../job/input' },
    { ...example, classes: [] },
    { ...example, version: 0 },
    { ...example, classes: [{}] },
  ]) {
    expect(() => parseMeasurements(JSON.stringify(bad))).toThrow();
  }
});

test('only a 3MF job with an installed library asks the offline CLI to read measurements', () => {
  const form = new FormData();
  expect(localPackArgs(form, false, true)).toContain('--probe-library');
  expect(localPackArgs(form, false, true).slice(-2)).toEqual(['--probe-library', LOCAL_PATHS.cacheDir]);
  expect(localPackArgs(form, false)).not.toContain('--probe-library');
  expect(localPackArgs(form, true, true)).not.toContain('--probe-library');
});

test('Orca observations retain the actual slicer label; other generators are not accepted', () => {
  const withProducer = (producer: string) =>
    JSON.stringify({
      ...example,
      classes: example.classes.map((c) => ({ ...c, producer })),
    });
  expect(Object.keys(parseMeasurements(withProducer('OrcaSlicer 2.5.1')))).toHaveLength(1);
  expect(() => parseMeasurements(withProducer('OrcaSlicer 2.5.1-dev'))).toThrow();
});

test('reject incomplete measurements before replacing a working local library', () => {
  const c = example.classes[0];
  for (const damaged of [
    { ...c, base: [[]] },
    { ...c, growth_mm2: [] },
    { ...c, rotation_deg: 180 },
    { ...c, producer: 'OrcaSlicer 2.5.1' },
    { ...c, above_base: [[]] },
    { ...c, interface: [[], []] },
    { ...c, saturated: false },
    { ...c, growth_mm2: [1, 0, 1] },
    { ...c, tower: [{ layer: 1 }] },
    { ...c, seconds: -1 },
  ]) {
    expect(() => parseMeasurements(JSON.stringify({ ...example, classes: [damaged, example.classes[1]] }))).toThrow();
  }
});

test('a complete unsaturated series is valid at the run limit; tower layers must be ordered', () => {
  const first = { layer: 1, z_bottom: 0, z: 0.2, extent: { min_x: 1, min_y: 1, max_x: 3, max_y: 3 } };
  const second = { ...first, layer: 2, z_bottom: 0.2, z: 0.4 };
  const parse = (tower: unknown) =>
    parseMeasurements(
      JSON.stringify({
        ...example,
        classes: [{ ...example.classes[0], saturated: false, runs: 8, growth_mm2: Array(8).fill(2), tower }],
      })
    );
  expect(Object.keys(parse([first, second]))).toHaveLength(1);
  expect(() => parse([first, first])).toThrow();
  expect(() => parse([{ ...first, z: 0 }])).toThrow();
  expect(() => parse([{ ...first, extent: { ...first.extent, min_y: 4 } }])).toThrow();
});
