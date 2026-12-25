import { locale, tr } from '@/i18n';
import { lazy, Suspense, useMemo, useRef, useState } from 'react';
import type { DragEvent, ReactNode } from 'react';
import type { PrinterProfile } from '@/api/types';
import ErrorBoundary from '@/components/ErrorBoundary';
import Icon from '@/components/Icon';
import { sceneLayout } from '@/scene/layout';
import type { ModelMesh } from '@/scene/model3d';
import { pushToast } from '@/store/useToastStore';
import { sceneClip } from '@/utils/progress';
import SampleProject from './SampleProject';
import type { PackJob } from './usePackJob';

// three.js тяжёлый: сцена грузится отдельным чанком, только когда известен профиль.
// Одна повторная попытка: сетевой сбой при загрузке чанка иначе сразу уводит в заглушку.
const BedScene = lazy(() => import('@/scene/BedScene').catch(() => import('@/scene/BedScene')));

const HINT_CONTROLS = 'колесо — масштаб, перетаскивание — поворот, правая кнопка — сдвиг';

interface PackSceneProps {
  /** Принтер сцены; null — стола ещё нет (заглушка). */
  profile: PrinterProfile | null;
  model: ModelMesh | null;
  /** Файл слишком большой для предпросмотра. */
  modelTooLarge: boolean;
  pack: PackJob;
  /** Текст поверх сцены со спиннером, пока её нечем заполнить; null — нет. */
  busyText: string | null;
  /** Беда со сценой (файл задачи недоступен) — поверх сцены с иконкой; null — нет. */
  failedText: string | null;
  /** Панель поверх сцены («Инфо»). */
  overlay?: ReactNode;
  /** Выбор файла перетаскиванием или кликом по пустой сцене. */
  onFileChange?: (file: File | null) => void;
}

/** Стол принтера с моделью и раскладкой задачи, подписи и оверлеи поверх него. */
export default function PackScene({
  profile,
  model,
  modelTooLarge,
  pack,
  busyText,
  failedText,
  overlay,
  onFileChange,
}: PackSceneProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragOver, setDragOver] = useState(false);

  const acceptDrop = (candidate: File | undefined) => {
    if (!candidate || !onFileChange) return;
    const lower = candidate.name.toLowerCase();
    if (!lower.endsWith('.3mf') && !lower.endsWith('.stl')) {
      pushToast(tr('Выберите .3mf или .stl'), 'error');
      return;
    }
    if (candidate.size === 0) {
      pushToast(tr('Файл пуст'), 'error');
      return;
    }
    onFileChange(candidate);
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragOver(false);
    acceptDrop(event.dataTransfer.files?.[0]);
  };
  const { job, running } = pack;
  // Ссылка на layout стабильна между опросами (structural sharing react-query) — сцена не перестраивается зря.
  const jobLayout = job?.layout;
  const referenceAngle = job?.pack?.orientationDeg ?? 0;
  const placed = useMemo(() => sceneLayout(jobLayout, referenceAngle), [jobLayout, referenceAngle]);
  const mode = running ? 'running' : job?.status === 'SUCCEEDED' ? 'done' : 'idle';
  /** Идёт перебор раскладок, позиций ещё нет: на столе мелькают проекции модели. */
  const searching = running && job?.stage?.id === 'packing' && placed.placements.length === 0;
  const clip = running && job?.stage ? sceneClip(job.stage.id, job.progressPercent) : 1;
  // Слишком большой файл — без предпросмотра (без тоста: упаковать его всё равно можно).
  const caption = modelTooLarge
    ? tr('Модель слишком большая для предпросмотра')
    : searching
      ? tr('поиск раскладки')
      : model
        ? tr(HINT_CONTROLS)
        : '';

  return (
    <div className="scene-wrap">
      {profile ? (
        <ErrorBoundary
          fallback={
            <div className="scene scene-fallback">
              {tr('Не удалось показать стол: браузер без WebGL или устаревшая версия страницы — обновите страницу')}
            </div>
          }
        >
          <Suspense fallback={<div className="scene" />}>
            <BedScene
              key={locale()}
              profile={profile}
              model={model}
              mode={mode}
              clip={clip}
              searching={searching}
              caption={caption}
              placements={placed.placements}
              footprintLoops={placed.footprintLoops}
              tower={placed.tower}
              usableOverride={placed.bed}
              readout={model ? tr('Модель: {0} мм', model.size.map((v) => Math.round(v)).join(' × ')) : ''}
              objectCount={pack.objectCount}
              countPreliminary={pack.countPreliminary}
            />
          </Suspense>
        </ErrorBoundary>
      ) : (
        <div
          className={`scene scene-empty${dragOver ? ' is-drag' : ''}`}
          onDragOver={(e) => {
            if (!onFileChange) return;
            e.preventDefault();
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={handleDrop}
        >
          {busyText ? null : (
            <div className="scene-empty-inner">
              <p>{tr('Перетащите STL или 3MF сюда, выберите принтер и нажмите «Упаковать».')}</p>
              {onFileChange && (
                <div className="scene-empty-actions">
                  <button type="button" className="btn btn-primary" onClick={() => inputRef.current?.click()}>
                    {tr('Выбрать файл')}
                  </button>
                  <SampleProject onSelect={onFileChange} />
                  <input
                    ref={inputRef}
                    type="file"
                    accept=".3mf,.stl"
                    className="file-drop-input"
                    onChange={(e) => {
                      acceptDrop(e.target.files?.[0]);
                      e.target.value = '';
                    }}
                  />
                </div>
              )}
            </div>
          )}
        </div>
      )}
      {busyText || failedText ? (
        <div className="scene-busy" aria-live="polite">
          <span>
            {busyText ? <span className="spinner" aria-hidden="true" /> : <Icon name="alert" />}
            {busyText ?? failedText}
          </span>
        </div>
      ) : null}
      {overlay}
    </div>
  );
}
