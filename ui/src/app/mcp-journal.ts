import { Component, computed, inject } from '@angular/core';

import { EditorStore } from './core/store';

@Component({
  selector: 'k-mcp-journal',
  template: `
    <header>
      <h2>Journal MCP</h2>
      <button
        class="btn"
        title="Annule les modifications de Claude faites depuis votre dernière modification"
        [disabled]="edits() === 0"
        (click)="store.undoMcp()"
      >
        Annuler tout{{ edits() > 0 ? ' (' + edits() + ')' : '' }}
      </button>
    </header>
    <ol>
      @for (entry of entries(); track entry.id) {
        <li [class.failed]="!entry.ok" [class.edit]="entry.edit">
          <span class="tool">{{ entry.tool }}</span>
          <time class="muted num">{{ clock(entry.time) }}</time>
          @if (entry.summary) {
            <span class="summary">{{ entry.summary }}</span>
          }
        </li>
      } @empty {
        <li class="muted">
          Les actions de Claude apparaîtront ici.
          <button class="link" (click)="store.dialog.set('mcp')">Connecter Claude</button>
        </li>
      }
    </ol>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      border-top: 1px solid var(--line);
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 10px 12px;
    }
    ol {
      flex: 1;
      margin: 0;
      padding: 0 12px 12px;
      overflow-y: auto;
      list-style: none;
    }
    li {
      display: grid;
      grid-template-columns: 1fr auto;
      padding: 5px 0;
    }
    li.muted {
      display: block;
    }
    .tool {
      color: var(--muted);
      font-family: 'Cascadia Mono', Consolas, monospace;
      font-size: 12px;
    }
    .edit .tool {
      color: var(--text);
    }
    .summary {
      grid-column: 1 / -1;
      color: var(--muted);
      overflow-wrap: anywhere;
      user-select: text;
    }
    .failed .tool,
    .failed .summary {
      color: var(--danger);
    }
    .link {
      padding: 0;
      border: 0;
      background: none;
      color: var(--track-video);
      cursor: pointer;
    }
  `,
})
export class McpJournal {
  protected readonly store = inject(EditorStore);
  protected readonly entries = computed(() => [...this.store.journal()].reverse());
  protected readonly edits = computed(() => this.store.state()?.mcp_edits ?? 0);

  protected clock(time: number): string {
    return new Date(time).toLocaleTimeString('fr-FR');
  }
}
