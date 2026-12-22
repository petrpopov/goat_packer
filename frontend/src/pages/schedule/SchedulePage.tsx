import { standalone } from '@/api/http';
import SubmissionNotice from '@/components/SubmissionNotice';
import { useJobSubmission } from '@/hooks/useJobSubmission';
import { tr } from '@/i18n';
import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { startScheduleJob } from '@/api/services';
import AmsCorrectionFields from '@/components/AmsCorrectionFields';
import Field from '@/components/Field';
import FileDrop from '@/components/FileDrop';
import JobCard from '@/components/JobCard';
import NumberInput from '@/components/NumberInput';
import { useAmsCorrection } from '@/hooks/useAmsCorrection';
import { useJobView } from '@/hooks/useJob';
import { useProfileDetection } from '@/hooks/useProfileDetection';
import { useProfiles } from '@/hooks/useProfiles';
import { pushToast } from '@/store/useToastStore';
import { useUiStore } from '@/store/useUiStore';
import { buildTimeFields, clockSeconds, inRange, LIMITS, validTimeWindow } from '@/utils/forms';
import ScheduleSummary from './ScheduleSummary';

type SourceKind = 'pack' | 'file';

const FORM_ID = 'schedule-form';
/** Время дня, ЧЧ:ММ; часы до 47 — горизонт может уходить в следующие сутки. */
const DEFAULT_CLOCKS = { dayStart: '10:00', nightStart: '23:00', horizonEnd: '34:00' };
const DEFAULT_MINUTES = '10';

