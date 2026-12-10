import { describe, expect, test } from 'bun:test';
import type { JobStage } from '../src/api/types';
import {
  looksLikeJson,
  packProgress,
  remainingText,
  sceneClip,
  stageElapsed,
  stageItems,
  stageRows,
  stripStage,
  stageClockText,
} from '../src/utils/progress';
import { formatDuration, objectsText } from '../src/utils/format';

function stage(partial: Partial<JobStage>): JobStage {
  return {
    id: 'probe_slice',
    startedAtMs: 0,
    elapsedSeconds: 0,
    expectedSeconds: null,
    objects: null,
    attempt: 1,
    visited: [],
    detail: null,
    ...partial,
  };
}

describe('stage timing text', () => {
  test('durations', () => {
    expect(formatDuration(45.7)).toBe('46 с');
    // Ненулевая длительность меньше секунды — «1 с», не «0 с».
    expect(formatDuration(0.3)).toBe('1 с');
    expect(formatDuration(0)).toBe('0 с');
    expect(formatDuration(59.2)).toBe('1 мин 00 с');
    expect(formatDuration(125)).toBe('2 мин 05 с');
    expect(formatDuration(3780)).toBe('1 ч 03 мин');
  });

  test('remaining only with packer estimate', () => {
    expect(remainingText(10, null)).toBeNull();
    expect(remainingText(100, 317)).toBe('осталось ≈ 4 мин');
    expect(remainingText(300, 317)).toBe('осталось < 1 мин');
    // До полутора оценок — ещё норма, не тревога.
    expect(remainingText(400, 317)).toBe('осталось < 1 мин');
    expect(remainingText(500, 317)).toBe('дольше обычного');
    expect(stageClockText(125, null)).toBe('2 мин 05 с');
    expect(stageClockText(20, 200)).toBe('осталось ≈ 3 мин');
  });

  test('elapsed ticks locally from the moment of receipt', () => {
    const s = stage({ elapsedSeconds: 30 });
    expect(stageElapsed(s, 1_000, 3_500)).toBe(32.5);
    expect(stageElapsed(s, 5_000, 3_000)).toBe(30);
    expect(stageElapsed(s, undefined, 9_999)).toBe(30);
  });

  test('plural objects', () => {
    expect(objectsText(1)).toBe('1 объект');
    expect(objectsText(3)).toBe('3 объекта');
    expect(objectsText(11)).toBe('11 объектов');
    expect(objectsText(37)).toBe('37 объектов');
    expect(objectsText(22)).toBe('22 объекта');
  });

  test('json is never shown, scheduler lines are', () => {
    expect(looksLikeJson('{"event":"slicer_output","stream":"stdout","message":"x"}')).toBe(true);
    expect(looksLikeJson('[Test Wide Bed] slicing sample 1/5: batch 8/30')).toBe(false);
    expect(looksLikeJson(null)).toBe(false);
  });
});

describe('sceneClip', () => {
  test('probe and final slice raise the cut plane through the stage band', () => {
    expect(sceneClip('probe_slice', 8)).toBeCloseTo(0.5);
    expect(sceneClip('final_slice', 33)).toBeCloseTo(0);
    expect(sceneClip('final_slice', 78)).toBeCloseTo(1);
  });
  test('other stages show whole objects', () => {
    expect(sceneClip('packing', 20)).toBe(1);
    expect(sceneClip('writing', 97)).toBe(1);
  });
});

describe('stripStage', () => {
  test('first pass: step = visited, steps = visited + required ahead', () => {
    const s = stripStage(
      stage({ id: 'final_slice', visited: ['probe_slice', 'packing', 'sample_slice', 'assembling', 'final_slice'] })
    );
    expect(s).toEqual({ label: 'Нарезка стола', step: 5, steps: 6 });
  });
  test('re-slice after a repack is one more step with its own label', () => {
    const visited = ['probe_slice', 'packing', 'assembling', 'final_slice', 'gcode_check', 'repacking'];
    const s = stripStage(stage({ id: 'final_slice', visited, attempt: 2 }));
    expect(s).toEqual({ label: 'Повторная нарезка', step: 7, steps: 8 });
  });
  test('a job that starts at a later stage counts from it', () => {
    expect(stripStage(stage({ id: 'final_slice', visited: ['final_slice'] }))).toEqual({
      label: 'Нарезка стола',
      step: 1,
      steps: 2,
    });
  });
});

