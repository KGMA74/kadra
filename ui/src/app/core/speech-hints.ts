import { Hints } from './models';

const WORDS = 'kadra.vocabulary';
const LANGUAGE = 'kadra.speech-language';

/** Noms propres et marques, séparés par des virgules ou des retours à la ligne. */
export function splitTerms(text: string): string[] {
  const terms = text.split(/[,;\n]/).map((term) => term.trim());
  return [...new Set(terms.filter(Boolean))];
}

/** Ce qu'on sait de la voix : retenu pour toutes les transcriptions, dans tous les projets. */
export function speechHints(): Hints {
  return {
    language: localStorage.getItem(LANGUAGE) || null,
    vocabulary: splitTerms(localStorage.getItem(WORDS) ?? ''),
    script: null,
  };
}

export function rememberHints({ language, vocabulary }: Hints): void {
  localStorage.setItem(LANGUAGE, language ?? '');
  localStorage.setItem(WORDS, vocabulary.join('\n'));
}
