import { SceneLook } from './models';
import { readNumber, SCENE_MODELS, sceneDefaults, sceneOrder } from './scenes';

const look: SceneLook = {
  theme: '',
  brand: '',
  accent: '#ffb454',
  card: '#204080',
  keep: false,
  background: 'transparent',
};
const at = { start: 3, word: '', tall: true, save: false };
const model = (id: string) => SCENE_MODELS.find((m) => m.id === id) ?? SCENE_MODELS[0];

describe('scènes', () => {
  beforeEach(() => localStorage.setItem('kadra.lang', 'fr'));

  it('lit les nombres écrits à la française', () => {
    expect(readNumber('12 500,50')).toEqual({ value: 12500.5, decimals: 2 });
    expect(readNumber('abc')).toEqual({ value: 0, decimals: 0 });
  });

  it('cale les éléments sur un mot, ou sur le début', () => {
    const card = model('card');
    const flip = (word: string) =>
      JSON.stringify(sceneOrder(card, sceneDefaults(card), look, { ...at, word }).scene);

    expect(flip('')).toContain('"type":"flip","at":1.9');
    expect(flip(' copie ')).toContain('"type":"flip","at":{"word":"copie","offset":1.8}');
  });

  it('oublie les textes vides et reconnaît les croix', () => {
    const { scene } = sceneOrder(
      model('list'),
      { title: ' ', items: 'Rapide\n\n✗ Cher' },
      look,
      at,
    );

    expect(scene['children']).toMatchObject([
      { type: 'chip', text: 'Rapide', ok: true },
      { type: 'chip', text: 'Cher', ok: false },
    ]);
  });

  it('dessine un titre en relief et une pièce', () => {
    const children = (id: string, values: Record<string, string>) =>
      sceneOrder(model(id), { ...sceneDefaults(model(id)), ...values }, look, at).scene['children'];

    expect(children('relief', { title: 'Promo', sub: '' })).toMatchObject([
      { type: 'extrude_text', text: 'Promo', size: 179 },
    ]);
    expect(children('relief', { title: ' ', sub: '' })).toEqual([]);
    expect(children('coin', { sign: ' $ ', title: '' })).toMatchObject([
      { type: 'coin', text: '$' },
    ]);
  });

  it("n'enregistre un thème que si on le demande, en ajoutant la scène", () => {
    const title = model('title');
    const theme = (change: Partial<SceneLook>, save: boolean) =>
      sceneOrder(title, sceneDefaults(title), { ...look, ...change }, { ...at, save }).theme;

    const kept = { brand: 'Kadra', keep: true };
    expect(theme(kept, true)).toMatchObject({ name: 'Kadra', card: { to: [32, 64, 128] } });
    expect(theme(kept, false)).not.toHaveProperty('name');
    expect(theme({ brand: 'Kadra' }, true)).not.toHaveProperty('name');
    expect(theme({ theme: 'Essai' }, true)).toBe('Essai');
  });
});
