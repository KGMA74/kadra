import { Component, computed, inject } from '@angular/core';

import {
  Animation,
  Clip,
  clipDuration,
  clipName,
  DEFAULT_FINISH,
  Finish,
  Fit,
  FONTS,
  formatTime,
  Framing,
  StylePreset,
  TextPatch,
  TextStyle,
  TransitionKind,
} from './core/models';
import { NumberField } from './core/number-field';
import { valueAt } from './core/motion';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { clamp } from './core/timeline-math';
import { CaptionSection } from './caption-section';
import { EffectsSection } from './effects-section';
import { KeyframeButton } from './keyframe-button';
import { MotionSection } from './motion-section';
import { engineText, lang, setLang, T } from './core/i18n';

@Component({
  selector: 'k-inspector',
  imports: [T, CaptionSection, EffectsSection, KeyframeButton, MotionSection, NumberField],
  templateUrl: './inspector.html',
  styleUrl: './inspector.css',
})
export class Inspector {
  protected readonly store = inject(EditorStore);
  protected readonly engineText = engineText;
  protected readonly lang = lang;
  protected readonly setLang = setLang;
  private readonly playback = inject(Playback);

  protected readonly transitions: { kind: TransitionKind; label: string }[] = [
    { kind: 'crossfade', label: 'Fondu enchaîné' },
    { kind: 'zoom', label: 'Zoom' },
    { kind: 'circle', label: 'Cercle' },
    { kind: 'slide_left', label: 'Glisse vers la gauche' },
    { kind: 'slide_right', label: 'Glisse vers la droite' },
    { kind: 'slide_up', label: 'Glisse vers le haut' },
    { kind: 'slide_down', label: 'Glisse vers le bas' },
    { kind: 'wipe_left', label: 'Rideau vers la gauche' },
    { kind: 'wipe_right', label: 'Rideau vers la droite' },
    { kind: 'wipe_up', label: 'Rideau vers le haut' },
    { kind: 'wipe_down', label: 'Rideau vers le bas' },
    { kind: 'flash', label: 'Flash' },
    { kind: 'black', label: 'Depuis le noir' },
  ];

  protected readonly name = computed(() => {
    const s = this.store.selection();
    return s ? clipName(s.clip, s.media) : '';
  });

  protected readonly duration = clipDuration;
  protected readonly time = formatTime;
  protected readonly presets: { name: StylePreset; label: string }[] = [
    { name: 'classic', label: 'Classique' },
    { name: 'karaoke', label: 'Karaoké' },
    { name: 'one_word', label: 'Mot à mot' },
    { name: 'bold', label: 'Accroche' },
    { name: 'boxed', label: 'Encadré' },
    { name: 'subtle', label: 'Discret' },
    { name: 'headline', label: 'Titre' },
    { name: 'comic', label: 'Cartoon' },
    { name: 'marker', label: 'Feutre' },
    { name: 'typewriter', label: 'Machine' },
  ];

  protected readonly fonts = FONTS;

  protected readonly formats = [
    { size: '1080×1920', label: 'Vertical 9:16' },
    { size: '1920×1080', label: 'Paysage 16:9' },
    { size: '1080×1080', label: 'Carré 1:1' },
    { size: '1080×1350', label: 'Portrait 4:5' },
  ];

  protected readonly format = computed(() => {
    const p = this.store.project();
    return p ? `${p.width}×${p.height}` : '';
  });

  /** Format du projet, s'il n'est pas dans la liste. */
  protected readonly customFormat = computed(() =>
    this.formats.some((f) => f.size === this.format()) ? null : this.format(),
  );

  protected readonly rates = computed(() => {
    const fps = this.store.project()?.fps ?? 30;
    const usual = [24, 25, 30, 50, 60];

    return usual.includes(fps) ? usual : [...usual, fps].sort((a, b) => a - b);
  });

  protected resizeCanvas(event: Event): void {
    const [width, height] = this.value(event).split('×').map(Number);
    void this.store.edit({ type: 'set_project', width, height });
  }

  /** Finition du projet, active ou non. */
  protected setFinishOn(on: boolean): void {
    void this.store.setFinish(on ? DEFAULT_FINISH : null);
  }

  /** Change un réglage de la finition, les autres gardés. */
  protected tuneFinish(current: Finish, patch: Partial<Finish>): void {
    void this.store.setFinish({ ...current, ...patch });
  }

  /** Mots à punch, séparés par des virgules. */
  protected punchWords(text: string): string[] {
    return text
      .split(',')
      .map((word) => word.trim())
      .filter((word) => word.length > 0);
  }

  protected checked(event: Event): boolean {
    return (event.target as HTMLInputElement).checked;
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

  /** Instant de la tête de lecture dans le clip. */
  private local(clip: Clip): number {
    return clamp(this.playback.playhead() - clip.start, 0, clipDuration(clip));
  }

  protected volume(clip: Clip): number {
    return valueAt(clip, 'volume', this.local(clip));
  }

  protected setVolume(clip: Clip, volume: number): void {
    if (!Number.isNaN(volume)) void this.store.setMotion(clip, { volume }, this.local(clip));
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
}
