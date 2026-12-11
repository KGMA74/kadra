import { Component, computed, inject } from '@angular/core';

import { Icon } from './core/icon';
import { fileName, formatTime, hasVideo, MediaItem } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { nearestFree } from './core/timeline-math';

@Component({
  selector: 'k-media-library',
  imports: [Icon],
  template: `
    <header>
      <h2>Médias</h2>
      <button class="btn" (click)="store.pickMedia()"><k-icon name="plus" />Importer</button>
    </header>

    @for (job of copies(); track job.id) {
      <p class="muted copy">Copie de {{ job.label }}…</p>
    }

    <ul>
      @for (media of store.media(); track media.id) {
        <li
          [title]="media.path"
          (pointerdown)="grab($event, media)"
          (pointermove)="drag($event)"
          (pointerup)="drop($event)"
          (pointercancel)="cancel()"
          (lostpointercapture)="cancel()"
          (dblclick)="add(media)"
        >
          <div class="thumb" [class.audio]="!video(media)">
            @if (store.fileUrl(media.thumbnail_path); as url) {
              <img [src]="url" alt="" draggable="false" />
            } @else if (!video(media)) {
              <k-icon name="sound" />
            }
          </div>
          <div class="info">
            <span class="name">{{ name(media) }}</span>
            <span class="muted num">
              {{ media.still ? 'Image' : time(media.duration) }}
              @if (proxyProgress(media); as progress) {
                · proxy {{ progress }}
              }
            </span>
          </div>
          <button
            class="btn ghost icon"
            title="Ajouter à la tête de lecture"
            [attr.aria-label]="'Ajouter ' + name(media) + ' à la timeline'"
            (pointerdown)="$event.stopPropagation()"
            (dblclick)="$event.stopPropagation()"
            (click)="add(media)"
          >
            <k-icon name="plus" />
          </button>
        </li>
      } @empty {
        <li class="empty muted">
          Glissez ici vos vidéos, voix, musiques et images. Elles seront copiées dans le projet.
        </li>
      }
    </ul>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      border-right: 1px solid var(--line);
      background: var(--panel);
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 10px 12px;
    }
    .copy {
      padding: 0 12px 8px;
    }
    ul {
      flex: 1;
      margin: 0;
      padding: 0 6px 12px;
      overflow-y: auto;
      list-style: none;
    }
    li {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 6px;
      border-radius: var(--radius);
      cursor: grab;
      touch-action: none;
    }
    li:hover:not(.empty) {
      background: var(--raised);
    }
    .empty {
      padding: 6px;
      cursor: default;
    }
    .thumb {
      display: grid;
      flex: none;
      place-items: center;
      width: 44px;
      height: 44px;
      overflow: hidden;
      border-radius: 4px;
      background: var(--bg);
      color: var(--muted);
    }
    .thumb.audio {
      color: var(--track-voice);
    }
    img {
      width: 100%;
      height: 100%;
      object-fit: cover;
    }
    .info {
      display: flex;
      flex: 1;
      flex-direction: column;
      min-width: 0;
    }
    .name {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  `,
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
    const jobs = this.store.jobs().filter((j) => j.kind === 'proxy' && j.label === this.name(media));
    const job = jobs.at(-1);
    if (!job) return 'en attente';
    return job.status === 'running' ? `${Math.round(job.progress * 100)} %` : 'indisponible';
  }

  protected add(media: MediaItem): void {
    const kind = hasVideo(media) ? 'video' : 'audio';
    const track = this.store.tracks().find((t) => t.kind === kind);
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
