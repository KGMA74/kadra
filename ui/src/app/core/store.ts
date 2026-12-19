import { computed, inject, Injectable, signal } from '@angular/core';

import { Backend } from './backend';
import {
  Clip,
  clipDuration,
  clipEnd,
  ConfirmRequest,
  EditIntent,
  ExportOptions,
  fileName,
  Finish,
  Hints,
  Job,
  JournalEntry,
  McpInfo,
  Rewording,
  SceneChange,
  SceneOrder,
  Shorts,
  TemplateInfo,
  Sound,
  MediaItem,
  ProjectState,
  Property,
  TextStyle,
  Track,
  UpdateInfo,
} from './models';
import { decimal, engineText, lang, t } from './i18n';
import { keyAt, keysOf, valueAt, withKey } from './motion';
import { speechHints } from './speech-hints';
import { lowerMusic } from './mix';
import { pasteTime } from './timeline-math';

const CLAUDE_KNOWN = 'kadra.claude-known';

/** Traitement de la voix. */
type Task = 'captions' | 'transcript' | 'clean' | 'silences';

export interface Toast {
  id: number;
  message: string;
  error: boolean;
}

/** Ce que Claude vient de faire : un message, et les clips à montrer. */
export interface ClaudeTouch {
  id: number;
  clips: readonly string[];
}

export interface MediaDrag {
  media: MediaItem;
  x: number;
  y: number;
  phase: 'move' | 'drop';
}

export interface MenuItem {
  label: string;
  action: () => void;
  danger?: boolean;
  disabled?: boolean;

  /** Raccourci clavier, pour rappel. */
  keys?: string;
}

export interface Menu {
  x: number;
  y: number;
  items: MenuItem[];
}

/** Question posée avant une action lourde. */
export interface Question {
  title: string;
  detail: string;
  ok: string;
  action: () => void;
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
  readonly selectedIds = signal<readonly string[]>([]);
  readonly menu = signal<Menu | null>(null);
  readonly question = signal<Question | null>(null);
  /** Nouvelle version disponible, et sa progression pendant l'installation. */
  readonly update = signal<UpdateInfo | null>(null);
  readonly updateProgress = signal<number | null>(null);

  /** Endroit où choisir un emoji. */
  readonly emojiPicker = signal<{ x: number; y: number } | null>(null);
  readonly jobs = signal<Job[]>([]);
  readonly journal = signal<JournalEntry[]>([]);
  readonly shorts = signal<Shorts>({ shorts: [], parent: null });
  readonly templates = signal<TemplateInfo[]>([]);
  readonly confirmations = signal<ConfirmRequest[]>([]);
  readonly mcp = signal<McpInfo | null>(null);
  readonly mcpActive = signal(false);
  /** Claude s'est déjà connecté avec le jeton actuel : il n'y a plus rien à configurer. */
  readonly claudeKnown = signal(localStorage.getItem(CLAUDE_KNOWN) !== null);
  readonly toasts = signal<Toast[]>([]);
  /** Clips que Claude vient de toucher, mis en évidence dans la timeline. */
  readonly touched = signal<ClaudeTouch | null>(null);
  readonly dialog = signal<
    | 'export'
    | 'mcp'
    | 'record'
    | 'sounds'
    | 'scenes'
    | 'projects'
    | 'publish'
    | 'transcribe'
    | 'mix'
    | null
  >(null);
  /** Clip dont la fenêtre des scènes reprend la scène. Rien : elle en fait une nouvelle. */
  readonly editedScene = signal<string | null>(null);
  readonly fileOver = signal(false);
  readonly mediaDrag = signal<MediaDrag | null>(null);
  /** Traitement de la voix en cours. */
  readonly busy = signal<Task | null>(null);

  readonly project = computed(() => this.state()?.project ?? null);
  readonly tracks = computed(() => this.project()?.tracks ?? []);
  readonly media = computed(() => this.project()?.media ?? []);
  readonly markers = computed(() => this.project()?.markers ?? []);
  readonly duration = computed(() => this.state()?.duration ?? 0);
  readonly mediaById = computed(() => new Map(this.media().map((m) => [m.id, m])));

