import {
  Component,
  computed,
  DestroyRef,
  ElementRef,
  inject,
  signal,
  viewChild,
  viewChildren,
} from '@angular/core';

import { Icon } from './core/icon';
import {
  Clip,
  clipDuration,
  clipEnd,
  formatTime,
  sourceAt,
  TextStyle,
  Track,
  zoomAt,
} from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import {
  clamp,
  entrance,
  fadeAt,
  popScale,
  tailOf,
  textParts,
  wordAt,
  wordStarts,
} from './core/timeline-math';

interface Source {
  clip: Clip;
  track: Track;
  url: string;
  still: boolean;
  layer: number;
  /** Temps pendant lequel le clip reste visible sous la transition du suivant. */
  tail: number;
}

/** Écart toléré entre un média et la tête de lecture pendant la lecture. */
const DRIFT = 0.15;
/** Atténuation approximative de la musique sous la voix (l'export fait un vrai ducking). */
const DUCKING = 0.35;

@Component({
  selector: 'k-preview',
  imports: [Icon],
  template: `
    <div class="stage">
      <div
        #frame
        class="frame"
        [style.aspect-ratio]="ratio()"
        (pointerdown)="store.selectedId.set(null)"
      >
        @for (source of videos(); track source.clip.id) {
          <div
            #shot
            class="shot"
            [class.whole]="source.clip.framing.fit !== 'cover'"
            [attr.data-clip]="source.clip.id"
            [style.z-index]="source.layer"
            [style.--at]="aim(source.clip)"
          >
            @if (source.still) {
              @if (source.clip.framing.fit === 'blur') {
                <img class="backdrop" [src]="source.url" alt="" />
              }
              <img [src]="source.url" alt="" />
            } @else {
              @if (source.clip.framing.fit === 'blur') {
                <video
                  #player
                  class="backdrop"
                  data-silent="true"
                  playsinline
                  preload="auto"
                  [attr.data-clip]="source.clip.id"
                  [src]="source.url"
                ></video>
              }
              <video
                #player
                playsinline
                preload="auto"
                [attr.data-clip]="source.clip.id"
                [src]="source.url"
              ></video>
            }
          </div>
        }
        @for (clip of texts(); track clip.id) {
          <div
            #text
            class="text"
            [attr.data-clip]="clip.id"
            [class.selected]="clip.id === store.selectedId()"
            [style]="textStyle(clip)"
            (pointerdown)="grabText($event, clip)"
            (pointermove)="dragText($event)"
            (pointerup)="dropText()"
            (pointercancel)="cancelText()"
            (lostpointercapture)="cancelText()"
            >@for (part of parts(clip); track $index) {<span
              [attr.data-part]="part.word ? 'word' : 'space'"
              [textContent]="part.text"
            ></span>}</div
          >
        }
        @if (waiting(); as message) {
          <p class="waiting">{{ message }}</p>
        }
        @if (safeZones()) {
          <div class="zones" aria-hidden="true">
            <div class="safe"></div>
            <span class="right">Boutons</span>
            <span class="bottom">Titre et chaîne</span>
          </div>
        }
      </div>
      @for (source of audios(); track source.clip.id) {
        <audio
          #player
          preload="auto"
          [attr.data-clip]="source.clip.id"
          [src]="source.url"
        ></audio>
      }
    </div>

    <div class="controls">
      <span class="num">
        {{ time(playback.playhead()) }}
        <span class="muted">/ {{ time(store.duration()) }}</span>
      </span>
      <div class="buttons">
        <button
          class="btn ghost icon"
          title="Revenir au début"
          aria-label="Revenir au début"
          (click)="playback.seek(0)"
        >
          <k-icon name="start" />
        </button>
        <button
          class="btn icon"
          title="Lecture / pause (Espace)"
          [attr.aria-label]="playback.playing() ? 'Pause' : 'Lecture'"
          [disabled]="store.duration() === 0"
          (click)="playback.toggle()"
        >
          <k-icon [name]="playback.playing() ? 'pause' : 'play'" />
        </button>
      </div>
      <button
        class="btn ghost"
        [class.on]="safeZones()"
        [attr.aria-pressed]="safeZones()"
        title="Zones couvertes par l'interface de YouTube Shorts"
        (click)="safeZones.set(!safeZones())"
      >
        <k-icon name="frame" />Zones sûres
      </button>
    </div>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-width: 0;
      min-height: 0;
    }
    .stage {
      display: flex;
      flex: 1;
      justify-content: center;
      min-height: 0;
      padding: 14px 14px 6px;
    }
    .frame {
      position: relative;
      height: 100%;
      max-width: 100%;
      overflow: hidden;
      border-radius: 4px;
      background: #000;
      container-type: size;
    }
    .shot {
      position: absolute;
      inset: 0;
      overflow: hidden;
      background: #000;
      visibility: hidden;
      pointer-events: none;
    }
    .shot::after {
      position: absolute;
      inset: 0;
      background: #fff;
      content: '';
      opacity: var(--flash, 0);
    }
    .shot > * {
      position: absolute;
      width: 100%;
      height: 100%;
      object-fit: cover;
      object-position: var(--at);
      transform: scale(var(--zoom, 1));
      transform-origin: var(--at);
    }
    .whole > * {
      object-fit: contain;
    }
    .shot > .backdrop {
      object-fit: cover;
      object-position: 50%;
      filter: blur(2.5cqh);
      /* Les bords floutés, à demi transparents, restent hors champ. */
      transform: scale(calc(var(--zoom, 1) * 1.1));
    }
    .text {
      position: absolute;
      z-index: 50;
      transform: translate(-50%, -50%);
      font-family: Arial, 'Liberation Sans', sans-serif;
      font-weight: 700;
      line-height: 1.15;
      text-align: center;
      white-space: pre;
      paint-order: stroke fill;
      cursor: move;
      touch-action: none;
    }
    .text.selected {
      outline: 1px dashed #fff;
      outline-offset: 4px;
    }
    .waiting {
      position: absolute;
      inset: auto 0 50%;
      z-index: 40;
      color: var(--muted);
      text-align: center;
    }
    .zones {
      position: absolute;
      inset: 0;
      z-index: 60;
      pointer-events: none;
    }
    /* Marges conseillées par YouTube pour 1080×1920 : haut 288, droite 192, bas 672,
       gauche 48. Les boutons ne sont qu'à droite : la zone libre n'est pas centrée. */
    .safe {
      position: absolute;
      inset: 15% 17.8% 35% 4.4%;
      outline: 1px dashed rgb(255 255 255 / 0.6);
      box-shadow: 0 0 0 100cqh rgb(255 90 79 / 0.2);
    }
    .zones span {
      position: absolute;
      color: #fff;
      font-size: 11px;
      text-shadow: 0 0 3px #000;
    }
    .zones .right {
      right: 8.9%;
      bottom: 36%;
      writing-mode: vertical-rl;
      transform: translateX(50%);
    }
    .zones .bottom {
      bottom: 16%;
      left: 4.4%;
    }
    .controls {
      display: grid;
      grid-template-columns: 1fr auto 1fr;
      align-items: center;
      padding: 4px 14px 10px;
    }
    .controls > :last-child {
      justify-self: end;
    }
    .buttons {
      display: flex;
      gap: 4px;
    }
  `,
})
export class Preview {
  protected readonly store = inject(EditorStore);
  protected readonly playback = inject(Playback);

