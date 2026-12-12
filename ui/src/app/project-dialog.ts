import { Component, inject, signal } from '@angular/core';

import { Icon } from './core/icon';
import { T } from './core/i18n';
import { Modal } from './modal';
import { TemplateInfo } from './core/models';
import { EditorStore } from './core/store';

/** Ouvrir un projet, en créer un à partir d'un modèle, ou enregistrer celui-ci comme modèle. */
@Component({
  selector: 'k-project-dialog',
  imports: [T, Modal, Icon],
  templateUrl: './project-dialog.html',
  styleUrl: './project-dialog.css',
})
export class ProjectDialog {
  protected readonly store = inject(EditorStore);
  protected readonly busy = signal(false);

  constructor() {
    void this.store.refreshTemplates();
  }

  protected async open(): Promise<void> {
    this.close();
    await this.store.openProject();
  }

  protected async create(template: TemplateInfo): Promise<void> {
    this.busy.set(true);
    const created = await this.store.createFromTemplate(template);
    this.busy.set(false);

    if (created) this.close();
  }

  protected async save(name: string): Promise<void> {
    this.busy.set(true);
    await this.store.saveTemplate(name);
    this.busy.set(false);
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}
