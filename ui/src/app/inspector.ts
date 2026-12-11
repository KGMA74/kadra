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
  templateUrl: './inspector.html',
  styleUrl: './inspector.css',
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
