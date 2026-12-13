import { sceneTexts, withTexts } from './scene-texts';

const scene = {
  background: 'theme',
  children: [
    { type: 'text', text: 'Pourquoi ?', color: 'accent', anim: 'pop', at: { word: 'pourquoi' } },
    {
      type: 'phone',
      screens: [
        {
          title: 'Activité',
          content: [
            { type: 'list_row', title: 'Netflix', amount: '-15 €', then: { text: 'Payé' } },
          ],
        },
      ],
    },
  ],
};

describe("textes d'une scène", () => {
  it("trouve ce qui se lit à l'image, et rien d'autre", () => {
    const values = sceneTexts(scene).map((t) => t.value);
    expect(values).toEqual(['Pourquoi ?', 'Activité', 'Netflix', '-15 €', 'Payé']);
  });

  it('change un texte sans toucher au reste', () => {
    const changed = withTexts(scene, { 'children/1/screens/0/content/0/amount': '-18 €' });

    expect(sceneTexts(changed).map((t) => t.value)).toContain('-18 €');
    expect(changed['children']).toMatchObject([scene.children[0], { type: 'phone' }]);
    expect(JSON.stringify(scene)).toContain('-15 €');
  });
});
