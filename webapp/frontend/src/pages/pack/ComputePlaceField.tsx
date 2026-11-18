import type { Range } from '@/compute/estimate';
import { formatDuration } from '@/utils/format';
import type { ComputePlace, ComputePlaceState } from './useComputePlace';

/** «40–55 с» или «1 мин 05 с – 1 мин 20 с». */
function rangeText({ from, to }: Range): string {
  return to < 60 ? `≈ ${Math.floor(from)}–${Math.ceil(to)} с` : `≈ ${formatDuration(from)} – ${formatDuration(to)}`;
}

function serverText(state: ComputePlaceState): string | null {
  if (state.server?.paused) return 'сервер на паузе — задачи сейчас не берёт';
  const { serverCompute, serverWait } = state.estimate;
  if (serverCompute === null) return null;
  const wait = serverWait && serverWait >= 1 ? ` + очередь ~${formatDuration(serverWait)}` : ', очереди нет';
  return `≈ ${formatDuration(serverCompute)}${wait}`;
}

interface OptionProps {
  place: ComputePlace;
  state: ComputePlaceState;
  title: string;
  estimate: string | null;
  note: string | null;
  disabledReason: string | null;
  disabled: boolean;
}

function Option({ place, state, title, estimate, note, disabledReason, disabled }: OptionProps) {
  const off = disabledReason !== null;
  const recommended =
    !off &&
    state.estimate.compared &&
    !state.estimate.close &&
    state.estimate.recommended === place &&
    state.blocker === null;
  return (
    <button
      type="button"
      role="radio"
      className="place-opt"
      aria-checked={!off && state.place === place}
      aria-disabled={off}
      disabled={disabled || off}
      onClick={() => state.choose(place)}
    >
      <span className="place-radio" aria-hidden="true" />
      <span className="place-body">
        <span className="place-title">
          {title}
          {recommended && <span className="place-rec">быстрее</span>}
        </span>
        {off ? (
          <span className="place-reason">Недоступно: {disabledReason}.</span>
        ) : (
          estimate && <span className="place-est">{estimate}</span>
        )}
        {!off && note && <span className="field-hint">{note}</span>}
      </span>
    </button>
  );
}

/** Где считать упаковку: этот компьютер (WASM) или сервер, с честными оценками (макет 2026-11-18). */
export default function ComputePlaceField({ state, disabled }: { state: ComputePlaceState; disabled: boolean }) {
  const local = state.estimate.local;
  return (
    <div className="field place" role="radiogroup" aria-label="Где считать">
      <span className="field-label">Где считать</span>
      <Option
        place="local"
        state={state}
        title="На этом компьютере"
        estimate={state.waiting ? 'оценка — после чтения модели' : local ? rangeText(local) : null}
        note={state.measuring ? null : 'Файл не уходит на сервер, очереди нет. Вкладку не закрывайте до конца расчёта.'}
        disabledReason={state.blocker ?? (state.measureFailed ? 'тест скорости в браузере не удался' : null)}
        disabled={disabled}
      />
      <Option
        place="server"
        state={state}
        title="На сервере"
        estimate={serverText(state)}
        note="Файл загружается на сервер. Вкладку можно закрыть: задача будет в «Моих задачах» и по ссылке."
        disabledReason={null}
        disabled={disabled}
      />
      {state.measuring && (
        <span className="place-measuring">
          <span className="spinner" aria-hidden="true" />
          Меряю скорость этого компьютера… (пара секунд, один раз)
        </span>
      )}
      {state.estimate.close && state.blocker === null && (
        <span className="field-hint">
          Примерно одинаково: разница меньше 20 %. По умолчанию сервер — вкладку можно закрыть.
        </span>
      )}
      {state.blocker === null && state.benchmark && (
        <details className="place-why">
          <summary>Откуда эти цифры</summary>
          <table>
            <thead>
              <tr>
                <th />
                <th>Этот компьютер</th>
                <th>Сервер</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>Потоков на расчёт</td>
                <td className="num">{state.benchmark.threads}</td>
                <td className="num">{state.server?.threadsPerJob ?? '—'}</td>
              </tr>
              <tr>
                <td>Тестовый расчёт</td>
                <td className="num">{state.benchmark.seconds.toFixed(1)} с</td>
                <td className="num">
                  {state.server?.benchmarkSeconds != null ? `${state.server.benchmarkSeconds.toFixed(1)} с` : '—'}
                </td>
              </tr>
              <tr>
                <td>Очередь сейчас</td>
                <td className="num">—</td>
                <td className="num">
                  {state.server
                    ? `${state.server.queue.waiting} в очереди, ${state.server.queue.running} считается`
                    : '—'}
                </td>
              </tr>
            </tbody>
          </table>
          <p>
            Число ядер не говорит о скорости: часть расчёта не параллелится, а в браузере тот же код в 1,4–1,7 раза
            медленнее, чем на сервере. Поэтому оба считают один и тот же короткий тест, и оценка берётся из него. Оценка
            приблизительная.{' '}
            <button type="button" className="link-btn" onClick={state.remeasure} disabled={state.measuring}>
              Перемерить
            </button>
          </p>
        </details>
      )}
    </div>
  );
}
