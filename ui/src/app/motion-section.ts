import { Component, computed, inject, input } from '@angular/core';

import { Clip, clipDuration, Easing, Property } from './core/models';
import { isTransformed, keysOf, NO_TRANSFORM, valueAt, VISUAL } from './core/motion';
import { NumberField } from './core/number-field';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { clamp } from './core/timeline-math';
import { KeyframeButton } from './keyframe-button';
import { t, T } from './core/i18n';

interface Field {
  property: Property;
  label: string;
  unit: string;

  /** Une unité affichée vaut `1 / factor`. */
  factor: number;
  min: number;
  max: number;
}

/** Place, taille et mouvement d'un clip, dans l'inspecteur. */
@Component({
  selector: 'k-motion',
  imports: [T, KeyframeButton, NumberField],
  template: `
    <section>
      <h3>{{ 'Place et mouvement' | t }}</h3>

      @for (f of fields; track f.property) {
        <div class="row">
          <span>{{ f.label | t }}</span>
          <k-number
            [label]="f.label"
            [unit]="f.unit"
            [min]="f.min"
            [max]="f.max"
            [value]="value(f)"
            (changed)="set(f, $event)"
          />
          <k-key [clip]="clip()" [property]="f.property" [label]="f.label" />
        </div>
      }

      @if (animated()) {
        <div class="row">
          <span>{{ 'Allure' | t }}</span>
          <select [attr.aria-label]="'Allure du mouvement' | t" (change)="setEasing($event)">
            @for (e of easings; track e.name) {
              <option [value]="e.name" [selected]="e.name === easing()">{{ e.label | t }}</option>
            }
            @if (custom()) {
              <option selected disabled>{{ 'Sur mesure' | t }}</option>
            }
          </select>
        </div>
      }

      @if (moved()) {
        <button class="btn" (click)="reset()">{{ 'Remettre en place' | t }}</button>
      }
    </section>
  `,
  styleUrl: './inspector.css',
  styles: `
    :host {
      display: contents;
    }
  `,
})
export class MotionSection {
  readonly clip = input.required<Clip>();

  private readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  protected readonly fields: Field[] = [
    { property: 'x', label: 'Horizontal', unit: '%', factor: 100, min: -300, max: 300 },
    { property: 'y', label: 'Vertical', unit: '%', factor: 100, min: -300, max: 300 },
    { property: 'scale', label: 'Taille', unit: '%', factor: 100, min: 1, max: 1000 },
    { property: 'rotation', label: 'Rotation', unit: '°', factor: 1, min: -3600, max: 3600 },
    { property: 'opacity', label: 'Opacité', unit: '%', factor: 100, min: 0, max: 100 },
  ];

  protected readonly easings: { name: Easing; label: string }[] = [
    { name: 'ease', label: 'En douceur' },
    { name: 'linear', label: 'Régulière' },
    { name: 'hold', label: 'Par sauts' },
    { name: 'expo_out', label: 'Vive, puis douce' },
  ];

  protected readonly animated = computed(() =>
    this.clip().keyframes.some((k) => k.property !== 'volume'),
  );

  protected readonly moved = computed(() => isTransformed(this.clip()));

  /** Une courbe de Bézier donnée par Claude : le menu ne la propose pas. */
  protected readonly custom = computed(() => typeof this.easing() === 'object');

  protected readonly easing = computed(
    () => this.clip().keyframes.find((k) => k.property !== 'volume')?.easing ?? 'ease',
  );

  private readonly local = computed(() => {
    const clip = this.clip();
    return clamp(this.playback.playhead() - clip.start, 0, clipDuration(clip));
  });

  protected value(field: Field): number {
    return valueAt(this.clip(), field.property, this.local()) * field.factor;
  }

  protected set(field: Field, shown: number): void {
    const values = { [field.property]: shown / field.factor };
    void this.store.setMotion(this.clip(), values, this.local());
  }

  protected setEasing(event: Event): void {
    const easing = (event.target as HTMLSelectElement).value as Easing;
    const clip = this.clip();

    const actions = VISUAL.filter((p) => keysOf(clip, p).length > 0).map((property) => ({
      type: 'set_keyframes' as const,
      clip_id: clip.id,
      property,
      keyframes: keysOf(clip, property).map(({ time, value }) => ({ time, value, easing })),
    }));

    void this.store.editAll(actions, t('Changer l’allure'));
  }

  protected reset(): void {
    const clip = this.clip();
    const cleared = VISUAL.filter((p) => keysOf(clip, p).length > 0).map((property) => ({
      type: 'set_keyframes' as const,
      clip_id: clip.id,
      property,
      keyframes: [],
    }));

    void this.store.editAll(
      [...cleared, { type: 'set_transform', clip_id: clip.id, ...NO_TRANSFORM }],
      t('Remettre en place'),
    );
  }
}
