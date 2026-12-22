import { tr } from '@/i18n';
/**
 * Калибровочный тест этого компьютера: `colored_3mf_packer --benchmark` в браузере (тот же тест
 * сервер гоняет нативно на старте исполнителя). Результат хранится в localStorage на сборку и
 * число потоков; «Перемерить» запускает заново.
 */
import { localThreads, runPacker } from './packer';

const STORAGE_KEY = 'goat.benchmark.v1';

export interface LocalBenchmark {
  seconds: number;
  threads: number;
  build: string;
  measuredAt: string;
}

function buildId(): string {
  return `${__GOAT_BUILD__.version}+${__GOAT_BUILD__.commit}`;
}

export function cachedBenchmark(threads = localThreads()): LocalBenchmark | null {
  try {
    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null') as LocalBenchmark | null;
    return stored && stored.build === buildId() && stored.threads === threads ? stored : null;
  } catch {
    return null;
  }
}

/** Секунды теста из строки `{"event":"benchmark","seconds":…}` вывода пакера. */
export function benchmarkSeconds(stdout: string): number | null {
  for (const line of stdout.split('\n')) {
    try {
      const event = JSON.parse(line) as { event?: string; seconds?: number };
      if (event.event === 'benchmark' && typeof event.seconds === 'number' && event.seconds > 0) return event.seconds;
    } catch {
      // не JSON — обычная строка вывода
    }
  }
  return null;
}

export async function measureBenchmark(signal?: AbortSignal, threads = localThreads()): Promise<LocalBenchmark> {
  let stdout = '';
  const result = await runPacker({
    args: ['colored_3mf_packer', '--benchmark'],
    execution: { mode: threads === 1 ? 'single' : 'shared', threads },
    files: {},
    dirs: [],
    collect: [],
    onOutput: (fd, text) => {
      if (fd === 1) stdout += text;
    },
    signal,
  });
  const seconds = benchmarkSeconds(stdout);
  if (result.code !== 0 || seconds === null) throw new Error(tr('Тест скорости в браузере не удался'));
  const measured: LocalBenchmark = {
    seconds,
    threads,
    build: buildId(),
    measuredAt: new Date().toISOString(),
  };
  localStorage.setItem(STORAGE_KEY, JSON.stringify(measured));
  return measured;
}
