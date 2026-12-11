import {
  Component,
  computed,
  DestroyRef,
  effect,
  ElementRef,
  inject,
  signal,
  untracked,
  viewChild,
} from '@angular/core';

import { Icon, IconName } from './core/icon';
import {
  accepts,
  Clip,
  clipDuration,
  clipEnd,
  clipName,
  formatTime,
  MediaItem,
  sourceAt,
  Track,
} from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import {
  clamp,
  clipToSplit,
  nearestFree,
  rulerStep,
  snap,
  snapMove,
  snapTargets,
  trimBounds,
} from './core/timeline-math';

const RULER = 26;
const ROW = 52;
const HANDLE = 8;
const SNAP_PX = 8;
const MIN_ZOOM = 4;
const MAX_ZOOM = 400;

interface Target {
  trackId: string;
  start: number;
}

type Drag =
  | { kind: 'scrub' }
  | { kind: 'move'; clip: Clip; grab: number; x: number; target: Target | null }
  | { kind: 'trim'; clip: Clip; edge: 'start' | 'end'; start: number; end: number }
  | { kind: 'drop'; media: MediaItem; target: Target | null };

interface Hit {
  track: Track;
  clip: Clip;
  edge: 'start' | 'end' | null;
}

@Component({
  selector: 'k-timeline',
  imports: [Icon],
  template: `
    <div class="tools">
      <button class="btn ghost" [disabled]="textLocked()" (click)="addText()">
        <k-icon name="text" />Texte
      </button>
      <button class="btn ghost" title="Couper (S)" [disabled]="!splittable()" (click)="split()">
        <k-icon name="split" />Couper
      </button>
      <button
        class="btn ghost"
        title="Supprimer (Suppr)"
        [disabled]="!removable()"
        (click)="remove()"
      >
        <k-icon name="trash" />Supprimer
      </button>
      <button
        class="btn ghost"
        title="Aimanter les clips entre eux et à la tête de lecture"
        [class.on]="magnet()"
        [attr.aria-pressed]="magnet()"
        (click)="magnet.set(!magnet())"
      >
        <k-icon name="magnet" />Magnétisme
      </button>
      <button
        class="btn ghost"
        title="Transcrire la voix et sous-titrer tout le montage"
        [disabled]="store.duration() === 0 || store.busy() !== null"
        (click)="store.captionTimeline()"
      >
        <k-icon name="captions" />{{ captionsLabel() }}
      </button>
      <button
        class="btn ghost"
        title="Retirer le bruit de fond et rendre la voix plus nette"
        [disabled]="store.duration() === 0 || store.busy() !== null"
        (click)="store.cleanTimeline()"
      >
        <k-icon name="voice" />{{ cleanLabel() }}
      </button>
      <button
        class="btn ghost"
        title="Retirer les silences de la voix et resserrer le montage"
        [disabled]="store.duration() === 0 || store.busy() !== null"
        (click)="store.cutSilences()"
      >
        <k-icon name="silence" />{{
          store.busy() === 'silences' ? 'Analyse…' : 'Couper les silences'
        }}
      </button>
      <span class="space"></span>
      <button
        class="btn ghost icon"
        title="Dézoomer (Ctrl + molette)"
        aria-label="Dézoomer"
        (click)="zoomBy(1 / 1.4)"
      >
        <k-icon name="minus" />
      </button>
      <button
        class="btn ghost icon"
        title="Zoomer (Ctrl + molette)"
        aria-label="Zoomer"
        (click)="zoomBy(1.4)"
      >
        <k-icon name="plus" />
      </button>
      <button
        class="btn ghost icon"
        title="Tout afficher"
        aria-label="Tout afficher"
        [disabled]="store.duration() === 0"
        (click)="fit()"
      >
        <k-icon name="fit" />
      </button>
    </div>

    <div class="body">
      <div class="heads">
        @for (track of store.tracks(); track track.id) {
          <div class="head" [style.--color]="color(track)">
            <span class="name">{{ track.name }}</span>
            <button
              class="btn ghost icon"
              [title]="muteLabel(track)"
              [attr.aria-label]="muteLabel(track) + ' : ' + track.name"
              [attr.aria-pressed]="track.muted"
              [class.off]="track.muted"
              (click)="
                store.edit({ type: 'set_track', track_id: track.id, muted: !track.muted })
              "
            >
              <k-icon [name]="muteIcon(track)" />
            </button>
            <button
              class="btn ghost icon"
              [title]="track.locked ? 'Déverrouiller' : 'Verrouiller'"
              [attr.aria-label]="(track.locked ? 'Déverrouiller ' : 'Verrouiller ') + track.name"
              [attr.aria-pressed]="track.locked"
              [class.off]="track.locked"
              (click)="
                store.edit({ type: 'set_track', track_id: track.id, locked: !track.locked })
              "
            >
              <k-icon [name]="track.locked ? 'lock' : 'unlock'" />
            </button>
          </div>
        }
      </div>
      <div #viewport class="viewport">
        <canvas
          #canvas
          aria-label="Timeline"
          [style.cursor]="cursor()"
          (pointerdown)="down($event)"
          (pointermove)="move($event)"
          (pointerup)="up()"
          (pointercancel)="drag.set(null)"
          (lostpointercapture)="drag.set(null)"
        ></canvas>
      </div>
    </div>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-width: 0;
      border-top: 1px solid var(--line);
      background: var(--panel);
    }
    .tools {
      display: flex;
      align-items: center;
      gap: 2px;
      padding: 4px 8px;
      border-bottom: 1px solid var(--line);
    }
    .space {
      flex: 1;
    }
    .body {
      display: grid;
      grid-template-columns: 168px 1fr;
      min-width: 0;
    }
    .heads {
      padding-top: 26px;
      border-right: 1px solid var(--line);
    }
    .head {
      display: flex;
      align-items: center;
      height: 52px;
      padding: 0 4px 0 12px;
      border-top: 1px solid var(--line);
    }
    .name {
      flex: 1;
      color: var(--color);
    }
    .head .btn {
      color: var(--muted);
    }
    .head .btn.off {
      color: var(--accent);
    }
    .viewport {
      min-width: 0;
      overflow: hidden;
    }
    canvas {
      display: block;
      touch-action: none;
    }
  `,
})
export class Timeline {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  private readonly viewport = viewChild.required<ElementRef<HTMLElement>>('viewport');
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');

