import { Component, computed, effect, ElementRef, inject, signal, viewChild } from '@angular/core';

import { Backend } from './core/backend';
import { formatTime, Speech } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { cutOf, paragraphs, pauseBefore, Range, wordAt } from './core/transcript';
import { decimal, T } from './core/i18n';

/** Paroles du montage : en retirer des mots, c'est couper la vidéo. */
@Component({
  selector: 'k-transcript',
  imports: [T],
  templateUrl: './transcript-panel.html',
  styleUrl: './transcript-panel.css',
})
export class TranscriptPanel {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);
  private readonly backend = inject(Backend);
  private readonly page = viewChild<ElementRef<HTMLElement>>('page');

  private readonly speech = signal<Speech | null>(null);

  /** Premier et dernier mots choisis, dans l'ordre où ils l'ont été. */
  private readonly picked = signal<{ from: number; to: number } | null>(null);
  private dragging = false;

  protected readonly time = formatTime;
  protected readonly words = computed(() => this.speech()?.words ?? []);
  protected readonly loaded = computed(() => this.speech() !== null);
  protected readonly incomplete = computed(() => this.speech()?.complete === false);
  protected readonly paragraphs = computed(() => paragraphs(this.words()));
  protected readonly current = computed(() => wordAt(this.words(), this.playback.playhead()));

  protected readonly selected = computed(() => {
    const picked = this.picked();
    if (!picked || picked.from >= this.words().length) return null;

    return { first: Math.min(picked.from, picked.to), last: Math.max(picked.from, picked.to) };
  });

  /** « euh » et mots répétés. */
  private readonly stumbles = computed(() =>
    (this.speech()?.findings ?? []).filter((f) => f.kind !== 'pause'),
  );

  protected readonly stumbleCount = computed(() => this.stumbles().length);

  protected readonly stumbling = computed(() => {
    const all = this.stumbles();

    return new Set(
      this.words().flatMap((word, index) => {
        const middle = (word.start + word.end) / 2;
        return all.some((f) => middle >= f.start && middle < f.end) ? [index] : [];
      }),
    );
  });

  constructor() {
    // Le montage change : ses paroles aussi.
    effect(() => {
      if (this.store.state()) void this.refresh();
    });

    effect(() => {
      const index = this.current();
      if (!this.playback.playing()) return;

      const page = this.page()?.nativeElement;
      page?.querySelector(`[data-word="${index}"]`)?.scrollIntoView({ block: 'nearest' });
    });
  }

  private async refresh(): Promise<void> {
    const speech = await this.backend.speech();
    const { words } = speech;
    const before = this.words();
    const same =
      words.length === before.length && words.every((w, i) => w.start === before[i].start);
    if (!same) this.picked.set(null);

    this.speech.set(speech);
  }

  protected async transcribe(): Promise<void> {
    await this.store.transcribeTimeline();
    await this.refresh();
  }

  protected pause(index: number): Range | null {
    return pauseBefore(this.words(), index);
  }

  protected seconds({ start, end }: Range): string {
    return `${decimal(end - start)} s`;
  }

  // --- Choix des mots ------------------------------------------------------

  private wordUnder(event: PointerEvent): number | null {
    const under = document.elementFromPoint(event.clientX, event.clientY);
    const index = (under as HTMLElement | null)?.dataset['word'];

    return index === undefined ? null : Number(index);
  }

  protected down(event: PointerEvent): void {
    const index = this.wordUnder(event);
    if (event.button !== 0 || (event.target as HTMLElement).closest('button')) return;

    if (index === null) {
      this.picked.set(null);
      return;
    }

    const from = event.shiftKey ? (this.picked()?.from ?? index) : index;
    this.picked.set({ from, to: index });
    this.dragging = true;

    if (!event.shiftKey) {
      this.playback.pause();
      this.playback.seek(this.words()[index].start);
    }
  }

  protected move(event: PointerEvent): void {
    if (!this.dragging) return;

    const to = this.wordUnder(event);
    if (to !== null) this.picked.update((p) => p && { ...p, to });
  }

  protected up(): void {
    this.dragging = false;
  }

  protected key(event: KeyboardEvent): void {
    if (!this.selected()) return;

    if (event.key === 'Delete' || event.key === 'Backspace') this.remove();
    else if (event.key === 'Escape') this.picked.set(null);
    else return;

    // Sinon l'application supprimerait aussi les clips choisis.
    event.stopPropagation();
    event.preventDefault();
  }

  // --- Coupes --------------------------------------------------------------

  protected remove(): void {
    const selected = this.selected();
    if (selected) this.cut([cutOf(this.words(), selected.first, selected.last)]);
  }

  protected removeStumbles(): void {
    this.cut(this.stumbles().map(({ start, end }) => ({ start, end })));
  }

  protected cut(ranges: Range[]): void {
    this.picked.set(null);
    this.playback.pause();
    this.playback.seek(ranges[0].start);
    void this.store.edit({ type: 'cut_ranges', ranges });
  }
}
