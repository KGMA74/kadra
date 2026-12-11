import { Clip, clipDuration, clipEnd, Track } from './models';

export const MIN_CLIP = 0.05;
const EPSILON = 1e-6;

/** Instants sur lesquels un clip peut s'aimanter. */
export function snapTargets(tracks: Track[], exceptId: string | null, playhead: number): number[] {
  const edges = tracks
    .flatMap((t) => t.clips)
    .filter((c) => c.id !== exceptId)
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

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(value, max));
}
