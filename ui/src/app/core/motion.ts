import { Clip, Easing, Effects, Keyframe, Property, Transform } from './models';

/** Même calcul que `model/motion.rs`. */

export const VISUAL: Property[] = ['x', 'y', 'scale', 'rotation', 'opacity'];

export const NO_TRANSFORM: Transform = { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 };

export const NO_EFFECTS: Effects = {
  brightness: 1,
  contrast: 1,
  saturation: 1,
  warmth: 0,
  blur: 0,
};

/** Deux instants plus proches que cela désignent la même image clé. */
const SAME = 0.02;

export function keysOf(clip: Clip, property: Property): Keyframe[] {
  return clip.keyframes.filter((k) => k.property === property);
}

/** Valeur d'un réglage, `local` secondes après le début du clip. */
export function valueAt(clip: Clip, property: Property, local: number): number {
  const keys = keysOf(clip, property);
  if (keys.length === 0) return property === 'volume' ? clip.volume_db : clip.transform[property];

  const next = keys.findIndex((k) => k.time > local);
  if (next === 0) return keys[0].value;
  if (next < 0) return keys[keys.length - 1].value;

  const [a, b] = [keys[next - 1], keys[next]];
  const progress = (local - a.time) / (b.time - a.time);
  return a.value + (b.value - a.value) * eased(a.easing, progress);
}

/** Part du chemin faite quand `x` du temps est passé, comme dans le moteur. */
export function eased(easing: Easing, x: number): number {
  if (typeof easing === 'object') return cubicBezier(easing.cubic_bezier, x);

  switch (easing) {
    case 'linear':
      return x;
    case 'ease':
      return x * x * (3 - 2 * x);
    case 'hold':
      return 0;
    case 'expo_out':
      return x >= 1 ? 1 : 1 - Math.pow(2, -10 * x);
  }
}

/** Comme `cubic-bezier()` en CSS : on cherche l'instant de la courbe par dichotomie. */
function cubicBezier([x1, y1, x2, y2]: number[], x: number): number {
  const along = (a: number, b: number, t: number) =>
    3 * (1 - t) ** 2 * t * a + 3 * (1 - t) * t * t * b + t ** 3;

  let [low, high] = [0, 1];
  for (let i = 0; i < 30; i++) {
    const middle = (low + high) / 2;
    if (along(x1, x2, middle) < x) low = middle;
    else high = middle;
  }

  return along(y1, y2, (low + high) / 2);
}

export function keyAt(clip: Clip, property: Property, local: number): Keyframe | undefined {
  return keysOf(clip, property).find((k) => Math.abs(k.time - local) < SAME);
}

/** Images clés d'un réglage, avec cette valeur à cet instant. */
export function withKey(
  clip: Clip,
  property: Property,
  local: number,
  value: number,
): Pick<Keyframe, 'time' | 'value' | 'easing'>[] {
  const old = keyAt(clip, property, local);
  const key = { time: old?.time ?? Math.max(0, local), value, easing: old?.easing ?? 'ease' };

  return [...keysOf(clip, property).filter((k) => k !== old), key]
    .map(({ time, value: v, easing }) => ({ time, value: v, easing }))
    .sort((a, b) => a.time - b.time);
}

/** L'image est-elle ailleurs qu'à sa place normale ? */
export function isTransformed(clip: Clip): boolean {
  const { transform: t } = clip;

  return (
    clip.keyframes.some((k) => k.property !== 'volume') ||
    t.x !== 0 ||
    t.y !== 0 ||
    t.scale !== 1 ||
    t.rotation !== 0 ||
    t.opacity !== 1
  );
}

/** Laisse-t-elle voir ce qu'il y a dessous ? */
export function isFloating(clip: Clip): boolean {
  return isTransformed(clip) || clip.framing.fit === 'overlay';
}

export function hasEffects(clip: Clip): boolean {
  return (Object.keys(NO_EFFECTS) as (keyof Effects)[]).some(
    (key) => clip.effects[key] !== NO_EFFECTS[key],
  );
}

/** Pente du rouge, du vert et du bleu, et décalage commun. */
export function levels({ brightness, contrast, warmth }: Effects): {
  slopes: [number, number, number];
  offset: number;
} {
  const slope = brightness * contrast;

  return {
    slopes: [slope * (1 + 0.25 * warmth), slope, slope * (1 - 0.25 * warmth)],
    offset: 0.5 - 0.5 * contrast,
  };
}

/** Rectangle occupé par l'image d'un clip, en pixels de l'aperçu. */
export interface Placed {
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
}

/** `ratio` : largeur / hauteur de l'image elle-même. */
export function placeOf(
  clip: Clip,
  local: number,
  ratio: number,
  frame: { width: number; height: number },
): Placed {
  const value = (property: Property) => valueAt(clip, property, local);
  const scale = value('scale');
  const whole = clip.framing.fit === 'overlay' || clip.framing.fit === 'contain';
  const wide = ratio > frame.width / frame.height;

  const width = !whole || wide ? frame.width : frame.height * ratio;
  const height = !whole || !wide ? frame.height : frame.width / ratio;

  return {
    x: (0.5 + value('x')) * frame.width,
    y: (0.5 + value('y')) * frame.height,
    width: width * scale,
    height: height * scale,
    rotation: value('rotation'),
  };
}

export function contains(box: Placed, x: number, y: number): boolean {
  const angle = (-box.rotation * Math.PI) / 180;
  const [dx, dy] = [x - box.x, y - box.y];
  const across = dx * Math.cos(angle) - dy * Math.sin(angle);
  const down = dx * Math.sin(angle) + dy * Math.cos(angle);

  return Math.abs(across) <= box.width / 2 && Math.abs(down) <= box.height / 2;
}
