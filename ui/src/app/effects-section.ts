import { Component, inject, input } from '@angular/core';

import { Clip, Effects } from './core/models';
import { hasEffects, NO_EFFECTS } from './core/motion';
import { EditorStore } from './core/store';
import { T } from './core/i18n';

interface Slider {
  name: keyof Effects;
  label: string;
  min: number;
  max: number;
}

/** Retouche de l'image d'un clip, dans l'inspecteur. */
@Component({
  selector: 'k-effects',
  imports: [T],
  template: `
    <section>
      <h3>{{ 'Couleurs' | t }}</h3>

      <div class="presets">
        @for (p of presets; track p.label) {
          <button class="btn" (click)="apply(p.effects)">{{ p.label | t }}</button>
        }
      </div>

      @for (s of sliders; track s.name) {
        <div class="row">
          <span>{{ s.label | t }}</span>
          <input
            type="range"
            step="0.01"
            [attr.aria-label]="s.label"
            [min]="s.min"
            [max]="s.max"
            [value]="clip().effects[s.name]"
            (change)="set(s.name, $event)"
            (dblclick)="apply(neutral(s.name))"
          />
        </div>
      }

      @if (changed(clip())) {
        <button class="btn" (click)="apply(none)">{{ "Image d'origine" | t }}</button>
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
export class EffectsSection {
  readonly clip = input.required<Clip>();

  private readonly store = inject(EditorStore);

  protected readonly none = NO_EFFECTS;
  protected readonly changed = hasEffects;

  protected readonly sliders: Slider[] = [
    { name: 'brightness', label: 'Lumière', min: 0.4, max: 1.6 },
    { name: 'contrast', label: 'Contraste', min: 0.4, max: 1.6 },
    { name: 'saturation', label: 'Couleurs', min: 0, max: 2 },
    { name: 'warmth', label: 'Chaleur', min: -1, max: 1 },
    { name: 'blur', label: 'Flou', min: 0, max: 1 },
  ];

  protected readonly presets: { label: string; effects: Effects }[] = [
    { label: 'Vif', effects: { ...NO_EFFECTS, contrast: 1.12, saturation: 1.35 } },
    { label: 'Chaud', effects: { ...NO_EFFECTS, warmth: 0.45, saturation: 1.08 } },
    { label: 'Froid', effects: { ...NO_EFFECTS, warmth: -0.45, saturation: 0.92 } },
    {
      label: 'Cinéma',
      effects: { ...NO_EFFECTS, brightness: 0.94, contrast: 1.2, saturation: 0.8, warmth: 0.15 },
    },
    { label: 'Noir et blanc', effects: { ...NO_EFFECTS, contrast: 1.12, saturation: 0 } },
    {
      label: 'Rétro',
      effects: { ...NO_EFFECTS, brightness: 1.06, contrast: 0.88, saturation: 0.62, warmth: 0.5 },
    },
  ];

  protected neutral(name: keyof Effects): Partial<Effects> {
    return { [name]: NO_EFFECTS[name] };
  }

  protected set(name: keyof Effects, event: Event): void {
    this.apply({ [name]: (event.target as HTMLInputElement).valueAsNumber });
  }

  protected apply(effects: Partial<Effects>): void {
    void this.store.edit({ type: 'set_effects', clip_id: this.clip().id, ...effects });
  }
}
