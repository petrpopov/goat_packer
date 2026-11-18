import { useCallback, useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { serverMode } from '@/api/http';
import { fetchCompute } from '@/api/services';
import type { PackPrecision } from '@/api/types';
import { cachedBenchmark, measureBenchmark } from '@/compute/benchmark';
import { localCapability } from '@/compute/capability';
import { placeEstimate } from '@/compute/estimate';

export type ComputePlace = 'local' | 'server';

/** Выбор пользователя запоминается (решение владельца); без выбора — рекомендация оценки. */
const PLACE_KEY = 'goat.computePlace';
/** Очередь и медиана меняются, пока форма открыта. */
const COMPUTE_REFRESH_MS = 15_000;

interface PlaceInput {
  profileId: string | null;
  precision: PackPrecision;
  windowOn: boolean;
  stl: boolean;
  custom: boolean;
}

function storedPlace(): ComputePlace | null {
  const stored = localStorage.getItem(PLACE_KEY);
  return stored === 'local' || stored === 'server' ? stored : null;
}

/** Почему этот запуск нельзя посчитать в браузере; null — можно. */
function localBlocker(input: PlaceInput, capabilityReason: string | null): string | null {
  if (capabilityReason) return capabilityReason;
  if (input.windowOn) return 'с окном печати время меряется нарезкой, слайсер есть только на сервере';
  if (input.stl) return 'STL пока превращается в проект только на сервере';
  if (input.custom) return 'свой стол пока считается только на сервере';
  return null;
}

/** «Где считать»: доступность компьютера, тест его скорости, живые данные сервера и оценка. */
export function useComputePlace(input: PlaceInput) {
  const capability = useMemo(() => (serverMode ? localCapability() : null), []);
  const blocker = localBlocker(input, capability && !capability.ok ? capability.reason : null);
  const [remeasure, setRemeasure] = useState(0);
  const benchmark = useQuery({
    queryKey: ['local-benchmark', remeasure],
    enabled: capability?.ok === true,
    queryFn: ({ signal }) => (remeasure === 0 ? cachedBenchmark() : null) ?? measureBenchmark(signal),
    staleTime: Infinity,
    retry: false,
  });
  const server = useQuery({
    queryKey: ['compute', input.profileId, input.precision],
    // Пока принтер не определён (id пустой), серверной оценки нет.
    enabled: serverMode && Boolean(input.profileId),
    queryFn: ({ signal }) => fetchCompute(input.profileId!, input.precision, signal),
    refetchInterval: COMPUTE_REFRESH_MS,
  });
  const localSeconds = blocker === null ? (benchmark.data?.seconds ?? null) : null;
  const estimate = placeEstimate(server.data ?? null, localSeconds, input.precision);
  const [chosen, setChosen] = useState<ComputePlace | null>(storedPlace);
  const choose = useCallback((next: ComputePlace) => {
    localStorage.setItem(PLACE_KEY, next);
    setChosen(next);
  }, []);
  const localReady = blocker === null && localSeconds !== null;
  const place: ComputePlace = !localReady ? 'server' : (chosen ?? estimate.recommended);

  return {
    /** Блок показывается только на сервере: в локальном режиме «сервер» и есть этот компьютер. */
    shown: serverMode,
    place,
    choose,
    blocker,
    measuring: blocker === null && benchmark.isFetching,
    measureFailed: benchmark.isError,
    benchmark: benchmark.data ?? null,
    server: server.data ?? null,
    estimate,
    remeasure: () => setRemeasure((n) => n + 1),
  };
}

export type ComputePlaceState = ReturnType<typeof useComputePlace>;
