import { tr } from '@/i18n';
import { useCallback, useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { serverMode, standalone } from '@/api/http';
import { fetchCompute } from '@/api/services';
import type { PackPrecision } from '@/api/types';
import { cachedBenchmark, measureBenchmark } from '@/compute/benchmark';
import { type Capability, localCapability } from '@/compute/capability';
import { device, threadPlan, preference, THREAD_KEY } from '@/compute/threads';
import { placeEstimate } from '@/compute/estimate';

export type ComputePlace = 'local' | 'server';

/** Выбор пользователя запоминается (решение владельца); без выбора — рекомендация оценки. */
const PLACE_KEY = 'goat.computePlace';
/** Очередь и медиана меняются, пока форма открыта. */
const COMPUTE_REFRESH_MS = 15_000;

interface PlaceInput {
  /**
   * Модель выбрана и разобрана: проверка памяти и тест скорости ждут этого, чтобы не делить память
   * вкладки с разбором модели (в долго открытом Firefox воркер разбора падал без сообщения, а сцена
   * теряла WebGL, 2026-11-18; в приватном окне тот же файл читался).
   */
  ready: boolean;
  autoOrient: boolean;
  profileId: string | null;
  precision: PackPrecision;
  stl: boolean;
  needsSupportProbes: boolean;
  custom: boolean;
}

function storedPlace(): ComputePlace | null {
  const stored = localStorage.getItem(PLACE_KEY);
  return stored === 'local' || stored === 'server' ? stored : null;
}

/** Почему этот запуск нельзя посчитать в браузере; null — можно. */
function localBlocker(input: PlaceInput, capabilityReason: string | null): string | null {
  if (standalone && input.needsSupportProbes)
    return tr('Для Tree Hybrid нужна пробная нарезка. Выберите другой тип поддержек в слайсере и сохраните проект.');
  if (standalone && input.custom) return tr('Для расчёта в браузере выберите принтер из каталога.');
  if (input.needsSupportProbes) return tr('для измерения поддержек Tree Hybrid нужна пробная нарезка на сервере');
  if (capabilityReason) return capabilityReason;
  if (input.stl && !standalone) return tr('STL пока превращается в проект только на сервере');
  if (input.custom) return tr('свой стол пока считается только на сервере');
  return null;
}

/** «Где считать»: доступность компьютера, тест его скорости, живые данные сервера и оценка. */
export function useComputePlace(input: PlaceInput) {
  const [hardware] = useState(device);
  const [request, setRequest] = useState(preference);
  const plan = threadPlan(hardware, request, input.autoOrient, standalone);
  const { execution } = plan;
  function selectThreads(n: number | null) {
    setRequest(n);
    try {
      if (n === null) localStorage.removeItem(THREAD_KEY);
      else localStorage.setItem(THREAD_KEY, String(n));
    } catch {
      /* The choice remains valid in this tab. */
    }
  }
  const [measured, setMeasured] = useState<{ key: string; value: Capability } | null>(null);
  const key = execution.mode + ':' + execution.threads;
  const capability = measured?.key === key ? measured.value : null;
  const { mode, threads } = execution;
  useEffect(() => {
    if ((standalone || serverMode) && input.ready && !input.needsSupportProbes && !capability)
      setMeasured({ key, value: localCapability({ mode, threads }) });
  }, [input.ready, input.needsSupportProbes, capability, key, mode, threads]);
  const blocker = localBlocker(input, capability && !capability.ok ? capability.reason : null);
  const checking = (standalone || serverMode) && !input.needsSupportProbes && capability === null;
  const [remeasure, setRemeasure] = useState(0);
  const benchmark = useQuery({
    queryKey: ['local-benchmark', threads, remeasure],
    enabled: !standalone && capability?.ok === true && input.ready && blocker === null,
    queryFn: ({ signal }) => (remeasure === 0 ? cachedBenchmark(threads) : null) ?? measureBenchmark(signal, threads),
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
  const [chosen, setChosen] = useState<ComputePlace | null>(standalone ? null : storedPlace);
  const choose = useCallback((next: ComputePlace) => {
    if (standalone) return;
    localStorage.setItem(PLACE_KEY, next);
    setChosen(next);
  }, []);
  const localReady = blocker === null && (standalone ? input.ready && capability?.ok === true : localSeconds !== null);
  const place: ComputePlace = standalone ? 'local' : !localReady ? 'server' : (chosen ?? estimate.recommended);

  return {
    /** Only the local native API has no choice of compute location. */
    shown: standalone || serverMode,
    plan,
    hardware,
    request,
    selectThreads,
    localReady,
    place,
    choose,
    blocker,
    measuring: blocker === null && (benchmark.isFetching || (checking && input.ready)),
    /** Модель ещё не выбрана или разбирается: о компьютере пока сказать нечего. */
    waiting: !input.ready,
    measureFailed: !standalone && benchmark.isError,
    benchmark: benchmark.data ?? null,
    server: server.data ?? null,
    estimate,
    remeasure: () => setRemeasure((n) => n + 1),
  };
}

export type ComputePlaceState = ReturnType<typeof useComputePlace>;
