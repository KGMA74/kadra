import { computed, inject, Injectable, signal } from '@angular/core';

import { Backend } from './backend';
import {
  Clip,
  ConfirmRequest,
  EditIntent,
  Job,
  JournalEntry,
  McpInfo,
  MediaItem,
  Preset,
  ProjectState,
  Track,
} from './models';

const CLAUDE_KNOWN = 'kadra.claude-known';

export interface Toast {
  id: number;
  message: string;
  error: boolean;
}

export interface MediaDrag {
  media: MediaItem;
  x: number;
  y: number;
  phase: 'move' | 'drop';
}

export interface Selection {
  track: Track;
  clip: Clip;
  media: MediaItem | undefined;
}

/** Reflet de l'état du backend, plus ce qui n'appartient qu'à l'écran (sélection, dialogues). */
@Injectable({ providedIn: 'root' })
export class EditorStore {
  private readonly backend = inject(Backend);

  readonly state = signal<ProjectState | null>(null);
  readonly selectedId = signal<string | null>(null);
  readonly jobs = signal<Job[]>([]);
  readonly journal = signal<JournalEntry[]>([]);
  readonly confirmations = signal<ConfirmRequest[]>([]);
  readonly mcp = signal<McpInfo | null>(null);
  readonly mcpActive = signal(false);
  /** Claude s'est déjà connecté avec le jeton actuel : il n'y a plus rien à configurer. */
  readonly claudeKnown = signal(localStorage.getItem(CLAUDE_KNOWN) !== null);
  readonly toasts = signal<Toast[]>([]);
  readonly dialog = signal<'export' | 'mcp' | null>(null);
  readonly fileOver = signal(false);
  readonly mediaDrag = signal<MediaDrag | null>(null);
  /** Traitement de la voix en cours. */
  readonly busy = signal<'captions' | 'clean' | 'silences' | null>(null);

  readonly project = computed(() => this.state()?.project ?? null);
  readonly tracks = computed(() => this.project()?.tracks ?? []);
  readonly media = computed(() => this.project()?.media ?? []);
  readonly duration = computed(() => this.state()?.duration ?? 0);
  readonly mediaById = computed(() => new Map(this.media().map((m) => [m.id, m])));

  readonly selection = computed<Selection | null>(() => {
    const id = this.selectedId();
    if (!id) return null;

    for (const track of this.tracks()) {
      const clip = track.clips.find((c) => c.id === id);
      if (clip) {
        const media = clip.media_id ? this.mediaById().get(clip.media_id) : undefined;
        return { track, clip, media };
      }
    }

    return null;
  });

  private toastId = 0;
  private activityTimer: ReturnType<typeof setTimeout> | undefined;

  async init(): Promise<void> {
    await Promise.all([
      this.backend.on('project-changed', (state) => this.applyState(state)),
      this.backend.on('job-updated', (job) => this.applyJob(job)),
      this.backend.on('mcp-log', (entry) => this.journal.update((j) => [...j, entry].slice(-500))),
      this.backend.on('confirm-request', (r) => this.confirmations.update((c) => [...c, r])),
      this.backend.on('confirm-closed', (id) =>
        this.confirmations.update((c) => c.filter((r) => r.id !== id)),
      ),
      this.backend.on('mcp-activity', () => this.markMcpActive()),
      this.backend.on('mcp-info', (info) => this.mcp.set(info)),
      this.backend.onFileDrop((drop) => {
        this.fileOver.set(drop.type === 'over');
        if (drop.type === 'drop') void this.importFiles(drop.paths);
      }),
    ]);

    await this.attempt(async () => {
      const startup = await this.backend.getState();
      this.applyState(startup.state);
      if (startup.error) this.toast(startup.error, true);
      this.jobs.set(await this.backend.listJobs());
      this.journal.set(await this.backend.mcpJournal());
      await this.refreshMcp();
    });
  }

  private applyState(state: ProjectState): void {
    const current = this.state();
    const sameProject = current?.project.id === state.project.id && current.dir === state.dir;
    // Un état plus ancien peut arriver après la réponse initiale.
    if (sameProject && state.revision < current.revision) return;

    if (current && !sameProject) {
      this.selectedId.set(null);
      this.journal.set([]);
    }

    this.state.set(state);
  }

  private applyJob(job: Job): void {
    this.jobs.update((jobs) =>
      jobs.some((j) => j.id === job.id)
        ? jobs.map((j) => (j.id === job.id ? job : j))
        : [...jobs, job],
    );

    // Un échec est déjà signalé par l'action qui l'attend.
    const awaited =
      job.kind === 'import' ||
      (job.kind === 'transcribe' && this.busy() === 'captions') ||
      (job.kind === 'clean' && this.busy() === 'clean');
    if (job.status === 'failed' && !awaited) {
      this.toast(`${job.label} : ${job.error ?? 'échec'}`, true);
    }

    if (job.status === 'done' && job.kind === 'export' && this.dialog() !== 'export') {
      this.toast(`Export terminé : ${job.label}`);
    }
  }

