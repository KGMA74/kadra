import { Component, computed, inject, signal } from '@angular/core';

import { decimal, T } from './core/i18n';
import { lowerMusic, reliefOf } from './core/mix';
import { formatTime, MixReport } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { MixChart } from './mix-chart';
import { Modal } from './modal';

/** La voix passe-t-elle devant la musique ? Mesuré sur le mélange de l'export. */
@Component({
  selector: 'k-mix-dialog',
  imports: [T, MixChart, Modal],
  templateUrl: './mix-dialog.html',
  styleUrl: './mix-dialog.css',
})
export class MixDialog {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);

  protected readonly report = signal<MixReport | null>(null);
  protected readonly measuring = signal(true);
  protected readonly time = formatTime;
  protected readonly decimal = decimal;

  /** De combien baisser la musique, si elle gêne et qu'on peut y toucher. */
  protected readonly relief = computed(() => {
    const report = this.report();
    const db = report ? reliefOf(report) : 0;

    return lowerMusic(this.store.tracks(), db).length > 0 ? db : 0;
  });

  constructor() {
    void this.measure();
  }

  private async measure(): Promise<void> {
    this.measuring.set(true);
    const report = await this.store.analyzeMix();
    this.measuring.set(false);

    if (report) this.report.set(report);
    else if (!this.report()) this.close();
  }

  protected async lower(): Promise<void> {
    await this.store.lowerMusic(this.relief());
    await this.measure();
  }

  /** Ferme la fenêtre et lit à partir de ce passage. */
  protected listen(time: number): void {
    this.close();
    this.playback.seek(Math.max(0, time - 0.5));
    this.playback.play();
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}
