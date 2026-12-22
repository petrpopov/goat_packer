import { useStore } from 'zustand';
import { language, setLanguage } from '@/i18n';

export default function LanguageSwitch() {
  const current = useStore(language);
  const next = current === 'ru' ? 'en' : 'ru';
  const label = next === 'en' ? 'Switch to English' : 'Переключить на русский';
  return (
    <button type="button" className="icon-btn language-switch" lang={next} aria-label={label}
      title={label} onClick={() => setLanguage(next)}>
      {next.toUpperCase()}
    </button>
  );
}
