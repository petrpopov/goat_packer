import { expect, test } from 'bun:test';
import { computeAsset } from '../src/compute/asset';

test('a newly deployed coordinator cannot reuse the previous cached engine or catalog', () => {
  for (const path of ['/free/single.wasm', '/wasm/packer.wasm', '/free/schedule.wasm', '/free/catalog.json']) {
    expect(computeAsset(path, 'abc')).toBe(path + '?v=abc');
    expect(computeAsset(path, 'abc')).not.toBe(computeAsset(path, 'def'));
    expect(computeAsset(path, '')).toBe(path);
  }
});
