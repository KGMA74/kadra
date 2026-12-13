import { Component, inject, input, signal } from '@angular/core';

import { T } from './core/i18n';
import { Icon } from './core/icon';
import { SavedStyle, TextStyle } from './core/models';
import { EditorStore } from './core/store';

/** Ce qui vaut pour tous les sous-titres, dans l'inspecteur : allure et hauteur. */
@Component({
  selector: 'k-captions',
  imports: [T, Icon],
  template: `
    <section>
      <h3>{{ 'Tous les sous-titres' | t }}</h3>

      <button class="btn wide" (click)="store.restyleCaptions(look())">
        {{ 'Donner cette allure à tous' | t }}
      </button>
      <button
        class="btn wide"
        [title]="'Choisit la hauteur qui cache le moins ce qui est à l\\'écran' | t"
        [disabled]="placing()"
        (click)="place()"
      >
        {{ (placing() ? 'Recherche…' : 'Trouver une place libre') | t }}
      </button>

      <h3 class="saved">{{ 'Styles enregistrés' | t }}</h3>

      @for (saved of styles(); track saved.name) {
        <div class="row">
          <button
            class="btn name"
            [title]="'Donner ce style à tous les sous-titres' | t"
            [style.font-family]="saved.style.font"
            (click)="store.restyleCaptions(saved.style)"
          >
            {{ saved.name }}
          </button>
          <button
            class="btn ghost icon"
            [title]="'Supprimer le style {name}' | t: { name: saved.name }"
            [attr.aria-label]="'Supprimer le style {name}' | t: { name: saved.name }"
            (click)="remove(saved)"
          >
            <k-icon name="trash" [size]="14" />
          </button>
        </div>
      }

      <div class="row">
        <input
          #name
          type="text"
          maxlength="60"
          [placeholder]="'Nom du style' | t"
          [attr.aria-label]="'Nom du style' | t"
          (keydown.enter)="save(name)"
        />
        <button class="btn" (click)="save(name)">{{ 'Enregistrer le style' | t }}</button>
      </div>
    </section>
  `,
  styleUrl: './inspector.css',
  styles: `
    :host {
      display: contents;
    }

    .wide {
      width: 100%;
      margin-bottom: 4px;
    }

    .saved {
      margin-top: 10px;
    }

    .row > .name:first-child {
      flex: 1;
      width: auto;
      min-width: 0;
      overflow: hidden;
    }

    .row > input:first-child {
      flex: 1;
      width: 0;
      min-width: 0;
    }
  `,
})
export class CaptionSection {
  /** Allure du sous-titre choisi. */
  readonly look = input.required<TextStyle>();

  protected readonly store = inject(EditorStore);
  protected readonly styles = signal<SavedStyle[]>([]);
  protected readonly placing = signal(false);

  constructor() {
    void this.refresh();
  }

  private async refresh(): Promise<void> {
    this.styles.set((await this.store.captionStyles()) ?? []);
  }

  protected async place(): Promise<void> {
    this.placing.set(true);
    await this.store.clearCaptions();
    this.placing.set(false);
  }

  protected async save(field: HTMLInputElement): Promise<void> {
    const name = field.value.trim();
    if (!name) {
      field.focus();
      return;
    }

    if (await this.store.saveCaptionStyle(name, this.look())) {
      field.value = '';
      await this.refresh();
    }
  }

  protected async remove(saved: SavedStyle): Promise<void> {
    await this.store.removeCaptionStyle(saved.name);
    await this.refresh();
  }
}
