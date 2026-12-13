import { Component, inject, signal } from '@angular/core';

import { Backend } from './core/backend';
import { T } from './core/i18n';
import { rememberHints, speechHints, splitTerms } from './core/speech-hints';
import { EditorStore } from './core/store';
import { Modal } from './modal';

/** Ce qu'on sait de la voix, pour une transcription plus juste. */
@Component({
  selector: 'k-transcribe-dialog',
  imports: [T, Modal],
  templateUrl: './transcribe-dialog.html',
  styleUrl: './transcribe-dialog.css',
})
export class TranscribeDialog {
  protected readonly store = inject(EditorStore);

  private readonly known = speechHints();
  protected readonly names = signal(this.known.vocabulary.join(', '));
  protected readonly language = signal(this.known.language ?? '');
  protected readonly script = signal('');

  /** Une partie est déjà transcrite, peut-être corrigée à la main. */
  protected readonly started = signal(false);

  /** Plusieurs voix : on ne sait pas à laquelle appartient le texte lu. */
  protected readonly severalVoices = signal(false);

  protected readonly languages = [
    { code: 'fr', name: 'Français' },
    { code: 'en', name: 'English' },
    { code: 'es', name: 'Español' },
    { code: 'pt', name: 'Português' },
    { code: 'de', name: 'Deutsch' },
    { code: 'it', name: 'Italiano' },
    { code: 'ar', name: 'العربية' },
  ];

  constructor() {
    void inject(Backend)
      .speech()
      .then((speech) => {
        this.started.set(speech.words.length > 0);
        this.severalVoices.set(speech.media > 1);
      })
      .catch(() => undefined);
  }

  protected start(): void {
    const hints = {
      language: this.language() || null,
      vocabulary: splitTerms(this.names()),
      script: this.severalVoices() ? null : this.script().trim() || null,
    };

    rememberHints(hints);
    this.close();
    void this.store.transcribeAgain(hints);
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}
