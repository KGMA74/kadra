import { Component, computed, inject, input } from '@angular/core';

import { t } from './core/i18n';
import { Layout, Pane } from './core/layout';

/** Bord du panneau que le séparateur déplace. */
type Edge = 'right' | 'left' | 'top';

const STEP = 16;

/**
 * Séparateur à glisser entre deux zones. Il se place en absolu sur le bord du panneau
 * `target` (son id) ; double-clic ou Échap : taille par défaut.
 */
@Component({
  selector: 'k-splitter',
  template: '',
  styleUrl: './splitter.css',
  host: {
    role: 'separator',
    tabindex: '0',
    '[class]': 'edge()',
    '[attr.aria-orientation]': "edge() === 'top' ? 'horizontal' : 'vertical'",
    '[attr.aria-label]': 'label()',
    '[attr.aria-valuenow]': 'layout.sizes()[pane()] ?? null',
    '[title]': 'label()',
    '(pointerdown)': 'start($event)',
    '(dblclick)': 'layout.set(pane(), null)',
    '(keydown)': 'key($event)',
  },
})
export class Splitter {
  protected readonly layout = inject(Layout);

  readonly pane = input.required<Pane>();
  readonly target = input.required<string>();
  readonly edge = input.required<Edge>();
  readonly min = input(120);
  /** Part de la fenêtre que le panneau ne dépasse pas. */
  readonly max = input(0.6);

  protected readonly label = computed(() =>
    t('Glisser pour redimensionner, double-clic pour revenir à la taille par défaut'),
  );

  protected start(event: PointerEvent): void {
    if (event.button !== 0) return;
    event.preventDefault();

    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);

    const origin = this.edge() === 'top' ? event.clientY : event.clientX;
    const size = this.size();

    const move = (e: PointerEvent) => {
      const delta = (this.edge() === 'top' ? e.clientY : e.clientX) - origin;
      // Bord droit : on agrandit vers la droite ; bord gauche ou haut : dans l'autre sens.
      this.resize(size + (this.edge() === 'right' ? delta : -delta));
    };

    const end = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', end);
      handle.removeEventListener('pointercancel', end);
      document.body.classList.remove('resizing');
    };

    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', end);
    handle.addEventListener('pointercancel', end);
    document.body.classList.add('resizing');
  }

  protected key(event: KeyboardEvent): void {
    const grow = { right: 'ArrowRight', left: 'ArrowLeft', top: 'ArrowUp' }[this.edge()];
    const shrink = { right: 'ArrowLeft', left: 'ArrowRight', top: 'ArrowDown' }[this.edge()];

    if (event.key === grow) this.resize(this.size() + STEP);
    else if (event.key === shrink) this.resize(this.size() - STEP);
    else if (event.key === 'Escape') this.layout.set(this.pane(), null);
    else return;

    event.preventDefault();
  }

  private size(): number {
    const rect = document.getElementById(this.target())?.getBoundingClientRect();
    if (!rect) return this.min();
    return this.edge() === 'top' ? rect.height : rect.width;
  }

  private resize(size: number): void {
    const window = this.edge() === 'top' ? innerHeight : innerWidth;
    const max = Math.max(this.min(), window * this.max());
    this.layout.set(this.pane(), Math.min(Math.max(size, this.min()), max));
  }
}
