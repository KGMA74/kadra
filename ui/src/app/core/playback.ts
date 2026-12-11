import { computed, inject, Injectable, signal } from '@angular/core';

import { EditorStore } from './store';
import { clamp } from './timeline-math';

/** Tête de lecture. L'horloge est celle du navigateur ; les médias la suivent. */
@Injectable({ providedIn: 'root' })
export class Playback {
  private readonly store = inject(EditorStore);

  readonly playhead = signal(0);
  readonly playing = signal(false);

  /** Position arrondie, pour ce qui n'a pas besoin de suivre chaque image. */
  readonly coarse = computed(() => Math.floor(this.playhead() * 4) / 4);

  private last = 0;

  toggle(): void {
    if (this.playing()) this.pause();
    else this.play();
  }

  play(): void {
    const duration = this.store.duration();
    if (duration === 0 || this.playing()) return;
    if (this.playhead() >= duration - 0.02) this.playhead.set(0);
    this.playing.set(true);
    this.last = performance.now();
    requestAnimationFrame(this.tick);
  }

  pause(): void {
    this.playing.set(false);
  }

  seek(time: number): void {
    this.playhead.set(clamp(time, 0, Math.max(this.store.duration(), 60)));
    this.last = performance.now();
  }

  step(frames: number): void {
    const fps = this.store.project()?.fps ?? 30;
    this.pause();
    this.seek((Math.round(this.playhead() * fps) + frames) / fps);
  }

  private readonly tick = (now: number): void => {
    if (!this.playing()) return;

    const next = this.playhead() + Math.max(0, now - this.last) / 1000;
    this.last = now;
    const duration = this.store.duration();

    if (next >= duration) {
      this.playhead.set(duration);
      this.playing.set(false);

      return;
    }

    this.playhead.set(next);
    requestAnimationFrame(this.tick);
  };
}
