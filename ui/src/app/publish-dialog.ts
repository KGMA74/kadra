import { Component, computed, inject, signal } from '@angular/core';

import { decimal, t, T } from './core/i18n';
import { Publish } from './core/models';
import { EditorStore } from './core/store';
import { Modal } from './modal';

const NO_PUBLISH: Publish = { title: '', description: '', hashtags: [], link: '' };
/** Longueur maximale d'une légende TikTok. */
const TIKTOK_MAX = 2200;

interface Check {
  ok: boolean;
  text: string;
}

/** Publication assistée : textes prêts à coller, vérifications, pages d'envoi. */
@Component({
  selector: 'k-publish-dialog',
  imports: [T, Modal],
  templateUrl: './publish-dialog.html',
  styleUrl: './publish-dialog.css',
})
export class PublishDialog {
  protected readonly store = inject(EditorStore);
  protected readonly copied = signal<string | null>(null);

  protected readonly publish = computed(() => this.store.project()?.publish ?? NO_PUBLISH);
  protected readonly tags = computed(() =>
    this.publish()
      .hashtags.map((h) => `#${h}`)
      .join(' '),
  );

  /** Dernière vidéo exportée. */
  protected readonly exported = computed(() =>
    this.store
      .jobs()
      .filter((j) => j.kind === 'export' && j.status === 'done')
      .at(-1),
  );

  /** YouTube range la vidéo dans les Shorts avec #Shorts. */
  protected readonly youtubeText = computed(() => {
    const { description, hashtags, link } = this.publish();
    const tags = hashtags.some((h) => h.toLowerCase() === 'shorts')
      ? hashtags
      : [...hashtags, 'Shorts'];

    return join(description, link, tags.map((h) => `#${h}`).join(' '));
  });

  protected readonly tiktokText = computed(() => {
    const { title, description } = this.publish();
    return join(title, description, this.tags());
  });

  protected readonly checks = computed<Check[]>(() => {
    const project = this.store.project();
    const duration = this.store.duration();
    const checks: Check[] = [];

    if (project) {
      const vertical = project.width * 16 === project.height * 9;
      checks.push(
        vertical
          ? { ok: true, text: t('Format vertical 9:16') }
          : { ok: false, text: t('Pas en 9:16 : YouTube n’en fera pas un Short.') },
      );
    }

    const seconds = decimal(duration, 0);
    if (duration <= 60) {
      checks.push({ ok: true, text: t('{s} s : idéal pour les Shorts et TikTok', { s: seconds }) });
    } else if (duration <= 180) {
      checks.push({
        ok: false,
        text: t('{s} s : accepté en Short, mais plus court retient mieux', { s: seconds }),
      });
    } else {
      checks.push({
        ok: false,
        text: t('Plus de 3 minutes : YouTube en fera une vidéo classique'),
      });
    }

    if (!this.publish().title) {
      checks.push({
        ok: false,
        text: t('Pas encore de titre : écrivez-le, ou demandez-le à Claude.'),
      });
    }

    if (this.tiktokText().length > TIKTOK_MAX) {
      checks.push({ ok: false, text: t('La légende TikTok dépasse 2200 caractères') });
    }

    const exported = this.exported();
    checks.push(
      exported
        ? { ok: true, text: t('Vidéo exportée : {name}', { name: exported.label }) }
        : { ok: false, text: t('Exportez d’abord la vidéo.') },
    );

    return checks;
  });

  protected save(patch: Partial<Publish>): void {
    const current = this.publish();
    const same =
      (patch.title === undefined || patch.title.trim() === current.title) &&
      (patch.description === undefined || patch.description.trim() === current.description) &&
      (patch.link === undefined || patch.link.trim() === current.link) &&
      (patch.hashtags === undefined ||
        patch.hashtags.filter(Boolean).join(' ') === this.tags().replaceAll('#', ''));

    if (!same) void this.store.edit({ type: 'set_publish', ...patch });
  }

  protected async copy(id: string, text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      this.copied.set(id);
      setTimeout(() => this.copied.set(null), 2000);
    } catch {
      this.store.toast(t('Copie impossible : sélectionnez le texte à la main.'), true);
    }
  }

  protected close(): void {
    this.store.dialog.set(null);
  }
}

function join(...parts: string[]): string {
  return parts.filter(Boolean).join('\n\n');
}
