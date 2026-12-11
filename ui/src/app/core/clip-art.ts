import { inject, Injectable, signal, untracked } from '@angular/core';

import { Backend } from './backend';
import { Filmstrip, MediaItem } from './models';
import { EditorStore } from './store';

export interface Strip extends Filmstrip {
  image: HTMLImageElement;
}

/** Formes d'onde et pellicules, demandées au backend la première fois qu'on les dessine. */
@Injectable({ providedIn: 'root' })
export class ClipArt {
  private readonly backend = inject(Backend);
  private readonly store = inject(EditorStore);

  private readonly waves = signal<ReadonlyMap<string, Uint8Array>>(new Map());
  private readonly strips = signal<ReadonlyMap<string, Strip>>(new Map());
  private readonly asked = new Set<string>();

  wave(media: MediaItem): Uint8Array | undefined {
    if (media.has_audio) this.ask(`wave ${media.id}`, () => this.loadWave(media));

    return this.waves().get(media.id);
  }

  strip(media: MediaItem): Strip | undefined {
    const ready = media.still ? media.thumbnail_path : media.proxy_path;
    if (ready) this.ask(`strip ${media.id}`, () => this.loadStrip(media));

    return this.strips().get(media.id);
  }

  private ask(key: string, load: () => Promise<void>): void {
    if (this.asked.has(key)) return;

    this.asked.add(key);
    // Sans dessin, le clip reste lisible : un échec ne mérite pas d'alerte.
    untracked(load).catch((error) => console.warn(key, error));
  }

  private async loadWave(media: MediaItem): Promise<void> {
    const peaks = new Uint8Array(await this.backend.waveform(media.id));
    this.waves.update((waves) => new Map(waves).set(media.id, peaks));
  }

  private async loadStrip(media: MediaItem): Promise<void> {
    const strip = media.still ? null : await this.backend.filmstrip(media.id);
    const url = this.store.fileUrl(strip?.path ?? media.thumbnail_path);
    if (!url) return;

    const image = new Image();
    image.src = url;
    await image.decode();

    // Une photo est une pellicule d'une seule image.
    const { naturalWidth: width, naturalHeight: height } = image;
    const still = { path: '', step: 1, count: 1, columns: 1, width, height };
    const loaded = { ...(strip ?? still), image };
    this.strips.update((strips) => new Map(strips).set(media.id, loaded));
  }
}
