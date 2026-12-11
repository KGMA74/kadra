import { Word } from './models';

/** Pause gardée de chaque côté d'un passage coupé. */
const BREATH = 0.06;

/** Silence assez long pour être montré. */
export const PAUSE = 0.6;

/** Silence qui ouvre un nouveau paragraphe. */
const NEW_PARAGRAPH = 1.2;

/** Nombre de mots d'un paragraphe, si la voix ne s'arrête jamais. */
const LONG_PARAGRAPH = 60;

export interface Range {
  start: number;
  end: number;
}

/** Passage à couper pour retirer les mots `first` à `last`, et la pause qui les suit. */
export function cutOf(words: readonly Word[], first: number, last: number): Range {
  const [previous, next] = [words[first - 1], words[last + 1]];
  const before = previous ? Math.max(0, words[first].start - previous.end) : 0;
  const after = next ? Math.max(0, next.start - words[last].end) : 0;

  return {
    start: Math.max(0, words[first].start - Math.min(BREATH, before / 2)),
    end: words[last].end + Math.max(after - BREATH, after / 2),
  };
}

/** Silence à couper avant ce mot, s'il est long. */
export function pauseBefore(words: readonly Word[], index: number): Range | null {
  const start = (words[index - 1]?.end ?? 0) + BREATH * 2;
  const end = words[index].start - BREATH * 2;

  return end - start >= PAUSE - BREATH * 4 ? { start, end } : null;
}

/** Numéros des mots de chaque paragraphe. */
export function paragraphs(words: readonly Word[]): number[][] {
  const out: number[][] = [];

  words.forEach((word, index) => {
    const previous = words[index - 1];
    const current = out[out.length - 1];
    const ended = /[.!?…]$/.test(previous?.text ?? '');

    const fresh =
      !previous ||
      word.start - previous.end > NEW_PARAGRAPH ||
      (ended && current.length >= LONG_PARAGRAPH);

    if (fresh) out.push([index]);
    else current.push(index);
  });

  return out;
}

/** Mot prononcé à cet instant, ou le dernier qui l'a été. */
export function wordAt(words: readonly Word[], time: number): number {
  let [low, high] = [0, words.length];

  while (low < high) {
    const middle = (low + high) >> 1;
    if (words[middle].start <= time + 1e-3) low = middle + 1;
    else high = middle;
  }

  return low - 1;
}
