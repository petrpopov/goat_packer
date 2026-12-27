import { standalone } from '@/api/http';
import type { PendingSubmission } from '@/hooks/useJobSubmission';
import { tr } from '@/i18n';
import { useCallback } from 'react';
import type { ReactNode } from 'react';
import { jobLink } from '@/api/services';
import type { JobStage, JobStatusResponse, PackJobInfo } from '@/api/types';
import Icon from '@/components/Icon';
import StatusStrip, { type StripLine } from '@/components/StatusStrip';
import { trackEvent } from '@/privacy/Analytics';
import { pushToast } from '@/store/useToastStore';
import { useUiStore } from '@/store/useUiStore';
import { startDownload } from '@/utils/artifacts';
import { formatBytes, formatHoursMinutes, formatWaitMinutes, objectsText } from '@/utils/format';
import { PRELIMINARY_HINT } from '@/utils/jobs';
import { splitJobError } from '@/utils/jobs';
import { stageClockText, stageElapsed, stripStage } from '@/utils/progress';
import type { PackJob } from './usePackJob';
import type { PrinterSelection } from './usePrinterSelection';
import { isLocalJobId } from '@/compute/localJobs';

/** id формы слева: «Упаковать» в строке статуса отправляет её через атрибут form. */
export const PACK_FORM_ID = 'pack-form';

const Num = ({ children }: { children: ReactNode }) => <span className="num">{children}</span>;

/** Части второй строки через « · ». */
const joinParts = (parts: ReactNode[]) =>
  parts.map((part, index) => (
    <span key={index}>
      {index ? ' · ' : ''}
      {part}
    </span>
  ));

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

/** Время до конца этапа или сколько он уже длится (если у пакера нет оценки). */
const stageClock = (stage: JobStage, receivedAtMs: number | undefined, now: number) =>
  stageClockText(stageElapsed(stage, receivedAtMs, now), stage.expectedSeconds);

function QueueText({ job, position }: { job: JobStatusResponse; position: number | null | undefined }) {
  if (position == null) return <>{tr('ждёт свободного исполнителя')}</>;
  const wait =
    job.status === 'QUEUED' && job.estimatedWaitFromSeconds != null && job.estimatedWaitToSeconds != null ? (
      <>
        {' '}
        {tr('· начнётся через ≈')}<Num>{formatWaitMinutes(job.estimatedWaitFromSeconds, job.estimatedWaitToSeconds)}</Num> {tr('мин')}
      </>
    ) : null;
  return (
    <>
      {tr('место')} <Num>{position}</Num>
      {wait}
    </>
  );
}

/** Тихая иконка слева от кнопок: ссылкой делятся реже, чем скачивают. */
function CopyLinkButton({ jobId }: { jobId: string }) {
  const copy = useCallback(() => {
    navigator.clipboard
      .writeText(jobLink(jobId))
      .then(() => pushToast(tr('Ссылка скопирована'), 'success'))
      .catch(() => pushToast(tr('Не удалось скопировать ссылку'), 'error'));
  }, [jobId]);
  return (
    <button
      type="button"
      className="icon-btn copy-quiet"
      aria-label={tr('Скопировать ссылку на задачу')}
      data-tip={tr('Скопировать ссылку на задачу')}
      data-tip-align="end"
      onClick={copy}
    >
      <Icon name="copy" />
    </button>
  );
}

const Spinner = () => <span className="spinner" aria-hidden="true" />;

// ───── Черновик: файл, его загрузка и определение принтера, готовность ─────

interface DraftStatusProps {
  file: File | null;
  selection: PrinterSelection;
  parsing: boolean;
  canSubmit: boolean;
  submitting: boolean;
  pending: PendingSubmission;
  /** «Упаковать на компьютере» / «Упаковать на сервере» — по выбору «Где считать». */
  submitLabel: string;
}

