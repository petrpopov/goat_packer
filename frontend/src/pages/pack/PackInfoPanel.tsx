import { tr } from '@/i18n';
import type { JobStage, JobStatusResponse } from '@/api/types';
import JobError from '@/components/JobError';
import JobFiles from '@/components/JobFiles';
import ScenePopover from '@/components/ScenePopover';
import { formatDuration, objectsText } from '@/utils/format';
import { PRELIMINARY_HINT, isActiveStatus } from '@/utils/jobs';
import { stageElapsed, stageRows } from '@/utils/progress';
import { ThreadStatus } from './ThreadControls';
import type { PackJob } from './usePackJob';

/** Панель «Инфо» поверх сцены: этапы задачи с длительностями, ошибка, файлы. */
export default function PackInfoPanel({
  jobId,
  job,
  pack,
  now,
  onClose,
}: {
  jobId: string;
  job: JobStatusResponse;
  pack: PackJob;
  now: number;
  onClose: () => void;
}) {
  const active = isActiveStatus(job.status);
  return (
    <ScenePopover title={tr('Задача #{0}', jobId.slice(0, 8))} onClose={onClose}>
      {job.execution && <p className="info-note"><ThreadStatus job={job} details /></p>}
      {job.status === 'RETRY_WAIT' || job.status === 'LOST' ? (
        <p className="hint info-note">{job.phaseMessage ?? tr('Задача запущена заново')}{tr(': этапы начнутся сначала.')}</p>
      ) : null}
      {pack.stage ? (
        <StageList
          stage={pack.stage}
          running={pack.running}
          failed={job.status === 'FAILED'}
          elapsedNow={stageElapsed(pack.stage, job.receivedAtMs, now)}
          finishedAt={job.finishedAt}
          layoutObjects={pack.objectCount}
          layoutPreliminary={pack.countPreliminary}
        />
      ) : (
        <p className="hint">{active ? tr('Этапы появятся, когда задача начнётся.') : tr('Этапов нет.')}</p>
      )}
      {job.status === 'FAILED' && job.error ? <JobError error={job.error} /> : null}
      {!active ? (
        <>
          <div className="group-title">{tr('Файлы')}</div>
          <JobFiles artifacts={job.artifacts} expiresAt={job.expiresAt} />
        </>
      ) : null}
    </ScenePopover>
  );
}

/** Этапы с длительностями: пройденные, текущий (со спиннером и тикающим временем) и ещё предстоящие. */
function StageList({
  stage,
  running,
  failed,
  elapsedNow,
  finishedAt,
  layoutObjects = null,
  layoutPreliminary = false,
}: {
  stage: JobStage;
  running: boolean;
  failed: boolean;
  elapsedNow: number;
  finishedAt: string | null;
  /** Объектов в раскладке — у последнего этапа раскладки, как только он начался. */
  layoutObjects?: number | null;
  layoutPreliminary?: boolean;
}) {
  const rows = stageRows(stage, {
    running,
    failed,
    elapsedNow,
    finishedAtMs: finishedAt ? Date.parse(finishedAt) : null,
  });
  const lastLayoutRow = rows.reduce(
    (last, row, index) => (row.state !== 'pending' && isLayoutStage(row.key) ? index : last),
    -1
  );
  return (
    <ol className="stage-list">
      {rows.map((row, index) => (
        <li key={row.key} className={row.state}>
          {row.state === 'current' ? <span className="spin" aria-hidden="true" /> : <i aria-hidden="true" />}
          {/* Шаг идущего этапа или итог пройденного — второй строкой, чтобы длинная подпись не теснила время. */}
          <span className="stage-name">
            {row.label}
            {row.note ? <span className="stage-sub">{row.note}</span> : null}
          </span>
          {index === lastLayoutRow && layoutObjects != null ? (
            <span className="stage-note" title={layoutPreliminary ? tr(PRELIMINARY_HINT) : undefined}>
              {layoutPreliminary ? '≈ ' : ''}
              {objectsText(layoutObjects)}
            </span>
          ) : null}
          <span className="t">{row.seconds == null ? '' : formatDuration(row.seconds)}</span>
        </li>
      ))}
    </ol>
  );
}

/** Этапы, после которых у пакера есть раскладка: строка «Раскладка»/«Перепаковка» (ключ — id этапа). */
function isLayoutStage(rowKey: string): boolean {
  const id = rowKey.split(':')[0];
  return id === 'packing' || id === 'repacking';
}
