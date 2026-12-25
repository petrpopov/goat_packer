import { afterEach, expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { splitJobError } from '../src/utils/jobs';
import { english } from '../src/i18n/en';
import { resolveLocale, serverText, setLanguage, tr } from '../src/i18n';
import { formatHoursMinutes, objectsText } from '../src/utils/format';
import { stepLabel } from '../src/utils/stageDetail';
import LandingPage from '../src/pages/portal/LandingPage';
import FileDrop from '../src/components/FileDrop';
import StatusPill from '../src/components/StatusPill';
import LanguageSwitch from '../src/components/LanguageSwitch';

afterEach(() => setLanguage('ru'));

test('explicit choice wins over browser language; non-Russian browsers use English', () => {
  expect(resolveLocale(null, 'ru-RU')).toBe('ru');
  expect(resolveLocale(null, 'ja-JP')).toBe('en');
  expect(resolveLocale('ru', 'en-US')).toBe('ru');
  expect(resolveLocale('en', 'ru')).toBe('en');
  expect(resolveLocale('invalid', 'ru')).toBe('ru');
});

test('same data renders in both languages and filenames are never translated', () => {
  const view = () => renderToStaticMarkup(
    <>
      <LandingPage member={false} />
      <StatusPill status="SUCCEEDED" />
      <LanguageSwitch />
      <FileDrop file={new File(['test'], 'Коза.3mf')} onFileChange={() => {}} />
    </>
  );
  setLanguage('en');
  const html = view();
  expect(html).toContain('One model. A full plate.');
  expect(html).toContain('Completed');
  expect(html).toContain('Коза.3mf');
  expect(html.replaceAll('Коза.3mf', '').replaceAll('Переключить на русский', '')).not.toMatch(/[а-яё]/i);
  expect(stepLabel('packing', {resolution_mm: 0.25})).toBe('grid: 0.25 mm');
  expect(objectsText(1)).toBe('1 object');
  expect(objectsText(21)).toBe('21 objects');
  expect(formatHoursMinutes(3900)).toBe('1 h 05 min');
  expect(serverText('Имя занято')).toBe('Username taken');
  expect(serverText('Коза.3mf')).toBe('Коза.3mf');
  expect(tr('Файл больше {0} МБ', 200)).toBe('The file exceeds 200 MB');
  setLanguage('ru');
  expect(objectsText(21)).toBe('21 объект');
  expect(view()).toContain('Одна модель. Полный стол.');
  expect(view()).toContain('Готово');
});

test('English translations retain all substitution slots', () => {
  const slots = (text: string) => (text.match(/\{\d+\}/g) ?? []).sort();
  const invalid = Object.entries(english).filter(([ru, en]) =>
    !en.trim() || /[а-яё]/i.test(en) || slots(ru).join() !== slots(en).join()
  );
  expect(invalid).toEqual([]);
});

test('saved support-interface errors offer a retry and keep the raw diagnostic in details', () => {
  const prefix = 'support model: unsupported support_interface_filament = 1: ';
  const old = prefix + 'interface filaments (soluble or not) change the roof rules and the tower (spec 01 §4)';
  setLanguage('ru');
  expect(splitJobError(old).headline).toContain('Упаковать заново');
  setLanguage('en');
  expect(splitJobError(old).headline).toContain('Pack again');
  expect(splitJobError(old).details).toBe(old);
  expect(splitJobError(prefix + 'unsupported material').headline).not.toContain('Pack again');
});
