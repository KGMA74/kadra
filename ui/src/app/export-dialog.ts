import { Component, computed, inject, signal } from '@angular/core';

import { Preset } from './core/models';
import { EditorStore } from './core/store';
import { Modal } from './modal';

@Component({
  selector: 'k-export-dialog',
  imports: [Modal],
  template: `
    <dialog kModal aria-labelledby="export-title" (closed)="close()">
      <h2 id="export-title">Exporter la vidéo</h2>

      @if (job(); as j) {
        @switch (j.status) {
          @case ('running') {
            <p>{{ j.label }} : <span class="num">{{ percent(j.progress) }}</span></p>
            <progress [value]="j.progress" max="1"></progress>
            <p class="muted hint">Vous pouvez fermer cette fenêtre, l'export continue.</p>
          }
          @case ('done') {
            <p>Export terminé.</p>
            <p class="muted path">{{ j.output }}</p>
          }
          @case ('cancelled') {
            <p>Export annulé.</p>
          }
          @default {
            <p class="error">{{ j.error }}</p>
          }
        }
        <div class="actions">
          @if (j.status === 'running') {
            <button class="btn" (click)="store.cancelJob(j.id)">Annuler l'export</button>
          } @else {
            <button class="btn" (click)="jobId.set(null)">Nouvel export</button>
          }
          @if (j.status === 'done') {
            <button class="btn" (click)="store.reveal(j.id)">Afficher dans le dossier</button>
          }
          <button class="btn primary" (click)="close()">Fermer</button>
        </div>
      } @else {
        @for (option of presets; track option.id) {
          <label class="option">
            <input
              type="radio"
              name="preset"
              [checked]="preset() === option.id"
              (change)="preset.set(option.id)"
            />
            <span>
              {{ option.name }}
              <span class="muted">{{ option.detail }}</span>
            </span>
          </label>
        }
        <label class="name">
          Nom du fichier
          <input
            type="text"
            maxlength="60"
            [value]="name()"
            (input)="name.set($any($event.target).value)"
          />
        </label>
        <div class="actions">
          <button class="btn" (click)="close()">Annuler</button>
          <button class="btn primary" [disabled]="starting()" (click)="start()">Exporter</button>
        </div>
      }
    </dialog>
  `,
  styles: `
    .option {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 6px 0;
    }
    .option .muted {
      margin-left: 6px;
    }
    .name {
      display: block;
      margin-top: 12px;
    }
    .hint {
      margin-top: 10px;
    }
    .path {
      margin-top: 6px;
      overflow-wrap: anywhere;
      user-select: text;
    }
    .error {
      color: var(--danger);
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }
    progress {
      margin-top: 8px;
    }
  `,
})
export class ExportDialog {
  protected readonly store = inject(EditorStore);

  protected readonly presets: { id: Preset; name: string; detail: string }[] = [
    { id: 'shorts_9x16', name: 'Shorts', detail: '1080×1920' },
    { id: 'youtube_16x9', name: 'YouTube', detail: '1920×1080, bandes noires' },
  ];
  protected readonly preset = signal<Preset>('shorts_9x16');
  protected readonly name = signal(this.store.project()?.name ?? '');
  protected readonly starting = signal(false);
  /** Export suivi : un export en cours est repris à l'ouverture. */
  protected readonly jobId = signal<string | null>(
    this.store.jobs().find((j) => j.kind === 'export' && j.status === 'running')?.id ?? null,
  );
  protected readonly job = computed(() => this.store.jobs().find((j) => j.id === this.jobId()));

  protected async start(): Promise<void> {
    this.starting.set(true);
    const job = await this.store.export(this.preset(), this.name());
    this.starting.set(false);
    if (job) this.jobId.set(job.id);
  }

  protected percent(progress: number): string {
    return `${Math.round(progress * 100)} %`;
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}
