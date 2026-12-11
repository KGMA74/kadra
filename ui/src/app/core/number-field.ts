import { Component, computed, effect, input, output, signal, untracked } from '@angular/core';

import { lang } from './i18n';
import { clamp } from './timeline-math';

/** Déplacement du pointeur qui fait avancer la valeur d'un pas. */
const PIXELS_PER_STEP = 3;

/**
 * Nombre réglable comme dans un logiciel de montage : on le fait glisser de côté, ou
 * on clique pour le saisir. Un glissement n'émet qu'une valeur, à la fin.
 */
@Component({
  selector: 'k-number',
  template: `
    <input
      #box
      type="text"
      inputmode="decimal"
      spellcheck="false"
      [attr.aria-label]="label()"
      [title]="label()"
      [disabled]="disabled()"
      [value]="shown()"
      (pointerdown)="grab($event, box)"
      (pointermove)="drag($event)"
      (pointerup)="release(box)"
      (pointercancel)="cancel()"
      (focus)="box.select()"
      (change)="type(box)"
      (keydown)="key($event, box)"
    />
    @if (unit()) {
      <span>{{ unit() }}</span>
    }
  `,
  styles: `
    :host {
      position: relative;
      display: flex;
      flex: 1;
      min-width: 0;
    }

    input {
      padding-right: 22px;
      font-variant-numeric: tabular-nums;
      cursor: ew-resize;
      touch-action: none;
    }

    input:focus {
      cursor: text;
    }

    input:disabled {
      cursor: default;
    }

    span {
      position: absolute;
      top: 0;
      right: 7px;
      color: var(--muted);
      line-height: 24px;
      pointer-events: none;
    }
  `,
})
export class NumberField {
  readonly value = input.required<number>();
  readonly label = input.required<string>();
  readonly unit = input('');
  readonly min = input(-Infinity);
  readonly max = input(Infinity);
  readonly step = input(1);
  readonly disabled = input(false);

  readonly changed = output<number>();

  /** Valeur en cours de réglage, pas encore confirmée par le moteur. */
  private readonly draft = signal<number | null>(null);
  private grabbed: { x: number; value: number } | null = null;

  protected readonly shown = computed(() => {
    const rounded = Math.round((this.draft() ?? this.value()) * 100) / 100;
    return lang() === 'fr' ? String(rounded).replace('.', ',') : String(rounded);
  });

  constructor() {
    effect(() => {
      this.value();
      untracked(() => this.draft.set(null));
    });
  }

  protected grab(event: PointerEvent, box: HTMLInputElement): void {
    const editing = document.activeElement === box;
    if (event.button !== 0 || editing || box.matches(':disabled')) return;

    event.preventDefault();
    box.setPointerCapture(event.pointerId);
    this.grabbed = { x: event.clientX, value: this.value() };
  }

  protected drag(event: PointerEvent): void {
    const from = this.grabbed;
    if (!from) return;

    const steps = Math.trunc((event.clientX - from.x) / PIXELS_PER_STEP);
    if (steps === 0 && this.draft() === null) return;

    const pace = event.shiftKey ? 10 : 1;
    this.draft.set(this.bound(from.value + steps * pace * this.step()));
  }

  protected release(box: HTMLInputElement): void {
    if (!this.grabbed) return;

    this.grabbed = null;
    const draft = this.draft();
    if (draft === null) box.focus();
    else this.emit(draft);
  }

  protected cancel(): void {
    this.grabbed = null;
    this.draft.set(null);
  }

  protected type(box: HTMLInputElement): void {
    const typed = box.value.trim().replace(',', '.');
    const value = Number(typed);

    if (typed === '' || Number.isNaN(value)) box.value = this.shown();
    else this.emit(this.bound(value));
  }

  protected key(event: KeyboardEvent, box: HTMLInputElement): void {
    if (event.key === 'Enter') box.blur();

    if (event.key === 'Escape') {
      box.value = this.shown();
      box.blur();
    }

    const direction = { ArrowUp: 1, ArrowDown: -1 }[event.key];
    if (direction) {
      event.preventDefault();
      const pace = event.shiftKey ? 10 : 1;
      this.emit(this.bound((this.draft() ?? this.value()) + direction * pace * this.step()));
    }
  }

  private bound(value: number): number {
    return clamp(Math.round(value * 1000) / 1000, this.min(), this.max());
  }

  private emit(value: number): void {
    if (value === this.value()) {
      this.draft.set(null);
      return;
    }

    this.draft.set(value);
    this.changed.emit(value);
    // Une valeur refusée par le moteur ne doit pas rester affichée.
    setTimeout(() => this.draft.set(null), 800);
  }
}
