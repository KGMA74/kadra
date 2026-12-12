import { Component, computed, inject, signal } from '@angular/core';

import { formatTime, MediaItem, Sound, SoundEffect, MusicStyle, Track } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { nearestFree } from './core/timeline-math';
import { Modal } from './modal';
import { t, T } from './core/i18n';

const EFFECTS: { id: SoundEffect; name: string; hint: string }[] = [
  { id: 'whoosh', name: 'Souffle', hint: 'Une coupe, un glissement' },
  { id: 'pop', name: 'Pop', hint: 'Un emoji, un mot qui apparaît' },
  { id: 'ding', name: 'Clochette', hint: 'Une bonne réponse, une astuce' },
  { id: 'boom', name: 'Boum', hint: 'Une révélation, un titre' },
  { id: 'rise', name: 'Montée', hint: 'La tension avant la révélation' },
  { id: 'click', name: 'Clic', hint: 'Un compteur, une case cochée' },
  { id: 'glitch', name: 'Bug', hint: 'Une erreur, un piratage' },
  { id: 'coin', name: 'Pièce', hint: 'De l’argent, une récompense' },
];

const STYLES: { id: MusicStyle; name: string; hint: string }[] = [
  { id: 'chill', name: 'Calme', hint: 'Lo-fi, piano et vinyle' },
  { id: 'upbeat', name: 'Entraînante', hint: 'Pop rythmée' },
  { id: 'tech', name: 'Tech', hint: 'Arpèges électroniques' },
  { id: 'ambient', name: 'Ambiance', hint: 'Nappes lentes, sans batterie' },
  { id: 'afrobeat', name: 'Afrobeat', hint: 'Guitare highlife et congas' },
  { id: 'amapiano', name: 'Amapiano', hint: 'Log drum, shaker et piano' },
  { id: 'coupe_decale', name: 'Coupé-décalé', hint: 'Guitares rapides et cuivres' },
];

const EFFECTS_TRACK = 'Bruitages';

/** Bruitages et musiques fabriqués sur l'ordinateur : originaux et libres de droits. */
@Component({
  selector: 'k-sound-dialog',
  imports: [T, Modal],
  templateUrl: './sound-dialog.html',
  styleUrl: './sound-dialog.css',
})
export class SoundDialog {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  protected readonly effects = EFFECTS;
  protected readonly styles = STYLES;
  protected readonly time = formatTime;

  protected readonly busy = signal(false);
  protected readonly style = signal<MusicStyle>('chill');
  protected readonly length = signal(
    Math.round(Math.min(300, Math.max(5, this.store.duration() || 30))),
  );

  /** Musique fabriquée, à écouter avant de l'ajouter. */
  protected readonly music = signal<MediaItem | null>(null);
  protected readonly musicUrl = signal<string | null>(null);

  /** Musique déjà posée, que la nouvelle peut remplacer. */
  protected readonly current = computed(() => this.musicTrack()?.clips ?? []);
  protected readonly replace = signal(true);

  private sample: HTMLAudioElement | null = null;

  /** Écoute un bruitage (fabriqué une fois, puis gardé dans les médias). */
  protected async listen(effect: SoundEffect): Promise<void> {
    const media = await this.effect(effect);
    const url = media && (await this.playable(media.id));
    if (!url) return;

    this.sample?.pause();
    this.sample = new Audio(url);
    void this.sample.play().catch(() => undefined);
  }

  /** Pose un bruitage à la tête de lecture, sur la piste des bruitages. */
  protected async place(effect: SoundEffect): Promise<void> {
    const media = await this.effect(effect);
    const track = media && (await this.track(EFFECTS_TRACK));
    if (!media || !track) return;

    const start = nearestFree(track.clips, null, this.playback.playhead(), media.duration);
    const outcome = await this.store.edit({
      type: 'add_clip',
      media_id: media.id,
      track_id: track.id,
      start,
    });

    if (outcome?.clip_id) this.store.select(outcome.clip_id);
    this.close();
  }

  protected async compose(): Promise<void> {
    const sound: Sound = {
      type: 'music',
      style: this.style(),
      duration: this.length(),
      seed: Math.floor(Math.random() * 2 ** 32),
    };

    this.music.set(null);
    this.musicUrl.set(null);

    const media = await this.generate(sound);
    if (!media) return;

    this.music.set(media);
    this.musicUrl.set(await this.playable(media.id));
  }

  /** Au début, sur la piste musique, assez bas pour laisser entendre la voix. */
  protected async addMusic(): Promise<void> {
    const media = this.music();
    const track = media && this.musicTrack();
    if (!media || !track) return;

    const replaced = this.replace() ? this.current() : [];
    const remaining = track.clips.filter((c) => !replaced.includes(c));
    const start = nearestFree(remaining, null, 0, media.duration);
    const index = replaced.length;

    const outcome = await this.store.editBatch(
      [
        ...replaced.map((c) => ({ type: 'remove_clip' as const, clip_id: c.id })),
        { type: 'add_clip', media_id: media.id, track_id: track.id, start },
        { type: 'set_audio', clip_id: `$${index}`, volume_db: -18, fade_out: 2 },
      ],
      t('Ajouter une musique'),
    );

    const id = outcome?.clip_ids[index];
    if (id) this.store.select(id);
    this.close();
  }

  protected close(): void {
    this.sample?.pause();
    this.store.dialog.set(null);
  }

  private async effect(effect: SoundEffect): Promise<MediaItem | null> {
    const name = `bruitage-${SLUGS[effect]}.wav`;
    const known = this.store.media().find((m) => m.path.replace(/\\/g, '/').endsWith('/' + name));
    return known ?? this.generate({ type: 'effect', effect });
  }

  /** Le son s'écoute par son proxy, dans le cache du projet, le seul dossier lisible ici. */
  private async playable(id: string): Promise<string | null> {
    for (let i = 0; i < 200; i++) {
      const proxy = this.store.mediaById().get(id)?.proxy_path;
      if (proxy) return this.store.fileUrl(proxy);
      await new Promise((done) => setTimeout(done, 100));
    }

    return null;
  }

  private async generate(sound: Sound): Promise<MediaItem | null> {
    this.busy.set(true);
    try {
      return await this.store.generateSound(sound);
    } finally {
      this.busy.set(false);
    }
  }

  private musicTrack(): Track | undefined {
    return this.store.tracks().find((t) => t.kind === 'audio' && t.role === 'music' && !t.locked);
  }

  private async track(name: string): Promise<Track | undefined> {
    const find = () =>
      this.store.tracks().find((t) => t.kind === 'audio' && t.name === name && !t.locked);

    if (!find()) {
      const added = await this.store.edit({ type: 'add_track', kind: 'audio', name });
      if (added) await this.store.reach(added.revision);
    }

    return find();
  }
}

/** Noms des fichiers, comme le moteur les écrit. */
const SLUGS: Record<SoundEffect, string> = {
  whoosh: 'souffle',
  pop: 'pop',
  ding: 'clochette',
  boom: 'boum',
  rise: 'montee',
  click: 'clic',
  glitch: 'bug',
  coin: 'piece',
};
