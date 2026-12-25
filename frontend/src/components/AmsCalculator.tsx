import { tr } from '@/i18n';
import { useState } from 'react';
import { pushToast } from '@/store/useToastStore';
import { useCalibrationStore } from '@/store/useCalibrationStore';
import { computeChangeSeconds, parseCalibrationJson, storeCalibration } from '@/utils/calibration';
import type { CalibrationValues } from '@/utils/calibration';
import { LIMITS, rangeHint } from '@/utils/forms';
import Field from './Field';
import NumberInput from './NumberInput';

interface AmsCalculatorProps {
  /** Принтер, для которого сохраняется результат; null — сохранить нельзя. */
  profileId: string | null;
  profileName?: string;
  /** Значения calibration.json (из задачи или сохранённые ранее); null — ввести вручную. */
  initial: CalibrationValues | null;
}

const toText = (value: number | undefined) => (value === undefined || !Number.isFinite(value) ? '' : String(value));

/**
 * Расчёт полной длительности смены по четырём записанным временам. Значения calibration.json
 * подставляются из задачи, но редактируемы: пользователь может вернуться через день, без задачи,
 * и ввести их вручную или вставить файл целиком. Родитель задаёт key, чтобы новые значения
 * задачи сбрасывали форму.
 */
export default function AmsCalculator({ profileId, profileName, initial }: AmsCalculatorProps) {
  const saveChangeSeconds = useCalibrationStore((state) => state.saveChangeSeconds);
  const [clocks, setClocks] = useState({ aStart: '', aFinish: '', bStart: '', bFinish: '' });
  const [estimateA, setEstimateA] = useState(toText(initial?.estimateASeconds));
  const [estimateB, setEstimateB] = useState(toText(initial?.estimateBSeconds));
  const [changes, setChanges] = useState(toText(initial?.changes));
  const [slicerChange, setSlicerChange] = useState(toText(initial?.slicerChangeSeconds));
  const [pasted, setPasted] = useState('');

  const num = (value: string) => (value.trim() === '' ? NaN : Number(value));
  const values: CalibrationValues = {
    estimateASeconds: num(estimateA),
    estimateBSeconds: num(estimateB),
    changes: num(changes),
    slicerChangeSeconds: num(slicerChange),
  };
  const outcome = computeChangeSeconds(clocks, values);
  const allClocks = Object.values(clocks).every((value) => value.trim() !== '');
  // Поле коррекции на бэкенде принимает 0–600 с.
  const storable =
    outcome.ok && outcome.realSeconds >= LIMITS.changeSeconds.min && outcome.realSeconds <= LIMITS.changeSeconds.max;

  const applyPasted = () => {
    const parsed = parseCalibrationJson(pasted);
    if (!parsed) {
      pushToast(tr('Не подходит формат calibration.json. Загрузите или вставьте файл, созданный при калибровке.'), 'error');
      return;
    }
    setEstimateA(String(parsed.estimateASeconds));
    setEstimateB(String(parsed.estimateBSeconds));
    setChanges(String(parsed.changes));
    setSlicerChange(String(parsed.slicerChangeSeconds));
    setPasted('');
  };

  const applyCorrection = () => {
    if (!profileId || !outcome.ok) return;
    saveChangeSeconds(profileId, outcome.realSeconds);
    storeCalibration(profileId, values);
    pushToast(tr('Смена филамента {0} с сохранена для «{1}»', outcome.realSeconds, profileName ?? profileId), 'success');
  };

  const clockField = (key: keyof typeof clocks, label: string) => (
    <Field label={label}>
      <input
        className="input"
        type="time"
        value={clocks[key]}
        onChange={(event) => setClocks((current) => ({ ...current, [key]: event.target.value }))}
      />
    </Field>
  );

  return (
    <section className="card stack">
      <div>
        <h2 className="job-card-title">{tr('Расчёт после печати')}</h2>
        <p className="field-hint">
          {tr('Время нажатия «Печать» и уведомления «Печать завершена», ЧЧ:ММ; конец раньше начала — после полуночи.')}
        </p>
      </div>
      <div className="form-grid">
        {clockField('aStart', tr('A: начало'))}
        {clockField('aFinish', tr('A: конец'))}
        {clockField('bStart', tr('B: начало'))}
        {clockField('bFinish', tr('B: конец'))}
      </div>

      <details className="params" open={initial === null}>
        <summary className="params-summary">{tr('Значения из calibration.json')}</summary>
        <div className="form-grid">
          <Field label={tr('Оценка A, с')}>
            <NumberInput value={estimateA} onChange={setEstimateA} />
          </Field>
          <Field label={tr('Оценка B, с')}>
            <NumberInput value={estimateB} onChange={setEstimateB} />
          </Field>
          <Field label={tr('Смен в B')}>
            <NumberInput min={1} step={1} value={changes} onChange={setChanges} />
          </Field>
          <Field label={tr('Смена по настройкам проекта, с')}>
            <NumberInput value={slicerChange} onChange={setSlicerChange} />
          </Field>
        </div>
        <div className="stack-sm">
          <textarea
            className="input mono"
            rows={3}
            placeholder={tr('…или вставьте сюда содержимое calibration.json')}
            value={pasted}
            onChange={(e) => setPasted(e.target.value)}
          />
          <div>
            <button type="button" className="btn" disabled={pasted.trim() === ''} onClick={applyPasted}>
              {tr('Подставить из calibration.json')}
            </button>
          </div>
        </div>
      </details>

      {outcome.ok ? (
        <div className="stack-sm">
          <p className="result-title">{tr('Полная длительность одной смены:')} {outcome.realSeconds} {tr('с')}</p>
          <p className="time-summary">{tr('сверх оценки проекта:')} {outcome.extraSeconds} {tr('с на смену')}</p>
          {outcome.warning ? <div className="warn-block">{outcome.warning}</div> : null}
          <div className="form-actions">
            <button
              type="button"
              className="btn btn-primary"
              disabled={!profileId || !storable}
              onClick={applyCorrection}
            >
              {tr('Использовать как коррекцию')}
            </button>
            {!profileId ? <span className="field-hint">{tr('выберите принтер, чтобы сохранить')}</span> : null}
            {profileId && !storable ? (
              <span className="field-hint">{tr('коррекция принимает')} {rangeHint(LIMITS.changeSeconds, tr('с'))}</span>
            ) : null}
          </div>
        </div>
      ) : allClocks ? (
        <div className="error-block">{outcome.error}</div>
      ) : null}
    </section>
  );
}
