import { Clip, clipDuration, clipEnd, MARKED, Marker, TextStyle, Track } from './models';

export const MIN_CLIP = 0.05;
const EPSILON = 1e-6;

/** Instants sur lesquels un clip peut s'aimanter. */
export function snapTargets(
  tracks: Track[],
  except: readonly string[],
  playhead: number,
): number[] {
  const edges = tracks
    .flatMap((t) => t.clips)
    .filter((c) => !except.includes(c.id))
    .flatMap((c) => [c.start, clipEnd(c)]);

  return [0, playhead, ...edges];
}

/** Aimante un instant sur la cible la plus proche, dans la tolérance. */
export function snap(time: number, targets: number[], tolerance: number): number {
  let best = time;
  let distance = tolerance;

  for (const target of targets) {
    const d = Math.abs(target - time);
    if (d <= distance) {
      best = target;
      distance = d;
    }
  }

  return best;
}

/** Aimante le bord (début ou fin) d'un clip le plus proche d'une cible. */
export function snapMove(
  start: number,
  duration: number,
  targets: number[],
  tolerance: number,
): number {
  const byStart = snap(start, targets, tolerance);
  const byEnd = snap(start + duration, targets, tolerance) - duration;
  const startMoved = byStart !== start;
  const endMoved = Math.abs(byEnd - start) > EPSILON;

  if (startMoved && endMoved) {
    return Math.abs(byStart - start) <= Math.abs(byEnd - start) ? byStart : byEnd;
  }

  return endMoved ? byEnd : byStart;
}

/** Décalage possible d'un groupe de clips, le plus proche de celui voulu. */
export function groupShift(tracks: Track[], ids: readonly string[], wanted: number): number {
  let min = -Infinity;
  let max = Infinity;

  for (const { clips } of tracks) {
    const moving = clips.filter((c) => ids.includes(c.id));
    const fixed = clips.filter((c) => !ids.includes(c.id));

    for (const clip of moving) {
      min = Math.max(min, -clip.start);

      for (const other of fixed) {
        if (other.start < clip.start) min = Math.max(min, clipEnd(other) - clip.start);
        else max = Math.min(max, other.start - clipEnd(clip));
      }
    }
  }

  return clamp(wanted, min, Math.max(min, max));
}

/** Plus petit instant, à partir de `from`, où poser ces clips sans en recouvrir d'autres. */
export function pasteTime(
  items: readonly { offset: number; duration: number; clips: Clip[] }[],
  from: number,
): number {
  let time = from;

  for (let moved = true; moved;) {
    moved = false;

    for (const { offset, duration, clips } of items) {
      const start = time + offset;
      const hit = clips.find(
        (c) => c.start < start + duration - EPSILON && clipEnd(c) > start + EPSILON,
      );

      if (hit) {
        time = clipEnd(hit) - offset;
        moved = true;
      }
    }
  }

  return time;
}

/** Position libre la plus proche de `start` pour un clip de cette durée. */
export function nearestFree(
  clips: Clip[],
  exceptId: string | null,
  start: number,
  duration: number,
): number {
  const others = clips.filter((c) => c.id !== exceptId).sort((a, b) => a.start - b.start);
  let best = Infinity;
  let gapStart = 0;

  for (const gapEnd of [...others.map((c) => c.start), Infinity]) {
    if (gapEnd - gapStart >= duration - EPSILON) {
      const candidate = Math.max(gapStart, Math.min(start, gapEnd - duration));
      if (Math.abs(candidate - start) < Math.abs(best - start)) best = candidate;
    }

    const next = others.find((c) => c.start === gapEnd);
    if (next) gapStart = Math.max(gapStart, clipEnd(next));
  }

  return best;
}

