import { Component, computed, effect, inject, signal, untracked, viewChild } from '@angular/core';

import { Icon } from './core/icon';
import { fileName } from './core/models';
import { Playback } from './core/playback';
import { hideSplash } from './core/splash';
import { EditorStore } from './core/store';
import { EmojiPicker } from './emoji-picker';
import { ExportDialog } from './export-dialog';
import { Inspector } from './inspector';
import { McpDialog } from './mcp-dialog';
import { McpJournal } from './mcp-journal';
import { MenuPopup } from './menu-popup';
import { MediaLibrary } from './media-library';
import { MixDialog } from './mix-dialog';
import { Modal } from './modal';
import { Preview } from './preview';
import { Splitter } from './splitter';
import { Layout } from './core/layout';
import { Recorder } from './recorder';
import { ProjectDialog } from './project-dialog';
import { PublishDialog } from './publish-dialog';
import { SceneDialog } from './scene-dialog';
import { SoundDialog } from './sound-dialog';
import { Timeline } from './timeline';
import { TopBar } from './top-bar';
import { ChatPanel } from './chat-panel';
import { SkillsPanel } from './skills-panel';
import { TranscribeDialog } from './transcribe-dialog';
import { TranscriptPanel } from './transcript-panel';
import { engineText, T } from './core/i18n';

@Component({
  selector: 'app-root',
  imports: [
    T,
    EmojiPicker,
    ExportDialog,
    Icon,
    Inspector,
    McpDialog,
    McpJournal,
    MediaLibrary,
    MenuPopup,
    MixDialog,
    Modal,
    Preview,
    Splitter,
    Recorder,
    SceneDialog,
    SoundDialog,
    ProjectDialog,
    PublishDialog,
    Timeline,
    TopBar,
    TranscribeDialog,
    TranscriptPanel,
    ChatPanel,
    SkillsPanel,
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
  protected readonly layout = inject(Layout);
  protected readonly mediaColumns = computed(() => {
    const width = this.layout.sizes().media;
    return width ? `${width}px minmax(0, 1fr)` : null;
  });
  protected readonly engineText = engineText;
  private readonly playback = inject(Playback);
  private readonly timeline = viewChild(Timeline);
  protected readonly fileName = fileName;

  /** Panneau affiché à côté des médias. */
  protected readonly panel = signal<'clip' | 'text' | 'mcp' | 'skills' | 'chat'>('clip');

  protected readonly ratio = computed(() => {
    const p = this.store.project();
    return p ? p.width / p.height : 9 / 16;
  });

  constructor() {
    // Projet chargé, ou impossible à charger : l'interface prend le relais.
    void this.store.init().finally(hideSplash);

    // Sélectionner un clip, c'est vouloir le régler.
    effect(() => {
      if (this.store.selectedIds().length > 0) untracked(() => this.panel.set('clip'));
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
    if (key === 'a') return () => this.store.selectAll();
    if (key === 'c') return () => this.store.copy();
    if (key === 'x') return () => void this.store.cut();
    if (key === 'v') return () => void this.store.paste(this.playback.playhead());
    if (key === 'd') return () => void this.store.duplicate();

    return undefined;
  }

  private plain(key: string, shift: boolean): (() => void) | undefined {
    switch (key) {
      case ' ':
        return () => this.playback.toggle();
      case 's':
        return () => this.timeline()?.split();
      case 'delete':
      case 'backspace':
        return () => void this.store.removeSelected(shift);
      case 'escape':
        return () => this.store.select(null);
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

  protected confirm(action: () => void): void {
    this.store.question.set(null);
    action();
  }

  /** Après un clic, un bouton garde le focus et Espace le réactiverait au lieu de lire. */
  protected releaseFocus(event: MouseEvent): void {
    const button = (event.target as HTMLElement).closest('button');
    if (event.detail > 0 && button) button.blur();
  }
}