export function DraftStatusStrip({ file, selection, parsing, canSubmit, submitting, pending, submitLabel }: DraftStatusProps) {
  const { upload, detection, selectedProfile, detectionError } = selection;
  let detail: ReactNode;
  if (pending) detail = <span role="status">{pending.text}</span>;
  else if (!file) detail = standalone ? tr('Откройте STL или 3MF') : tr('Загрузите слева проект .3mf или модель .stl');
  else if (upload)
    detail = (
      <>
        {tr('Загрузка файла ·')} <Num>{Math.round((upload.sent / Math.max(1, upload.total)) * 100)}</Num> %
      </>
    );
  else if (detection === 'detecting') detail = tr('Определяю принтер…');
  else if (parsing) detail = tr('Читаю модель…');
  else if (selectedProfile)
    detail = tr('{0} · рабочая область {1} × {2} мм', selectedProfile.name, selectedProfile.bedWidthMm, selectedProfile.bedDepthMm);
  else detail = detectionError ?? tr('Выберите принтер слева');

  const loading = file !== null && (detection === 'detecting' || parsing);
  const actions = pending ? (
    <button type="button" className="btn btn-lg btn-main btn-cancel" onClick={pending.cancel}>
      <Icon name="stop" />{tr('Отменить')}
    </button>
  ) : loading ? (
    <button type="button" className="btn btn-primary btn-lg btn-main" disabled>
      <Spinner />
      {tr('Загрузка…')}
    </button>
  ) : (
    <button
      type="submit"
      form={PACK_FORM_ID}
      className="btn btn-primary btn-lg btn-main"
      disabled={!canSubmit}
      data-tip={canSubmit ? tr('Разложить объекты на столе') : undefined}
      data-tip-align="end"
    >
      {submitting ? <Spinner /> : null}
      {submitLabel}
    </button>
  );
  return (
    <StatusStrip
      title={<span className="fname">{file ? file.name : tr('Модель не выбрана')}</span>}
      detail={detail}
      line={!pending ? { kind: 'off' } : pending.percent == null
        ? { kind: 'waiting' }
        : { kind: 'progress', percent: pending.percent }}
      actions={actions}
      // У черновика «Инфо» есть, но недоступна: этапов и файлов ещё нет, а текст не прыгает при запуске.
      lead={
        <button type="button" className="info-btn" disabled>
          <Icon name="info" />
          {tr('Инфо')}
        </button>
      }
    />
  );
}

// ───── Открытая задача: имя файла и итог (не меняются), что происходит, действия ─────

interface JobStatusProps {
  jobId: string;
  pack: PackJob;
  /** Имя на случай, если статус ещё не пришёл. */
  fallbackName: string;
  now: number;
  infoOpen: boolean;
  onToggleInfo: () => void;
  onOpenInfo: () => void;
  onRepack: () => void;
  repackDisabled: boolean;
}

interface StripContent {
  detail: ReactNode;
  line: StripLine;
  lineLabel?: string;
  actions: ReactNode;
}

export function JobStatusStrip(props: JobStatusProps) {
  const { jobId, pack, fallbackName, infoOpen, onToggleInfo } = props;
  const send = useUiStore((s) => s.sendToSchedule);
  const scheduleProfile =
    pack.job?.status === 'SUCCEEDED' && pack.job.canManage !== false && !pack.job.params?.customBed && (standalone || !isLocalJobId(jobId))
      ? pack.job.profile?.id
      : null;
  const name = pack.job?.originalName ?? fallbackName;
  // Рядом с именем — сколько объектов на столе (id задачи пользователю ничего не говорит): итог или, пока его
  // нет, число последней раскладки с «≈»; до первой раскладки — ничего.
  const title = (
    <>
      <span className="fname">{name || tr('Задача')}</span>
      {pack.objectCount != null ? (
        <span
          className={pack.countPreliminary ? 'job-id is-preliminary' : 'job-id'}
          title={pack.countPreliminary ? tr(PRELIMINARY_HINT) : undefined}
        >
          {pack.countPreliminary ? '≈ ' : ''}
          {objectsText(pack.objectCount)}
        </span>
      ) : null}
    </>
  );
  const content = useJobStripContent(props);
  return (
    <StatusStrip
      title={title}
      {...content}
      // «Инфо» слева: у задачи — всегда на месте (и после завершения).
      lead={
        <button
          type="button"
          className="info-btn"
          aria-expanded={infoOpen}
          onClick={onToggleInfo}
          data-tip={tr('Этапы, время и файлы задачи')}
        >
          <Icon name="info" />
          {tr('Инфо')}
        </button>
      }
      actions={
        <>
          {/* Задача, посчитанная в браузере, есть только здесь: ссылки на неё нет. */}
          {pack.gone || isLocalJobId(jobId) ? null : <CopyLinkButton jobId={jobId} />}
          {scheduleProfile && (
            <button
              type="button"
              className="btn"
              onClick={() => {
                trackEvent('send_to_schedule');
                send({ packJobId: jobId, profileId: scheduleProfile, originalName: pack.job?.originalName });
              }}
            >
              <Icon name="calendar" />{tr('В расписание')}
            </button>
          )}
          {content.actions}
        </>
      }
    />
  );
}

