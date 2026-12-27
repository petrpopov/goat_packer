import SupportMeasurements from './SupportMeasurements';
import { EXTRA_ROTATIONS } from '@/compute/packArgs';
import { standalone } from '@/api/http';
import { tr } from '@/i18n';
import type { FormEvent, ReactNode } from 'react';
import type { PrinterProfile, SlicerOption } from '@/api/types';
import AmsCorrectionFields from '@/components/AmsCorrectionFields';
import Field from '@/components/Field';
import FileDrop from '@/components/FileDrop';
import NumberInput from '@/components/NumberInput';
import PrinterPicker, { CUSTOM_PRINTER } from '@/components/PrinterPicker';
import type { useAmsCorrection } from '@/hooks/useAmsCorrection';
import { formatBytes } from '@/utils/format';
import { inRange, LIMITS, rangeHint, type NozzleCleanMode } from '@/utils/forms';
import { parseCustomBed, slicerLabel } from '@/utils/printers';
import CustomBedFields from './CustomBedFields';
import { DEFAULT_TOWER_WIDTH_MM, towerWidthValid, type PackFormValues, type PackRequestParts } from './packFormValues';
import { PACK_FORM_ID } from './PackStatusStrip';
import type { PrinterSelection } from './usePrinterSelection';
import { ThreadControls } from './ThreadControls';
import ComputePlaceField from './ComputePlaceField';
import type { ComputePlaceState } from './useComputePlace';

type Update = <K extends keyof PackFormValues>(key: K, value: PackFormValues[K]) => void;

interface PackFormProps {
  values: PackFormValues;
  update: Update;
  /** Файл в поле: черновика или открытой задачи. */
  shownFile: File | null;
  onFileChange: (file: File | null) => void;
  /** Идёт задача или отправка: поля и файл недоступны. */
  busy: boolean;
  /** Форма только для чтения: открыта задача, идёт отправка или файл ещё загружается. */
  locked: boolean;
  /** Открыта задача (не черновик). */
  viewing: boolean;
  /** Принтер и тип стола открытой задачи или, на /pack, черновика. */
  profile: PrinterProfile | null;
  custom: boolean;
  /** Файл черновика ещё читается в воркере. */
  parsing: boolean;
  selection: PrinterSelection;
  profiles: PrinterProfile[];
  profilesLoading: boolean;
  onPick: (value: string) => void;
  parts: PackRequestParts;
  ams: ReturnType<typeof useAmsCorrection>;
  onCalibrate: () => void;
  onSubmit: (event: FormEvent<HTMLFormElement>) => void;
  /** «Где считать»: компьютер или сервер (только на сервере и только у черновика). */
  computePlace: ComputePlaceState;
  /** Слайсер STL: варианты принтера и выбор; null — не STL (3MF режется своим слайсером). */
  slicer: { options: SlicerOption[]; value: string } | null;
  /** «Упаковать заново» под формой у завершённой задачи; null — нет. */
  repack: ReactNode;
}

