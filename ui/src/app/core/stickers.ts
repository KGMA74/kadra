import { inject, Injectable } from '@angular/core';

import { t } from './i18n';
import { fileName, MediaItem, Track } from './models';
import { Playback } from './playback';
import { EditorStore } from './store';
import { nearestFree } from './timeline-math';

const TRACK = 'Emojis';
const SIZE = 512;
const DURATION = 2;

/** Part de la largeur de la vidéo. */
const SCALE = 0.28;

/** Nom du fichier d'un emoji : `emoji-1f600`. */
export function stickerName(emoji: string): string {
  return 'emoji-' + [...emoji].map((c) => (c.codePointAt(0) ?? 0).toString(16)).join('-');
}

/** Emojis posés sur la vidéo, comme des images. */
@Injectable({ providedIn: 'root' })
export class Stickers {
  private readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  async add(emoji: string): Promise<void> {
    const media = this.find(emoji) ?? (await this.create(emoji));
    const track = media && (await this.track());
    if (!track) return;

    const start = nearestFree(track.clips, null, this.playback.playhead(), DURATION);
    const outcome = await this.store.editBatch(
      [
        {
          type: 'add_clip',
          media_id: media.id,
          track_id: track.id,
          start,
          out_point: DURATION,
        },
        { type: 'set_framing', clip_id: '$0', fit: 'overlay' },
        { type: 'set_transform', clip_id: '$0', scale: SCALE, y: -0.15 },
      ],
      t('Ajouter {emoji}', { emoji }),
    );

    const id = outcome?.clip_ids[0];
    if (id) {
      this.store.select(id);
      this.playback.pause();
      this.playback.seek(start);
    }
  }

  private find(emoji: string): MediaItem | undefined {
    const name = stickerName(emoji) + '.png';
    return this.store.media().find((m) => fileName(m.path) === name);
  }

  private async create(emoji: string): Promise<MediaItem | null> {
    const png = await draw(emoji);
    return png && this.store.addMedia(stickerName(emoji) + '.png', png);
  }

  /** Piste des emojis, au premier plan. */
  private async track(): Promise<Track | undefined> {
    const find = () =>
      this.store.tracks().find((t) => t.kind === 'video' && t.name === TRACK && !t.locked);

    if (!find()) {
      const added = await this.store.edit({
        type: 'add_track',
        kind: 'video',
        name: TRACK,
        index: 0,
      });

      if (added) await this.store.reach(added.revision);
    }

    return find();
  }
}

/** Dessine un emoji en PNG, aussi grand que possible. */
async function draw(emoji: string): Promise<Uint8Array | null> {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = SIZE;

  const ctx = canvas.getContext('2d');
  if (!ctx) return null;

  const font = (size: number) =>
    `${size}px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif`;

  ctx.font = font(100);
  const box = ctx.measureText(emoji);
  const width = box.actualBoundingBoxLeft + box.actualBoundingBoxRight;
  const height = box.actualBoundingBoxAscent + box.actualBoundingBoxDescent;
  const scale = (SIZE - 16) / Math.max(width, height, 1);

  ctx.font = font(100 * scale);
  ctx.fillStyle = '#fff';
  ctx.fillText(
    emoji,
    SIZE / 2 + ((box.actualBoundingBoxLeft - box.actualBoundingBoxRight) / 2) * scale,
    SIZE / 2 + ((box.actualBoundingBoxAscent - box.actualBoundingBoxDescent) / 2) * scale,
  );

  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/png'));
  return blob && new Uint8Array(await blob.arrayBuffer());
}
