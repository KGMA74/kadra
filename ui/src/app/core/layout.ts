import { Injectable, signal } from '@angular/core';

export type Pane = 'media' | 'preview' | 'timeline';
export type Sizes = Partial<Record<Pane, number>>;

const KEY = 'kadra.layout';

/** Tailles choisies en glissant les séparateurs, gardées d'une session à l'autre. */
@Injectable({ providedIn: 'root' })
export class Layout {
  readonly sizes = signal<Sizes>(read());

  /** `null` rend au panneau sa taille par défaut. */
  set(pane: Pane, size: number | null): void {
    this.sizes.update((sizes) => {
      const next = { ...sizes };
      if (size === null) delete next[pane];
      else next[pane] = Math.round(size);
      return next;
    });

    try {
      localStorage.setItem(KEY, JSON.stringify(this.sizes()));
    } catch {
      // Stockage plein ou refusé : la taille vaut pour cette session.
    }
  }
}

function read(): Sizes {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? '{}');
    if (typeof value !== 'object' || value === null) return {};

    return Object.fromEntries(
      Object.entries(value).filter(
        ([pane, size]) =>
          ['media', 'preview', 'timeline'].includes(pane) && typeof size === 'number' && size > 0,
      ),
    );
  } catch {
    return {};
  }
}
