import { Component, computed, inject, signal } from '@angular/core';

import { EditorStore } from './core/store';
import { Modal } from './modal';
import { engineText, t, T } from './core/i18n';

@Component({
  selector: 'k-mcp-dialog',
  imports: [T, Modal],
  templateUrl: './mcp-dialog.html',
  styleUrl: './mcp-dialog.css',
})
export class McpDialog {
  protected readonly store = inject(EditorStore);
  protected readonly engineText = engineText;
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
      this.store.toast(t('Copie impossible : sélectionnez le texte à la main.'), true);
    }
  }
}