/** Левая колонка упаковки: файл, принтер, раскладка, чистка, окно печати, дополнительное. */
export default function PackForm(props: PackFormProps) {
  const { values, update, busy, viewing, selection, profile, custom, parts } = props;
  const native = !standalone && (!props.computePlace.shown || props.computePlace.place === 'server');
  const plainStl = standalone && Boolean(props.shownFile?.name.toLowerCase().endsWith('.stl'));
  const nozzleCleanAvailable = profile === null || profile.supportsNozzleClean;
  return (
    <form id={PACK_FORM_ID} className="form-col" onSubmit={props.onSubmit}>
      <FileDrop file={props.shownFile} onFileChange={props.onFileChange} disabled={busy} allowStl />
      {standalone && selection.stl && !viewing && (
        <p className="field-hint">
          {tr(
            'В STL нет настроек печати. Пакер расставит копии без поддержек. Перед печатью проверьте профиль в слайсере.'
          )}
        </p>
      )}
      {standalone && !viewing && props.computePlace.blocker && (
        <div className="error-block" role="status">
          {props.computePlace.blocker}
        </div>
      )}
      {viewing ? null : (
        <FileProgress selection={selection} parsing={props.parsing} hasFile={props.shownFile !== null} />
      )}
      {!viewing && selection.detectionError ? <div className="error-block">{selection.detectionError}</div> : null}
      <fieldset className="form-lock" disabled={props.locked}>
        <PrinterField {...props} />
        <details className="params form-group" open={Boolean(props.shownFile || viewing)}>
          <summary className="params-summary">{tr('Настройки')}</summary>
          {!viewing && (standalone || (props.computePlace.shown && props.computePlace.place === 'local')) &&
            <ThreadControls state={props.computePlace} disabled={busy}/>}
          {props.slicer ? (
            <SlicerField
              options={props.slicer.options}
              value={props.slicer.value}
              onChange={(kind) => update('slicer', kind)}
              disabled={busy}
            />
          ) : null}
          {custom && !standalone ? (
            <CustomBedFields
              bed={values.bed}
              onChange={(bed) => update('bed', bed)}
              parsed={parseCustomBed(values.bed)}
              projectBed={viewing ? null : selection.projectBed}
              disabled={busy}
            />
          ) : null}
          <Field
            label={tr('Раскладка')}
            hint={
              values.layout === 'grid'
                ? tr('Ровные ряды. Расчёт быстрее, но копий может поместиться меньше.')
                : tr('Больше копий, но не всегда ровными рядами.')
            }
          >
            <div className="seg" role="group" aria-label={tr('Раскладка')}>
              <button
                type="button"
                aria-pressed={values.layout === 'dense'}
                onClick={() => update('layout', 'dense')}
                disabled={busy}
              >
                {tr('Плотная')}
              </button>
              <button
                type="button"
                aria-pressed={values.layout === 'grid'}
                onClick={() => update('layout', 'grid')}
                disabled={busy}
              >
                {tr('Сетка')}
              </button>
            </div>
          </Field>
          <label className="check">
            <input
              type="checkbox"
              checked={values.autoOrient}
              onChange={(event) => update('autoOrient', event.target.checked)}
              disabled={busy}
            />
            <span className="check-text">
              {tr('Подбирать угол раскладки')}
              <small className="field-hint">
                {tr('Пакер проверит и другие углы. Это дольше, но копий может поместиться больше.')}
              </small>
            </span>
          </label>
          {!values.autoOrient && (
            <Field
              label={tr('Угол раскладки, °')}
              hint={
                standalone && !plainStl
                  ? tr('Введите 0, чтобы сохранить исходный поворот. Пустое поле допускает автоматический выбор.')
                  : tr('Поворот относительно исходной модели. Например, 30° даёт пару 30° и 210°.')
              }
            >
              <NumberInput
                value={values.orientationDeg}
                min={-360}
                max={360}
                placeholder={standalone && !plainStl ? tr('Авто') : '0'}
                disabled={busy}
                onChange={(v) => update('orientationDeg', v)}
              />
            </Field>
          )}
          {native && (
            <Field label={tr('Источник поддержек')} hint={
              values.supportMethod === 'probe' ? tr('Слайсер нарежет одну деталь для каждого угла и проверит готовый стол. Это дольше.')
                : values.supportMethod === 'model' ? tr('Пакер оценит форму поддержек без пробной нарезки.')
                : tr('Для Tree Hybrid и Organic с отдельным филаментом контактного слоя пакер запустит слайсер.')
            }>
              <select className="input" disabled={busy} value={values.supportMethod}
                onChange={(e) => update('supportMethod', e.target.value as PackFormValues['supportMethod'])}>
                <option value="auto">{tr('Автоматически')}</option>
                <option value="probe">{tr('Пробная нарезка и проверка')}</option>
                <option value="model">{tr('Прогноз без нарезки')}</option>
              </select>
            </Field>
          )}
          {!plainStl && !(native && values.supportMethod === 'probe') && (
            <Field
              label={tr('Расчёт поддержек')}
              hint={
                values.precision === 'fast'
                  ? tr('Быстрее примерно на треть. Иногда на стол помещается на одну копию меньше.')
                  : tr('Точная оценка формы поддержек.')
              }
            >
              <div className="seg" role="group" aria-label={tr('Расчёт поддержек')}>
                <button
                  type="button"
                  aria-pressed={values.precision === 'precise'}
                  onClick={() => update('precision', 'precise')}
                  disabled={busy}
                >
                  {tr('Точно')}
                </button>
                <button
                  type="button"
                  aria-pressed={values.precision === 'fast'}
                  onClick={() => update('precision', 'fast')}
                  disabled={busy}
                >
                  {tr('Быстро')}
                </button>
              </div>
            </Field>
          )}
          <NozzleCleanFields
            values={values}
            update={update}
            available={nozzleCleanAvailable}
            invalid={parts.nozzleCleanInvalid}
            disabled={busy}
          />
          <div className="form-group">
            <label className="check">
              <input
                type="checkbox"
                checked={values.windowOn}
                onChange={(event) => update('windowOn', event.target.checked)}
                disabled={busy}
              />
              <span className="check-text">
                {tr('Ограничить время печати')}
                <small className="field-hint">
                  {values.windowOn
                    ? tr('Пакер оценит время без нарезки и подберёт число копий с учётом запаса.')
                    : tr('Без лимита времени — максимум копий.')}
                </small>
              </span>
            </label>
            {values.windowOn && (
              <div className="nested">
                <PrintWindowFields values={values} update={update} disabled={busy} />
                <AmsCorrectionFields
                  available={props.ams.available}
                  on={props.ams.on}
                  onToggle={props.ams.setOn}
                  seconds={props.ams.seconds}
                  onSecondsChange={props.ams.setSeconds}
                  disabled={busy}
                  onCalibrate={standalone ? undefined : props.onCalibrate}
                />
                {standalone && props.ams.on && (
                  <span className="field-hint">{tr('Укажите, сколько секунд занимает одна смена филамента.')}</span>
                )}
              </div>
            )}
          </div>
          {!standalone && props.computePlace.shown && !props.viewing && (
            <ComputePlaceField state={props.computePlace} disabled={busy} />
          )}
          <details className="params form-group">
            <summary className="params-summary">{tr('Дополнительно')}</summary>
            {standalone && !plainStl && !viewing && <SupportMeasurements />}
            <AdvancedFields
              values={values}
              update={update}
              plainStl={plainStl}
              supportInvalid={parts.supportInvalid}
              custom={custom}
              profile={profile}
              disabled={busy}
            />
          </details>
        </details>
      </fieldset>
      {props.repack}
    </form>
  );
}