  protected readonly time = formatTime;
  protected readonly safeZones = signal(false);
  /** Position provisoire d'un texte en cours de déplacement. */
  protected readonly moved = signal<{ id: string; x: number; y: number } | null>(null);

  private readonly frame = viewChild.required<ElementRef<HTMLElement>>('frame');
  private readonly shots = viewChildren<ElementRef<HTMLElement>>('shot');
  private readonly players = viewChildren<ElementRef<HTMLMediaElement>>('player');
  private readonly textElements = viewChildren<ElementRef<HTMLElement>>('text');
  private grabbed: { clip: Clip; x: number; y: number } | null = null;

  protected readonly ratio = computed(() => {
    const p = this.store.project();
    return p ? `${p.width} / ${p.height}` : '9 / 16';
  });

  /** Clips à précharger autour de la tête de lecture. */
  private readonly sources = computed<Source[]>(
    () => {
      const now = this.playback.coarse();
      const tracks = this.store.tracks();
      return tracks.flatMap((track, index) =>
        track.clips
          .map((clip, i) => ({ clip, tail: tailOf(clip, track.clips[i + 1]) }))
          .filter(
            ({ clip: c, tail }) =>
              c.media_id && c.start < now + 2.5 && clipEnd(c) + tail > now - 0.5,
          )
          .flatMap(({ clip, tail }) => {
            const media = this.store.mediaById().get(clip.media_id ?? '');
            const url = this.store.fileUrl(media?.proxy_path);
            const still = media?.still ?? false;
            const layer = tracks.length - index;
            return url ? [{ clip, track, url, still, layer, tail }] : [];
          }),
      );
    },
    {
      equal: (a, b) =>
        a.length === b.length &&
        a.every((s, i) => s.clip === b[i].clip && s.track === b[i].track && s.url === b[i].url),
    },
  );

