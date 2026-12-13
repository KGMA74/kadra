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

  /** Correction en cours de saisie. */
  protected readonly correcting = signal(false);
  protected readonly saving = signal(false);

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

  /** Mots choisis, tels que transcrits. Nul s'ils viennent de plusieurs prises. */
  protected readonly passage = computed(() => {
    const selected = this.selected();
    const sources = this.speech()?.sources ?? [];
    if (!selected) return null;

    const [first, last] = [sources[selected.first], sources[selected.last]];
    const count = selected.last - selected.first + 1;
    if (first?.media_id !== last?.media_id || last.index - first.index !== count - 1) return null;

    const words = this.words().slice(selected.first, selected.last + 1);
    return { ...first, count, text: words.map((w) => w.text).join(' ') };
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
    // Plus rien à corriger sans mots choisis.
    effect(() => {
      if (!this.passage()) this.correcting.set(false);
    });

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
    else if (event.key === 'Enter') this.edit();
    else if (event.key === 'Escape') this.picked.set(null);
    else return;

    // Sinon l'application supprimerait aussi les clips choisis.
    event.stopPropagation();
    event.preventDefault();
  }

  // --- Corrections ---------------------------------------------------------

  protected edit(): void {
    if (this.passage()) this.correcting.set(true);
  }

  /** Le champ qui apparaît prend le focus, texte sélectionné. */
  protected focus(input: HTMLInputElement): void {
    queueMicrotask(() => input.select());
  }

  protected async correct(text: string, everywhere: boolean): Promise<void> {
    const passage = this.passage();
    if (!passage || this.saving()) return;

    const { media_id, index, count } = passage;
    this.saving.set(true);

    // Même texte : il n'y a qu'à refermer.
    const same = text.trim() === passage.text && !everywhere;
    const done =
      same || (await this.store.reword({ media_id, index, count, text: text.trim(), everywhere }));
    this.saving.set(false);
    if (!done) return;

    this.correcting.set(false);
    this.picked.set(null);
    if (!same) await this.refresh();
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
