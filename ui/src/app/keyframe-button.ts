import { Component, computed, inject, input } from '@angular/core';

import { Clip, clipDuration, Property } from './core/models';
import { keyAt, keysOf } from './core/motion';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { clamp } from './core/timeline-math';
import { T } from './core/i18n';

/** Losange : pose ou retire une image clé à la tête de lecture. */
@Component({
  selector: 'k-key',
  imports: [T],
  template: `
    <button
      type="button"
      [title]="'Image clé à la tête de lecture' | t"
      [attr.aria-label]="'Image clé : ' + label()"
      [attr.aria-pressed]="current() !== undefined"
      [class.some]="count() > 0"
      [class.here]="current() !== undefined"
      (click)="toggle()"
    ></button>
  `,
  styles: `
    button {
      display: grid;
      place-items: center;
      width: 22px;
      height: 22px;
      padding: 0;
      border: 0;
      background: none;
      cursor: pointer;
    }

    button::before {
      width: 8px;
      height: 8px;
      border: 1px solid #6c6c6c;
      transform: rotate(45deg);
      content: '';
    }

    button:hover::before,
    .some::before {
      border-color: var(--accent);
    }

    .here::before {
      background: var(--accent);
    }
  `,
})
export class KeyframeButton {
  readonly clip = input.required<Clip>();
  readonly property = input.required<Property>();
  readonly label = input.required<string>();

  private readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  private readonly local = computed(() => {
    const clip = this.clip();
    return clamp(this.playback.playhead() - clip.start, 0, clipDuration(clip));
  });

  protected readonly count = computed(() => keysOf(this.clip(), this.property()).length);
  protected readonly current = computed(() => keyAt(this.clip(), this.property(), this.local()));

  protected toggle(): void {
    this.store.toggleKey(this.clip(), this.property(), this.local());
  }
}
