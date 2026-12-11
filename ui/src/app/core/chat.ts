import { inject, Injectable, signal } from '@angular/core';

import { Backend } from './backend';
import { engineText } from './i18n';

/** Ce que Claude Code envoie pendant qu'il répond. */
export type ChatEvent =
  | { kind: 'text'; text: string }
  | { kind: 'tool'; name: string }
  | { kind: 'done'; error: string | null };

export interface ChatLine {
  from: 'user' | 'claude' | 'tools' | 'error';
  text: string;

  /** Outils utilisés d'affilée, dans l'ordre. */
  tools?: string[];
}

/** Conversation avec Claude, dans Kadra. */
@Injectable({ providedIn: 'root' })
export class Chat {
  private readonly backend = inject(Backend);

  readonly lines = signal<ChatLine[]>([]);
  readonly busy = signal(false);

  constructor() {
    void this.backend.on('chat-event', (event) => this.receive(event));
  }

  async send(text: string): Promise<boolean> {
    text = text.trim();
    if (!text || this.busy()) return false;

    this.push({ from: 'user', text });
    this.busy.set(true);

    try {
      await this.backend.chatSend(text);
      return true;
    } catch (error) {
      this.busy.set(false);
      this.push({
        from: 'error',
        text: engineText(error instanceof Error ? error.message : String(error)),
      });
      return false;
    }
  }

  stop(): void {
    void this.backend.chatStop();
  }

  /** Nouvelle conversation : Claude oublie la précédente. */
  reset(): void {
    void this.backend.chatReset();
    this.lines.set([]);
    this.busy.set(false);
  }

  private receive(event: ChatEvent): void {
    switch (event.kind) {
      case 'text':
        this.push({ from: 'claude', text: event.text });
        break;

      case 'tool': {
        const last = this.lines().at(-1);
        if (last?.from === 'tools') {
          this.lines.update((lines) => [
            ...lines.slice(0, -1),
            { ...last, tools: [...(last.tools ?? []), event.name] },
          ]);
        } else {
          this.push({ from: 'tools', text: '', tools: [event.name] });
        }
        break;
      }

      case 'done':
        this.busy.set(false);
        if (event.error) this.push({ from: 'error', text: engineText(event.error) });
        break;
    }
  }

  private push(line: ChatLine): void {
    this.lines.update((lines) => [...lines, line]);
  }
}

/** Morceau de réponse : texte, **gras** ou `code`. */
export interface Span {
  text: string;
  kind: 'plain' | 'strong' | 'code';
}

/** Le peu de Markdown que Claude écrit dans une réponse courte. */
export function spans(text: string): Span[] {
  return text
    .split(/(\*\*[^*]+\*\*|`[^`]+`)/)
    .filter(Boolean)
    .map((part) => {
      if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
        return { text: part.slice(2, -2), kind: 'strong' };
      }

      if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
        return { text: part.slice(1, -1), kind: 'code' };
      }

      return { text: part, kind: 'plain' };
    });
}

/** « get_frame ×3, set_transform » */
export function toolSummary(tools: string[]): string {
  const counted: [string, number][] = [];
  for (const tool of tools) {
    const last = counted.at(-1);
    if (last?.[0] === tool) last[1]++;
    else counted.push([tool, 1]);
  }

  return counted.map(([tool, n]) => (n > 1 ? `${tool} ×${n}` : tool)).join(', ');
}