/** Bornes (début, fin) d'un clip dont on tire un bord jusqu'à `time`. */
export function trimBounds(
  clip: Clip,
  edge: 'start' | 'end',
  time: number,
  clips: Clip[],
  mediaDuration: number | null,
): { start: number; end: number } {
  const others = clips.filter((c) => c.id !== clip.id);
  const end = clipEnd(clip);

  if (edge === 'start') {
    const previous = Math.max(
      0,
      ...others.filter((c) => c.start < clip.start).map((c) => clipEnd(c)),
    );

    const source = mediaDuration === null ? 0 : clip.start - clip.in_point / clip.speed;

    return { start: clamp(time, Math.max(previous, source), end - MIN_CLIP), end };
  }

  const next = Math.min(
    Infinity,
    ...others.filter((c) => c.start >= end - EPSILON).map((c) => c.start),
  );

  const source =
    mediaDuration === null ? Infinity : clip.start + (mediaDuration - clip.in_point) / clip.speed;
  return {
    start: clip.start,
    end: clamp(time, clip.start + MIN_CLIP, Math.min(next, source)),
  };
}

/** Clip que la touche S doit couper : la sélection, sinon celui sous la tête de lecture. */
export function clipToSplit(tracks: Track[], selectedId: string | null, at: number): Clip | null {
  const under = tracks
    .filter((t) => !t.locked)
    .flatMap((t) => t.clips.map((clip) => ({ clip, kind: t.kind })))
    .filter(({ clip }) => at >= clip.start + MIN_CLIP && at <= clipEnd(clip) - MIN_CLIP);

  const selected = under.find(({ clip }) => clip.id === selectedId);
  const video = under.find(({ kind }) => kind === 'video');

  return (selected ?? video ?? under[0])?.clip ?? null;
}

/** Pas de la règle : au moins `minPx` entre deux graduations chiffrées. */
export function rulerStep(pxPerSecond: number, minPx = 64): number {
  const steps = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300];
  return steps.find((s) => s * pxPerSecond >= minPx) ?? 600;
}

/** Gain (0..1) d'un fondu à cet instant de la timeline. */
export function fadeAt(clip: Clip, time: number): number {
  const local = time - clip.start;
  const left = clipDuration(clip) - local;
  const rise = clip.fade_in > 0 ? local / clip.fade_in : 1;
  const fall = clip.fade_out > 0 ? left / clip.fade_out : 1;

  return clamp(Math.min(rise, fall), 0, 1);
}

/** Temps pendant lequel un clip reste visible sous la transition du suivant. */
export function tailOf(clip: Clip, next: Clip | undefined): number {
  const transition = next?.transition;
  if (!next || !transition || ['flash', 'black'].includes(transition.kind)) return 0;

  return Math.abs(next.start - clipEnd(clip)) < 0.02 ? transition.duration : 0;
}

export interface Entrance {
  opacity: number;

  /** Décalages, en fraction de l'image. */
  x: number;
  y: number;
  scale: number;

  /** Éclair blanc, de 0 à 1. */
  flash: number;

  /** Partie visible, en CSS. */
  clip: string;
  mask: string;
}

/** Entrée en scène d'un clip. */
export function entrance(clip: Clip, time: number): Entrance {
  const state = { opacity: 1, x: 0, y: 0, scale: 1, flash: 0, clip: '', mask: '' };
  if (!clip.transition) return state;

  const { kind, duration } = clip.transition;
  const progress = clamp((time - clip.start) / duration, 0, 1);
  const left = (1 - progress) ** 3;
  if (kind === 'crossfade' || kind === 'black') state.opacity = progress;
  if (kind === 'zoom') {
    state.opacity = progress;
    state.scale = 1 + 0.35 * left;
  }

  if (progress < 1) {
    const hidden = `${(1 - progress) * 100}%`;
    if (kind === 'wipe_left') state.clip = `inset(0 0 0 ${hidden})`;
    if (kind === 'wipe_right') state.clip = `inset(0 ${hidden} 0 0)`;
    if (kind === 'wipe_up') state.clip = `inset(${hidden} 0 0 0)`;
    if (kind === 'wipe_down') state.clip = `inset(0 0 ${hidden} 0)`;

    if (kind === 'circle') {
      // Le même bord fondu que la transition `circleopen` de ffmpeg.
      const inner = (progress - 0.5) * 300;
      const stops = [0, 0.2, 0.4, 0.6, 0.8, 1].map((s) => {
        const opacity = 1 - s * s * (3 - 2 * s);
        return `rgb(0 0 0 / ${opacity.toFixed(3)}) ${(inner + s * 100).toFixed(2)}%`;
      });

      state.mask = `radial-gradient(circle farthest-corner, ${stops.join(', ')})`;
    }
  }

  if (kind === 'flash') state.flash = 1 - progress;
  if (kind === 'slide_left') state.x = left;
  if (kind === 'slide_right') state.x = -left;
  if (kind === 'slide_up') state.y = left;
  if (kind === 'slide_down') state.y = -left;

  return state;
}

