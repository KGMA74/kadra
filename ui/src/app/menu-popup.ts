import { afterRenderEffect, Component, ElementRef, inject, input, signal } from '@angular/core';

import { EditorStore, Menu, MenuItem } from './core/store';
import { T } from './core/i18n';

/** Menu qui s'ouvre sous la souris. */
@Component({
  selector: 'k-menu-popup',
  imports: [T],
  template: `
    @for (item of menu().items; track $index) {
      <button
        role="menuitem"
        [class.danger]="item.danger"
        [disabled]="item.disabled"
        (click)="run(item)"
      >
        {{ item.label | t }}
        @if (item.keys) {
          <span class="muted">{{ item.keys | t }}</span>
        }
      </button>
    }
  `,
  styles: `
    :host {
      position: fixed;
      z-index: 50;
      display: flex;
      flex-direction: column;
      min-width: 170px;
      padding: 4px;
      border: 1px solid #3a3a3a;
      border-radius: 4px;
      background: #232323;
      box-shadow: 0 8px 24px rgb(0 0 0 / 0.55);
    }

    button {
      display: flex;
      justify-content: space-between;
      gap: 24px;
      padding: 5px 9px;
      border: 0;
      border-radius: 3px;
      background: none;
      text-align: left;
      cursor: pointer;
    }

    button:hover:not(:disabled) {
      background: var(--hover);
    }

    button:disabled {
      opacity: 0.35;
      cursor: default;
    }

    .danger {
      color: var(--danger);
    }
  `,
  host: {
    role: 'menu',
    '[style.left.px]': 'place().x',
    '[style.top.px]': 'place().y',
    '(document:pointerdown)': 'outside($event)',
    '(document:keydown.escape)': 'close()',
    '(window:blur)': 'close()',
  },
})
export class MenuPopup {
  readonly menu = input.required<Menu>();

  private readonly store = inject(EditorStore);
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  protected readonly place = signal({ x: -1000, y: -1000 });

  constructor() {
    // Sa taille n'est connue qu'une fois affiché : il ne doit pas sortir de la fenêtre.
    afterRenderEffect(() => {
      const { x, y } = this.menu();
      const { width, height } = this.element.getBoundingClientRect();
      this.place.set({
        x: Math.max(4, Math.min(x, innerWidth - width - 4)),
        y: Math.max(4, Math.min(y, innerHeight - height - 4)),
      });
    });
  }

  protected run(item: MenuItem): void {
    this.close();
    item.action();
  }

  protected outside(event: Event): void {
    if (!this.element.contains(event.target as Node)) this.close();
  }

  protected close(): void {
    this.store.menu.set(null);
  }
}
