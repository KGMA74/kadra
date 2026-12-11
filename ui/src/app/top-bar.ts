import { Component, computed, inject } from '@angular/core';

import { Icon } from './core/icon';
import { EditorStore } from './core/store';

@Component({
  selector: 'k-top-bar',
  imports: [Icon],
  template: `
    <button class="btn ghost" title="Ouvrir ou créer un projet" (click)="store.openProject()">
      <k-icon name="folder" />
      <strong>{{ store.project()?.name }}</strong>
    </button>
    <span class="muted num">{{ format() }}</span>
    <span class="muted saved">{{ store.state()?.dirty ? 'Enregistrement…' : 'Enregistré' }}</span>

    <div class="group">
      <button
        class="btn ghost icon"
        [title]="undoTitle()"
        [attr.aria-label]="undoTitle()"
        [disabled]="!store.state()?.undo_label"
        (click)="store.undo()"
      >
        <k-icon name="undo" />
      </button>
      <button
        class="btn ghost icon"
        [title]="redoTitle()"
        [attr.aria-label]="redoTitle()"
        [disabled]="!store.state()?.redo_label"
        (click)="store.redo()"
      >
        <k-icon name="redo" />
      </button>
    </div>

    <button class="btn ghost pill" [class]="mcp().state" (click)="store.dialog.set('mcp')">
      <span class="dot"></span>{{ mcp().label }}
    </button>
    <button
      class="btn primary"
      [disabled]="store.duration() === 0"
      (click)="store.dialog.set('export')"
    >
      Exporter
    </button>
  `,
  styles: `
    :host {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 0 12px;
      border-bottom: 1px solid var(--line);
      background: var(--panel);
    }
    strong {
      max-width: 260px;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .saved {
      min-width: 110px;
    }
    .group {
      display: flex;
      margin: 0 auto;
    }
    .dot {
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--muted);
    }
    .active .dot {
      background: var(--track-voice);
    }
    .error .dot {
      background: var(--accent);
    }
  `,
})
export class TopBar {
  protected readonly store = inject(EditorStore);

  protected readonly format = computed(() => {
    const p = this.store.project();
    return p ? `${p.width}×${p.height} · ${p.fps} i/s` : '';
  });

  protected readonly mcp = computed(() => {
    if (this.store.mcp()?.error) return { state: 'error', label: 'MCP arrêté' };
    if (this.store.mcpActive()) return { state: 'active', label: 'MCP connecté' };
    return { state: 'ready', label: 'MCP en attente' };
  });

  protected readonly undoTitle = computed(() =>
    ['Annuler', this.store.state()?.undo_label].filter(Boolean).join(' : '),
  );
  protected readonly redoTitle = computed(() =>
    ['Rétablir', this.store.state()?.redo_label].filter(Boolean).join(' : '),
  );
}