/** Под полем файла: полоса отправки («1.4 из 2.6 МБ»), затем «Определяю принтер…» / «Читаю модель…». */
function FileProgress({
  selection,
  parsing,
  hasFile,
}: {
  selection: PrinterSelection;
  parsing: boolean;
  hasFile: boolean;
}) {
  const { upload, detection } = selection;
  if (upload) {
    return (
      <div className="file-progress">
        <div className="track">
          <i style={{ ['--p' as string]: upload.sent / Math.max(1, upload.total) }} />
        </div>
        <span>
          {tr('Загрузка')} <span className="num">{formatBytes(upload.sent)}</span> {tr('из')}{' '}
          <span className="num">{formatBytes(upload.total)}</span>
        </span>
      </div>
    );
  }
  if (!hasFile || (detection !== 'detecting' && !parsing)) return null;
  return (
    <div className="file-progress">
      <div className="track waiting">
        <i />
      </div>
      <span>{detection === 'detecting' ? tr('Определяю принтер…') : tr('Читаю модель…')}</span>
    </div>
  );
}

/**
 * 3MF известного принтера — выбор заблокирован (сервер примет только его), неизвестного — только
 * свой стол; STL и «до файла» — любой принтер каталога. Не Field: label-обёртка уводила бы клик по опции в поле.
 */
function PrinterField({ selection, profiles, profilesLoading, onPick, busy, viewing, profile }: PackFormProps) {
  const { choice } = selection;
  return (
    <div className="field">
      <label className="field-label" htmlFor="pack-printer">
        {tr('Принтер')}
      </label>
      {viewing ? (
        <output id="pack-printer" className="input">
          {profile?.name ?? tr('Принтер задачи')}
        </output>
      ) : (
        <PrinterPicker
          id="pack-printer"
          profiles={profiles}
          value={choice?.kind === 'custom' ? CUSTOM_PRINTER : (choice?.id ?? null)}
          onChange={onPick}
          locked={choice?.kind === 'detected'}
          allowCustom={!standalone}
          customOnly={selection.unknown3mf}
          disabled={busy || selection.detecting3mf || (standalone && selection.unknown3mf)}
          placeholder={profilesLoading ? tr('Загрузка…') : tr('Выберите принтер')}
        />
      )}
      {standalone && profile?.packingOnly && (
        <span className="field-hint">{tr('Проверили упаковку в браузере. Полную проверку нарезки профиль не прошёл.')}</span>
      )}
      {selection.pickerHint && !viewing && !(standalone && selection.custom) ? (
        <span className="field-hint">{selection.pickerHint}</span>
      ) : null}
    </div>
  );
}

