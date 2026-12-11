import { Component, computed, effect, ElementRef, inject, signal } from '@angular/core';

import { Icon } from './core/icon';
import { formatTime } from './core/models';
import { EditorStore } from './core/store';

@Component({
  selector: 'k-top-bar',
  imports: [Icon],
  templateUrl: './top-bar.html',
  styleUrl: './top-bar.css',
  host: {
    '(document:pointerdown)': 'outside($event)',
    '(document:keydown.escape)': 'menu.set(false)',
  },
})
export class TopBar {
  protected readonly store = inject(EditorStore);
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  protected readonly menu = signal(false);
  protected readonly time = formatTime;

  constructor() {
    // Un autre projet, ou Claude qui vient d'agir : les shorts ont pu changer.
    effect(() => {
      this.store.project()?.id;
      this.store.journal().length;
      void this.store.refreshShorts();
    });
  }

  protected open(folder: string): void {
    this.menu.set(false);
    void this.store.openShort(folder);
  }

  protected outside(event: Event): void {
    const menu = this.element.querySelector('.shorts');
    if (menu && !menu.contains(event.target as Node)) this.menu.set(false);
  }

  protected readonly mcp = computed(() => {
    if (this.store.mcp()?.error) return { state: 'error', label: 'MCP arrêté' };
    if (this.store.mcpActive()) return { state: 'active', label: 'Claude connecté' };
    if (this.store.claudeKnown()) return { state: 'ready', label: 'Claude au repos' };

    return { state: 'ready', label: 'Connecter Claude' };
  });

  protected readonly undoTitle = computed(() =>
    ['Annuler', this.store.state()?.undo_label].filter(Boolean).join(' : '),
  );

  protected readonly redoTitle = computed(() =>
    ['Rétablir', this.store.state()?.redo_label].filter(Boolean).join(' : '),
  );
}