  protected readonly videos = computed(() => this.sources().filter((s) => s.track.kind === 'video'));
  protected readonly audios = computed(() => this.sources().filter((s) => s.track.kind === 'audio'));

  protected readonly texts = computed(
    () => {
      const now = this.playback.playhead();
      return this.store
        .tracks()
        .filter((t) => t.kind === 'text' && !t.muted)
        .flatMap((t) => t.clips)
        .filter((c) => now >= c.start && now < clipEnd(c));
    },
    { equal: (a, b) => a.length === b.length && a.every((c, i) => c === b[i]) },
  );

  protected readonly waiting = computed(() => {
    const now = this.playback.playhead();
    const missing = this.store
      .tracks()
      .filter((t) => t.kind === 'video')
      .flatMap((t) => t.clips)
      .some(
        (c) =>
          now >= c.start &&
          now < clipEnd(c) &&
          !this.store.mediaById().get(c.media_id ?? '')?.proxy_path,
      );
    return missing ? 'Préparation de l’aperçu…' : null;
  });

  constructor() {
    let request = 0;
    const loop = () => {
      this.sync();
      request = requestAnimationFrame(loop);
    };
    request = requestAnimationFrame(loop);
    inject(DestroyRef).onDestroy(() => cancelAnimationFrame(request));
  }

  /** Aligne chaque média sur la tête de lecture. Appelé à chaque image. */
  private sync(): void {
    const now = this.playback.playhead();
    const playing = this.playback.playing();
    const sources = new Map(this.sources().map((s) => [s.clip.id, s]));
    const isActive = (s: Source) => now >= s.clip.start && now < clipEnd(s.clip) + s.tail;
    const voice = this.sources().some(
      (s) => s.track.role === 'voice' && !s.track.muted && isActive(s),
    );

    for (const { nativeElement: el } of this.shots()) {
      const source = sources.get(el.dataset['clip'] ?? '');
      if (!source) continue;
      el.style.visibility = isActive(source) ? 'visible' : 'hidden';
      const { opacity, x, y, flash } = entrance(source.clip, now);
      el.style.opacity = String(opacity * fadeAt(source.clip, now));
      el.style.transform = `translate(${x * 100}%, ${y * 100}%)`;
      el.style.setProperty('--zoom', String(zoomAt(source.clip, now)));
      el.style.setProperty('--flash', String(flash));
    }

    for (const { nativeElement: el } of this.players()) {
      const source = sources.get(el.dataset['clip'] ?? '');
      if (!source) continue;
      const { clip, track } = source;
      const active = isActive(source);
      const target = sourceAt(clip, clamp(now, clip.start, clipEnd(clip) + source.tail));
      const drift = Math.abs(el.currentTime - target);
      const tolerance = active && playing ? DRIFT * Math.max(1, clip.speed) : 0.02;
      if (!el.seeking && drift > tolerance) el.currentTime = target;
      if (el.playbackRate !== clip.speed) el.playbackRate = clip.speed;

      if (active && playing) {
        if (el.paused) el.play().catch(() => undefined);
      } else if (!el.paused) {
        el.pause();
      }

      const fade = fadeAt(clip, now);
      const ducking = track.role === 'music' && voice ? DUCKING : 1;
      el.muted = track.muted || el.dataset['silent'] === 'true' || now >= clipEnd(clip);
      el.volume = clamp(10 ** (clip.volume_db / 20) * fade * ducking, 0, 1);
    }

    for (const { nativeElement: el } of this.textElements()) {
      const clip = this.texts().find((c) => c.id === el.dataset['clip']);
      if (clip) this.animateText(el, clip, now);
    }
  }

