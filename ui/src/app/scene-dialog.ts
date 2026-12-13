import { Component, computed, DestroyRef, effect, inject, signal } from '@angular/core';

import { engineText, T } from './core/i18n';
import { formatTime, SceneLook, SceneOrder } from './core/models';
import { Playback } from './core/playback';
import { sceneTexts, withTexts } from './core/scene-texts';
import { SCENE_MODELS, sceneDefaults, SceneModel, sceneOrder } from './core/scenes';
import { EditorStore } from './core/store';
import { Modal } from './modal';
import { SceneReel } from './scene-reel';

/** Temps laissé à la frappe avant de redessiner l'aperçu. */
const PAUSE = 300;

/**
 * Scènes animées prêtes à remplir, posées sur la vidéo à la tête de lecture. Ouverte sur une
 * scène déjà posée, la fenêtre la reprend : ses champs si elle a été faite ici, ses textes si
 * Claude l'a composée.
 */
@Component({
  selector: 'k-scene-dialog',
  imports: [T, Modal, SceneReel],
  templateUrl: './scene-dialog.html',
  styleUrl: './scene-dialog.css',
})
export class SceneDialog {
  protected readonly store = inject(EditorStore);

  protected readonly models = SCENE_MODELS;
  protected readonly time = formatTime;

  protected readonly edited = this.store
    .tracks()
    .flatMap((track) => track.clips)
    .find((clip) => clip.id === this.store.editedScene());
  protected readonly recipe = this.store.mediaById().get(this.edited?.media_id ?? '')?.scene;
  private readonly form = this.recipe?.form;

  /** Début de la scène, même si son clip a été rogné. */
  protected readonly start = this.edited
    ? Math.max(0, this.edited.start - this.edited.in_point / this.edited.speed)
    : inject(Playback).playhead();

  /** Textes d'une scène composée par Claude. */
  protected readonly texts = this.recipe && !this.form ? sceneTexts(this.recipe.scene) : null;
  private readonly corrected = signal<Record<string, string>>({});

  protected readonly model = signal<SceneModel>(
    SCENE_MODELS.find((m) => m.id === this.form?.model) ?? SCENE_MODELS[0],
  );

  /** Textes de chaque modèle : passer de l'un à l'autre ne les efface pas. */
  private readonly written = signal(
    Object.fromEntries(
      SCENE_MODELS.map((m) => [
        m.id,
        { ...sceneDefaults(m), ...(m.id === this.form?.model ? this.form.values : {}) },
      ]),
    ),
  );
  protected readonly values = computed(() => this.written()[this.model().id]);
  protected readonly word = signal(this.form?.word ?? '');

  protected readonly themes = signal<string[]>([]);
  protected readonly look = signal<SceneLook>({
    theme: '',
    brand: '',
    accent: '#ffb454',
    card: '#545c82',
    keep: false,
    background: 'transparent',
    ...this.form?.look,
  });

  protected readonly reel = signal<ArrayBuffer | null>(null);
  protected readonly problem = signal<string | null>(null);
  protected readonly busy = signal(false);

  private readonly preview = computed(() => this.order(false));
  private timer: ReturnType<typeof setTimeout> | undefined;
  private drawing = false;
  private closed = false;

  constructor() {
    void this.store.sceneThemes().then((themes) => this.themes.set(themes ?? []));

    effect(() => {
      this.preview();
      clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.draw(), PAUSE);
    });

    inject(DestroyRef).onDestroy(() => {
      this.closed = true;
      clearTimeout(this.timer);
    });
  }

  protected write(key: string, value: string): void {
    const id = this.model().id;
    this.written.update((all) => ({ ...all, [id]: { ...all[id], [key]: value } }));
  }

  protected correct(id: string, value: string): void {
    this.corrected.update((all) => ({ ...all, [id]: value }));
  }

  protected restyle(change: Partial<SceneLook>): void {
    this.look.update((look) => ({ ...look, ...change }));
  }

  protected async add(): Promise<void> {
    this.busy.set(true);
    const order = this.order(true);
    const made = this.edited
      ? await this.store.updateScene(this.edited.id, order)
      : await this.store.createScene(this.model().id, order);
    this.busy.set(false);
    if (!made) return;

    if (made.clip_id) this.store.select(made.clip_id);
    this.close();
  }

  protected close(): void {
    this.store.editedScene.set(null);
    this.store.dialog.set(null);
  }

  private order(save: boolean): SceneOrder {
    if (this.recipe && this.texts) {
      return {
        scene: withTexts(this.recipe.scene, this.corrected()),
        theme: this.recipe.theme ?? null,
        start: this.start,
      };
    }

    const project = this.store.project();
    const tall = !project || project.height > project.width * 1.3;

    return sceneOrder(this.model(), this.values(), this.look(), {
      start: this.start,
      word: this.word(),
      tall,
      save,
    });
  }

  /** Un dessin à la fois ; s'il est dépassé à son arrivée, on recommence avec le dernier. */
  private async draw(): Promise<void> {
    if (this.drawing) return;
    this.drawing = true;

    let order;
    do {
      order = this.preview();
      try {
        const reel = await this.store.sceneReel(order);
        this.reel.set(reel);
        this.problem.set(null);
      } catch (error) {
        const message = engineText(error instanceof Error ? error.message : String(error));
        // La parenthèse s'adresse à Claude.
        this.problem.set(message.replace(/ \([^)]*get_transcript\)/, ''));
      }
    } while (!this.closed && order !== this.preview());

    this.drawing = false;
  }
}