export interface TextPart {
  text: string;
  word: boolean;

  /** Mot écrit entre astérisques. */
  marked: boolean;
}

/** Mots et blancs d'un texte, dans l'ordre. */
export function textParts(content: string): TextPart[] {
  const parts: TextPart[] = [];

  const add = (chars: string, marked: boolean) => {
    for (const text of chars.split(/([ \n]+)/)) {
      if (text === '') continue;

      const word = /[^ \n]/.test(text);
      const last = parts.at(-1);

      // Un mot peut commencer avant l'astérisque et finir après.
      if (last && last.word === word) {
        last.text += text;
        last.marked ||= word && marked;
      } else {
        parts.push({ text, word, marked: word && marked });
      }
    }
  };

  let from = 0;
  for (const match of content.matchAll(MARKED)) {
    add(content.slice(from, match.index), false);
    add(match[1], true);
    from = match.index + match[0].length;
  }

  add(content.slice(from), false);

  return parts;
}

/** Scène à cet instant : du repère qui la nomme au suivant, ou à la fin du montage. */
export function sceneAt(
  markers: readonly Marker[],
  time: number,
  duration: number,
): { name: string; start: number; end: number } | null {
  const passed = markers.filter((m) => m.time <= time + 1e-3).length;
  const marker = markers[passed - 1];
  const end = markers[passed]?.time ?? duration;

  return marker && end > marker.time ? { name: marker.name, start: marker.time, end } : null;
}

/** Début de chaque mot depuis le début du clip, comme à l'export. */
export function wordStarts(style: TextStyle, duration: number): number[] {
  const words = textParts(style.content)
    .filter((p) => p.word)
    .map((p) => p.text);

  if (style.word_times.length === words.length) return style.word_times;

  const weight = (word: string) => [...word].length + 1;
  const total = words.reduce((sum, word) => sum + weight(word), 0);
  let before = 0;

  return words.map((word) => {
    const start = (duration * before) / total;
    before += weight(word);

    return start;
  });
}

/** Indice du mot prononcé à cet instant du clip. */
export function wordAt(starts: number[], local: number): number {
  let index = 0;
  starts.forEach((start, i) => {
    if (start <= local) index = i;
  });

  return index;
}

/** Taille d'un texte qui rebondit, `local` secondes après son apparition. */
export function popScale(local: number): number {
  if (local < 0.12) return 0.7 + (0.36 * Math.max(0, local)) / 0.12;
  if (local < 0.2) return 1.06 - (0.06 * (local - 0.12)) / 0.08;

  return 1;
}

/** Raccourcit un texte à la largeur disponible. */
export function ellipsis(text: string, room: number, measure: (text: string) => number): string {
  if (measure(text) <= room) return text;

  let low = 0;
  let high = text.length;

  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (measure(`${text.slice(0, middle)}…`) <= room) low = middle;
    else high = middle - 1;
  }

  return low > 0 ? `${text.slice(0, low).trimEnd()}…` : '';
}

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(value, max));
}
