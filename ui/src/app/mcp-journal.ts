import { Component, computed, inject } from '@angular/core';

import { EditorStore } from './core/store';

@Component({
  selector: 'k-mcp-journal',
  templateUrl: './mcp-journal.html',
  styleUrl: './mcp-journal.css',
})
export class McpJournal {
  protected readonly store = inject(EditorStore);
  protected readonly entries = computed(() => [...this.store.journal()].reverse());
  protected readonly edits = computed(() => this.store.state()?.mcp_edits ?? 0);

  protected clock(time: number): string {
    return new Date(time).toLocaleTimeString('fr-FR');
  }
}
