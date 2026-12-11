import { Pipe, PipeTransform } from '@angular/core';

import { EN } from './i18n-en';
import { EN_ENGINE } from './i18n-engine';

export type Lang = 'fr' | 'en';

const KEY = 'kadra.lang';
let current: Lang | null = null;

/** Langue de l'interface : celle choisie, sinon celle du système. Fixe pendant la session. */
export function lang(): Lang {
  if (current) return current;

  const saved = localStorage.getItem(KEY);
  if (saved === 'fr' || saved === 'en') return (current = saved);

  return (current = navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en');
}

/** Change de langue : l'interface se recharge, le projet reste ouvert. */
export function setLang(next: Lang): void {
  localStorage.setItem(KEY, next);
  location.reload();
}

/** Texte de l'interface, écrit en français dans le code. `{n}` est remplacé par `values.n`. */
export function t(text: string, values?: Record<string, string | number>): string {
  let out = lang() === 'en' ? (EN[text] ?? text) : text;

  for (const [key, value] of Object.entries(values ?? {})) {
    out = out.replaceAll(`{${key}}`, String(value));
  }

  return out;
}

/** Nombre décimal : virgule en français, point en anglais. */
export function decimal(value: number, digits = 1): string {
  const text = value.toFixed(digits);
  return lang() === 'fr' ? text.replace('.', ',') : text;
}

/**
 * Message venu du moteur (erreur, étiquette d'annulation, tâche) : il est écrit en
 * français ; en anglais, on le retrouve parmi des modèles où `{}` vaut n'importe quoi.
 */
export function engineText(text: string): string {
  if (lang() === 'fr' || !text) return text;

  const exact = EN_ENGINE.get(text);
  if (exact !== undefined) return exact;

  for (const [pattern, english] of PATTERNS) {
    const match = pattern.exec(text);
    if (match) {
      const parts = match.slice(1).map(engineText);
      return english.replace(/\{\}/g, () => parts.shift() ?? '');
    }
  }

  return text;
}

const PATTERNS: [RegExp, string][] = [...EN_ENGINE]
  .filter(([french]) => french.includes('{}'))
  .map(([french, english]) => {
    const escaped = french.split('{}').map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
    return [new RegExp(`^${escaped.join('(.+?)')}$`, 's'), english];
  });

@Pipe({ name: 't' })
export class T implements PipeTransform {
  transform(text: string, values?: Record<string, string | number>): string {
    return t(text, values);
  }
}
