import { lowerMusic, reliefOf } from './mix';
import { Clip, MixReport, Track } from './models';

const report = (...margins: number[]): MixReport => ({
  step: 0.5,
  masked: margins.map((margin_db, i) => ({ start: i, end: i + 0.5, margin_db })),
});

describe('mix', () => {
  it('propose de quoi dégager la voix, sans excès', () => {
    expect(reliefOf(report())).toBe(0);
    expect(reliefOf(report(6, 3.4))).toBe(7);
    expect(reliefOf(report(-20))).toBe(12);
  });

  it('baisse la musique, même animée, et rien d’autre', () => {
    const clip = (id: string, volume_db: number, keyframes: unknown[] = []) =>
      ({ id, volume_db, keyframes }) as unknown as Clip;
    const track = (role: string, clips: Clip[], locked = false) =>
      ({ role, clips, locked, muted: false }) as unknown as Track;
    const key = { property: 'volume', time: 1, value: -10, easing: 'ease' };

    const actions = lowerMusic(
      [
        track('voice', [clip('v', 0)]),
        track('music', [clip('a', -6), clip('b', 0, [key]), clip('c', -58)]),
        track('music', [clip('d', 0)], true),
      ],
      4,
    );

    expect(actions).toEqual([
      { type: 'set_audio', clip_id: 'a', volume_db: -10 },
      {
        type: 'set_keyframes',
        clip_id: 'b',
        property: 'volume',
        keyframes: [{ time: 1, value: -14, easing: 'ease' }],
      },
      { type: 'set_audio', clip_id: 'c', volume_db: -60 },
    ]);
  });
});
