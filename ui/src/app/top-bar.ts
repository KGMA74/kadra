import { Component, computed, inject } from '@angular/core';

import { Icon } from './core/icon';
import { EditorStore } from './core/store';

@Component({
  selector: 'k-top-bar',
  imports: [Icon],
  templateUrl: './top-bar.html',
  styleUrl: './top-bar.css',
})
export class TopBar {
  protected readonly store = inject(EditorStore);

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