describe('stageItems', () => {
  test('done, current, then required pending; optional stages only once visited', () => {
    const items = stageItems(
      stage({ id: 'final_slice', visited: ['probe_slice', 'packing', 'assembling', 'final_slice'] })
    );
    expect(items.map((i) => [i.label, i.state])).toEqual([
      ['Пробная нарезка 1 объекта', 'done'],
      ['Раскладка', 'done'],
      ['Сборка проекта', 'done'],
      ['Нарезка стола', 'current'],
      ['Запись результата', 'pending'],
    ]);
  });
});

describe('stageRows', () => {
  const history = [
    { id: 'probe_slice', attempt: 1, startedAtMs: 0, endedAtMs: 41_000 },
    { id: 'packing', attempt: 1, startedAtMs: 41_000, endedAtMs: 50_000 },
    { id: 'assembling', attempt: 1, startedAtMs: 50_000, endedAtMs: null },
  ];

  test('finished job: every span timed, the open one closed by finishedAt', () => {
    const rows = stageRows(stage({ id: 'assembling', visited: ['probe_slice', 'packing', 'assembling'], history }), {
      running: false,
      failed: false,
      elapsedNow: 0,
      finishedAtMs: 52_000,
    });
    expect(rows.map((r) => [r.label, r.state, r.seconds])).toEqual([
      ['Пробная нарезка 1 объекта', 'done', 41],
      ['Раскладка', 'done', 9],
      ['Сборка проекта', 'done', 2],
    ]);
  });

  test('running job: current span counts live, required stages follow as pending', () => {
    const rows = stageRows(stage({ id: 'assembling', visited: ['probe_slice', 'packing', 'assembling'], history }), {
      running: true,
      failed: false,
      elapsedNow: 3,
      finishedAtMs: null,
    });
    expect(rows[2]).toMatchObject({ state: 'current', seconds: 3 });
    expect(rows.slice(3).map((r) => r.state)).toEqual(['pending', 'pending']);
  });

  test('failed job marks its last span; a repeat span gets the repeat label', () => {
    const repeat = [
      ...history.slice(0, 2),
      { id: 'final_slice', attempt: 1, startedAtMs: 50_000, endedAtMs: 60_000 },
      { id: 'final_slice', attempt: 2, startedAtMs: 60_000, endedAtMs: null },
    ];
    const rows = stageRows(
      stage({ id: 'final_slice', attempt: 2, visited: ['probe_slice', 'packing', 'final_slice'], history: repeat }),
      {
        running: false,
        failed: true,
        elapsedNow: 0,
        finishedAtMs: 65_000,
      }
    );
    expect(rows.at(-1)).toMatchObject({ label: 'Повторная нарезка', state: 'failed', seconds: 5 });
  });

  test('old jobs without history fall back to the plain list', () => {
    const rows = stageRows(stage({ id: 'packing', visited: ['probe_slice', 'packing'] }), {
      running: true,
      failed: false,
      elapsedNow: 1,
      finishedAtMs: null,
    });
    expect(rows.every((r) => r.seconds === null)).toBe(true);
  });
});

