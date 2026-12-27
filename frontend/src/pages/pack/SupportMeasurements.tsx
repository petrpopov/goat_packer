import { useEffect, useRef, useState } from 'react';
import { tr } from '@/i18n';
import { measurementCount, replaceMeasurements } from '@/compute/localStore';
import { LIBRARY_LIMIT, parseMeasurements } from '@/compute/measurements';

export default function SupportMeasurements() {
  const picker = useRef<HTMLInputElement>(null);
  const [count, setCount] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  useEffect(() => {
    void measurementCount().then(setCount, () => setError(true));
  }, []);

  async function install(file: File | null) {
    setBusy(true);
    setError(false);
    try {
      if (file && file.size > LIBRARY_LIMIT) throw Error('Oversized file');
      const files = file ? parseMeasurements(await file.text()) : {};
      await replaceMeasurements(files);
      setCount(Object.keys(files).length);
    } catch {
      setError(true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="field">
      <span className="field-label">{tr('Замеры поддержек')}</span>
      <span className="field-hint">
        {tr(
          'Выберите JSON с замерами из CLI. Используйте только доверенные файлы. Набор останется в браузере и подойдёт только к исходному проекту и его настройкам.'
        )}
      </span>
      <input
        hidden
        ref={picker}
        type="file"
        accept=".json,application/json"
        onChange={(event) => {
          const input = event.currentTarget;
          const file = input.files?.[0];
          input.value = '';
          if (file) void install(file);
        }}
      />
      {(busy || !!count) && (
        <span className="field-hint" role="status">
          {busy ? tr('Обновляю замеры…') : tr('Наборов в этом браузере: {0}', count ?? 0)}
        </span>
      )}
      <div className="row2">
        <button type="button" className="btn" disabled={busy || count === null} onClick={() => picker.current?.click()}>
          {count ? tr('Заменить') : tr('Импорт JSON')}
        </button>
        {!!count && (
          <button type="button" className="btn" disabled={busy} onClick={() => void install(null)}>
            {tr('Удалить замеры')}
          </button>
        )}
      </div>
      {error && (
        <span className="field-hint" role="alert">
          {tr('Не удалось загрузить замеры. Проверьте JSON и доступ к хранилищу браузера.')}
        </span>
      )}
    </div>
  );
}
