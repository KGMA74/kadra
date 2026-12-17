import { Clip } from './models';
import { contains, eased, NO_EFFECTS, NO_TRANSFORM, placeOf, valueAt, withKey } from './motion';

const clip: Clip = {
  id: 'c',
  media_id: 'm',
  start: 0,
  in_point: 0,
  out_point: 8,
  volume_db: -3,
  fade_in: 0,
  fade_out: 0,
  speed: 1,
  framing: { fit: 'overlay', zoom: 1, zoom_end: 1, x: 0.5, y: 0.5 },
  transform: { ...NO_TRANSFORM, x: 0.25, scale: 0.5 },
  keyframes: [
    { property: 'opacity', time: 1, value: 0, easing: 'linear' },
    { property: 'opacity', time: 3, value: 1, easing: 'ease' },
    { property: 'opacity', time: 5, value: 0, easing: 'hold' },
  ],
  effects: NO_EFFECTS,
  transition: null,
  text: null,
};

describe('images clés', () => {
  it('donne la valeur à chaque instant', () => {
    const at = (time: number) => valueAt(clip, 'opacity', time);
    expect([0, 1, 2, 3, 4, 5, 9].map(at)).toEqual([0, 0, 0.5, 1, 0.5, 0, 0]);
    expect(valueAt(clip, 'x', 4)).toBe(0.25);
    expect(valueAt(clip, 'volume', 4)).toBe(-3);
  });

  it('ajoute ou remplace une image clé', () => {
    const times = (local: number) => withKey(clip, 'opacity', local, 0.3).map((k) => k.time);
    expect(times(2)).toEqual([1, 2, 3, 5]);
    expect(times(3.01)).toEqual([1, 3, 5]);
    expect(withKey(clip, 'x', -0.5, 0.1)).toEqual([{ time: 0, value: 0.1, easing: 'ease' }]);
  });
});

describe('allures', () => {
  it('suit les mêmes courbes que le moteur', () => {
    expect(eased('expo_out', 0.5)).toBeCloseTo(0.96875, 5);
    expect(eased({ cubic_bezier: [0.25, 0.1, 0.25, 1] }, 0.5)).toBeCloseTo(0.8024, 3);
    expect(eased({ cubic_bezier: [0, 0, 1, 1] }, 0.3)).toBeCloseTo(0.3, 5);
    expect(eased('hold', 0.9)).toBe(0);
  });
});

describe('place d’une image', () => {
  const frame = { width: 100, height: 200 };

  it('tient compte de sa forme, de sa taille et de sa position', () => {
    expect(placeOf(clip, 0, 2, frame)).toEqual({
      x: 75,
      y: 100,
      width: 50,
      height: 25,
      rotation: 0,
    });
  });

  it('reconnaît les points qu’elle couvre, même tournée', () => {
    const box = { x: 50, y: 50, width: 40, height: 10, rotation: 90 };
    expect(contains(box, 50, 65)).toBe(true);
    expect(contains(box, 65, 50)).toBe(false);
  });
});
