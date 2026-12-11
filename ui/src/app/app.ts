import { Component, computed, effect, inject, signal, untracked, viewChild } from '@angular/core';

import { Icon } from './core/icon';
import { fileName } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { ExportDialog } from './export-dialog';
import { Inspector } from './inspector';
import { McpDialog } from './mcp-dialog';
import { McpJournal } from './mcp-journal';
import { MediaLibrary } from './media-library';
import { Modal } from './modal';
import { Preview } from './preview';
import { Timeline } from './timeline';
import { TopBar } from './top-bar';

@Component({
  selector: 'app-root',
  imports: [
    ExportDialog,
    Icon,
    Inspector,
    McpDialog,
    McpJournal,
    MediaLibrary,
    Modal,
    Preview,
    Timeline,
    TopBar,
  ],
  templateUrl: './app.html',
  styleUrl: './app.css',
  host: {
    '(document:keydown)': 'shortcut($event)',
    '(document:click)': 'releaseFocus($event)',
    '(document:contextmenu)': '$event.preventDefault()',
  },
})
export class App {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);
  private readonly timeline = viewChild(Timeline);
  protected readonly fileName = fileName;

  /** Panneau affiché à côté des médias. */
  protected readonly panel = signal<'clip' | 'mcp'>('clip');

  protected readonly ratio = computed(() => {
    const p = this.store.project();
    return p ? p.width / p.height : 9 / 16;
  });

  constructor() {
    void this.store.init();

    // Sélectionner un clip, c'est vouloir le régler.
    effect(() => {
      if (this.store.selectedId()) untracked(() => this.panel.set('clip'));
    });
  }

  protected shortcut(event: KeyboardEvent): void {
    const target = event.target as HTMLElement;
    const typing = target.matches('input:not([type=range], [type=checkbox]), textarea, select');
    if (typing || document.querySelector('dialog[open]')) return;

    const ctrl = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    const action = ctrl ? this.withCtrl(key, event.shiftKey) : this.plain(key, event.shiftKey);
    if (!action) return;

    event.preventDefault();
    action();
  }

  private withCtrl(key: string, shift: boolean): (() => void) | undefined {
    if (key === 'z') return () => void (shift ? this.store.redo() : this.store.undo());
    if (key === 'y') return () => void this.store.redo();
    if (key === 's') return () => void this.store.save();

    return undefined;
  }

  private plain(key: string, shift: boolean): (() => void) | undefined {
    switch (key) {
      case ' ':
        return () => this.playback.toggle();
      case 's':
        return () => this.timeline()?.split();
      case 'delete':
        return () => this.timeline()?.remove();
      case 'arrowleft':
        return () => this.playback.step(shift ? -10 : -1);
      case 'arrowright':
        return () => this.playback.step(shift ? 10 : 1);
      case 'home':
        return () => this.playback.seek(0);
      default:
        return undefined;
    }
  }

  /** Après un clic, un bouton garde le focus et Espace le réactiverait au lieu de lire. */
  protected releaseFocus(event: MouseEvent): void {
    const button = (event.target as HTMLElement).closest('button');
    if (event.detail > 0 && button) button.blur();
  }
}