/**
 * Слайсер, в котором пользователь откроет и напечатает стол (только STL: 3MF режется слайсером, для
 * которого сохранён). Им же сервер собирает проект и проверяет раскладку. Один вариант — подпись
 * без выбора. Не Field: label-обёртка уводила бы клик по кнопке в первую.
 */
function SlicerField({
  options,
  value,
  onChange,
  disabled,
}: {
  options: SlicerOption[];
  value: string;
  onChange: (kind: string) => void;
  disabled: boolean;
}) {
  const hint = tr('Выберите слайсер, в котором откроете готовый проект.');
  if (options.length <= 1) {
    const only = options[0] ?? { kind: value, gui: '' };
    return (
      <div className="field">
        <span className="field-label">{tr('Слайсер')}</span>
        <output className="input">{slicerLabel(only)}</output>
        <span className="field-hint">{hint}</span>
      </div>
    );
  }
  return (
    <div className="field">
      <span className="field-label">{tr('Слайсер')}</span>
      <div className="seg" role="group" aria-label={tr('Слайсер')}>
        {options.map((option) => (
          <button
            key={option.kind}
            type="button"
            aria-pressed={value === option.kind}
            onClick={() => onChange(option.kind)}
            disabled={disabled}
          >
            {slicerLabel(option)}
          </button>
        ))}
      </div>
      <span className="field-hint">{hint}</span>
    </div>
  );
}

interface SectionProps {
  values: PackFormValues;
  update: Update;
  disabled: boolean;
}

function NozzleCleanFields({
  values,
  update,
  available,
  invalid,
  disabled,
}: SectionProps & { available: boolean; invalid: boolean }) {
  const everyField = (key: 'globalEvery' | 'fromZEvery') => (
    <Field label={tr('Каждые N слоёв')}>
      <NumberInput min={1} step={1} value={values[key]} onChange={(value) => update(key, value)} disabled={disabled} />
    </Field>
  );
  return (
    <>
      <Field
        label={tr('Чистка сопла')}
        hint={available ? undefined : tr('Для этого принтера чистка сопла не поддерживается')}
      >
        <select
          className="input"
          value={values.cleanMode}
          onChange={(event) => update('cleanMode', event.target.value as NozzleCleanMode)}
          disabled={!available || disabled}
        >
          <option value="off">{tr('Выкл')}</option>
          <option value="global">{tr('Всегда (каждый N-й слой)')}</option>
          <option value="from-z">{tr('С высоты H мм')}</option>
        </select>
      </Field>
      {values.cleanMode === 'global' && everyField('globalEvery')}
      {values.cleanMode === 'from-z' && (
        <>
          <Field label={tr('Высота H, мм')} error={invalid} hint={invalid ? tr('Укажите высоту') : undefined}>
            <NumberInput
              min={0}
              value={values.fromZ}
              onChange={(value) => update('fromZ', value)}
              disabled={disabled}
            />
          </Field>
          {everyField('fromZEvery')}
        </>
      )}
    </>
  );
}

function PrintWindowFields({ values, update, disabled }: SectionProps) {
  const hoursValid = inRange(values.windowHours, LIMITS.windowHours);
  const marginValid = inRange(values.marginPct, LIMITS.marginPct);
  return (
    <div className="row2">
      <Field
        label={tr('Окно, ч')}
        error={!hoursValid}
        hint={hoursValid ? undefined : rangeHint(LIMITS.windowHours, tr('ч'))}
      >
        <NumberInput
          min={LIMITS.windowHours.min}
          max={LIMITS.windowHours.max}
          value={values.windowHours}
          onChange={(value) => update('windowHours', value)}
          disabled={disabled}
        />
      </Field>
      <Field
        label={tr('Запас, %')}
        error={!marginValid}
        hint={marginValid ? tr('Добавляется к расчётному времени.') : rangeHint(LIMITS.marginPct, '%')}
      >
        <NumberInput
          min={LIMITS.marginPct.min}
          max={LIMITS.marginPct.max}
          value={values.marginPct}
          onChange={(value) => update('marginPct', value)}
          disabled={disabled}
        />
      </Field>
    </div>
  );
}

