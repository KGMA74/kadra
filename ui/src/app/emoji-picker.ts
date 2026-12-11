import { afterRenderEffect, Component, ElementRef, inject, signal } from '@angular/core';

import { EditorStore } from './core/store';
import { Stickers } from './core/stickers';
import { T } from './core/i18n';

const EMOJIS =
  '😂 🤣 😍 🥰 😎 🤩 🤯 😱 😭 😡 🤔 🙄 😴 🤫 🥳 😇 ' +
  '🤡 💀 👻 🤖 👀 🧠 💪 🙏 👏 👍 👎 👉 👈 👆 👇 ✌️ ' +
  '❤️ 💔 💯 🔥 ✨ ⭐ ⚡ 💥 🎉 🎁 🏆 🥇 🚀 💎 💰 💸 ' +
  '📈 📉 💡 🔒 🔑 🎯 📌 📣 🔔 ⏰ ✅ ❌ ⚠️ ❓ ❗ 🆕';

/** Choix d'un emoji à poser sur la vidéo. */
@Component({
  selector: 'k-emoji-picker',
  imports: [T],
  template: `
    <div class="grid">
      @for (emoji of emojis; track emoji) {
        <button [attr.aria-label]="'Ajouter ' + emoji" (click)="add(emoji)">{{ emoji }}</button>
      }
    </div>

    <input
      #field
      type="text"
      [attr.aria-label]="'Un autre emoji' | t"
      [placeholder]="'Un autre emoji (Windows + .)' | t"
      maxlength="16"
      (keydown.enter)="add(field.value)"
    />
  `,
  styles: `
    :host {
      position: fixed;
      z-index: 50;
      padding: 8px;
      border: 1px solid #3a3a3a;
      border-radius: 4px;
      background: #232323;
      box-shadow: 0 8px 24px rgb(0 0 0 / 0.55);
    }

    .grid {
      display: grid;
      grid-template-columns: repeat(8, 34px);
      margin-bottom: 8px;
    }

    button {
      height: 34px;
      padding: 0;
      border: 0;
      border-radius: 3px;
      background: none;
      font-size: 20px;
      cursor: pointer;
    }

    button:hover {
      background: var(--hover);
    }

    input {
      width: 100%;
    }
  `,
  host: {
    role: 'dialog',
    'aria-label': 'Emojis',
    '[style.left.px]': 'place().x',
    '[style.top.px]': 'place().y',
    '(document:pointerdown)': 'outside($event)',
    '(document:keydown.escape)': 'close()',
  },
})
export class EmojiPicker {
  private readonly store = inject(EditorStore);
  private readonly stickers = inject(Stickers);
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  protected readonly emojis = EMOJIS.split(' ');
  protected readonly place = signal({ x: -1000, y: -1000 });

  constructor() {
    afterRenderEffect(() => {
      const { x, y } = this.store.emojiPicker() ?? { x: 0, y: 0 };
      const { width, height } = this.element.getBoundingClientRect();
      this.place.set({
        x: Math.max(4, Math.min(x, innerWidth - width - 4)),
        y: Math.max(4, Math.min(y, innerHeight - height - 4)),
      });
    });
  }

  protected add(emoji: string): void {
    if (!emoji.trim()) return;

    this.close();
    void this.stickers.add(emoji.trim());
  }

  protected outside(event: Event): void {
    if (!this.element.contains(event.target as Node)) this.close();
  }

  protected close(): void {
    this.store.emojiPicker.set(null);
  }
}
