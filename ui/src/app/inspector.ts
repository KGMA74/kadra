import { Component, computed, inject } from '@angular/core';

import { Icon } from './core/icon';
import {
  Animation,
  Clip,
  clipDuration,
  clipName,
  Fit,
  Framing,
  StylePreset,
  TextPatch,
  TextStyle,
  TransitionKind,
} from './core/models';
import { EditorStore } from './core/store';

@Component({
  selector: 'k-inspector',
  imports: [Icon],
  template: `
    @if (store.selection(); as s) {
      <header>
        <h2 [title]="name()">{{ name() }}</h2>
        <button
          class="btn ghost icon"
          title="Supprimer (Suppr)"
          aria-label="Supprimer le clip"
          [disabled]="s.track.locked"
          (click)="remove(s.clip)"
        >
          <k-icon name="trash" />
        </button>
      </header>

      @if (s.track.locked) {
        <p class="muted">La piste « {{ s.track.name }} » est verrouillée.</p>
      }

      <fieldset [disabled]="s.track.locked">
        @if (s.clip.text; as text) {
          <label class="wide">
            Texte
            <textarea
              rows="3"
              [value]="text.content"
              (change)="style(s.clip, { content: value($event) })"
            ></textarea>
          </label>
          <label>
            Modèle
            <select (change)="preset(s.clip, $event)">
              <option value="">Choisir…</option>
              @for (p of presets; track p.name) {
                <option [value]="p.name">{{ p.label }}</option>
              }
            </select>
          </label>
          <label>
            Animation
            <select
              [value]="text.animation"
              (change)="style(s.clip, { animation: animation($event) })"
            >
              <option value="none">Aucune</option>
              <option value="pop">Rebond</option>
              <option value="slide">Glissement</option>
              <option value="highlight">Mot coloré</option>
              <option value="word">Mot par mot</option>
              <option value="reveal">Mots ajoutés</option>
            </select>
          </label>
          @if (text.animation === 'highlight') {
            <label class="wide">
              Couleur du mot
              <input
                type="color"
                [value]="text.highlight_color.slice(0, 7)"
                (change)="style(s.clip, { highlight_color: value($event) })"
              />
            </label>
          }
          <label>
            Taille
            <input
              type="number"
              min="8"
              max="400"
              [value]="text.size"
              (change)="style(s.clip, { size: number($event) })"
            />
          </label>
          <label>
            Couleur
            <input
              type="color"
              [value]="text.color.slice(0, 7)"
              (change)="style(s.clip, { color: value($event) })"
            />
          </label>
          <label>
            Contour
            <input
              type="number"
              min="0"
              max="40"
              [value]="text.outline"
              (change)="style(s.clip, { outline: number($event) })"
            />
          </label>
          <label>
            Couleur du contour
            <input
              type="color"
              [value]="text.outline_color.slice(0, 7)"
              (change)="style(s.clip, { outline_color: value($event) })"
            />
          </label>
          <label class="check">
            <input
              type="checkbox"
              [checked]="text.background !== null"
              (change)="style(s.clip, { background: text.background ? '' : '#000000AA' })"
            />
            Fond
          </label>
          <label>
            Couleur du fond
            <input
              type="color"
              [disabled]="text.background === null"
              [value]="(text.background ?? '#000000').slice(0, 7)"
              (change)="style(s.clip, { background: value($event) + alpha(text) })"
            />
          </label>
          <label>
            Position X
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              [value]="text.x"
              (change)="style(s.clip, { x: number($event) })"
            />
          </label>
          <label>
            Position Y
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              [value]="text.y"
              (change)="style(s.clip, { y: number($event) })"
            />
          </label>
        }

        <label>
          Début (s)
          <input
            type="number"
            min="0"
            step="0.1"
            [value]="round(s.clip.start)"
            (change)="move(s.clip, number($event))"
          />
        </label>
        <label>
          Durée (s)
          <input
            type="number"
            min="0.05"
            step="0.1"
            [value]="round(duration(s.clip))"
            (change)="resize(s.clip, number($event))"
          />
        </label>

        @if (s.track.kind === 'video') {
          <label class="wide">
            Cadrage
            <select [value]="s.clip.framing.fit" (change)="frame(s.clip, { fit: fit($event) })">
              <option value="cover">Remplir (rogne les bords)</option>
              <option value="contain">Image entière, fond noir</option>
              <option value="blur">Image entière, fond flouté</option>
            </select>
          </label>
          <label>
            <span class="row">
              Zoom <span class="muted num">×{{ round(s.clip.framing.zoom) }}</span>
            </span>
            <input
              type="range"
              min="1"
              max="5"
              step="0.05"
              [value]="s.clip.framing.zoom"
              (change)="zoom(s.clip, number($event))"
            />
          </label>
          <label>
            <span class="row">
              Zoom à la fin <span class="muted num">×{{ round(s.clip.framing.zoom_end) }}</span>
            </span>
            <input
              type="range"
              min="1"
              max="5"
              step="0.05"
              [value]="s.clip.framing.zoom_end"
              (change)="frame(s.clip, { zoom_end: number($event) })"
            />
          </label>
          <label>
            Viser en X
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              [value]="s.clip.framing.x"
              (change)="frame(s.clip, { x: number($event) })"
            />
          </label>
          <label>
            Viser en Y
            <input
              type="range"
              min="0"
              max="1"
              step="0.01"
              [value]="s.clip.framing.y"
              (change)="frame(s.clip, { y: number($event) })"
            />
          </label>
        }

        @if (s.track.kind === 'video') {
          <label>
            Transition
            <select
              [value]="s.clip.transition?.kind ?? ''"
              (change)="transition(s.clip, { kind: kind($event) })"
            >
              <option value="">Aucune</option>
              <option value="crossfade">Fondu enchaîné</option>
              <option value="slide_left">Vers la gauche</option>
              <option value="slide_right">Vers la droite</option>
              <option value="slide_up">Vers le haut</option>
              <option value="slide_down">Vers le bas</option>
              <option value="flash">Flash</option>
            </select>
          </label>
          <label>
            Durée de transition (s)
            <input
              type="number"
              min="0.05"
              max="2"
              step="0.1"
              [disabled]="!s.clip.transition"
              [value]="round(s.clip.transition?.duration ?? 0.4)"
              (change)="transition(s.clip, { duration: number($event) })"
            />
          </label>
        }

        @if (s.media && !s.media.still) {
          <label>
            Vitesse
            <input
              type="number"
              min="0.25"
              max="4"
              step="0.25"
              [value]="round(s.clip.speed)"
              (change)="speed(s.clip, number($event))"
            />
          </label>
        }

        @if (s.media?.has_audio) {
          <label class="wide">
            <span class="row">
              Volume <span class="muted num">{{ round(s.clip.volume_db) }} dB</span>
            </span>
            <input
              type="range"
              min="-60"
              max="12"
              step="0.5"
              [value]="s.clip.volume_db"
              (change)="audio(s.clip, { volume_db: number($event) })"
            />
          </label>
        }
        <label>
          Fondu entrant (s)
          <input
            type="number"
            min="0"
            step="0.1"
            [value]="round(s.clip.fade_in)"
            (change)="audio(s.clip, { fade_in: number($event) })"
          />
        </label>
        <label>
          Fondu sortant (s)
          <input
            type="number"
            min="0"
            step="0.1"
            [value]="round(s.clip.fade_out)"
            (change)="audio(s.clip, { fade_out: number($event) })"
          />
        </label>
      </fieldset>
    } @else {
      <header><h2>Inspecteur</h2></header>
      <p class="muted">Sélectionnez un clip pour le régler.</p>
    }
  `,
  styles: `
    :host {
      display: block;
      padding: 10px 12px 14px;
      overflow-y: auto;
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      min-height: 30px;
      margin-bottom: 8px;
    }
    h2 {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    fieldset {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 10px;
      margin: 0;
      padding: 0;
      border: 0;
    }
    fieldset:disabled {
      opacity: 0.5;
    }
    label {
      display: flex;
      flex-direction: column;
      gap: 3px;
      min-width: 0;
      color: var(--muted);
    }
    .wide {
      grid-column: 1 / -1;
    }
    .check {
      flex-direction: row;
      align-items: center;
      gap: 8px;
      color: var(--text);
    }
    .row {
      display: flex;
      justify-content: space-between;
    }
    input,
    select,
    textarea {
      color: var(--text);
    }
    textarea {
      resize: vertical;
    }
  `,
})
export class Inspector {
  protected readonly store = inject(EditorStore);

