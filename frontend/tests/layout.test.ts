import { describe, expect, test } from 'bun:test';
import type { PackLayout } from '../src/api/types';
import { footprintPlacement, sceneLayout } from '../src/scene/layout';

const layout: PackLayout = {
  source: 'repack', objects: 2, bed: [0, 0, 256, 256], keepouts: [[0, 0, 22, 32]], tower: [214, 214, 246, 246],
  footprint: [[[-5, -5], [5, -5], [5, 5], [-5, -5]]], placements: [[20, 20, 0], [40, 20, 90]], epsilon_mm: 0,
};

describe('sceneLayout', () => {
  test('placements become scene placements in packer order (centre-out)', () => {
    expect(sceneLayout(layout).placements).toEqual([
      { x: 20, y: 20, angleDeg: 0 },
      { x: 40, y: 20, angleDeg: 90 },
    ]);
    expect(sceneLayout(layout).footprintLoops).toEqual(layout.footprint);
  });
  test('tower becomes a rect; missing layout gives an empty scene layout', () => {
    expect(sceneLayout(layout).tower).toEqual({ x0: 214, y0: 214, x1: 246, y1: 246 });
    expect(sceneLayout({ ...layout, tower: null }).tower).toBeNull();
    expect(sceneLayout({ ...layout, footprint: [] }).footprintLoops).toBeNull();
    expect(sceneLayout(null)).toEqual({ placements: [], footprintLoops: null, tower: null, bed: null });
    expect(sceneLayout(undefined)).toEqual({ placements: [], footprintLoops: null, tower: null, bed: null });
  });
  test('usable bed comes from the packer (user edge margin), not the profile', () => {
    expect(sceneLayout({ ...layout, bed: [10, 10, 246, 246] }).bed).toEqual({ x0: 10, y0: 10, x1: 246, y1: 246 });
    expect(sceneLayout({ ...layout, bed: [] }).bed).toBeNull();
  });
});

test('a saved class contour is unturned once, independently of copy order; new contours already are local', () => {
  const placements: PackLayout['placements'] = [[0, 0, 215], [12, 14, 35]];
  const angle = 35 * Math.PI / 180;
  const rotated: PackLayout = { ...layout, placements, footprint: [[[8*Math.cos(angle), 8*Math.sin(angle)]]] };
  const legacy = sceneLayout(rotated, 35);
  expect(legacy.footprintLoops![0][0][0]).toBeCloseTo(8);
  expect(legacy.footprintLoops![0][0][1]).toBeCloseTo(0);
  expect(legacy.placements.map(p => p.angleDeg)).toEqual([215, 35]);
  const current: PackLayout = { ...layout, placements, footprint_frame: 'object' };
  expect(sceneLayout(current, 35).footprintLoops).toEqual(layout.footprint);
});

test('footprintPlacement rotates center offset around Z and preserves Y-up orientation', () => {
  const p0 = footprintPlacement([4, -2], { x: 100, y: 50, angleDeg: 0 });
  expect(p0.x).toBeCloseTo(104);
  expect(p0.y).toBeCloseTo(48);
  expect(p0.angleRad).toBeCloseTo(0);

  const p90 = footprintPlacement([4, -2], { x: 100, y: 50, angleDeg: 90 });
  expect(p90.x).toBeCloseTo(102);
  expect(p90.y).toBeCloseTo(54);
  expect(p90.angleRad).toBeCloseTo(Math.PI / 2);

  const p180 = footprintPlacement([4, -2], { x: 100, y: 50, angleDeg: 180 });
  expect(p180.x).toBeCloseTo(96);
  expect(p180.y).toBeCloseTo(52);
});
