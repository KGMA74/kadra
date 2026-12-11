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
  sourceAt,
  TextStyle,
  timecode,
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
  TextPart,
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
  templateUrl: './preview.html',
  styleUrl: './preview.css',
})
export class Preview {
  protected readonly store = inject(EditorStore);
  protected readonly playback = inject(Playback);

  protected readonly safeZones = signal(false);
  /** Position provisoire d'un texte en cours de déplacement. */
  protected readonly moved = signal<{ id: string; x: number; y: number } | null>(null);

  private readonly frame = viewChild.required<ElementRef<HTMLElement>>('frame');
  private readonly shots = viewChildren<ElementRef<HTMLElement>>('shot');
  private readonly players = viewChildren<ElementRef<HTMLMediaElement>>('player');
  private readonly textElements = viewChildren<ElementRef<HTMLElement>>('text');
  private grabbed: { clip: Clip; x: number; y: number } | null = null;

  /** Minutes, secondes et images. */
  protected time(seconds: number): string {
    return timecode(seconds, this.store.project()?.fps ?? 30);
  }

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

  protected readonly videos = computed(() =>
    this.sources().filter((s) => s.track.kind === 'video'),
  );

  protected readonly audios = computed(() =>
    this.sources().filter((s) => s.track.kind === 'audio'),
  );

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

      const lit = part.dataset['marked'] === 'true' || (animation === 'highlight' && spoken);
      part.style.color = lit ? style.highlight_color : '';
    }
  }

  protected parts(clip: Clip): TextPart[] {
    return textParts(clip.text?.content ?? '');
  }

  protected aim(clip: Clip): string {
    return `${clip.framing.x * 100}% ${clip.framing.y * 100}%`;
  }

  /** Même rendu qu'à l'export, à l'échelle de l'aperçu. */
  protected textStyle(clip: Clip): Record<string, string> {
    const text = clip.text as TextStyle;
    const height = this.store.project()?.height ?? 1920;
    const unit = (pixels: number) => `${(pixels / height) * 100}cqh`;
    const moved = this.moved();
    const { x, y } = moved?.id === clip.id ? moved : text;

    return {
      left: `${x * 100}%`,
      top: `${y * 100}%`,
      'font-family': text.font === 'Arial' ? "'Kadra Arial', Arial, sans-serif" : `'${text.font}'`,
      'font-size': unit(text.size),
      color: text.color,
      filter:
        text.shadow > 0 && !text.background
          ? `drop-shadow(${unit(text.shadow)} ${unit(text.shadow)} 0 rgb(0 0 0 / 0.62))`
          : '',
      // Le contour CSS est centré sur le tracé, celui de ffmpeg est à l'extérieur.
      '-webkit-text-stroke': `${unit(text.outline * 2)} ${text.outline_color}`,
      background: text.background ?? 'transparent',
      padding: text.background ? unit(text.size * 0.3) : '0',
    };
  }

  protected grabText(event: PointerEvent, clip: Clip): void {
    event.stopPropagation();
    this.store.select(clip.id);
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