  protected readonly name = computed(() => {
    const s = this.store.selection();
    return s ? clipName(s.clip, s.media) : '';
  });

  protected readonly duration = clipDuration;
  protected readonly presets: { name: StylePreset; label: string }[] = [
    { name: 'classic', label: 'Classique' },
    { name: 'karaoke', label: 'Karaoké' },
    { name: 'one_word', label: 'Un mot à la fois' },
    { name: 'bold', label: 'Accroche' },
    { name: 'boxed', label: 'Encadré' },
    { name: 'subtle', label: 'Discret' },
  ];

  protected round(value: number): number {
    return Math.round(value * 100) / 100;
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement).value;
  }

  protected number(event: Event): number {
    return (event.target as HTMLInputElement).valueAsNumber;
  }

  /** Transparence du fond actuel, perdue par le sélecteur de couleur. */
  protected alpha(text: TextStyle): string {
    return text.background?.slice(7) ?? '';
  }

  protected style(clip: Clip, patch: TextPatch): void {
    if (Object.values(patch).some((v) => Number.isNaN(v))) return;
    void this.store.edit({ type: 'update_text', clip_id: clip.id, ...patch });
  }

  protected move(clip: Clip, start: number): void {
    if (!Number.isNaN(start)) void this.store.edit({ type: 'move_clip', clip_id: clip.id, start });
  }

  protected resize(clip: Clip, duration: number): void {
    if (Number.isNaN(duration)) return;
    const out_point = clip.in_point + duration * clip.speed;
    void this.store.edit({ type: 'trim_clip', clip_id: clip.id, out_point });
  }

  protected audio(
    clip: Clip,
    patch: { volume_db?: number; fade_in?: number; fade_out?: number },
  ): void {
    if (Object.values(patch).some((v) => Number.isNaN(v))) return;
    void this.store.edit({ type: 'set_audio', clip_id: clip.id, ...patch });
  }

  protected animation(event: Event): Animation {
    return this.value(event) as Animation;
  }

  protected preset(clip: Clip, event: Event): void {
    const select = event.target as HTMLSelectElement;
    const preset = select.value as StylePreset;
    select.value = '';
    if (preset) this.style(clip, { preset });
  }

  protected kind(event: Event): TransitionKind | undefined {
    return (this.value(event) || undefined) as TransitionKind | undefined;
  }

  protected transition(clip: Clip, patch: { kind?: TransitionKind; duration?: number }): void {
    if (Number.isNaN(patch.duration)) return;
    const { kind, duration } = { ...clip.transition, ...patch };
    void this.store.edit({ type: 'set_transition', clip_id: clip.id, kind, duration });
  }

  protected fit(event: Event): Fit {
    return this.value(event) as Fit;
  }

  protected frame(clip: Clip, patch: Partial<Framing>): void {
    void this.store.edit({ type: 'set_framing', clip_id: clip.id, ...patch });
  }

  /** Change le zoom de départ, sans toucher à la fin d'un zoom progressif. */
  protected zoom(clip: Clip, zoom: number): void {
    const { zoom: start, zoom_end } = clip.framing;
    this.frame(clip, zoom_end === start ? { zoom } : { zoom, zoom_end });
  }

  protected speed(clip: Clip, speed: number): void {
    if (!Number.isNaN(speed)) void this.store.edit({ type: 'set_speed', clip_id: clip.id, speed });
  }

  protected remove(clip: Clip): void {
    void this.store.edit({ type: 'remove_clip', clip_id: clip.id });
  }
}
