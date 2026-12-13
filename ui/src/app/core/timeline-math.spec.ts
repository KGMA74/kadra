import { Clip, clipEnd, formatTime, sourceAt, timecode, Track, zoomAt } from './models';
import { NO_EFFECTS, NO_TRANSFORM } from './motion';
import {
  clipToSplit,
  ellipsis,
  entrance,
  fadeAt,
  groupShift,
  nearestFree,
  pasteTime,
  popScale,
  rulerStep,
  sceneAt,
  snap,
  snapMove,
  tailOf,
  textParts,
  trimBounds,
  wordAt,
  wordStarts,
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
    transform: NO_TRANSFORM,
    keyframes: [],
    effects: NO_EFFECTS,
    transition: null,
    text: null,
  };
}

function track(kind: Track['kind'], clips: Clip[], locked = false): Track {
  return { id: kind, kind, role: 'main', name: kind, muted: false, locked, clips };
}

describe('affichage', () => {
  it('compte les images dans le timecode', () => {
    expect(timecode(0, 30)).toBe('00:00:00');
    expect(timecode(75.5, 30)).toBe('01:15:15');
    // 0,1 s n'est pas exact en binaire : c'est pourtant bien la troisième image.
    expect(timecode(0.1, 30)).toBe('00:00:03');
    expect(timecode(-1, 30)).toBe('00:00:00');
  });

  it('raccourcit un nom trop long', () => {
    const measure = (text: string) => text.length;
    expect(ellipsis('voix.wav', 8, measure)).toBe('voix.wav');
    expect(ellipsis('voix.wav', 5, measure)).toBe('voix…');
    expect(ellipsis('voix.wav', 0, measure)).toBe('');
  });
});

describe('groupes de clips', () => {
  const tracks = [
    track('video', [clip('a', 2, 2), clip('b', 4, 2), clip('c', 8, 2)]),
    track('audio', [clip('v', 1, 3)]),
  ];

  it('s’arrête contre les voisins et au début', () => {
    expect(groupShift(tracks, ['a', 'b'], 1)).toBe(1);
    expect(groupShift(tracks, ['a', 'b'], 9)).toBe(2);
    expect(groupShift(tracks, ['a', 'v'], -9)).toBe(-1);
    expect(groupShift(tracks, ['a', 'b', 'c', 'v'], 99)).toBe(99);
  });

  it('colle à la première place libre pour tous', () => {
    const { clips } = tracks[0];
    expect(pasteTime([{ offset: 0, duration: 2, clips }], 6)).toBe(6);
    expect(pasteTime([{ offset: 0, duration: 3, clips }], 6)).toBe(10);

    const pair = [
      { offset: 0, duration: 1, clips },
      { offset: 1, duration: 1, clips: tracks[1].clips },
    ];
    expect(pasteTime(pair, 0)).toBe(6);
  });
});

describe('mots en couleur', () => {
  const words = (content: string) =>
    textParts(content)
      .filter((p) => p.word)
      .map((p) => (p.marked ? `<${p.text}>` : p.text));

  it('suit les astérisques', () => {
    expect(words('un *gros secret*, oui')).toEqual(['un', '<gros>', '<secret,>', 'oui']);
    expect(words('2 * 3 * 4')).toEqual(['2', '*', '3', '*', '4']);
    expect(words('**')).toEqual(['**']);
  });
});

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

describe('transitions', () => {
  const a = clip('a', 0, 2);
  const b: Clip = { ...clip('b', 2, 2), transition: { kind: 'slide_left', duration: 0.5 } };

  it('prolonge le clip recouvert', () => {
    expect(tailOf(a, b)).toBe(0.5);
    expect(tailOf(a, { ...b, start: 3 })).toBe(0);
    expect(tailOf(a, { ...b, transition: { kind: 'flash', duration: 0.5 } })).toBe(0);
    expect(tailOf(a, undefined)).toBe(0);
  });

  it('fait entrer le clip', () => {
    expect(entrance(b, 2)).toMatchObject({ opacity: 1, x: 1, y: 0, flash: 0 });
    expect(entrance(b, 2.5).x).toBe(0);
    expect(entrance(a, 0).opacity).toBe(1);
    const fade: Clip = { ...b, transition: { kind: 'crossfade', duration: 0.5 } };
    expect(entrance(fade, 2.25).opacity).toBe(0.5);
  });
});

describe('textes animés', () => {
  const style = { content: 'Un  deux\ntrois', word_times: [] as number[] };
  const starts = (times: number[]) =>
    wordStarts({ ...style, word_times: times } as Parameters<typeof wordStarts>[0], 14);

  it('sépare mots et blancs sans rien perdre', () => {
    const parts = textParts(style.content);
    expect(parts.map((p) => p.text).join('')).toBe(style.content);
    expect(parts.filter((p) => p.word)).toHaveLength(3);
  });

  it('minute les mots comme l’export', () => {
    expect(starts([])).toEqual([0, 3, 8]);
    expect(starts([0, 1, 2])).toEqual([0, 1, 2]);
    expect(wordAt([0, 3, 8], 4)).toBe(1);
    expect(wordAt([0.5, 3], 0)).toBe(0);
  });

  it('rebondit puis se stabilise', () => {
    expect(popScale(0)).toBe(0.7);
    expect(popScale(0.12)).toBeCloseTo(1.06);
    expect(popScale(5)).toBe(1);
  });
});

describe('scènes', () => {
  const markers = [
    { id: 'a', time: 1, name: 'Accroche' },
    { id: 'b', time: 4, name: 'Suite' },
  ];

  it('va d’un repère au suivant, puis à la fin', () => {
    expect(sceneAt(markers, 0.5, 9)).toBeNull();
    expect(sceneAt(markers, 1, 9)).toEqual({ name: 'Accroche', start: 1, end: 4 });
    expect(sceneAt(markers, 6, 9)).toEqual({ name: 'Suite', start: 4, end: 9 });
    expect(sceneAt(markers, 6, 4)).toBeNull();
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