/** Расписание на сутки: упакованный стол (из упаковки или файлом) → партии по времени и мультипластинный 3MF. */
export default function SchedulePage() {
  const packHandoff = useUiStore((state) => state.packHandoff);

  const [source, setSource] = useState<SourceKind>(packHandoff ? 'pack' : 'file');
  const [file, setFile] = useState<File | null>(null);
  const { profiles, loading: profilesLoading } = useProfiles(true);
  const detection = useProfileDetection(source === 'file' ? file : null, profiles);
  const profileId = source === 'pack' ? (packHandoff?.profileId ?? '') : (detection.data?.profileId ?? '');
  useEffect(() => {
    if (packHandoff) setSource('pack');
  }, [packHandoff]);
  const [clocks, setClocks] = useState(DEFAULT_CLOCKS);
  const [turnaroundMin, setTurnaroundMin] = useState(DEFAULT_MINUTES);
  const [prepMin, setPrepMin] = useState(DEFAULT_MINUTES);
  const [nativeId, setNativeId] = useState<string | null>(null);
  const route = useUiStore((s) => s.route);
  const navigate = useUiStore((s) => s.navigate);
  const jobId = standalone ? (route.name === 'schedule' ? (route.jobId ?? null) : null) : nativeId;
  const setJobId = (id: string | null) =>
    standalone ? navigate(id ? '/schedule/' + id : '/schedule') : setNativeId(id);

  const selectedProfile = profiles.find((p) => p.id === profileId) ?? null;
  const ams = useAmsCorrection(selectedProfile);
  let timeFields: [string, string][] = [];
  let timeInvalid = false;
  try {
    // В расписании окна нет — только коррекция смены прутка.
    timeFields = buildTimeFields(
      { windowOn: false, windowHours: '', marginPct: '', amsOn: ams.on, changeSeconds: ams.seconds },
      ams.available
    );
  } catch {
    timeInvalid = true;
  }

  const { query: jobQuery, job, active: jobActive } = useJobView(jobId);
  const timesValid = validTimeWindow(clocks.dayStart, clocks.nightStart, clocks.horizonEnd);

  const startMutation = useJobSubmission(startScheduleJob, (response) => {
    setJobId(response.jobId);
    pushToast(tr('Задача расписания запущена'), 'success');
  });
  const busy = jobActive || startMutation.isPending;

  const sourceReady = source === 'pack' ? packHandoff !== null : file !== null;
  const canSubmit =
    sourceReady &&
    selectedProfile !== null &&
    timesValid &&
    inRange(turnaroundMin, LIMITS.scheduleMinutes, true) &&
    inRange(prepMin, LIMITS.scheduleMinutes, true) &&
    !timeInvalid &&
    !busy;

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!canSubmit) return;
    if (source === 'pack' ? !packHandoff : !file) return;

    const form = new FormData();
    if (source === 'pack' && packHandoff) form.append('packJobId', packHandoff.packJobId);
    else if (file) form.append('file', file);
    form.append('profileId', profileId);
    form.append('dayStart', clocks.dayStart.trim());
    form.append('nightStart', clocks.nightStart.trim());
    form.append('horizonEnd', clocks.horizonEnd.trim());
    form.append('turnaroundMin', turnaroundMin);
    form.append('prepMin', prepMin);
    for (const [name, value] of timeFields) form.append(name, value);
    startMutation.mutate(form);
  };

  const clockField = (key: keyof typeof DEFAULT_CLOCKS, label: string, hint?: string) => {
    const valid = clockSeconds(clocks[key]) !== null;
    return (
      <Field label={label} error={!valid} hint={valid ? hint : tr('Формат ЧЧ:ММ')}>
        <input
          className="input mono"
          type="text"
          placeholder={DEFAULT_CLOCKS[key]}
          value={clocks[key]}
          onChange={(event) => setClocks((current) => ({ ...current, [key]: event.target.value }))}
          disabled={busy}
        />
      </Field>
    );
  };
  const minutesField = (label: string, value: string, onChange: (value: string) => void) => (
    <Field label={label}>
      <NumberInput
        min={LIMITS.scheduleMinutes.min}
        max={LIMITS.scheduleMinutes.max}
        step={1}
        value={value}
        onChange={onChange}
        disabled={busy}
      />
    </Field>
  );

  return (
    <div className="work">
      <form id={FORM_ID} className="form-col" onSubmit={handleSubmit}>
        <section className="stack">
          {/* Источник — выбор из двух, а не действие: сегменты, чтобы главной кнопкой на экране осталась «Построить».
              Без результата упаковки выбирать не из чего — переключателя нет. */}
          {packHandoff && (
            <div className="seg" role="group" aria-label={tr('Источник')}>
              <button type="button" aria-pressed={source === 'pack'} disabled={busy} onClick={() => setSource('pack')}>
                {tr('Из упаковки')}
              </button>
              <button type="button" aria-pressed={source === 'file'} disabled={busy} onClick={() => setSource('file')}>
                {tr('Файл .3mf')}
              </button>
            </div>
          )}

          {source === 'pack' && packHandoff ? (
            <p className="source-note">
              {tr('Из упаковки')}: <span>{packHandoff.originalName ?? 'packed.3mf'}</span>
              <button type="button" className="btn-ghost" disabled={busy} onClick={() => setSource('file')}>
                {tr('Заменить файлом')}
              </button>
            </p>
          ) : (
            <FileDrop file={file} onFileChange={setFile} disabled={busy} />
          )}

          {source === 'file' && detection.isError && <div className="error-block">{detection.error.message}</div>}
          {source === 'file' && file && detection.isSuccess && !profileId && (
            <div className="error-block">{tr('Не найден профиль принтера в файле')}</div>
          )}
          {!timesValid && (
            <div className="error-block">
              {tr('Часы 0–47; начало дня должно быть раньше ночи, а ночь — раньше горизонта.')}
            </div>
          )}
          {/* Колонка формы узкая: поля идут одной колонкой. */}
          <div className="stack">
            <Field label={tr('Профиль принтера')}>
              <select className="input" value={profileId} disabled>
                <option value="">{profilesLoading ? tr('Загрузка…') : tr('— выберите профиль —')}</option>
                {profiles.map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name} · {profile.bedWidthMm}×{profile.bedDepthMm} {tr('мм')}
                  </option>
                ))}
              </select>
            </Field>
            {clockField('dayStart', tr('Начало дня'))}
            {clockField('nightStart', tr('Начало ночи'))}
            {clockField('horizonEnd', tr('Горизонт'), tr('часы могут быть >24 — это следующий день'))}
            {minutesField(tr('Смена партий, мин'), turnaroundMin, setTurnaroundMin)}
            {minutesField(tr('Подготовка, мин'), prepMin, setPrepMin)}
            <p className="field-hint">
              {tr('Время и расход для всех размеров партии рассчитываются по модели, без нарезки.')}
            </p>
            <AmsCorrectionFields
              available={ams.available}
              on={ams.on}
              onToggle={ams.setOn}
              seconds={ams.seconds}
              onSecondsChange={ams.setSeconds}
              disabled={busy}
            />
          </div>
        </section>
      </form>

      <section className="main-col">
        <div className="action-bar">
          <div className="title">
            <h1>{tr('Расписание на сутки')}</h1>
            <p>{selectedProfile ? selectedProfile.name : tr('Принтер определится по проекту')}</p>
          </div>
          <button type="submit" form={FORM_ID} className="btn btn-primary btn-lg" disabled={!canSubmit}>
            {startMutation.isPending ? <span className="spinner" aria-hidden="true" /> : null}
            {tr('Построить')}
          </button>
        </div>
        {standalone && !jobId && !sourceReady && (
          <div className="card schedule-help">
            <h2>{tr('Начните с готового стола')}</h2>
            <p>
              {tr(
                'Выберите 3MF с одной заполненной пластиной или нажмите «В расписание» после упаковки. Укажите, когда вы можете менять партии. Планировщик подберёт размеры партий и время запуска, включая ночную печать.'
              )}
            </p>
            <button type="button" className="btn" onClick={() => navigate('/pack')}>
              {tr('Открыть упаковщик')}
            </button>
          </div>
        )}
        <SubmissionNotice pending={startMutation.pending} />
        {standalone && !jobId && sourceReady && selectedProfile && (
          <div className="card schedule-help">
            <h2>{tr('Стол готов к планированию')}</h2>
            <p>
              {tr(
                'Укажите, когда сможете сменить партию и к какому часу закончить печать. Нажмите «Построить», чтобы получить расписание и 3MF.'
              )}
            </p>
          </div>
        )}
        {standalone && jobActive && (
          <p className="field-hint">{tr('Расчёт идёт на вашем устройстве. Не закрывайте вкладку до завершения.')}</p>
        )}
        <JobCard
          jobId={jobId}
          onDismiss={() => setJobId(null)}
          job={job}
          pollError={jobQuery.isError ? jobQuery.error : undefined}
          successContent={
            job?.status === 'SUCCEEDED' && job.schedule ? <ScheduleSummary schedule={job.schedule} /> : null
          }
        />
      </section>
    </div>
  );
}
