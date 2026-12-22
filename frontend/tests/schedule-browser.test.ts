import { expect, test } from 'bun:test';
import { scheduleArgs, scheduleInfo } from '../src/compute/schedule';
import { parseRoute, routePath } from '../src/utils/routes';
import { pageFor } from '../src/privacy/consent';
import { localPackArgs } from '../src/compute/packArgs';

function form() {
  const data = new FormData();
  for (const [key, value] of Object.entries({
    dayStart: '10:00',
    nightStart: '23:00',
    horizonEnd: '34:00',
    prepMin: '8',
    turnaroundMin: '12',
  }))
    data.set(key, value);
  return data;
}

test('scheduler uses a private virtual input and never a pasted path or slicer', () => {
  const data = form();
  data.set('packJobId', 'local-never-send-this');
  data.set('amsCorrection', 'true');
  data.set('changeSeconds', '73.5');
  const args = scheduleArgs(data);
  expect(args[2]).toBe(
    'profile=/job/profile.json,source=/job/input.3mf,plates-3mf=/out/plates.3mf,prep-min=8,change-s=73.5'
  );
  expect(args).toContain('model');
  expect(args).toContain('--ams-correction');
  expect(args.join(' ')).not.toContain('local-never');
  data.set('changeSeconds', '8,source=/other');
  expect(() => scheduleArgs(data)).toThrow();
  data.delete('changeSeconds');
  expect(scheduleArgs(data)[2]).not.toContain('change-s=');
});

test('one project plate per distinct batch size; completion is next day', () => {
  const batch = {
    batch_size: 13,
    sequence: 1,
    start_seconds: 36000,
    end_seconds: 50400,
    slicer_seconds: 13800,
    preparation_seconds: 600,
    filament_grams: 17,
    cumulative_objects: 13,
    overnight: false,
  };
  const plan = {
    printer: 'U1',
    total_objects: 26,
    total_filament_grams: 34,
    completion_seconds: 97200,
    jobs: [
      batch,
      { ...batch, sequence: 2, start_seconds: 82800, end_seconds: 97200, cumulative_objects: 26, overnight: true },
    ],
  };
  const out = scheduleInfo(new TextEncoder().encode(JSON.stringify({ printers: [{ variable_batch_schedule: plan }] })));
  expect(out.plates).toEqual([{ label: '13 pcs @ 10:00', objectCount: 13 }]);
  expect(out.jobs[1].overnight).toBe(true);
  expect(out.jobs[1].endClock).toBe('D+1 03:00');
  expect(out.totalObjects).toBe(26);
});

test('schedule results have their own route and anonymous analytics path', () => {
  const path = '/schedule/local-abc123';
  expect(routePath(parseRoute(path))).toBe(path);
  expect(pageFor(parseRoute(path))).toBe('/schedule');
  expect(parseRoute('/schedule/some-file').name).toBe('notfound');
});

test('only STL gets the browser conversion flag and a coarser search grid', () => {
  const data = form();
  expect(localPackArgs(data)).not.toContain('--web-stl');
  expect(localPackArgs(data)).not.toContain('--resolution');
  const args = localPackArgs(data, true);
  expect(args[1]).toBe('--web-stl');
  expect(args[args.indexOf('--resolution') + 1]).toBe('0.5');
});