  /** Mêmes animations que les sous-titres ASS de l'export. */
  private animateText(el: HTMLElement, clip: Clip, now: number): void {
    const style = clip.text as TextStyle;
    const local = now - clip.start;
    const starts = wordStarts(style, clipDuration(clip));
    const current = wordAt(starts, local);

    let scale = 1;
    let drop = 0;
    let fade_in = clip.fade_in;
    if (style.animation === 'pop') scale = popScale(local);
    if (style.animation === 'word') scale = popScale(local - (current ? starts[current] : 0));
    if (style.animation === 'slide') {
      drop = 3 * (1 - clamp(local / 0.22, 0, 1));
      fade_in = Math.max(fade_in, 0.15);
    }
    el.style.opacity = String(fadeAt({ ...clip, fade_in }, now));
    el.style.transform = `translate(-50%, calc(-50% + ${drop}cqh)) scale(${scale})`;

    let word = -1;
    for (const part of Array.from(el.children) as HTMLElement[]) {
      const isWord = part.dataset['part'] === 'word';
      if (isWord) word++;
      const spoken = isWord && word === current;
      const { animation } = style;
      part.style.display = animation === 'word' && !spoken ? 'none' : '';
      part.style.visibility = animation === 'reveal' && word > current ? 'hidden' : '';
      part.style.color = animation === 'highlight' && spoken ? style.highlight_color : '';
    }
  }

  protected parts(clip: Clip): { text: string; word: boolean }[] {
    return textParts(clip.text?.content ?? '');
  }

  protected aim(clip: Clip): string {
    return `${clip.framing.x * 100}% ${clip.framing.y * 100}%`;
  }

  /** Même rendu que `drawtext` à l'export, à l'échelle de l'aperçu. */
  protected textStyle(clip: Clip): Record<string, string> {
    const text = clip.text as TextStyle;
    const height = this.store.project()?.height ?? 1920;
    const unit = (pixels: number) => `${(pixels / height) * 100}cqh`;
    const moved = this.moved();
    const { x, y } = moved?.id === clip.id ? moved : text;
    return {
      left: `${x * 100}%`,
      top: `${y * 100}%`,
      'font-size': unit(text.size),
      color: text.color,
      // Le contour CSS est centré sur le tracé, celui de ffmpeg est à l'extérieur.
      '-webkit-text-stroke': `${unit(text.outline * 2)} ${text.outline_color}`,
      background: text.background ?? 'transparent',
      padding: text.background ? unit(text.size * 0.3) : '0',
    };
  }

  protected grabText(event: PointerEvent, clip: Clip): void {
    event.stopPropagation();
    this.store.selectedId.set(clip.id);
    const locked = this.store.tracks().find((t) => t.clips.includes(clip))?.locked;
    if (event.button !== 0 || locked) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    this.grabbed = { clip, x: event.clientX, y: event.clientY };
  }

  protected dragText(event: PointerEvent): void {
    const g = this.grabbed;
    if (!g?.clip.text) return;
    const dx = event.clientX - g.x;
    const dy = event.clientY - g.y;
    if (!this.moved() && Math.hypot(dx, dy) < 4) return;
    const box = this.frame().nativeElement.getBoundingClientRect();
    const center = (v: number) => (Math.abs(v - 0.5) < 0.015 ? 0.5 : v);
    this.moved.set({
      id: g.clip.id,
      x: center(clamp(g.clip.text.x + dx / box.width, 0, 1)),
      y: clamp(g.clip.text.y + dy / box.height, 0, 1),
    });
  }

  protected cancelText(): void {
    if (!this.grabbed) return;
    this.grabbed = null;
    this.moved.set(null);
  }

  protected async dropText(): Promise<void> {
    this.grabbed = null;
    const moved = this.moved();
    if (!moved) return;
    await this.store.edit({ type: 'update_text', clip_id: moved.id, x: moved.x, y: moved.y });
    this.moved.set(null);
  }
}
