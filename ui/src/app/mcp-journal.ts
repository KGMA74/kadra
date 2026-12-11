import { Component, computed, inject } from '@angular/core';

import { EditorStore } from './core/store';
import { engineText, lang, T } from './core/i18n';

@Component({
  selector: 'k-mcp-journal',
  imports: [T],
  templateUrl: './mcp-journal.html',
  styleUrl: './mcp-journal.css',
})
export class McpJournal {
  protected readonly store = inject(EditorStore);
  protected readonly engineText = engineText;
  protected readonly entries = computed(() => [...this.store.journal()].reverse());
  protected readonly edits = computed(() => this.store.state()?.mcp_edits ?? 0);

  protected clock(time: number): string {
    return new Date(time).toLocaleTimeString(lang() === 'fr' ? 'fr-FR' : 'en-US');
  }
}
