import { useState } from 'react';
import { tr } from '@/i18n';
import { pushToast } from '@/store/useToastStore';

/** A public sample, never the owner's production 3MF. */
export default function SampleProject({ onSelect }: { onSelect: (file: File) => void }) {
  const [loading, setLoading] = useState(false);
  async function load() {
    setLoading(true);
    try {
      const response = await fetch('/free/goat-tag.3mf');
      if (!response.ok) throw new Error();
      onSelect(new File([await response.blob()], 'goat-tag.3mf', { type: 'model/3mf' }));
    } catch {
      pushToast(tr('Не удалось открыть пример'), 'error');
    } finally {
      setLoading(false);
    }
  }
  return (
    <button className="btn btn-block" type="button" onClick={() => void load()} disabled={loading}>
      {tr('Попробовать пример · Snapmaker U1')}
    </button>
  );
}
