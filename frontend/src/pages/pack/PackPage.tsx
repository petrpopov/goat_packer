import { standalone } from '@/api/http';
import { useJobSubmission } from '@/hooks/useJobSubmission';
import { tr } from '@/i18n';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { fetchPackerProfile, startPackJob } from '@/api/services';
import type { PrinterProfile } from '@/api/types';
import { isLocalJobId, localParamsView, startLocalPack } from '@/compute/localJobs';
import Icon from '@/components/Icon';
import { useAmsCorrection } from '@/hooks/useAmsCorrection';
import { useNow } from '@/hooks/useNow';
import { useProfiles } from '@/hooks/useProfiles';
import CalibrationPage from '@/pages/CalibrationPage';
import { trackEvent } from '@/privacy/Analytics';
import { useUiStore } from '@/store/useUiStore';
import { isActiveStatus } from '@/utils/jobs';
import { effectiveSlicer, slicerOptions, type CustomBedInput } from '@/utils/printers';
import { DEFAULT_PACK_FORM, EMPTY_BED, newLocalFile, packFormData, packRequestParts } from './packFormValues';
import type { PackFormValues } from './packFormValues';
import { rememberJobInput } from './jobWorkspace';
import PackForm from './PackForm';
import PackInfoPanel from './PackInfoPanel';
import PackScene from './PackScene';
import GoatPreview from './GoatPreview';
import { packDraftSource, tagSampleOptions } from './packSamples';
import { DraftStatusStrip, JobStatusStrip } from './PackStatusStrip';
import { useModelPreview } from './useModelPreview';
import { ThreadStatus } from './ThreadControls';
import { useComputePlace } from './useComputePlace';
import { usePackJob } from './usePackJob';
import { usePrinterSelection } from './usePrinterSelection';

/**
 * Упаковка: черновик (/pack — файл, принтер, параметры) или открытая задача (/pack/<id> — её ход,
 * стол, итог; форма только для чтения). Страница смонтирована всегда: задача переживает переходы.
 */