  /** Pixels par seconde. */
  private readonly zoom = signal(40);
  /** Décalage horizontal en pixels. */
  private readonly scroll = signal(0);
  private readonly width = signal(0);
  protected readonly magnet = signal(true);
  protected readonly drag = signal<Drag | null>(null);
  protected readonly cursor = signal('default');

  private readonly height = computed(() => RULER + this.store.tracks().length * ROW);

  protected readonly splittable = computed(() =>
    clipToSplit(this.store.tracks(), this.store.selectedId(), this.playback.playhead()),
  );
  protected readonly removable = computed(() => {
    const s = this.store.selection();
    return s && !s.track.locked ? s.clip : null;
  });
  protected readonly captionsLabel = computed(() => {
    if (this.store.busy() !== 'captions') return 'Sous-titres';
    const job = this.store.jobs().find((j) => j.kind === 'transcribe' && j.status === 'running');
    return job ? `Transcription ${Math.round(job.progress * 100)} %` : 'Transcription…';
  });
  protected readonly cleanLabel = computed(() => {
    if (this.store.busy() !== 'clean') return 'Nettoyer la voix';
    const job = this.store.jobs().find((j) => j.kind === 'clean' && j.status === 'running');
    return `Nettoyage ${Math.round((job?.progress ?? 0) * 100)} %`;
  });
  private readonly textTrack = computed(() =>
    this.store.tracks().find((t) => t.kind === 'text' && t.role !== 'captions'),
  );
  protected readonly textLocked = computed(() => this.textTrack()?.locked ?? true);

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const observer = new ResizeObserver(() =>
      this.width.set(this.viewport().nativeElement.clientWidth),
    );
    observer.observe(host);

