import { useCallback, useEffect, useRef, useState } from 'react';
import { useStore } from 'zustand';
import { language } from '@/i18n';
import { pushToast } from '@/store/useToastStore';

export type SampleKey = 'tag' | 'supports';

const SAMPLES: Record<SampleKey, { file: string; path: string }> = {
  tag: { file: 'goat-tag.3mf', path: '/free/goat-tag.3mf' },
  supports: { file: 'goat-demo-supports.3mf', path: '/free/goat-demo-supports.3mf' },
};

function parseSampleKey(raw: string | null | undefined): SampleKey | null {
  return raw === 'tag' || raw === 'supports' ? raw : null;
}

/** Public samples, never the owner's production 3MF. */
export default function SampleProject({
  onSelect,
  sample,
}: {
  onSelect: (file: File) => void;
  sample?: SampleKey;
}) {
  const loc = useStore(language);
  const [loading, setLoading] = useState<SampleKey | null>(null);
  const autoLoaded = useRef(false);

  const load = useCallback(
    async (key: SampleKey) => {
      const target = SAMPLES[key];
      setLoading(key);
      try {
        const response = await fetch(target.path);
        if (!response.ok) throw new Error();
        onSelect(new File([await response.blob()], target.file, { type: 'model/3mf' }));
      } catch {
        pushToast(loc === 'en' ? 'Failed to open sample' : 'Не удалось открыть пример', 'error');
      } finally {
        setLoading(null);
      }
    },
    [loc, onSelect]
  );

  useEffect(() => {
    if (autoLoaded.current) return;
    const fromQuery =
      typeof window !== 'undefined'
        ? parseSampleKey(new URLSearchParams(window.location.search).get('sample'))
        : null;
    const initial = parseSampleKey(sample) ?? fromQuery;
    if (!initial) return;
    autoLoaded.current = true;
    void load(initial);
  }, [load, sample]);

  const busy = loading !== null;
  return (
    <div className="sample-projects" style={{ display: 'grid', gap: '8px' }}>
      <button className="btn btn-block" type="button" onClick={() => void load('tag')} disabled={busy}>
        {loc === 'en'
          ? 'Open sample · Flat charm (fast ~4s test)'
          : 'Открыть пример · Плоский брелок (быстрый тест ~4 с)'}
      </button>
      <button className="btn btn-block" type="button" onClick={() => void load('supports')} disabled={busy}>
        {loc === 'en'
          ? 'Open sample · 3D figurine with tree supports'
          : 'Открыть пример · 3D-фигурка с древовидными поддержками'}
      </button>
      <p className="field-hint">
        {loc === 'en'
          ? 'The 3D sample is a simplified unpainted low-poly demo mesh for Snapmaker U1.'
          : '3D-пример — упрощённая неокрашенная low-poly демо-модель для Snapmaker U1.'}
      </p>
    </div>
  );
}