  readonly selections = computed<Selection[]>(() => {
    const ids = this.selectedIds();
    if (ids.length === 0) return [];

    return this.tracks().flatMap((track) =>
      track.clips
        .filter((clip) => ids.includes(clip.id))
        .map((clip) => ({ track, clip, media: this.mediaById().get(clip.media_id ?? '') })),
    );
  });

  /** Le clip sélectionné, s'il n'y en a qu'un. */
  readonly selection = computed<Selection | null>(() => {
    const all = this.selections();
    return all.length === 1 ? all[0] : null;
  });

  /** Clips copiés, avec leur piste. */
  readonly clipboard = signal<{ clip: Clip; track: Track }[]>([]);

  private toastId = 0;
  private claudeToast = 0;
  private touchId = 0;
  private activityTimer: ReturnType<typeof setTimeout> | undefined;

  async init(): Promise<void> {
    await Promise.all([
      this.backend.on('project-changed', (state) => this.applyState(state)),
      this.backend.on('job-updated', (job) => this.applyJob(job)),
      this.backend.on('mcp-log', (entry) => this.logMcp(entry)),
      this.backend.on('confirm-request', (r) => this.confirmations.update((c) => [...c, r])),
      this.backend.on('confirm-closed', (id) =>
        this.confirmations.update((c) => c.filter((r) => r.id !== id)),
      ),
      this.backend.on('mcp-activity', () => this.markMcpActive()),
      this.backend.on('mcp-info', (info) => this.mcp.set(info)),
      this.backend.on('update-progress', (p) => this.updateProgress.set(p)),
      this.backend.onFileDrop((drop) => {
        this.fileOver.set(drop.type === 'over');
        if (drop.type === 'drop') void this.importFiles(drop.paths);
      }),
    ]);

    await this.attempt(async () => {
      const startup = await this.backend.getState();
      this.applyState(startup.state);
      if (startup.error) this.toast(engineText(startup.error), true);
      this.jobs.set(await this.backend.listJobs());
      this.journal.set(await this.backend.mcpJournal());
      await this.refreshMcp();
    });

    // Sans attendre : la page est prête, GitHub peut répondre lentement.
    void this.backend
      .checkUpdate()
      .then((update) => this.update.set(update))
      .catch(() => undefined);
  }

  installUpdate(): void {
    const update = this.update();
    if (!update) return;

    this.question.set({
      title: t('Installer Kadra {v} ?', { v: update.version }),
      detail: update.notes?.trim() || t('Le projet est enregistré, puis Kadra redémarre.'),
      ok: t('Installer et redémarrer'),
      action: () => {
        this.updateProgress.set(0);
        void this.attempt(() => this.backend.installUpdate()).finally(() =>
          this.updateProgress.set(null),
        );
      },
    });
  }

  private applyState(state: ProjectState): void {
    const current = this.state();
    const sameProject = current?.project.id === state.project.id && current.dir === state.dir;
    // Un état plus ancien peut arriver après la réponse initiale.
    if (sameProject && state.revision < current.revision) return;

    if (current && !sameProject) {
      this.selectedIds.set([]);
      this.clipboard.set([]);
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
      (job.kind === 'transcribe' && ['captions', 'transcript'].includes(this.busy() ?? '')) ||
      (job.kind === 'clean' && this.busy() === 'clean');
    if (job.status === 'failed' && !awaited) {
      const label = engineText(job.label);
      this.toast(`${label} : ${job.error ? engineText(job.error) : t('échec')}`, true);
    }

    if (job.status === 'done' && job.kind === 'export' && this.dialog() !== 'export') {
      this.toast(t('Export terminé : {name}', { name: engineText(job.label) }));
    }
  }

  private markMcpActive(): void {
    this.mcpActive.set(true);
    this.claudeKnown.set(true);
    localStorage.setItem(CLAUDE_KNOWN, '1');
    clearTimeout(this.activityTimer);
    this.activityTimer = setTimeout(() => this.mcpActive.set(false), 5 * 60_000);
  }

  // --- Sélection ----------------------------------------------------------

  select(id: string | null): void {
    this.selectedIds.set(id ? [id] : []);
  }

  toggle(id: string): void {
    this.selectedIds.update((ids) =>
      ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id],
    );
  }

