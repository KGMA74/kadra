import { EditIntent, MixReport, Track } from './models';
import { keysOf } from './motion';

/** Niveau d'un silence dans les mesures. */
export const FLOOR = -60;

/** Écart visé entre la voix et la musique : sous 8 dB, elle gêne. */
const COMFORT = 10;

/** Baisse la plus forte en une fois : on réécoute avant d'aller plus loin. */
const LARGEST = 12;

/** De combien baisser la musique pour que la voix passe partout, en dB. */
export function reliefOf(report: MixReport): number {
  if (report.masked.length === 0) return 0;

  const worst = Math.min(...report.masked.map((m) => m.margin_db));
  return Math.min(LARGEST, Math.max(1, Math.ceil(COMFORT - worst)));
}

/** Baisse toutes les musiques de `db`, y compris celles dont le volume est animé. */
export function lowerMusic(tracks: readonly Track[], db: number): EditIntent[] {
  const lower = (volume: number) => Math.max(FLOOR, volume - db);

  return tracks
    .filter((track) => track.role === 'music' && !track.muted && !track.locked)
    .flatMap((track) => track.clips)
    .map((clip): EditIntent => {
      const keys = keysOf(clip, 'volume');
      if (keys.length === 0) {
        return { type: 'set_audio', clip_id: clip.id, volume_db: lower(clip.volume_db) };
      }

      return {
        type: 'set_keyframes',
        clip_id: clip.id,
        property: 'volume',
        keyframes: keys.map(({ time, value, easing }) => ({ time, value: lower(value), easing })),
      };
    });
}
