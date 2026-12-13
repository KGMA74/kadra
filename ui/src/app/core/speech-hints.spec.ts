import { rememberHints, speechHints, splitTerms } from './speech-hints';

describe('speech-hints', () => {
  beforeEach(() => localStorage.clear());

  it('sépare les noms propres', () => {
    expect(splitTerms('Moov Money, Wave\n Orange ;Wave,,')).toEqual([
      'Moov Money',
      'Wave',
      'Orange',
    ]);
  });

  it('les retient, mais pas le texte lu', () => {
    expect(speechHints()).toEqual({ language: null, vocabulary: [], script: null });

    rememberHints({ language: 'fr', vocabulary: ['Moov Money', 'Wave'], script: 'Bonjour' });
    expect(speechHints()).toEqual({
      language: 'fr',
      vocabulary: ['Moov Money', 'Wave'],
      script: null,
    });
  });
});