    // Angular déclare ses écouteurs `wheel` passifs : preventDefault y serait sans effet.
    const wheel = (event: WheelEvent) => this.wheel(event);
    host.addEventListener('wheel', wheel, { passive: false });
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') this.drag.set(null);
    };
    document.addEventListener('keydown', escape);
    inject(DestroyRef).onDestroy(() => {
      observer.disconnect();
      host.removeEventListener('wheel', wheel);
      document.removeEventListener('keydown', escape);
    });

    effect(() => this.draw());
    effect(() => {
      const drag = this.store.mediaDrag();
      untracked(() => this.followMediaDrag(drag));
    });
    // La vue suit la tête de lecture pendant la lecture.
    effect(() => {
      if (!this.playback.playing()) return;
      const x = this.playback.playhead() * this.zoom();
      const scroll = untracked(this.scroll);
      const width = this.width();
      if (x < scroll || x > scroll + width * 0.9) this.setScroll(x - width * 0.1);
    });
  }

  // --- Actions ------------------------------------------------------------

  split(): void {
    const clip = this.splittable();
    if (!clip) return;
    const at = this.playback.playhead();
    void this.store.edit({ type: 'split_clip', clip_id: clip.id, at });
  }

  remove(): void {
    const clip = this.removable();
    if (clip) void this.store.edit({ type: 'remove_clip', clip_id: clip.id });
  }

  protected async addText(): Promise<void> {
    const track = this.textTrack();
    if (!track) return;
    const duration = 2;
    const start = nearestFree(track.clips, null, this.playback.playhead(), duration);
    const outcome = await this.store.edit({
      type: 'add_text',
      track_id: track.id,
      start,
      duration,
      content: 'Votre texte',
    });
    if (outcome?.clip_id) {
      this.store.selectedId.set(outcome.clip_id);
      this.playback.pause();
      this.playback.seek(start);
    }
  }

  protected zoomBy(factor: number, x = this.width() / 2): void {
    const time = this.timeAt(x);
    this.zoom.update((z) => clamp(z * factor, MIN_ZOOM, MAX_ZOOM));
    this.setScroll(time * this.zoom() - x);
  }

  protected fit(): void {
    const duration = this.store.duration();
    if (duration === 0) return;
    this.zoom.set(clamp((this.width() - 48) / duration, MIN_ZOOM, MAX_ZOOM));
    this.setScroll(0);
  }

  protected color(track: Track): string {
    if (track.kind === 'text') return '#d9a441';
    if (track.kind === 'video') return '#5b8def';
    return track.role === 'music' ? '#b075d6' : '#4fb286';
  }

  protected muteLabel(track: Track): string {
    if (track.kind === 'text') return track.muted ? 'Afficher' : 'Masquer';
    return track.muted ? 'Rétablir le son' : 'Couper le son';
  }

  protected muteIcon(track: Track): IconName {
    if (track.kind === 'text') return track.muted ? 'hidden' : 'eye';
    return track.muted ? 'mute' : 'sound';
  }

  // --- Géométrie ----------------------------------------------------------

  private timeAt(x: number): number {
    return (x + this.scroll()) / this.zoom();
  }

  private xOf(time: number): number {
    return time * this.zoom() - this.scroll();
  }

  private rowAt(y: number): number {
    return Math.floor((y - RULER) / ROW);
  }

  private setScroll(x: number): void {
    const end = Math.max(this.store.duration(), this.playback.playhead()) * this.zoom();
    this.scroll.set(clamp(x, 0, Math.max(0, end - this.width() * 0.4)));
  }

  private hit(x: number, y: number): Hit | null {
    const track = this.store.tracks()[this.rowAt(y)];
    if (!track || y < RULER) return null;
    const time = this.timeAt(x);
    const clip = track.clips.find((c) => time >= c.start && time < clipEnd(c));
    if (!clip) return null;
    const left = x - this.xOf(clip.start);
    const right = this.xOf(clipEnd(clip)) - x;
    // Sur un clip étroit, le centre reste saisissable.
    const handle = Math.min(HANDLE, (left + right) / 3);
    const edge = left < handle ? 'start' : right < handle ? 'end' : null;
    return { track, clip, edge: track.locked ? null : edge };
  }

  private targets(exceptId: string | null): number[] {
    if (!this.magnet()) return [];
    return snapTargets(this.store.tracks(), exceptId, this.playback.playhead());
  }

  /** Destination d'un clip posé sur la ligne `y`, ou `null` si elle ne convient pas. */
  private target(
    y: number,
    start: number,
    duration: number,
    exceptId: string | null,
    fits: (track: Track) => boolean,
    fallback: Track | null,
  ): Target | null {
    const under = this.store.tracks()[this.rowAt(y)];
    const track = under && fits(under) ? under : fallback;
    if (!track) return null;
    const snapped = snapMove(start, duration, this.targets(exceptId), SNAP_PX / this.zoom());
    return {
      trackId: track.id,
      start: nearestFree(track.clips, exceptId, Math.max(0, snapped), duration),
    };
  }

  // --- Pointeur -----------------------------------------------------------

  protected down(event: PointerEvent): void {
    if (event.button !== 0) return;
    const { offsetX: x, offsetY: y } = event;
    this.canvas().nativeElement.setPointerCapture(event.pointerId);
    const hit = this.hit(x, y);
    if (!hit) {
      if (y >= RULER) this.store.selectedId.set(null);
      this.drag.set({ kind: 'scrub' });
      this.scrub(x);
      return;
    }
    const { clip, track, edge } = hit;
    this.store.selectedId.set(clip.id);
    if (track.locked) return;
    this.drag.set(
      edge
        ? { kind: 'trim', clip, edge, start: clip.start, end: clipEnd(clip) }
        : { kind: 'move', clip, grab: this.timeAt(x) - clip.start, x, target: null },
    );
  }

  protected move(event: PointerEvent): void {
    const { offsetX: x, offsetY: y } = event;
    const drag = this.drag();
    switch (drag?.kind) {
      case 'scrub':
        this.scrub(x);
        break;
      case 'move': {
        if (!drag.target && Math.abs(x - drag.x) < 4) break;
        const { clip } = drag;
        const media = this.store.mediaById().get(clip.media_id ?? '');
        const origin = this.store.tracks().find((t) => t.clips.some((c) => c.id === clip.id));
        const fits = (t: Track) =>
          clip.text ? t.kind === 'text' && !t.locked : !!media && t.kind === origin?.kind && accepts(t, media);
        const start = this.timeAt(x) - drag.grab;
        const target = this.target(y, start, clipDuration(clip), clip.id, fits, origin ?? null);
        this.drag.set({ ...drag, target });
        break;
      }
      case 'trim': {
        const { clip, edge } = drag;
        const track = this.store.tracks().find((t) => t.clips.some((c) => c.id === clip.id));
        const media = this.store.mediaById().get(clip.media_id ?? '');
        const time = snap(this.timeAt(x), this.targets(clip.id), SNAP_PX / this.zoom());
        const limit = media && !media.still ? media.duration : null;
        const bounds = trimBounds(clip, edge, time, track?.clips ?? [], limit);
        this.drag.set({ ...drag, ...bounds });
        break;
      }
      case 'drop':
        break;
      default: {
        const hit = this.hit(x, y);
        this.cursor.set(hit?.edge ? 'ew-resize' : hit ? 'grab' : 'default');
      }
    }
  }

  protected up(): void {
    const drag = this.drag();
    this.drag.set(null);
    if (drag?.kind === 'move' && drag.target) {
      const { trackId: track_id, start } = drag.target;
      const unchanged =
        start === drag.clip.start &&
        this.store.tracks().find((t) => t.id === track_id)?.clips.includes(drag.clip);
      if (!unchanged) {
        void this.store.edit({ type: 'move_clip', clip_id: drag.clip.id, track_id, start });
      }
    } else if (drag?.kind === 'trim') {
      const { clip, edge, start, end } = drag;
      if (edge === 'start' && start !== clip.start) {
        const in_point = sourceAt(clip, start);
        void this.store.edit({ type: 'trim_clip', clip_id: clip.id, start, in_point });
      } else if (edge === 'end' && end !== clipEnd(clip)) {
        const out_point = sourceAt(clip, end);
        void this.store.edit({ type: 'trim_clip', clip_id: clip.id, out_point });
      }
    }
  }

  private scrub(x: number): void {
    this.playback.pause();
    this.playback.seek(this.timeAt(x));
  }

  private wheel(event: WheelEvent): void {
    event.preventDefault();
    if (event.ctrlKey) {
      const x = event.clientX - this.canvas().nativeElement.getBoundingClientRect().left;
      this.zoomBy(Math.exp(-event.deltaY * 0.002), Math.max(0, x));
    } else {
      this.setScroll(this.scroll() + event.deltaX + event.deltaY);
    }
  }

  /** Média glissé depuis la bibliothèque. */
  private followMediaDrag(drag: ReturnType<typeof this.store.mediaDrag>): void {
    if (!drag) {
      if (this.drag()?.kind === 'drop') this.drag.set(null);
      return;
    }
    const box = this.canvas().nativeElement.getBoundingClientRect();
    const inside =
      drag.x >= box.left && drag.x < box.right && drag.y >= box.top && drag.y < box.bottom;
    const { media } = drag;
    const fits = (t: Track) => accepts(t, media);
    const target = inside
      ? this.target(
          drag.y - box.top,
          this.timeAt(drag.x - box.left),
          media.duration,
          null,
          fits,
          this.store.tracks().find(fits) ?? null,
        )
      : null;
    if (drag.phase === 'move') {
      this.drag.set({ kind: 'drop', media, target });
      return;
    }
    this.drag.set(null);
    this.store.mediaDrag.set(null);
    if (target) {
      void this.store.edit({
        type: 'add_clip',
        media_id: media.id,
        track_id: target.trackId,
        start: target.start,
      });
    }
  }

  // --- Dessin -------------------------------------------------------------

  private draw(): void {
    const canvas = this.canvas().nativeElement;
    const width = this.width();
    const height = this.height();
    const ratio = devicePixelRatio;
    const pixelWidth = Math.round(width * ratio);
    const pixelHeight = Math.round(height * ratio);
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
    }
    const ctx = canvas.getContext('2d');
    if (!ctx || width === 0) return;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    ctx.font = '12px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';
    ctx.textBaseline = 'middle';

    this.drawRuler(ctx, width);
    const drag = this.drag();
    this.store.tracks().forEach((track, row) => {
      const y = RULER + row * ROW;
      ctx.fillStyle = '#2e3136';
      ctx.fillRect(0, y, width, 1);
      for (const clip of track.clips) {
        let { start } = clip;
        let end = clipEnd(clip);
        if (drag?.kind === 'move' && drag.clip.id === clip.id && drag.target) continue;
        if (drag?.kind === 'trim' && drag.clip.id === clip.id) ({ start, end } = drag);
        this.drawClip(ctx, track, clip, y, start, end);
      }
      if (drag?.kind === 'move' && drag.target?.trackId === track.id) {
        const { start } = drag.target;
        this.drawClip(ctx, track, drag.clip, y, start, start + clipDuration(drag.clip));
      }
      if (drag?.kind === 'drop' && drag.target?.trackId === track.id) {
        const { start } = drag.target;
        ctx.fillStyle = this.color(track) + '66';
        this.box(ctx, this.xOf(start), y, drag.media.duration * this.zoom());
        ctx.fill();
      }
    });
    this.drawPlayhead(ctx, height);
  }

  private drawRuler(ctx: CanvasRenderingContext2D, width: number): void {
    const step = rulerStep(this.zoom());
    ctx.fillStyle = '#9a9ca3';
    const first = Math.floor(this.timeAt(0) / step);
    const last = Math.ceil(this.timeAt(width) / step);
    for (let i = first; i <= last; i++) {
      const x = Math.round(this.xOf(i * step));
      ctx.fillRect(x, RULER - 8, 1, 8);
      const label = formatTime(i * step);
      ctx.fillText(step < 1 ? label : label.slice(0, -2), x + 4, RULER - 13);
      for (let sub = 1; sub < 5; sub++) {
        ctx.fillRect(Math.round(this.xOf((i + sub / 5) * step)), RULER - 4, 1, 4);
      }
    }
  }

  private box(ctx: CanvasRenderingContext2D, x: number, y: number, width: number): void {
    ctx.beginPath();
    ctx.roundRect(x + 0.5, y + 5, Math.max(width - 1, 2), ROW - 9, 4);
  }

  private drawClip(
    ctx: CanvasRenderingContext2D,
    track: Track,
    clip: Clip,
    y: number,
    start: number,
    end: number,
  ): void {
    const x = this.xOf(start);
    const w = (end - start) * this.zoom();
    if (x > this.width() || x + w < 0) return;
    const color = this.color(track);
    const selected = clip.id === this.store.selectedId();

    ctx.save();
    ctx.globalAlpha = track.muted || track.locked ? 0.45 : 1;
    this.box(ctx, x, y, w);
    ctx.fillStyle = color + (selected ? 'aa' : '66');
    ctx.fill();
    ctx.save();
    ctx.clip();

    ctx.fillStyle = 'rgb(0 0 0 / 0.35)';
    const top = y + 5;
    const bottom = y + ROW - 4;
    const fade = (from: number, to: number) => {
      ctx.beginPath();
      ctx.moveTo(from, top);
      ctx.lineTo(to, top);
      ctx.lineTo(from, bottom);
      ctx.fill();
    };
    if (clip.fade_in > 0) fade(x, x + clip.fade_in * this.zoom());
    if (clip.fade_out > 0) fade(x + w, x + w - clip.fade_out * this.zoom());

    if (clip.transition) {
      ctx.fillStyle = 'rgb(255 255 255 / 0.28)';
      ctx.beginPath();
      ctx.moveTo(x, top);
      ctx.lineTo(x + clip.transition.duration * this.zoom(), bottom);
      ctx.lineTo(x, bottom);
      ctx.fill();
    }

    const media = this.store.mediaById().get(clip.media_id ?? '');
    ctx.fillStyle = '#ecebe6';
    // Le nom reste visible quand le début du clip sort de l'écran.
    const speed = clip.speed === 1 ? '' : ` ×${clip.speed}`;
    ctx.fillText(clipName(clip, media) + speed, Math.max(x, 0) + 10, y + ROW / 2);
    if (selected && !track.locked) {
      ctx.fillStyle = '#fff';
      ctx.fillRect(x + 3, y + 18, 2, ROW - 35);
      ctx.fillRect(x + w - 5, y + 18, 2, ROW - 35);
    }
    ctx.restore();

    ctx.strokeStyle = selected ? '#fff' : color;
    ctx.lineWidth = selected ? 1.5 : 1;
    this.box(ctx, x, y, w);
    ctx.stroke();
    ctx.restore();
  }

  private drawPlayhead(ctx: CanvasRenderingContext2D, height: number): void {
    const x = Math.round(this.xOf(this.playback.playhead()));
    ctx.fillStyle = '#ff5a4f';
    ctx.fillRect(x, 8, 1, height - 8);
    ctx.beginPath();
    ctx.roundRect(x - 4.5, 2, 10, 12, 3);
    ctx.fill();
  }
}
