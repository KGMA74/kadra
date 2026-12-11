import { Clip, clipEnd, formatTime, sourceAt, Track, zoomAt } from './models';
import {
  clipToSplit,
  fadeAt,
  nearestFree,
  rulerStep,
  snap,
  snapMove,
  trimBounds,
} from './timeline-math';

function clip(id: string, start: number, duration: number, inPoint = 0): Clip {
  return {
    id,
    media_id: 'm',
    start,
    in_point: inPoint,
    out_point: inPoint + duration,
    volume_db: 0,
    fade_in: 0,
    fade_out: 0,
    speed: 1,
    framing: { fit: 'cover', zoom: 1, zoom_end: 1, x: 0.5, y: 0.5 },
    text: null,
  };
}

function track(kind: Track['kind'], clips: Clip[], locked = false): Track {
  return { id: kind, kind, role: 'main', name: kind, muted: false, locked, clips };
}

describe('magnétisme', () => {
  it('aimante dans la tolérance seulement', () => {
    expect(snap(1.05, [0, 1, 2], 0.1)).toBe(1);
    expect(snap(1.2, [0, 1, 2], 0.1)).toBe(1.2);
  });

  it('aimante le bord le plus proche', () => {
    expect(snapMove(0.95, 2, [1], 0.1)).toBe(1);
    expect(snapMove(0.95, 2, [3], 0.1)).toBe(1);
    expect(snapMove(0.95, 2, [1.04, 3], 0.1)).toBe(1);
    expect(snapMove(0.5, 2, [1], 0.1)).toBe(0.5);
  });
});

describe('nearestFree', () => {
  const clips = [clip('a', 2, 2), clip('b', 6, 2)];

  it('garde une position libre', () => {
    expect(nearestFree(clips, null, 4, 2)).toBe(4);
    expect(nearestFree(clips, null, 9, 5)).toBe(9);
  });

  it('pousse vers le trou le plus proche', () => {
    expect(nearestFree(clips, null, 3.5, 2)).toBe(4);
    expect(nearestFree(clips, null, 5.5, 2)).toBe(4);
    expect(nearestFree(clips, null, 7, 2)).toBe(8);
    expect(nearestFree(clips, null, -1, 1)).toBe(0);
  });

  it('saute les trous trop petits', () => {
    expect(nearestFree(clips, null, 4, 3)).toBe(8);
  });

  it('ignore le clip déplacé', () => {
    expect(nearestFree(clips, 'a', 2.5, 2)).toBe(2.5);
  });
});

describe('trimBounds', () => {
  const a = clip('a', 2, 2, 1);
  const clips = [clip('z', 0, 1.5), a, clip('b', 5, 2)];

  it('borne le début par le clip précédent et la source', () => {
    expect(trimBounds(a, 'start', 0, clips, 10).start).toBe(1.5);
    expect(trimBounds(a, 'start', 0, [a], 10).start).toBe(1);
    expect(trimBounds(a, 'start', 9, clips, 10).start).toBeCloseTo(3.95);
  });

  it('borne la fin par le clip suivant et la source', () => {
    expect(trimBounds(a, 'end', 9, clips, 10).end).toBe(5);
    expect(trimBounds(a, 'end', 9, clips, 3.5).end).toBe(4.5);
    expect(trimBounds(a, 'end', 0, clips, 10).end).toBeCloseTo(2.05);
  });

  it('tient compte de la vitesse', () => {
    const fast = { ...a, speed: 2 };
    expect(clipEnd(fast)).toBe(3);
    expect(sourceAt(fast, 2.5)).toBe(2);
    expect(trimBounds(fast, 'start', 0, [fast], 10).start).toBe(1.5);
    expect(trimBounds(fast, 'end', 60, [fast], 10).end).toBe(6.5);
  });

  it('laisse un texte s’étirer librement', () => {
    expect(trimBounds(a, 'start', 0, [a], null).start).toBe(0);
    expect(trimBounds(a, 'end', 60, [a], null).end).toBe(60);
  });
});

describe('clipToSplit', () => {
  const tracks = [track('text', [clip('t', 0, 4)]), track('video', [clip('v', 0, 4)])];

  it('préfère la sélection, puis la vidéo', () => {
    expect(clipToSplit(tracks, 't', 2)?.id).toBe('t');
    expect(clipToSplit(tracks, null, 2)?.id).toBe('v');
  });

  it('ignore les bords et les pistes verrouillées', () => {
    expect(clipToSplit(tracks, null, 0)).toBeNull();
    expect(clipToSplit([track('video', [clip('v', 0, 4)], true)], null, 2)).toBeNull();
  });
});

describe('affichage', () => {
  it('formate le temps', () => {
    expect(formatTime(0)).toBe('0:00.0');
    expect(formatTime(75.34)).toBe('1:15.3');
    expect(formatTime(59.96)).toBe('1:00.0');
  });

  it('espace les graduations', () => {
    expect(rulerStep(40)).toBe(2);
    expect(rulerStep(700)).toBe(0.1);
  });

  it('calcule le zoom progressif', () => {
    const c = clip('a', 1, 4);
    c.framing = { ...c.framing, zoom_end: 2 };
    expect(zoomAt(c, 0)).toBe(1);
    expect(zoomAt(c, 3)).toBe(1.5);
    expect(zoomAt(c, 9)).toBe(2);
  });

  it('calcule les fondus', () => {
    const c = { ...clip('a', 1, 4), fade_in: 1, fade_out: 2 };
    expect(fadeAt(c, 1.5)).toBe(0.5);
    expect(fadeAt(c, 2.5)).toBe(1);
    expect(fadeAt(c, 4)).toBe(0.5);
  });
});
