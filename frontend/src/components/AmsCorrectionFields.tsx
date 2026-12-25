import { tr } from '@/i18n';
import { inRange, LIMITS, rangeHint } from '@/utils/forms';
import Field from './Field';
import NumberInput from './NumberInput';

interface AmsCorrectionFieldsProps {
  available: boolean;
  on: boolean;
  onToggle: (on: boolean) => void;
  seconds: string;
  onSecondsChange: (value: string) => void;
  disabled?: boolean;
  /** Открыть панель калибровки (только в упаковке). */
  onCalibrate?: () => void;
}

/** Галочка коррекции смены прутка AMS + длительность смены, с (по умолчанию — из профиля). */
export default function AmsCorrectionFields({
  available,
  on,
  onToggle,
  seconds,
  onSecondsChange,
  disabled = false,
  onCalibrate,
}: AmsCorrectionFieldsProps) {
  // Пусто — значение профиля, это не ошибка.
  const invalid = seconds.trim() !== '' && !inRange(seconds, LIMITS.changeSeconds);
  return (
    <>
      <div className="field">
        <label className="check">
          <input
            type="checkbox"
            checked={on}
            onChange={(event) => onToggle(event.target.checked)}
            disabled={!available || disabled}
          />
          {tr('Учитывать реальную смену филамента')}
        </label>
        <span className="field-hint">
          {/* Про окно — только в упаковке (там коррекция работает лишь внутри окна печати). */}
          {available
            ? onCalibrate
              ? tr('слайсер занижает время смены AMS — окно считается точнее')
              : tr('слайсер занижает время смены AMS — учесть реальное')
            : tr('для этого принтера коррекция не нужна')}
        </span>
      </div>
      {on && (
        <Field
          label={tr('Смена филамента, с')}
          error={invalid}
          hint={invalid ? rangeHint(LIMITS.changeSeconds, tr('с')) : tr('пусто — значение профиля')}
        >
          <NumberInput
            min={LIMITS.changeSeconds.min}
            max={LIMITS.changeSeconds.max}
            value={seconds}
            onChange={onSecondsChange}
            disabled={disabled}
          />
        </Field>
      )}
      {on && onCalibrate && (
        <button type="button" className="link link-start" onClick={onCalibrate}>
          {tr('Откалибровать…')}
        </button>
      )}
    </>
  );
}
