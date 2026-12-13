import { Component, computed, inject } from '@angular/core';

import { Icon } from './core/icon';
import { accepts, fileName, formatTime, hasVideo, MediaItem, RangeFit } from './core/models';
import { Playback } from './core/playback';
import { EditorStore, MenuItem } from './core/store';
import { nearestFree, sceneAt } from './core/timeline-math';
import { t, T } from './core/i18n';

@Component({
  selector: 'k-media-library',
  imports: [T, Icon],
  templateUrl: './media-library.html',
  styleUrl: './media-library.css',
})
export class MediaLibrary {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  protected readonly video = hasVideo;
  protected readonly time = formatTime;

  protected readonly copies = computed(() =>
    this.store.jobs().filter((j) => j.kind === 'import' && j.status === 'running'),
  );

  private grabbed: { media: MediaItem; x: number; y: number } | null = null;

  protected name(media: MediaItem): string {
    return fileName(media.path);
  }

  protected proxyProgress(media: MediaItem): string | null {
    if (media.proxy_path) return null;

    const jobs = this.store
      .jobs()
      .filter((j) => j.kind === 'proxy' && j.label === this.name(media));

    const job = jobs.at(-1);
    if (!job) return t('en attente');

    return job.status === 'running' ? `${Math.round(job.progress * 100)} %` : t('indisponible');
  }

  protected menu(event: MouseEvent, media: MediaItem): void {
    const chosen = this.store.selection();
    const clip = chosen?.media && accepts(chosen.track, media) ? chosen.clip : null;

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        { label: 'Ajouter à la tête de lecture', action: () => this.add(media) },
        {
          label: 'Remplacer le clip choisi',
          disabled: !clip || clip.media_id === media.id,
          action: () => {
            if (clip) void this.store.replaceMedia(clip, media);
          },
        },
        ...this.sceneItems(media),
        {
          label: 'Retirer du projet',
          action: () => this.store.removeMedia(media),
          danger: true,
        },
        {
          label: 'Mettre son fichier à la corbeille…',
          action: () => this.store.deleteMedia(media),
          danger: true,
        },
      ],
    });
  }

  /** Remplacer l'image de la scène où se trouve la tête de lecture. */
  private sceneItems(media: MediaItem): MenuItem[] {
    const scene = sceneAt(this.store.markers(), this.playback.playhead(), this.store.duration());
    if (!scene || !hasVideo(media)) return [];

    const { name, start, end } = scene;
    const replace = (label: string, fit: RangeFit): MenuItem => ({
      label: t(label, { name }),
      action: () =>
        void this.store.edit({ type: 'replace_range', start, end, media_id: media.id, fit }),
    });

    const length = end - start;
    if (media.still || media.duration >= length - 0.02) {
      return [replace('Remplacer l’image de la scène « {name} »', 'trim')];
    }

    // Trop court pour la scène : le ralentir, ou raccourcir la scène.
    const slow = replace('Remplacer la scène « {name} », au ralenti', 'stretch');
    return [
      { ...slow, disabled: media.duration / length < 0.25 },
      replace('Remplacer la scène « {name} », et la raccourcir', 'ripple'),
    ];
  }

  protected add(media: MediaItem): void {
    const kind = hasVideo(media) ? 'video' : 'audio';
    const tracks = this.store.tracks().filter((t) => t.kind === kind && !t.locked);
    const track = tracks.find((t) => t.role === 'voice') ?? tracks.at(-1);
    if (!track) return;

    const start = nearestFree(track.clips, null, this.playback.playhead(), media.duration);
    void this.store.edit({ type: 'add_clip', media_id: media.id, track_id: track.id, start });
  }

  // Le glisser-déposer HTML5 est capté par Tauri (dépôt de fichiers) : on utilise les
  // événements pointeur.

  protected grab(event: PointerEvent, media: MediaItem): void {
    if (event.button !== 0) return;

    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    this.grabbed = { media, x: event.clientX, y: event.clientY };
  }

  protected drag(event: PointerEvent): void {
    const g = this.grabbed;
    if (!g) return;

    const moving = this.store.mediaDrag() !== null;
    if (!moving && Math.hypot(event.clientX - g.x, event.clientY - g.y) < 5) return;

    this.store.mediaDrag.set({
      media: g.media,
      x: event.clientX,
      y: event.clientY,
      phase: 'move',
    });
  }

  protected drop(event: PointerEvent): void {
    this.grabbed = null;
    if (!this.store.mediaDrag()) return;

    this.store.mediaDrag.update(
      (d) => d && { ...d, x: event.clientX, y: event.clientY, phase: 'drop' },
    );
  }

  protected cancel(): void {
    this.grabbed = null;
    // La capture est aussi perdue après un dépôt réussi, que la timeline doit encore traiter.
    this.store.mediaDrag.update((d) => (d?.phase === 'drop' ? d : null));
  }
}