function AdvancedFields({
  values,
  update,
  supportInvalid,
  plainStl,
  custom,
  profile,
  disabled,
}: SectionProps & { plainStl: boolean; supportInvalid: boolean; custom: boolean; profile: PrinterProfile | null }) {
  const towerWidthInvalid = !towerWidthValid(values.towerWidth);
  return (
    <>
      {standalone && !plainStl && !values.autoOrient && (
        <Field
          label={tr('Дополнительная пара поворотов')}
          hint={tr(
            'Например, +60° добавит 60° и 240° к 0° и 180°. Расчёт дольше. Если используете замеры, нужны все четыре угла.'
          )}
        >
          <select
            className="input"
            disabled={disabled}
            value={values.extraRotationDeg}
            onChange={(e) => update('extraRotationDeg', e.target.value)}
          >
            <option value="">{tr('Нет · два поворота')}</option>
            {EXTRA_ROTATIONS.map((v) => (
              <option key={v} value={v}>
                {v > 0 ? '+' : ''}
                {v}°
              </option>
            ))}
          </select>
        </Field>
      )}
      {!plainStl && (
        <Field
          label={tr('Перекрытие поддержек, мм')}
          error={supportInvalid}
          hint={
            supportInvalid
              ? tr('{0} или пусто', rangeHint(LIMITS.supportOverlapMm, tr('мм')))
              : tr(
                  'пусто — без ограничений, 0 — поддержки соседей не пересекаются; тело модели никогда не перекрывается'
                )
          }
        >
          <NumberInput
            min={LIMITS.supportOverlapMm.min}
            max={LIMITS.supportOverlapMm.max}
            placeholder={tr('без ограничений')}
            value={values.supportOverlap}
            onChange={(value) => update('supportOverlap', value)}
            disabled={disabled}
          />
        </Field>
      )}
      <Field
        label={tr('Зазор, мм')}
        hint={tr(
          'наименьшее расстояние между соседями вместе с их поддержками и каймой; меньше — плотнее, но поддержки могут слипнуться'
        )}
      >
        <NumberInput
          min={LIMITS.clearanceMm.min}
          value={values.clearance}
          onChange={(value) => update('clearance', value)}
          disabled={disabled}
        />
      </Field>
      {/* Свой стол несёт отступ в своих полях. */}
      {custom ? null : (
        <Field
          label={tr('Отступ от края, мм')}
          hint={profile ? tr('пусто — значение профиля ({0} мм)', profile.edgeMarginMm) : tr('пусто — значение профиля')}
        >
          <NumberInput
            min={LIMITS.edgeMarginMm.min}
            placeholder={profile ? String(profile.edgeMarginMm) : ''}
            value={values.edgeMargin}
            onChange={(value) => update('edgeMargin', value)}
            disabled={disabled}
          />
        </Field>
      )}
      {!plainStl && (
        <Field
          label={tr('Ширина башни, мм')}
          error={towerWidthInvalid}
          hint={
            towerWidthInvalid
              ? tr('{0} или пусто', rangeHint(LIMITS.towerWidthMm, tr('мм')))
              : standalone
                ? tr('Пусто — автоматический выбор для плотной раскладки. Введите ширину, чтобы её зафиксировать.')
                : tr('Узкая башня экономит место; глубину задаёт слайсер')
          }
        >
          <NumberInput
            min={LIMITS.towerWidthMm.min}
            max={LIMITS.towerWidthMm.max}
            placeholder={standalone ? tr('Авто') : String(DEFAULT_TOWER_WIDTH_MM)}
            value={values.towerWidth}
            onChange={(value) => update('towerWidth', value)}
            disabled={disabled}
          />
        </Field>
      )}
    </>
  );
}
