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
import {
  contains,
  hasEffects,
  isFloating,
  levels,
  NO_EFFECTS,
  Placed,
  placeOf,
  valueAt,
} from './core/motion';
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
import { t, T } from './core/i18n';

interface Source {
  clip: Clip;
  track: Track;
  url: string;
  still: boolean;
  layer: number;

  /** Largeur / hauteur de l'image. */
  ratio: number;

  /** Temps pendant lequel le clip reste visible sous la transition du suivant. */
  tail: number;
}

/** Écart toléré entre un média et la tête de lecture pendant la lecture. */
const DRIFT = 0.15;
/** Baisse approximative de la musique sous la voix, en dB, quand elle est automatique. */
const DUCKING = 10;

@Component({
  selector: 'k-preview',
  imports: [T, Icon],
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
  private readonly outline = viewChild.required<ElementRef<HTMLElement>>('outline');
  private grabbed: { clip: Clip; x: number; y: number } | null = null;

  /** Image que l'on déplace ou agrandit à la souris. */
  private held: { clip: Clip; x: number; y: number; from: Placed; resizing: boolean } | null = null;
  private placed: { x: number; y: number; scale: number } | null = null;

  protected readonly graded = hasEffects;
  protected readonly neutral = NO_EFFECTS;
  protected readonly levels = levels;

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
            const ratio = media?.height ? media.width / media.height : 1;

            return url ? [{ clip, track, url, still, layer, ratio, tail }] : [];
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
    return missing ? t('Préparation de l’aperçu…') : null;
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

      el.style.visibility = isActive(source) && !source.track.hidden ? 'visible' : 'hidden';
      const enter = entrance(source.clip, now);
      const local = now - source.clip.start;
      const held = this.held?.clip.id === source.clip.id ? this.placed : null;
      const value = (property: 'x' | 'y' | 'scale' | 'rotation' | 'opacity') =>
        held && property in held
          ? held[property as keyof typeof held]
          : valueAt(source.clip, property, local);

      const x = (value('x') + enter.x) * 100;
      const y = (value('y') + enter.y) * 100;
      const size = value('scale') * enter.scale;
      const opacity = value('opacity') * enter.opacity * fadeAt(source.clip, now);

      el.style.opacity = String(opacity);
      el.style.transform = `translate(${x}%, ${y}%) rotate(${value('rotation')}deg) scale(${size})`;
      el.style.clipPath = enter.clip;
      el.style.maskImage = enter.mask;
      el.style.setProperty('--zoom', String(zoomAt(source.clip, now)));
      el.style.setProperty('--flash', String(enter.flash));
    }

    this.drawOutline(now);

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
      const duck = track.role === 'music' && voice ? (track.duck_db ?? DUCKING) : 0;
      el.muted = track.muted || el.dataset['silent'] === 'true' || now >= clipEnd(clip);
      const level = valueAt(clip, 'volume', now - clip.start);
      el.volume = clamp(10 ** ((level - duck) / 20) * fade, 0, 1);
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

    const value = (property: 'x' | 'y' | 'scale' | 'rotation' | 'opacity') =>
      valueAt(clip, property, local);

    const x = `calc(-50% + ${value('x') * 100}cqw)`;
    const y = `calc(-50% + ${value('y') * 100 + drop}cqh)`;

    el.style.opacity = String(fadeAt({ ...clip, fade_in }, now) * value('opacity'));
    el.style.transform =
      `translate(${x}, ${y}) rotate(${value('rotation')}deg) ` + `scale(${scale * value('scale')})`;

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

  // --- Images déplacées à la souris ---------------------------------------

  /** Contour du clip sélectionné, s'il a une image à cet instant. */
  private drawOutline(now: number): void {
    const el = this.outline().nativeElement;
    const s = this.store.selection();
    const shown =
      s?.track.kind === 'video' &&
      !s.track.locked &&
      !s.track.hidden &&
      now >= s.clip.start &&
      now < clipEnd(s.clip);

    el.style.display = shown ? '' : 'none';
    if (!shown) return;

    const box = this.placeOf(s.clip, now);
    el.style.width = `${box.width}px`;
    el.style.height = `${box.height}px`;
    el.style.transform =
      `translate(${box.x - box.width / 2}px, ${box.y - box.height / 2}px) ` +
      `rotate(${box.rotation}deg)`;
  }

  private placeOf(clip: Clip, now: number): Placed {
    const media = this.store.mediaById().get(clip.media_id ?? '');
    const ratio = media?.height ? media.width / media.height : 1;
    const { clientWidth: width, clientHeight: height } = this.frame().nativeElement;
    const held = this.held?.clip.id === clip.id ? this.placed : null;
    const shown = held
      ? {
          ...clip,
          keyframes: clip.keyframes.filter((k) => k.property === 'rotation'),
          transform: { ...clip.transform, ...held },
        }
      : clip;

    return placeOf(shown, now - clip.start, ratio, { width, height });
  }

  /** Clic dans l'image : sélectionne ce qui s'y trouve. */
  protected grab(event: PointerEvent): void {
    if (event.button !== 0) return;

    const now = this.playback.playhead();
    const box = this.frame().nativeElement.getBoundingClientRect();
    const [x, y] = [event.clientX - box.left, event.clientY - box.top];
    const resizing = (event.target as HTMLElement).classList.contains('grip');

    const under = this.videos()
      .filter(({ clip }) => now >= clip.start && now < clipEnd(clip))
      .sort((a, b) => b.layer - a.layer)
      .find(({ clip }) => contains(this.placeOf(clip, now), x, y));

    const source = resizing
      ? this.videos().find(({ clip }) => clip.id === this.store.selection()?.clip.id)
      : under;

    if (!source) {
      this.store.select(null);
      return;
    }

    // Une image plein cadre ne bouge que si elle était déjà sélectionnée.
    const ready = this.store.selection()?.clip.id === source.clip.id || isFloating(source.clip);
    this.store.select(source.clip.id);
    if (!ready || source.track.locked) return;

    this.frame().nativeElement.setPointerCapture(event.pointerId);
    this.held = {
      clip: source.clip,
      x: event.clientX,
      y: event.clientY,
      from: this.placeOf(source.clip, now),
      resizing,
    };
  }

  protected dragImage(event: PointerEvent): void {
    const { held } = this;
    if (!held) return;

    const [dx, dy] = [event.clientX - held.x, event.clientY - held.y];
    if (!this.placed && Math.hypot(dx, dy) < 4) return;

    const frame = this.frame().nativeElement;
    const local = this.playback.playhead() - held.clip.start;
    const from = {
      x: valueAt(held.clip, 'x', local),
      y: valueAt(held.clip, 'y', local),
      scale: valueAt(held.clip, 'scale', local),
    };

    if (held.resizing) {
      const box = frame.getBoundingClientRect();
      const [cx, cy] = [box.left + held.from.x, box.top + held.from.y];
      const before = Math.hypot(held.x - cx, held.y - cy);
      const after = Math.hypot(event.clientX - cx, event.clientY - cy);
      this.placed = { ...from, scale: clamp(from.scale * (after / before), 0.02, 10) };
    } else {
      // Le centre de l'image s'aimante au centre du cadre.
      const snap = (value: number) => (Math.abs(value) < 0.012 ? 0 : value);
      this.placed = {
        ...from,
        x: snap(clamp(from.x + dx / frame.clientWidth, -3, 3)),
        y: snap(clamp(from.y + dy / frame.clientHeight, -3, 3)),
      };
    }
  }

  protected async dropImage(): Promise<void> {
    const { held, placed } = this;
    if (held && placed) {
      const { x, y, scale } = placed;
      const local = this.playback.playhead() - held.clip.start;
      await this.store.setMotion(held.clip, held.resizing ? { scale } : { x, y }, local);
    }

    this.held = null;
    this.placed = null;
  }

  /** Filtre CSS équivalent aux effets de l'export. */
  protected look(clip: Clip): string | null {
    if (!hasEffects(clip)) return null;

    return `url(#look-${clip.id}) blur(${clip.effects.blur * 4}cqh)`;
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