describe('stepped stages (probe runs, gap variants, grid levels)', () => {
  test('the strip carries the live sub-label; the plan decides how many stages remain', () => {
    const s = stripStage(
      stage({
        id: 'probe_slice',
        visited: ['probe_slice'],
        label: 'поворот 180° · прогон 3 (до 8)',
        planned: ['probe_slice', 'packing', 'assembling', 'writing'],
      })
    );
    // Задача без проверки нарезкой: итоговой нарезки в плане нет — «этап 1 из 4», не «из 5».
    expect(s).toEqual({ label: 'Пробная нарезка 1 объекта', step: 1, steps: 4, sublabel: 'поворот 180° · прогон 3 (до 8)' });
  });

  test('a verifying plan lists the plate slice and its check as pending', () => {
    const items = stageItems(
      stage({
        id: 'packing',
        visited: ['probe_slice', 'packing'],
        planned: ['probe_slice', 'packing', 'assembling', 'final_slice', 'gcode_check', 'writing'],
      })
    );
    expect(items.filter((i) => i.state === 'pending').map((i) => i.label)).toEqual([
      'Сборка проекта',
      'Нарезка стола',
      'Проверка поддержек по слоям',
      'Запись результата',
    ]);
  });

  test('Инфо: the running row shows the current step, a finished row its summary', () => {
    const history = [
      { id: 'probe_slice', attempt: 1, startedAtMs: 0, endedAtMs: 326_000, note: '0°: 8 прогонов · 180°: 3 прогона' },
      { id: 'packing', attempt: 1, startedAtMs: 326_000, endedAtMs: null, note: 'сетка 0,25 мм' },
    ];
    const rows = stageRows(
      stage({
        id: 'packing',
        visited: ['probe_slice', 'packing'],
        history,
        label: 'уточнение · сетка 0,2 мм',
        planned: ['probe_slice', 'packing', 'assembling', 'writing'],
      }),
      { running: true, failed: false, elapsedNow: 12, finishedAtMs: null }
    );
    expect(rows.map((r) => [r.label, r.state, r.note])).toEqual([
      ['Пробная нарезка 1 объекта', 'done', '0°: 8 прогонов · 180°: 3 прогона'],
      ['Раскладка', 'current', 'уточнение · сетка 0,2 мм'],
      ['Сборка проекта', 'pending', undefined],
      ['Запись результата', 'pending', undefined],
    ]);
  });

  test('old histories: consecutive probe and packing spans read as one row each', () => {
    const history = [
      { id: 'probe_slice', attempt: 1, startedAtMs: 0, endedAtMs: 240_000 },
      { id: 'probe_slice', attempt: 2, startedAtMs: 240_000, endedAtMs: 326_000 },
      { id: 'packing', attempt: 1, startedAtMs: 326_000, endedAtMs: 348_000 },
      { id: 'packing', attempt: 2, startedAtMs: 348_000, endedAtMs: 366_000 },
      { id: 'assembling', attempt: 1, startedAtMs: 366_000, endedAtMs: 370_000 },
      { id: 'writing', attempt: 1, startedAtMs: 370_000, endedAtMs: null },
    ];
    const rows = stageRows(
      stage({ id: 'writing', visited: ['probe_slice', 'packing', 'assembling', 'writing'], history }),
      { running: false, failed: false, elapsedNow: 0, finishedAtMs: 371_000 }
    );
    expect(rows.map((r) => [r.label, r.seconds])).toEqual([
      ['Пробная нарезка 1 объекта', 326],
      ['Раскладка', 40],
      ['Сборка проекта', 4],
      ['Запись результата', 1],
    ]);
  });
});

test('native schedule has exactly two steps and never promises a slice', () => {
  const planned = ['estimating', 'scheduling'];
  const start = stripStage(stage({ id: 'estimating', visited: ['estimating'], planned }));
  const end = stripStage(stage({ id: 'scheduling', visited: planned, planned }));
  expect([start.step, start.steps, end.step, end.steps]).toEqual([1, 2, 2, 2]);
});


test('legacy auto-orient: the 29th turn does not inflate the list or restart its clock', () => {
  const history = Array.from({ length: 57 }, (_, i) => ({
    id: i % 2 === 0 ? 'modelling' : 'packing', attempt: 1 + Math.floor(i / 2),
    startedAtMs: i * 1000, endedAtMs: i === 56 ? null : (i + 1) * 1000,
  }));
  const raw = stage({ ...history[56], elapsedSeconds: 2, history, label: 'predicting supports (rotation 310°)...',
    planned: ['modelling', 'packing', 'assembling', 'writing'], visited: ['modelling', 'packing'],
  });
  const s = packProgress(raw, true);
  expect(stripStage(s)).toEqual({ label: 'Подбор угла', sublabel: 'поворот 310°', step: 1, steps: 3 });
  expect(stageRows(s, { running: true, failed: false, elapsedNow: s.elapsedSeconds, finishedAtMs: null })
    .map(r => [r.label, r.seconds])).toEqual([['Подбор угла', 58], ['Сборка проекта', null], ['Запись результата', null]]);
  expect(packProgress(raw, false)).toBe(raw);
});

test('new native orientation steps share the localized browser label, without grouping its explicit plan', () => {
  const raw = stage({ id: 'orientation', planned: ['geometry','orientation','packing','assembling','writing'],
    visited: ['geometry', 'orientation'], stepDetail: { step: 2, steps: 4, phase: 'screen', turn_deg: 35 } });
  expect(stripStage(packProgress(raw, true))).toEqual({ label: 'Подбор угла', sublabel: 'угол 35° · вариант 3 из 4', step: 2, steps: 5 });
});