function useJobStripContent({ jobId, pack, now, infoOpen, onOpenInfo, onRepack, repackDisabled }: JobStatusProps) {
  const newDraft = useUiStore((state) => state.newDraft);
  const { job, query } = pack;

  if (pack.gone) {
    return {
      detail: tr('Задача недоступна: удалена или истёк срок хранения файлов'),
      line: { kind: 'off' },
      actions: (
        <button
          type="button"
          className="btn btn-primary btn-lg btn-main"
          onClick={newDraft}
          data-tip={tr('Начать с чистой формы')}
          data-tip-align="end"
        >
          <Icon name="plus" />
          {tr('Новая упаковка')}
        </button>
      ),
    } satisfies StripContent;
  }
  if (!job) {
    return {
      detail: query.isError && query.error instanceof Error ? query.error.message : tr('Получаю статус задачи…'),
      line: { kind: 'waiting' },
      actions: null,
    } satisfies StripContent;
  }

  const cancel = (
    <button
      type="button"
      className="btn btn-lg btn-main btn-cancel"
      disabled={pack.cancelJob.isPending || job.canManage === false}
      onClick={() => pack.cancelJob.mutate(jobId)}
      data-tip={tr('Отменить задачу')}
      data-tip-align="end"
    >
      <Icon name="stop" />
      {tr('Отменить')}
    </button>
  );
  const status = job.status;

  if (status === 'QUEUED' || status === 'RETRY_WAIT' || status === 'LOST') {
    // Повтор — с причиной от сервера («Сервер перезапускался — задача запущена заново»).
    return {
      detail: joinParts([
        status === 'QUEUED' ? tr('В очереди') : (job.phaseMessage ?? tr('Задача запущена заново')),
        <QueueText key="queue" job={job} position={job.queuePosition} />,
      ]),
      line: { kind: 'waiting' },
      actions: cancel,
    } satisfies StripContent;
  }

  if (status === 'RUNNING' || status === 'FINALIZING') {
    const stage = pack.stage;
    const strip = stage ? stripStage(stage) : null;
    return {
      detail:
        stage && strip
          ? joinParts([
              <>
                {tr('Упаковка · этап')} <Num>{strip.step}</Num> {tr('из')} <Num>{strip.steps}</Num>
              </>,
              lowerFirst(strip.label),
              // Шаг внутри этапа (прогон пробы, вариант зазора): видно, что долгий этап движется.
              ...(strip.sublabel ? [strip.sublabel] : []),
              stageClock(stage, job.receivedAtMs, now),
            ])
          : tr('Запуск упаковки…'),
      line: { kind: 'progress', percent: job.progressPercent },
      lineLabel: strip
        ? tr('{0}{1}, этап {2} из {3}', strip.label, strip.sublabel ? ` (${strip.sublabel})` : '', strip.step, strip.steps)
        : undefined,
      actions: cancel,
    } satisfies StripContent;
  }

  if (status === 'SUCCEEDED' && pack.result) {
    return succeededContent(pack, pack.result, onRepack, repackDisabled);
  }

  // FAILED / CANCELLED / EXPIRED
  const failed = status === 'FAILED';
  return {
    detail: failed ? (
      <>
        <span className="err">
          {tr('Не удалось:')} {job.error ? splitJobError(job.error).headline : tr('задача завершилась с ошибкой')}
        </span>{' '}
        ·{' '}
        <button type="button" className="linkish" aria-expanded={infoOpen} onClick={onOpenInfo}>
          {tr('подробности')}
        </button>
      </>
    ) : status === 'CANCELLED' ? (
      tr('Задача отменена')
    ) : (
      tr('Срок хранения истёк')
    ),
    line: { kind: failed ? 'fail' : 'off' },
    actions: (
      <button
        type="button"
        className="btn btn-primary btn-lg btn-main"
        onClick={onRepack}
        disabled={repackDisabled}
        data-tip={tr('Те же файл и параметры — можно поправить перед запуском')}
        data-tip-align="end"
      >
        <Icon name="refresh" />
        {tr('Упаковать заново')}
      </button>
    ),
  } satisfies StripContent;
}