  selectAll(): void {
    this.selectedIds.set(this.tracks().flatMap((t) => t.clips.map((c) => c.id)));
  }

  copy(): void {
    const copied = this.selections().map(({ clip, track }) => ({ clip, track }));
    if (copied.length > 0) this.clipboard.set(copied);
  }

  async cut(): Promise<void> {
    this.copy();
    await this.removeSelected();
  }

  paste(at: number): Promise<void> {
    return this.placeCopies(this.clipboard(), at, t('Coller'));
  }

  /** Pose une copie de la sélection juste après elle. */
  duplicate(): Promise<void> {
    const copies = this.selections();
    const end = Math.max(0, ...copies.map(({ clip }) => clipEnd(clip)));

    return this.placeCopies(copies, end, t('Dupliquer'));
  }

  private async placeCopies(
    copies: readonly { clip: Clip; track: Track }[],
    at: number,
    label: string,
  ): Promise<void> {
    if (copies.length === 0) return;

    const first = Math.min(...copies.map(({ clip }) => clip.start));
    const placed = copies.map(({ clip, track }) => ({
      clip,
      offset: clip.start - first,
      duration: clipDuration(clip),
      target: this.hostOf(track),
    }));

    if (placed.some(({ target }) => !target)) {
      this.toast(t('Aucune piste libre pour coller : déverrouillez-en une.'), true);
      return;
    }

    const items = placed.map(({ offset, duration, target }) => ({
      offset,
      duration,
      clips: target?.clips ?? [],
    }));

    const start = pasteTime(items, at);
    const actions = placed.map(({ clip, offset, target }): EditIntent => ({
      type: 'insert_clip',
      clip,
      track_id: target?.id ?? '',
      start: start + offset,
    }));

    const outcome = await this.editBatch(actions, label);
    if (outcome) this.selectedIds.set(outcome.clip_ids.filter((id) => id !== null));
  }

  /** Piste où coller un clip venu de `track` : la même, sinon une semblable. */
  private hostOf(track: Track): Track | undefined {
    const free = this.tracks().filter((t) => t.kind === track.kind && !t.locked);

    return (
      free.find((t) => t.id === track.id) ?? free.find((t) => t.role === track.role) ?? free[0]
    );
  }

  /** `ripple` : les clips suivants avancent pour combler le trou. */
  async removeSelected(ripple = false): Promise<void> {
    const actions = this.selections()
      .filter(({ track }) => !track.locked)
      .map(({ clip }): EditIntent =>
        ripple
          ? { type: 'remove_clip', clip_id: clip.id, ripple }
          : { type: 'remove_clip', clip_id: clip.id },
      );

    // Les derniers d'abord : resserrer ne déplace que ce qui suit.
    if (ripple) actions.reverse();

    await this.editAll(actions, t('Supprimer {n} clips', { n: actions.length }));
  }

  // --- Actions ------------------------------------------------------------

  edit(intent: EditIntent) {
    return this.attempt(() => this.backend.edit(intent));
  }

  /** Attend que l'écran reflète cette révision du projet. */
  async reach(revision: number): Promise<void> {
    for (let i = 0; i < 100 && (this.state()?.revision ?? 0) < revision; i++) {
      await new Promise((done) => setTimeout(done, 20));
    }
  }

  editBatch(actions: EditIntent[], label: string) {
    return this.attempt(() => this.backend.editBatch(actions, label));
  }

  /** Une modification, ou plusieurs annulées ensemble. */
  async editAll(actions: EditIntent[], label: string): Promise<void> {
    if (actions.length === 1) await this.edit(actions[0]);
    else if (actions.length > 1) await this.editBatch(actions, label);
  }

