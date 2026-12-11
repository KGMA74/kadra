import { afterRenderEffect, Component, ElementRef, inject, viewChild } from '@angular/core';

import { Chat, spans, toolSummary } from './core/chat';
import { T, t } from './core/i18n';

const IDEAS = [
  'Ajoute des sous-titres et coupe les silences',
  'Fais une intro animée avec le titre de la vidéo',
  'Mets une musique calme sous la voix',
  'Trouve les meilleurs moments de ma vidéo longue et fais-en des shorts',
];

/** Discuter avec Claude, qui monte avec les mêmes outils que l'interface. */
@Component({
  selector: 'k-chat',
  imports: [T],
  template: `
    <div #list class="list" aria-live="polite">
      @for (line of chat.lines(); track $index) {
        @switch (line.from) {
          @case ('user') {
            <p class="user">{{ line.text }}</p>
          }
          @case ('claude') {
            <p class="claude">
              @for (span of spans(line.text); track $index) {
                @switch (span.kind) {
                  @case ('strong') {
                    <strong>{{ span.text }}</strong>
                  }
                  @case ('code') {
                    <code>{{ span.text }}</code>
                  }
                  @default {
                    <span>{{ span.text }}</span>
                  }
                }
              }
            </p>
          }
          @case ('tools') {
            <p class="tools num">{{ summary(line.tools ?? []) }}</p>
          }
          @case ('error') {
            <p class="error">{{ line.text }}</p>
          }
        }
      } @empty {
        <div class="intro">
          <p>
            {{
              "Demandez à Claude de monter avec vous. Il voit le projet, regarde les images et modifie la timeline ; chaque action s'annule depuis le journal MCP."
                | t
            }}
          </p>
          <p class="muted">{{ 'Il passe par Claude Code et votre abonnement Claude.' | t }}</p>

          @for (idea of ideas; track idea) {
            <button class="idea" (click)="field.value = t(idea); field.focus()">
              {{ idea | t }}
            </button>
          }
        </div>
      }

      @if (chat.busy()) {
        <p class="thinking muted">{{ 'Claude travaille…' | t }}</p>
      }
    </div>

    <form (submit)="$event.preventDefault(); send(field)">
      <textarea
        #field
        rows="2"
        [attr.aria-label]="'Message pour Claude' | t"
        [placeholder]="'Écrire à Claude…' | t"
        (keydown.enter)="enter($event, field)"
      ></textarea>

      <div class="actions">
        <button type="button" class="btn ghost" (click)="chat.reset()">
          {{ 'Nouvelle conversation' | t }}
        </button>

        @if (chat.busy()) {
          <button type="button" class="btn" (click)="chat.stop()">{{ 'Arrêter' | t }}</button>
        } @else {
          <button type="submit" class="btn primary">{{ 'Envoyer' | t }}</button>
        }
      </div>
    </form>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      height: 100%;
    }

    .list {
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      padding: 12px 16px;
    }

    p {
      margin: 0 0 10px;
      line-height: 1.45;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }

    .user {
      margin-left: 15%;
      padding: 8px 10px;
      border-radius: var(--radius);
      background: var(--well);
    }

    code {
      padding: 0 3px;
      border-radius: 2px;
      background: var(--well);
      font-size: 0.92em;
    }

    .tools {
      color: var(--muted);
      font-size: 12px;
    }

    .tools::before {
      content: '⚙ ';
    }

    .error {
      color: var(--danger);
    }

    .intro p {
      max-width: 46ch;
    }

    .idea {
      display: block;
      margin: 6px 0;
      padding: 6px 10px;
      border: 1px solid var(--line);
      border-radius: var(--radius);
      background: none;
      color: inherit;
      font: inherit;
      text-align: left;
      cursor: pointer;
    }

    .idea:hover {
      background: var(--hover);
    }

    form {
      padding: 10px 16px 12px;
      border-top: 1px solid var(--line);
    }

    textarea {
      width: 100%;
      resize: none;
    }

    .actions {
      display: flex;
      justify-content: space-between;
      margin-top: 8px;
    }
  `,
})
export class ChatPanel {
  protected readonly chat = inject(Chat);
  private readonly list = viewChild<ElementRef<HTMLElement>>('list');

  protected readonly ideas = IDEAS;
  protected readonly t = t;
  protected readonly summary = toolSummary;
  protected readonly spans = spans;

  constructor() {
    // Le dernier message reste visible.
    afterRenderEffect(() => {
      this.chat.lines();
      this.chat.busy();
      const list = this.list()?.nativeElement;
      if (list) list.scrollTop = list.scrollHeight;
    });
  }

  protected enter(event: Event, field: HTMLTextAreaElement): void {
    if ((event as KeyboardEvent).shiftKey) return;

    event.preventDefault();
    this.send(field);
  }

  protected send(field: HTMLTextAreaElement): void {
    const text = field.value;
    void this.chat.send(text).then((sent) => {
      if (sent && field.value === text) field.value = '';
    });
  }
}