/** «Готово: N на столе», на что рассчитан стол и, если стол резался под окно печати, время печати. */
function succeededContent(pack: PackJob, result: PackJobInfo, onRepack: () => void, repackDisabled: boolean): StripContent {
  const { plateFile } = pack;
  const parts: ReactNode[] = [<>{tr('Готово:')} {objectsText(result.objectCount)} {tr('на столе')}</>];
  if (result.targetSlicer) parts.push(<>{tr('рассчитано на')} {result.targetSlicer}</>);
  if (result.supportSource === 'model' && result.supportsDetected && !result.supportModel) {
    parts.push(<>{tr('Поддержки рассчитаны по модели, без замеров. Проверьте нарезку.')}</>);
  }
  if (result.supportSource === 'probe') {
    parts.push(<>{tr('Поддержки измерены пробной нарезкой одной детали. Готовый стол проверьте в слайсере.')}</>);
  }
  if (result.supportModel === 'tree_organic_measured') {
    parts.push(<>{tr('Использованы сохранённые замеры поддержек. Проверьте итоговую нарезку.')}</>);
  }
  if (result.supportModel === 'tree_hybrid_measured') {
    parts.push(<>{tr('Tree Hybrid: использованы сохранённые измерения поддержек. Стол не проверен нарезкой.')}</>);
  }
  if (result.supportModel === 'tree_hybrid_envelope') {
    parts.push(<>{tr('Tree Hybrid: поддержки рассчитаны по модели. Проверьте нарезку в Bambu Studio перед печатью.')}</>);
  }
  if (result.supportModel === 'organic_angle_refit' || result.supportModel === 'independent_tree_envelope') {
    parts.push(<>{tr('Поддержки рассчитаны по модели, без замеров. Проверьте нарезку.')}</>);
  }
  if (result.autoTowerWidthMm != null) parts.push(<>{tr('Ширина башни: {0} мм', result.autoTowerWidthMm)}</>);
  if (result.orientationDeg != null) parts.push(<>{tr('подобранный угол')} {result.orientationDeg}°</>);
  if (result.precision === 'fast') parts.push(<>{tr('быстрый расчёт')}</>);
  if (result.time) {
    parts.push(<>{result.time.source === 'model' ? tr('прогноз печати') : tr('печать')} ≈{formatHoursMinutes(result.time.correctedSeconds)}</>);
    if (result.time.windowHours != null)
      parts.push(
        <>
          {tr('окно')} <Num>{result.time.windowHours}</Num> {tr('ч:')} <Num>{result.time.chosenCount}</Num> {tr('из')}{' '}
          <Num>{result.time.fullCount}</Num>
        </>
      );
  }
  const line: StripLine = { kind: 'ok' };
  return {
    detail: joinParts(parts),
    line,
    actions: (
      <>
        <button
          type="button"
          className="btn"
          onClick={onRepack}
          disabled={repackDisabled}
          data-tip={tr('Те же файл и параметры — можно поправить перед запуском')}
        >
          <Icon name="refresh" />
          {tr('Упаковать заново')}
        </button>
        <button
          type="button"
          className="btn btn-primary btn-lg btn-main"
          disabled={!plateFile}
          onClick={() => {
            if (plateFile) {
              trackEvent('download_3mf');
              startDownload(plateFile);
            }
          }}
          data-tip={plateFile ? `${plateFile.name} · ${formatBytes(plateFile.sizeBytes)}` : undefined}
          data-tip-align="end"
        >
          <Icon name="download" />
          {tr('Скачать 3MF')}
        </button>
      </>
    ),
  };
}