export default function PackPage() {
  const client = useQueryClient();
  const navigate = useUiStore((state) => state.navigate);
  // Открытая задача — адрес /pack/<id>: при запуске, по ссылке и из списка задач.
  const jobId = useUiStore((state) => state.packJobId);
  const calibOpen = useUiStore((state) => state.calibOpen);
  const setCalibOpen = useUiStore((state) => state.setCalibOpen);
  const draftNonce = useUiStore((state) => state.draftNonce);

  const route = useUiStore((state) => state.route);
  const { printer, sample } = packDraftSource(route, typeof location === 'undefined' ? '' : location.search, standalone);
  const tag = useQuery(tagSampleOptions(sample));
  const [draftFile, setFile] = useState<File | null>(null);
  const file = sample === 'tag' ? (tag.data ?? null) : sample === 'goat' ? null : draftFile;
  const [draftValues, setDraftValues] = useState<PackFormValues>(DEFAULT_PACK_FORM);
  const update = useCallback(
    <K extends keyof PackFormValues>(key: K, value: PackFormValues[K]) =>
      setDraftValues((current) => ({ ...current, [key]: value })),
    []
  );
  const setBed = useCallback((bed: CustomBedInput) => update('bed', bed), [update]);
  /** Выбор в PrinterPicker (id или CUSTOM_PRINTER); переживает смену файла, определение по 3MF его перекрывает. */
  const [picked, setPicked] = useState(printer);
  /** Панель «Инфо» поверх сцены: этапы задачи и проверки, ошибка, файлы. */
  const [infoOpen, setInfoOpen] = useState(false);

  useEffect(() => {
    if (printer) setPicked(printer);
  }, [printer]);

  const openedSample = sample === 'tag' && !tag.isSuccess ? null : sample;
  const trackedSample = useRef<string | null>(null);
  useEffect(() => {
    if (openedSample && trackedSample.current !== openedSample) trackEvent('open_sample');
    trackedSample.current = openedSample;
  }, [openedSample]);

  // «Упаковка» в меню и «Новая упаковка» — чистый черновик: файл и стол прошлой упаковки не переносятся.
  useEffect(() => {
    if (draftNonce === 0) return;
    setFile(null);
    setBed(EMPTY_BED);
    update('extraRotationDeg', '');
  }, [draftNonce, setBed, update]);

  const { profiles, loading: profilesLoading } = useProfiles(true);
  const selection = usePrinterSelection({ file, picked, profiles, bed: draftValues.bed, setBed });
  const pack = usePackJob(jobId);
  const { job, workspace } = pack;
  const viewing = workspace !== null;
  const {
    file: shownFile,
    profile,
    values,
    custom,
  } = workspace ?? {
    file,
    profile: selection.selectedProfile,
    values: draftValues,
    custom: selection.custom,
  };
  const params = job?.params;
  const preview = useModelPreview(shownFile);

  // Калибровка нужна только для коррекции внутри окна: без окна панель закрывается.
  useEffect(() => {
    if (!values.windowOn) setCalibOpen(false);
  }, [values.windowOn, setCalibOpen]);

  const slicerChoices = profile ? slicerOptions(profile) : [];
  const stlSlicer = !standalone && !viewing && selection.stl && profile ? effectiveSlicer(slicerChoices, values.slicer) : null;
  const slicerField = viewing
    ? values.slicer
      ? { options: slicerChoices, value: values.slicer }
      : null
    : stlSlicer
      ? { options: slicerChoices, value: stlSlicer }
      : null;

  const draftAms = useAmsCorrection(profile);
  const ams = params
    ? {
        ...draftAms,
        on: params.amsCorrection,
        seconds: params.changeSeconds == null ? '' : String(params.changeSeconds),
      }
    : draftAms;
  const plainStl = standalone && selection.stl;
  const requestedValues = plainStl ? { ...values, towerWidth:'',supportOverlap:'',precision:'precise' as const } : values;
  const parts = packRequestParts(requestedValues, {
    nozzleCleanAvailable: profile === null || profile.supportsNozzleClean,
    ams,
  });

  const computePlace = useComputePlace({
    autoOrient: values.autoOrient,
    ready: !viewing && file !== null && selection.detection === 'ok' && !preview.parsing,
    profileId: viewing || selection.custom ? null : selection.profileId,
    precision: values.precision,
    stl: selection.stl,
    needsSupportProbes: selection.needsSupportProbes,
    custom: selection.custom,
  });

  const startMutation = useJobSubmission(
    async (form, flow) => {
      if (!standalone && computePlace.place !== 'local') return startPackJob(form, flow);
      // Free ships the catalog with the app; the portal serves individual profiles.
      const profile = selection.selectedProfile as PrinterProfile;
      const packerProfile = await fetchPackerProfile(profile.id, stlSlicer, undefined, selection.alias);
      const jobId = startLocalPack({ execution: computePlace.plan.execution, file: file!, form, profile, params: localParamsView(form), packerProfile });
      return { jobId };
    },
    (response, submitted) => {
      // Строка статуса сама показывает запуск — без тоста; у задачи сразу свой адрес.
      rememberJobInput(client, response.jobId, submitted);
      navigate(`/pack/${response.jobId}`);
    },
  );

  // A fresh draft must not be replaced later by the previous draft's queued upload.
  const cancelSubmission = startMutation.cancel;
  useEffect(() => {
    if (draftNonce !== 0) cancelSubmission();
  }, [draftNonce, cancelSubmission]);

  const canSubmit =
    file !== null &&
    // Свой стол: selectedProfile есть, только когда все размеры в границах (parseCustomBed).
    selection.selectedProfile !== null &&
    parts.valid &&
    (!standalone || (computePlace.localReady && !preview.parsing)) &&
    selection.detection === 'ok' &&
    !viewing &&
    !startMutation.isPending;

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!canSubmit || !file) return;
    const target =
      selection.custom && selection.customBed
        ? ({ kind: 'custom', bed: selection.customBed } as const)
        : ({ kind: 'profile', profileId: selection.profileId } as const);
    const form = packFormData(file, requestedValues, target, parts, stlSlicer);
    if (standalone || (computePlace.shown && computePlace.place === 'local')) form.delete('supportMethod');
    startMutation.mutate(form);
  };

  /** Новый файл — новая упаковка: открытая задача к нему не относится (идущая продолжает работать). */
  const handleFileChange = (next: File | null) => {
    // A previous project's extra pair may not be measured for this file.
    if (standalone && next) setDraftValues((current) => newLocalFile(current, next.name));
    else if (file || viewing) update('extraRotationDeg', '');
    setFile(next);
    // Размеры своего стола от прошлого файла к новому не относятся: стол проекта нового 3MF заполнит их снова.
    setBed(EMPTY_BED);
    if (next) {
      trackEvent(next.name.toLowerCase().endsWith('.stl') ? 'open_stl' : 'open_3mf');
    }
    if (viewing) navigate('/pack');
    else if (sample) navigate('/pack', { replace: true });
  };
  /** Только «Упаковать заново» переносит вход и параметры открытой задачи в черновик. */
  const repack = () => {
    if (!workspace?.file) return;
    setFile(workspace.file);
    setPicked(profile?.id ?? null);
    setDraftValues(values);
    if (params) {
      draftAms.setOn(ams.on);
      if (ams.on) draftAms.setSeconds(ams.seconds);
    }
    navigate('/pack');
  };
  const repackDisabled = !workspace?.file;

  const busy = pack.active || startMutation.isPending;
  const now = useNow(pack.running);
  const trackedDone = useRef<string | null>(null);
  useEffect(() => {
    if (jobId && job?.status === 'SUCCEEDED' && trackedDone.current !== jobId) {
      trackedDone.current = jobId;
      trackEvent('pack_done');
    }
  }, [jobId, job?.status]);
  const closeInfo = useCallback(() => setInfoOpen(false), []);
  /** Файл задачи не скачался (истёк срок хранения, нет сети): сцена без модели — сказать прямо. */
  const sceneFailed = viewing && pack.input.isError ? tr('Файл задачи недоступен — стол без модели') : null;
  /** Текст поверх сцены, пока её нечем заполнить. */
  const sceneBusy = sceneFailed
    ? null
    : viewing && pack.query.isPending
      ? tr('Загружаю задачу…')
      : viewing && pack.input.isPending && job?.kind === 'pack'
        ? tr('Загружаю файл задачи…')
        : preview.parsing
          ? tr('Читаю модель…')
          : !viewing && file && selection.detection === 'detecting' && !profile
            ? tr('Определяю принтер…')
            : null;

  if (sample === 'goat') return <GoatPreview printer={printer} onFileChange={handleFileChange} />;

  return (
    <div className={`work${calibOpen ? ' with-side' : ''}`}>
      <PackForm
        values={requestedValues}
        slicer={slicerField}
        update={update}
        shownFile={shownFile}
        onFileChange={handleFileChange}
        busy={busy}
        locked={viewing || startMutation.isPending || selection.detection === 'detecting'}
        viewing={viewing}
        profile={profile}
        custom={custom}
        parsing={preview.parsing}
        selection={selection}
        profiles={profiles}
        profilesLoading={profilesLoading}
        onPick={setPicked}
        parts={parts}
        ams={ams}
        onCalibrate={() => setCalibOpen(!calibOpen)}
        onSubmit={handleSubmit}
        computePlace={computePlace}
        repack={
          viewing && job && !isActiveStatus(job.status) ? (
            // Параметры задачи слева только для чтения; поменять их — здесь же, новой упаковкой.
            <div className="repack">
              <button type="button" className="btn btn-block" onClick={repack} disabled={repackDisabled}>
                <Icon name="refresh" />
                {tr('Упаковать заново')}
              </button>
              <span className="field-hint">{tr('Тот же файл, параметры снова можно менять. Получится новая задача.')}</span>
            </div>
          ) : null
        }
      />

      <section className="main-col">
        {jobId !== null ? (
          <JobStatusStrip
            jobId={jobId}
            pack={pack}
            fallbackName={shownFile?.name ?? ''}
            now={now}
            infoOpen={infoOpen}
            onToggleInfo={() => setInfoOpen((open) => !open)}
            onOpenInfo={() => setInfoOpen(true)}
            onRepack={repack}
            repackDisabled={repackDisabled}
          />
        ) : sample === 'tag' && !file ? (
          <div className="sample-status" role="status">
            {tag.isError ? (
              <>
                <h1>{tr('Не удалось открыть пример')}</h1>
                <button type="button" className="btn" onClick={() => void tag.refetch()}>
                  {tr('Повторить')}
                </button>
              </>
            ) : (
              <h1>{tr('Загрузка…')}</h1>
            )}
          </div>
        ) : (
          <DraftStatusStrip
            file={file}
            selection={selection}
            parsing={preview.parsing}
            canSubmit={canSubmit}
            submitting={startMutation.isPending}
            pending={startMutation.pending}
            submitLabel={
              computePlace.shown
                ? computePlace.place === 'local'
                  ? tr('Упаковать на компьютере')
                  : tr('Упаковать на сервере')
                : tr('Упаковать')
            }
          />
        )}
        {isLocalJobId(jobId) && job ? (
          <div className="local-note" role="note">
            {job.execution && <><ThreadStatus job={job} /> · </>}
            {isActiveStatus(job.status)
              ? tr('Не закрывайте вкладку до конца расчёта.')
              : tr('Задача и файлы — в разделе «Мои задачи» в этом браузере.')}
          </div>
        ) : null}
        <PackScene
          profile={profile}
          model={preview.model}
          modelTooLarge={preview.tooLarge}
          pack={pack}
          busyText={sceneBusy}
          failedText={sceneFailed}
          onFileChange={viewing || busy ? undefined : handleFileChange}
          overlay={
            infoOpen && jobId !== null && job ? (
              <PackInfoPanel jobId={jobId} job={job} pack={pack} now={now} onClose={closeInfo} />
            ) : null
          }
        />
      </section>

      {/* Скрыта, а не размонтирована: jobId калибровки живёт в её состоянии и терялся при закрытии. */}
      <aside className="side-col" hidden={!calibOpen}>
        {!standalone && <CalibrationPage embedded onClose={() => setCalibOpen(false)} />}
      </aside>
    </div>
  );
}
