import { createStore } from 'zustand/vanilla';
import { english } from './en';

export type Locale = 'ru' | 'en';
const key = 'goat-packer-language';

export function resolveLocale(saved: string | null, browserLanguage: string): Locale {
  if (saved === 'en' || saved === 'ru') return saved;
  return /^ru(-|$)/i.test(browserLanguage) ? 'ru' : 'en';
}

function initialLocale(): Locale {
  if (typeof window === 'undefined') return 'ru';
  let saved = null;
  try { saved = window.localStorage.getItem(key); } catch { /* Storage is optional. */ }
  return resolveLocale(saved, window.navigator.language);
}

export const language = createStore<Locale>(() => initialLocale());
export const locale = language.getState;

export function setLanguage(next: Locale) {
  try { localStorage.setItem(key, next); } catch { /* Keep the choice for this tab. */ }
  language.setState(next);
}

export function tr(key: keyof typeof english, ...values: unknown[]): string {
  const pattern = locale() === 'en' ? english[key] : key;
  return pattern.replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)]));
}

// The API supplies plain text, not message IDs. Only translate known messages.
export function serverText(message: string): string {
  if (locale() === 'ru') return message;
  if (Object.hasOwn(english, message)) return english[message as keyof typeof english];
  return message.replace(/^Не установлен STL-шаблон для /, 'STL template not installed for ');
}