  private markMcpActive(): void {
    this.mcpActive.set(true);
    this.claudeKnown.set(true);
    localStorage.setItem(CLAUDE_KNOWN, '1');
    clearTimeout(this.activityTimer);
    this.activityTimer = setTimeout(() => this.mcpActive.set(false), 5 * 60_000);
  }

  // --- Actions ------------------------------------------------------------

  edit(intent: EditIntent) {
    return this.attempt(() => this.backend.edit(intent));
  }

  async undo(): Promise<void> {
    if (this.state()?.undo_label) await this.attempt(() => this.backend.undo());
  }

  async redo(): Promise<void> {
    if (this.state()?.redo_label) await this.attempt(() => this.backend.redo());
  }

  async undoMcp(): Promise<void> {
    const result = await this.attempt(() => this.backend.undoMcp());
    if (!result) return;

    const { undone, remaining } = result;

    if (remaining > 0) {
      this.toast(
        `${undone} annulée(s). ${remaining} autre(s) précèdent vos propres modifications : ` +
          'utilisez Annuler pour remonter plus loin.',
      );
    } else {
      this.toast(undone === 1 ? '1 modification annulée' : `${undone} modifications annulées`);
    }
  }

  async pickMedia(): Promise<void> {
    const paths = await this.attempt(() => this.backend.pickMedia());
    if (paths) await this.importFiles(paths);
  }

  async importFiles(paths: string[]): Promise<void> {
    for (const path of paths) await this.attempt(() => this.backend.importMedia(path));
  }

  async openProject(): Promise<void> {
    await this.attempt(() => this.backend.pickProject());
  }

  async save(): Promise<void> {
    await this.attempt(() => this.backend.saveProject());
  }

  async captionTimeline(): Promise<void> {
    const count = await this.whileBusy('captions', () => this.backend.captionTimeline());
    if (count) this.toast(count === 1 ? '1 sous-titre ajouté' : `${count} sous-titres ajoutés`);
  }

  async cleanTimeline(): Promise<void> {
    const count = await this.whileBusy('clean', () => this.backend.cleanTimeline());
    if (count) this.toast('Voix nettoyée');
  }

  async cutSilences(): Promise<void> {
    const saved = await this.whileBusy('silences', () => this.backend.cutSilences());
    if (saved) this.toast(`${saved.toFixed(1).replace('.', ',')} s de silence retirées`);
  }

  private async whileBusy<T>(
    task: 'captions' | 'clean' | 'silences',
    action: () => Promise<T>,
  ): Promise<T | null> {
    if (this.busy()) return null;

    this.busy.set(task);
    const result = await this.attempt(action);
    this.busy.set(null);

    return result;
  }

  export(preset: Preset, name: string) {
    return this.attempt(() => this.backend.export(preset, name || null));
  }

  cancelJob(id: string) {
    return this.attempt(() => this.backend.cancelJob(id));
  }

  reveal(id: string) {
    return this.attempt(() => this.backend.reveal(id));
  }

  openFolder() {
    return this.attempt(() => this.backend.openFolder());
  }

  async refreshMcp(): Promise<void> {
    this.mcp.set(await this.backend.mcpInfo());
  }

  async setMcpPort(port: number): Promise<void> {
    const info = await this.attempt(() => this.backend.setMcpPort(port));
    if (info) this.mcp.set(info);
  }

  async regenerateMcpToken(): Promise<void> {
    const info = await this.attempt(() => this.backend.regenerateMcpToken());
    if (info) {
      this.mcp.set(info);
      this.mcpActive.set(false);
      this.claudeKnown.set(false);
      localStorage.removeItem(CLAUDE_KNOWN);
    }
  }

  async setAutoAccept(enabled: boolean): Promise<void> {
    const info = await this.attempt(() => this.backend.setAutoAccept(enabled));
    if (info) this.mcp.set(info);
  }

  /** Accepte cette demande et toutes les suivantes. */
  async acceptAlways(id: string): Promise<void> {
    await this.setAutoAccept(true);
    await this.answer(id, true);
  }

  async answer(id: string, accepted: boolean): Promise<void> {
    this.confirmations.update((c) => c.filter((r) => r.id !== id));
    await this.attempt(() => this.backend.resolveConfirmation(id, accepted));
  }

  fileUrl(relative: string | null | undefined): string | null {
    const dir = this.state()?.dir;
    return dir && relative ? this.backend.fileUrl(dir, relative) : null;
  }

  toast(message: string, error = false): void {
    const id = ++this.toastId;
    this.toasts.update((t) => [...t, { id, message, error }]);
    setTimeout(() => this.dismiss(id), error ? 8000 : 4000);
  }

  dismiss(id: number): void {
    this.toasts.update((t) => t.filter((toast) => toast.id !== id));
  }

  /** Exécute une action ; en cas d'échec, l'affiche et retourne `null`. */
  private async attempt<T>(action: () => Promise<T>): Promise<T | null> {
    try {
      return await action();
    } catch (error) {
      this.toast(error instanceof Error ? error.message : String(error), true);
      return null;
    }
  }
}
