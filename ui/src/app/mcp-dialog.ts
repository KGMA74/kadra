import { Component, computed, inject, signal } from '@angular/core';

import { EditorStore } from './core/store';
import { Modal } from './modal';

@Component({
  selector: 'k-mcp-dialog',
  imports: [Modal],
  template: `
    <dialog kModal aria-labelledby="mcp-title" (closed)="store.dialog.set(null)">
      <h2 id="mcp-title">Connexion MCP</h2>
      @if (store.mcp(); as mcp) {
        @if (mcp.error) {
          <p class="error">{{ mcp.error }}. Choisissez un autre port.</p>
        } @else {
          <p>
            Claude peut modifier ce montage tant que Kadra est ouvert. Vous pouvez annuler tout
            ce qu'il fait.
          </p>
        }

        <label class="check">
          <input
            #auto
            type="checkbox"
            [checked]="mcp.auto_accept"
            (change)="store.setAutoAccept(auto.checked)"
          />
          <span>
            Accepter sans demander
            <span class="muted">
              Claude importe les fichiers du dossier du projet et exporte sans votre accord.
            </span>
          </span>
        </label>

        <label class="port">
          Port
          <input #port type="number" min="1024" max="65535" [value]="mcp.port" />
          <button class="btn" (click)="store.setMcpPort(port.valueAsNumber)">Appliquer</button>
        </label>

        @if (!mcp.error) {
          @for (snippet of snippets(); track snippet.id) {
            <section>
              <header>
                <h3>{{ snippet.title }}</h3>
                <button class="btn" (click)="copy(snippet.id, snippet.text)">
                  {{ copied() === snippet.id ? 'Copié' : 'Copier' }}
                </button>
              </header>
              <p class="muted">{{ snippet.help }}</p>
              <pre>{{ snippet.text }}</pre>
            </section>
          }
          <p class="muted">
            Le jeton donne accès à ce montage : ne le partagez pas. Un nouveau jeton déconnecte
            Claude jusqu'à ce que vous le recopiiez.
          </p>
        }
      }
      <div class="actions">
        <button class="btn" (click)="store.regenerateMcpToken()">Nouveau jeton</button>
        <button class="btn primary" (click)="store.dialog.set(null)">Fermer</button>
      </div>
    </dialog>
  `,
  styles: `
    dialog {
      width: min(640px, calc(100vw - 48px));
    }
    .port {
      display: flex;
      align-items: center;
      gap: 8px;
      margin: 14px 0;
    }
    .check {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      margin-top: 14px;
    }
    .check .muted {
      display: block;
    }
    .port input {
      width: 100px;
    }
    section {
      margin-bottom: 14px;
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
    }
    h3 {
      font-size: 13px;
    }
    pre {
      max-height: 190px;
      margin: 6px 0 0;
      padding: 10px;
      overflow: auto;
      border-radius: var(--radius);
      background: var(--bg);
      font:
        12px/1.5 'Cascadia Mono',
        Consolas,
        monospace;
      user-select: text;
    }
    .error {
      color: var(--danger);
    }
  `,
})
export class McpDialog {
  protected readonly store = inject(EditorStore);
  protected readonly copied = signal<string | null>(null);

  protected readonly snippets = computed(() => {
    const mcp = this.store.mcp();
    if (!mcp) return [];
    // Claude Desktop ne parle pas HTTP avec jeton depuis son fichier de configuration :
    // mcp-remote fait le pont. Le jeton passe par `env`, un argument avec espace étant
    // mal transmis sous Windows.
    const desktop = {
      mcpServers: {
        kadra: {
          command: 'npx',
          args: ['-y', 'mcp-remote', mcp.url, '--header', 'Authorization:${KADRA_AUTH}'],
          env: { KADRA_AUTH: `Bearer ${mcp.token}` },
        },
      },
    };
    return [
      {
        id: 'desktop',
        title: 'Claude Desktop',
        help: 'Paramètres › Développeur › Modifier la configuration, puis redémarrez Claude.',
        text: JSON.stringify(desktop, null, 2),
      },
      {
        id: 'code',
        title: 'Claude Code',
        help: 'À lancer dans un terminal.',
        text: `claude mcp add --transport http kadra ${mcp.url} --header "Authorization: Bearer ${mcp.token}"`,
      },
    ];
  });

  protected async copy(id: string, text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      this.copied.set(id);
      setTimeout(() => this.copied.set(null), 2000);
    } catch {
      this.store.toast('Copie impossible : sélectionnez le texte à la main.', true);
    }
  }
}
