import { describe, expect, it, beforeEach } from 'vitest';

describe('i18n', () => {
  beforeEach(() => {
    localStorage.setItem('kadra.lang', 'en');
    vi.resetModules();
  });

  it('traduit les textes de l’interface et leurs valeurs', async () => {
    const { t } = await import('./i18n');

    expect(t('Exporter')).toBe('Export');
    expect(t('{n} clips sélectionnés', { n: 3 })).toBe('3 clips selected');
    expect(t('Texte jamais traduit')).toBe('Texte jamais traduit');
  });

  it('traduit les messages du moteur, même composés', async () => {
    const { engineText } = await import('./i18n');

    expect(engineText('rien à annuler')).toBe('nothing to undo');
    expect(engineText('Voix 2')).toBe('Voice 2');
    expect(engineText('la piste « Voix » est verrouillée')).toBe('track “Voice” is locked');
    expect(engineText('action 2 : le texte est vide')).toBe('action 2: the text is empty');
    expect(engineText('« Bonjour » à 1.50 s')).toBe('“Bonjour” at 1.50 s');
    expect(engineText('Couper 3 passages')).toBe('Cut 3 passages');
  });

  it('écrit les nombres avec un point', async () => {
    const { decimal } = await import('./i18n');

    expect(decimal(2.5)).toBe('2.5');
  });
});