  /** Change des réglages d'un clip : à cet instant s'ils ont des images clés. */
  async setMotion(
    clip: Clip,
    values: Partial<Record<Property, number>>,
    local: number,
  ): Promise<void> {
    const actions: EditIntent[] = [];
    const fixed: Partial<Record<Property, number>> = {};

    for (const [name, value] of Object.entries(values)) {
      const property = name as Property;

      if (keysOf(clip, property).length > 0) {
        const keyframes = withKey(clip, property, local, value);
        actions.push({ type: 'set_keyframes', clip_id: clip.id, property, keyframes });
      } else if (property === 'volume') {
        actions.push({ type: 'set_audio', clip_id: clip.id, volume_db: value });
      } else {
        fixed[property] = value;
      }
    }

    if (Object.keys(fixed).length > 0) {
      actions.push({ type: 'set_transform', clip_id: clip.id, ...fixed });
    }

    await this.editAll(actions, t('Placer un clip'));
  }

  /** Pose ou retire une image clé à cet instant du clip. */
  toggleKey(clip: Clip, property: Property, local: number): void {
    const here = keyAt(clip, property, local);
    const keyframes = here
      ? keysOf(clip, property)
          .filter((k) => k !== here)
          .map(({ time, value, easing }) => ({ time, value, easing }))
      : withKey(clip, property, local, valueAt(clip, property, local));

    const intent: EditIntent = {
      type: 'set_keyframes',
      clip_id: clip.id,
      property,
      keyframes,
    };

    // La dernière retirée, le clip garde la valeur qu'elle avait.
    if (here && keyframes.length === 0) {
      const base: EditIntent =
        property === 'volume'
          ? { type: 'set_audio', clip_id: clip.id, volume_db: here.value }
          : { type: 'set_transform', clip_id: clip.id, [property]: here.value };

      void this.editBatch([intent, base], t('Retirer une image clé'));
    } else {
      void this.edit(intent);
    }
  }

  removeMedia(media: MediaItem): void {
    const uses = this.tracks()
      .flatMap((t) => t.clips)
      .filter((c) => c.media_id === media.id).length;

    const remove = () =>
      void this.edit({ type: 'remove_media', media_id: media.id, remove_clips: true });

    if (uses === 0) return remove();

    const name = fileName(media.path);
    this.question.set({
      title: t('Retirer ce média ?'),
      detail:
        uses === 1
          ? t('Le clip tiré de « {name} » sera aussi supprimé.', { name })
          : t('Les {n} clips tirés de « {name} » seront aussi supprimés.', { n: uses, name }),
      ok: t('Retirer'),
      action: remove,
    });
  }

  /** Retire un média et met son fichier à la corbeille, toujours après confirmation. */
  deleteMedia(media: MediaItem): void {
    const uses = this.tracks()
      .flatMap((t) => t.clips)
      .filter((c) => c.media_id === media.id).length;

    this.question.set({
      title: t('Mettre « {name} » à la corbeille ?', { name: fileName(media.path) }),
      detail:
        (uses === 0
          ? ''
          : uses === 1
            ? t('Son clip sera supprimé.') + ' '
            : t('Ses {n} clips seront supprimés.', { n: uses }) + ' ') +
        t('Annuler dans Kadra ne fait pas revenir le fichier.'),
      ok: t('Mettre à la corbeille'),
      action: () => void this.attempt(() => this.backend.deleteMedia(media.id)),
    });
  }

  /** Change la source d'un clip : sa place, son cadrage et ses réglages restent. */
  replaceMedia(clip: Clip, media: MediaItem) {
    return this.edit({ type: 'replace_media', clip_id: clip.id, media_id: media.id });
  }

  /** La même chose avec un fichier à choisir sur l'ordinateur. */
  async replaceWithFile(clip: Clip): Promise<void> {
    const [path] = (await this.attempt(() => this.backend.pickMedia())) ?? [];
    if (!path) return;

    const media = await this.attempt(() => this.backend.importMedia(path));
    if (media) await this.replaceMedia(clip, media);
  }

  analyzeMix() {
    return this.attempt(() => this.backend.analyzeMix());
  }

  reviewEdit() {
    return this.attempt(() => this.backend.reviewEdit());
  }

  /** Règle la finition (null : aucune) ; ses whooshs sont refaits. */
  setFinish(finish: Finish | null) {
    return this.attempt(() => this.backend.setFinish(finish));
  }

  skillProposals() {
    return this.attempt(() => this.backend.skillProposals());
  }

  measureSkillProposal(id: number) {
    return this.attempt(() => this.backend.measureSkillProposal(id));
  }

