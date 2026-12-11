import { Word } from './models';
import { cutOf, paragraphs, pauseBefore, wordAt } from './transcript';

const word = (start: number, end: number, text = 'mot'): Word => ({ start, end, text });
const words = [word(0.5, 0.8), word(0.8, 1.2), word(1.4, 2), word(4, 4.5)];

describe('montage par le texte', () => {
  it('coupe les mots et la pause qui les suit', () => {
    const cut = cutOf(words, 1, 2);
    expect(cut.start).toBe(0.8);
    expect(cut.end).toBeCloseTo(3.94);

    const last = cutOf(words, 3, 3);
    expect(last.start).toBeCloseTo(3.94);
    expect(last.end).toBe(4.5);
  });

  it('repère les longues pauses', () => {
    expect(pauseBefore(words, 1)).toBeNull();
    expect(pauseBefore(words, 3)).toEqual({ start: 2.12, end: 3.88 });
  });

  it('forme des paragraphes', () => {
    expect(paragraphs(words)).toEqual([[0, 1, 2], [3]]);
    expect(paragraphs([])).toEqual([]);
  });

  it('trouve le mot prononcé', () => {
    expect([0, 0.5, 1, 3, 9].map((t) => wordAt(words, t))).toEqual([-1, 0, 1, 2, 3]);
  });
});
