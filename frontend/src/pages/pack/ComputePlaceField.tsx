import { singleThread } from '@/compute/packer';
import { standalone } from '@/api/http';
import { tr } from '@/i18n';
import type { Range } from '@/compute/estimate';
import { formatDuration } from '@/utils/format';
import type { ComputePlace, ComputePlaceState } from './useComputePlace';

/** «40–55 с» или «1 мин 05 с – 1 мин 20 с». */
function rangeText({ from, to }: Range): string {
  return to < 60 ? tr('≈ {0}–{1} с', Math.floor(from), Math.ceil(to)) : `≈ ${formatDuration(from)} – ${formatDuration(to)}`;
}

function serverText(state: ComputePlaceState): string | null {
  if (state.server?.paused) return tr('сервер на паузе — задачи сейчас не берёт');
  const { serverCompute, serverWait } = state.estimate;
  if (serverCompute === null) return null;
  const wait = serverWait && serverWait >= 1 ? tr(' + очередь ~{0}', formatDuration(serverWait)) : tr(', очереди нет');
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
          {recommended && <span className="place-rec">{tr('быстрее')}</span>}
        </span>
        {off ? (
          <span className="place-reason">{tr('Недоступно:')} {disabledReason}.</span>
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
    <div className="field place" role="radiogroup" aria-label={tr('Где считать')}>
      <span className="field-label">{tr('Где считать')}</span>
      <Option
        place="local"
        state={state}
        title={singleThread ? tr('На этом компьютере · один поток') : tr('На этом компьютере')}
        estimate={standalone ? null : state.waiting ? tr('оценка — после чтения модели') : local ? rangeText(local) : null}
        note={state.measuring ? null : tr('Файл не уходит на сервер, очереди нет. Вкладку не закрывайте до конца расчёта.')}
        disabledReason={state.blocker ?? (state.measureFailed ? tr('тест скорости в браузере не удался') : null)}
        disabled={disabled}
      />
      <Option
        place="server"
        state={state}
        title={tr('На сервере')}
        estimate={serverText(state)}
        note={tr('Дождитесь загрузки файла и создания задачи. Затем вкладку можно закрыть: расчёт продолжится на сервере.')}
        disabledReason={standalone ? tr('Free считает в браузере. На своём сервере можно запустить задачу и закрыть вкладку') : null}
        disabled={disabled}
      />
      {state.measuring && (
        <span className="place-measuring">
          <span className="spinner" aria-hidden="true" />
          {tr('Проверяем скорость этого компьютера…')}
        </span>
      )}
      {!standalone && state.estimate.close && state.blocker === null && (
        <span className="field-hint">
          {tr('Примерно одинаково: разница меньше 20 %. По умолчанию сервер — вкладку можно закрыть.')}
        </span>
      )}
      {!standalone && state.blocker === null && state.benchmark && (
        <details className="place-why">
          <summary>{tr('Откуда эти цифры')}</summary>
          <table>
            <thead>
              <tr>
                <th />
                <th>{tr('Этот компьютер')}</th>
                <th>{tr('Сервер')}</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>{tr('Потоков на расчёт')}</td>
                <td className="num">{state.benchmark.threads}</td>
                <td className="num">{state.server?.threadsPerJob ?? '—'}</td>
              </tr>
              <tr>
                <td>{tr('Тестовый расчёт')}</td>
                <td className="num">{state.benchmark.seconds.toFixed(1)} {tr('с')}</td>
                <td className="num">
                  {state.server?.benchmarkSeconds != null ? tr('{0} с', state.server.benchmarkSeconds.toFixed(1)) : '—'}
                </td>
              </tr>
              <tr>
                <td>{tr('Очередь сейчас')}</td>
                <td className="num">—</td>
                <td className="num">
                  {state.server
                    ? tr('{0} в очереди, {1} считается', state.server.queue.waiting, state.server.queue.running)
                    : '—'}
                </td>
              </tr>
            </tbody>
          </table>
          <p>
            {tr('Браузер и сервер выполняют один и тот же тест. По его результатам и длине очереди оцениваем, сколько придётся ждать.')}{' '}
            <button type="button" className="link-btn" onClick={state.remeasure} disabled={state.measuring}>
              {tr('Перемерить')}
            </button>
          </p>
        </details>
      )}
    </div>
  );
}
