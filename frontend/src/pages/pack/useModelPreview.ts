import { tr } from '@/i18n';
import { useEffect, useState } from 'react';
import type { ModelMesh } from '@/scene/model3d';
import { parseModelInWorker, PREVIEW_MAX_BYTES } from '@/scene/parseModelAsync';
import { pushToast } from '@/store/useToastStore';
import { errorMessage } from '@/utils/jobs';

/**
 * Предпросмотр модели в сцене разбирается в браузере из того же файла, что уйдёт на сервер —
 * в воркере, чтобы разбор крупного 3MF не замораживал страницу. Слишком большой файл не разбирается.
 */
export function useModelPreview(file: File | null): { model: ModelMesh | null; parsing: boolean; tooLarge: boolean } {
  // При смене адреса нельзя даже на один кадр расставить предыдущую модель по новым позициям.
  const [result, setResult] = useState<{ file: File; model: ModelMesh | null } | null>(null);
  const tooLarge = file !== null && file.size > PREVIEW_MAX_BYTES;

  useEffect(() => {
    let cancelled = false;
    let cancelParse: (() => void) | null = null;
    setResult(null);
    if (!file || file.size > PREVIEW_MAX_BYTES) return;
    file
      .arrayBuffer()
      .then((buffer) => {
        if (cancelled) return null;
        const parse = parseModelInWorker(file.name, buffer);
        cancelParse = parse.cancel;
        return parse.promise;
      })
      .then((mesh) => {
        if (!cancelled && mesh) setResult({ file, model: mesh });
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setResult({ file, model: null });
        pushToast(errorMessage(error, tr('Не удалось прочитать модель')), 'error');
      });
    return () => {
      cancelled = true;
      cancelParse?.();
    };
  }, [file]);

  const current = result?.file === file ? result : null;
  return { model: current?.model ?? null, parsing: file !== null && !tooLarge && !current, tooLarge };
}