  acceptSkillProposal(id: number, bench: string) {
    return this.attempt(() => this.backend.acceptSkillProposal(id, bench));
  }

  refuseSkillProposal(id: number, reason: string) {
    return this.attempt(() => this.backend.refuseSkillProposal(id, reason));
  }

  exportSkills() {
    return this.attempt(() => this.backend.exportSkills());
  }

  openBench() {
    return this.attempt(() => this.backend.openBench());
  }

  async lowerMusic(db: number): Promise<void> {
    await this.editAll(lowerMusic(this.tracks(), db), t('Baisser la musique de {db} dB', { db }));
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
        t(
          '{undone} annulée(s). {remaining} autre(s) précèdent vos propres modifications : ' +
            'utilisez Annuler pour remonter plus loin.',
          { undone, remaining },
        ),
      );
    } else {
      this.toast(
        undone === 1 ? t('1 modification annulée') : t('{n} modifications annulées', { n: undone }),
      );
    }
  }

  async pickMedia(): Promise<void> {
    const paths = await this.attempt(() => this.backend.pickMedia());
    if (paths) await this.importFiles(paths);
  }

  async importFiles(paths: string[]): Promise<void> {
    for (const path of paths) await this.attempt(() => this.backend.importMedia(path));
  }

  generateSound(sound: Sound) {
    return this.attempt(() => this.backend.generateSound(sound));
  }

  /** Dessine une scène et la pose sur la timeline. */
  createScene(name: string, order: SceneOrder) {
    return this.attempt(() => this.backend.createScene(name, order));
  }

  /** Redessine une scène posée, à la même place. */
  updateScene(clipId: string, change: SceneChange) {
    return this.attempt(() => this.backend.updateScene(clipId, change));
  }

  openScenes(clipId: string | null = null): void {
    this.editedScene.set(clipId);
    this.dialog.set('scenes');
  }

  /** Aperçu animé. L'erreur revient à l'appelant : elle change à chaque lettre tapée. */
  sceneReel(order: SceneOrder): Promise<ArrayBuffer> {
    return this.backend.sceneReel(order);
  }

  sceneThemes() {
    return this.attempt(() => this.backend.sceneThemes());
  }

  addRecording(bytes: Uint8Array) {
    return this.attempt(() => this.backend.addRecording(bytes));
  }

  addMedia(name: string, bytes: Uint8Array) {
    return this.attempt(() => this.backend.addMedia(name, bytes));
  }

  async openPublishSite(site: 'youtube' | 'tiktok'): Promise<void> {
    await this.attempt(() => this.backend.openPublishSite(site));
  }

  async openProject(): Promise<void> {
    await this.attempt(() => this.backend.pickProject());
  }

  // --- Modèles de projets ------------------------------------------------

  async refreshTemplates(): Promise<void> {
    const templates = await this.attempt(() => this.backend.listTemplates(lang()));
    if (templates) this.templates.set(templates);
  }

  /** Vrai si le projet a été créé et ouvert. */
  async createFromTemplate(template: TemplateInfo): Promise<boolean> {
    const created = await this.attempt(() => this.backend.newFromTemplate(template.id, lang()));
    return created === true;
  }

  async saveTemplate(name: string): Promise<void> {
    const saved = await this.attempt(() => this.backend.saveTemplate(name));
    if (!saved) return;

    this.toast(t('Modèle « {name} » enregistré', { name: saved.name }));
    await this.refreshTemplates();
  }

  removeTemplate(template: TemplateInfo): void {
    this.question.set({
      title: t('Supprimer le modèle « {name} » ?', { name: template.name }),
      detail: t('Les projets déjà créés avec lui ne changent pas.'),
      ok: t('Supprimer'),
      action: async () => {
        await this.attempt(() => this.backend.removeTemplate(template.id));
        await this.refreshTemplates();
      },
    });
  }

  async refreshShorts(): Promise<void> {
    const shorts = await this.attempt(() => this.backend.listShorts());
    if (shorts) this.shorts.set(shorts);
  }

  async openShort(folder: string | null): Promise<void> {
    await this.attempt(() =>
      folder === null ? this.backend.openParent() : this.backend.openShort(folder),
    );
  }

  async save(): Promise<void> {
    await this.attempt(() => this.backend.saveProject());
  }

  async captionTimeline(): Promise<void> {
    const count = await this.whileBusy('captions', () =>
      this.backend.captionTimeline(speechHints()),
    );
    if (count) {
      this.toast(
        count === 1 ? t('1 sous-titre ajouté') : t('{n} sous-titres ajoutés', { n: count }),
      );
    }
  }

  /** Refait les sous-titres d'un passage seulement. */
  async redoCaptions(start: number, end: number): Promise<void> {
    await this.attempt(() => this.backend.redoCaptions(start, end));
  }

  captionStyles() {
    return this.attempt(() => this.backend.captionStyles());
  }

  async saveCaptionStyle(name: string, style: TextStyle): Promise<boolean> {
    const saved = await this.attempt(() => this.backend.saveCaptionStyle(name, style));
    if (saved) this.toast(t('Style « {name} » enregistré', { name: saved.name }));

    return saved !== null;
  }

  async removeCaptionStyle(name: string): Promise<void> {
    await this.attempt(() => this.backend.removeCaptionStyle(name));
  }

  async restyleCaptions(style: TextStyle): Promise<void> {
    await this.attempt(() => this.backend.restyleCaptions(style));
  }

  /** Monte ou descend les sous-titres pour qu'ils cachent le moins possible l'image. */
  async clearCaptions(): Promise<void> {
    const room = await this.attempt(() => this.backend.clearCaptions());
    if (!room) return;

    const place = { y: Math.round(room.y * 100) };
    this.toast(
      room.clear
        ? t('Sous-titres placés à {y} % de la hauteur', place)
        : t(
            "Aucune place entièrement libre : {y} % est la hauteur qui cache le moins l'image",
            place,
          ),
    );
  }

  async cleanTimeline(): Promise<void> {
    const count = await this.whileBusy('clean', () => this.backend.cleanTimeline());
    if (count) this.toast(t('Voix nettoyée'));
  }

  async cutSilences(): Promise<void> {
    const saved = await this.whileBusy('silences', () => this.backend.cutSilences());
    if (saved) this.toast(t('{s} s de silence retirées', { s: decimal(saved) }));
  }

  async transcribeTimeline(): Promise<void> {
    await this.whileBusy('transcript', () => this.backend.transcribeTimeline(speechHints(), false));
  }

  /** Transcrit tout le montage, même ce qui l'est déjà. */
  async transcribeAgain(hints: Hints): Promise<void> {
    await this.whileBusy('transcript', async () => {
      await this.backend.transcribeTimeline(hints, true);
      this.toast(t('Voix transcrite'));
    });
  }

  /** Corrige des mots mal entendus. Vrai si c'est fait. */
  async reword(wanted: Rewording): Promise<boolean> {
    const done = await this.attempt(() => this.backend.reword(wanted));
    if (done && done.passages > 1) {
      this.toast(t('{n} passages corrigés', { n: done.passages }));
    }

    return done !== null;
  }

  private async whileBusy<T>(task: Task, action: () => Promise<T>): Promise<T | null> {
    if (this.busy()) return null;

    this.busy.set(task);
    const result = await this.attempt(action);
    this.busy.set(null);

    return result;
  }

  export(options: ExportOptions, name: string) {
    return this.attempt(() => this.backend.export(options, name || null));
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

  /** Une modification de Claude : un seul message par appel, qui remplace le précédent. */
  private logMcp(entry: JournalEntry): void {
    this.journal.update((j) => [...j, entry].slice(-500));
    if (!entry.ok || !entry.edit) return;

    if (this.claudeToast) this.dismiss(this.claudeToast);
    const summary = entry.summary ? engineText(entry.summary) : entry.tool;
    this.toast(t('Claude : {action}', { action: summary }));
    this.claudeToast = this.toastId;

    const clips = entry.clips ?? [];
    if (clips.length) this.touched.set({ id: ++this.touchId, clips });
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
      this.toast(engineText(error instanceof Error ? error.message : String(error)), true);
      return null;
    }
  }
}
