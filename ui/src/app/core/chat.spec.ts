import { spans, toolSummary } from './chat';

describe('chat', () => {
  it('lit le gras et le code', () => {
    expect(spans('Il y a **8 clips**, tous de `a.mp4`.')).toEqual([
      { text: 'Il y a ', kind: 'plain' },
      { text: '8 clips', kind: 'strong' },
      { text: ', tous de ', kind: 'plain' },
      { text: 'a.mp4', kind: 'code' },
      { text: '.', kind: 'plain' },
    ]);
    expect(spans('2 * 3 = 6')).toEqual([{ text: '2 * 3 = 6', kind: 'plain' }]);
  });

  it('regroupe les outils répétés', () => {
    expect(toolSummary(['get_frame', 'get_frame', 'add_clip', 'get_frame'])).toBe(
      'get_frame ×2, add_clip, get_frame',
    );
  });
});
