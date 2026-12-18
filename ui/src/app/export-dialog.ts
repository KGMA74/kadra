import { Component, computed, inject, signal } from '@angular/core';

import { Preset, ReviewCode, ReviewIssue, ReviewReport } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { Modal } from './modal';
import { decimal, engineText, T } from './core/i18n';

@Component({
  selector: 'k-export-dialog',
  imports: [T, Modal],
  templateUrl: './export-dialog.html',
  styleUrl: './export-dialog.css',
})
export class ExportDialog {
  protected readonly store = inject(EditorStore);
  protected readonly engineText = engineText;
  private readonly playback = inject(Playback);

  /** Vérification du montage, faite avant d'exporter. */
  protected readonly review = signal<ReviewReport | null>(null);
  protected readonly reviewing = signal(false);

  /** Ce que chaque problème veut dire, pour l'utilisateur ; le détail est pour Claude. */
  protected readonly labels: Record<ReviewCode, string> = {
    too_many_entrances: 'Un élément de scène entre avec plusieurs animations',
    too_many_emphasis: "Plusieurs éléments d'une scène attirent l'attention",
    too_many_fonts: 'Plus de deux polices dans la vidéo',
    too_many_accents: 'Trop de couleurs vives hors du thème',
    text_too_small: 'Texte trop petit pour un téléphone',
    outside_safe_zone: 'Texte sous les boutons des applications',
    low_contrast: 'Texte peu lisible sur son fond',
    text_overlap: 'Deux textes au même endroit',
    static_shot: 'Plus de 3 s sans que rien ne change',
    slow_hook: 'Rien qui accroche dans la première seconde et demie',
    dead_time: 'Un silence de la voix où rien ne se passe',
    loudness_off: "Volume de l'export hors de la cible",
    voice_masked: 'La musique couvre la voix',
    abrupt_cut: 'Son coupé net, sans fondu',
    whoosh_off: 'Whoosh absent ou décalé',
  };

  protected readonly presets: { id: Preset; name: string; detail: string }[] = [
    { id: 'shorts_9x16', name: 'Shorts', detail: '1080×1920' },
    { id: 'tiktok', name: 'TikTok', detail: '1080×1920, fichier plus léger' },
    { id: 'reels', name: 'Reels', detail: '1080×1920, fichier plus léger' },
    { id: 'youtube_16x9', name: 'YouTube', detail: '1920×1080, bandes noires' },
    { id: 'project', name: 'Projet', detail: this.projectSize() },
  ];

  protected readonly hardware = signal(true);
  protected readonly normalize = signal(true);

  protected readonly preset = signal<Preset>('shorts_9x16');

  /** Débit de l'image en Mbit/s ; 0 : automatique. */
  protected readonly bitrate = signal(0);
  protected readonly bitrates = [4, 8, 12, 20, 40];
  protected readonly name = signal(this.store.project()?.name ?? '');
  protected readonly starting = signal(false);
  /** Export suivi : un export en cours est repris à l'ouverture. */
  protected readonly jobId = signal<string | null>(
    this.store.jobs().find((j) => j.kind === 'export' && j.status === 'running')?.id ?? null,
  );

  protected readonly job = computed(() => this.store.jobs().find((j) => j.id === this.jobId()));

  protected async start(): Promise<void> {
    this.starting.set(true);
    const bitrate = this.bitrate();
    const options = {
      preset: this.preset(),
      hardware: this.hardware(),
      normalize: this.normalize(),
      ...(bitrate > 0 && { bitrate_mbps: bitrate }),
    };

    const job = await this.store.export(options, this.name());
    this.starting.set(false);
    if (job) this.jobId.set(job.id);
  }

  /** Poids approximatif du fichier, son compris. */
  protected weight(bitrate: number): string {
    const megabytes = ((bitrate + 0.2) * this.store.duration()) / 8;
    return megabytes < 10 ? decimal(megabytes) : String(Math.round(megabytes));
  }

  private projectSize(): string {
    const p = this.store.project();
    return p ? `${p.width}×${p.height}` : '';
  }

  protected async check(): Promise<void> {
    this.reviewing.set(true);
    this.review.set((await this.store.reviewEdit()) ?? null);
    this.reviewing.set(false);
  }

  /** Amène la tête de lecture sur le passage concerné. */
  protected show(issue: ReviewIssue): void {
    if (issue.at) this.playback.seek(issue.at[0]);
  }

  protected span(issue: ReviewIssue): string {
    return issue.at ? `${decimal(issue.at[0])}–${decimal(issue.at[1])} s` : '';
  }

  protected percent(progress: number): string {
    return `${Math.round(progress * 100)} %`;
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}
