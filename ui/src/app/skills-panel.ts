import { Component, effect, inject, signal, untracked } from '@angular/core';

import { T, t } from './core/i18n';
import { Bench, SkillProposal } from './core/models';
import { EditorStore } from './core/store';

/**
 * Règles de goût que Claude propose de changer. L'utilisateur mesure chaque proposition sur
 * son banc d'essai, puis l'accepte ou la refuse en disant pourquoi.
 */
@Component({
  selector: 'k-skills-panel',
  imports: [T],
  templateUrl: './skills-panel.html',
  styleUrl: './skills-panel.css',
})
export class SkillsPanel {
  protected readonly store = inject(EditorStore);

  protected readonly proposals = signal<SkillProposal[]>([]);
  /** Mesures du banc d'essai, par proposition. */
  protected readonly benches = signal<Record<number, Bench>>({});
  protected readonly measuring = signal<number | null>(null);
  /** Proposition dont on écrit la raison du refus. */
  protected readonly refusing = signal<number | null>(null);
  protected readonly reason = signal('');

  constructor() {
    // Une proposition de Claude arrive par le journal MCP : on relit la liste.
    effect(() => {
      const last = this.store.journal().at(-1);
      if (last?.tool === 'propose_skill_change' || last === undefined) {
        untracked(() => void this.load());
      }
    });
  }

  protected async load(): Promise<void> {
    const list = await this.store.skillProposals();
    if (list) this.proposals.set([...list].sort(byStatus));
  }

  protected async measure(id: number): Promise<void> {
    this.measuring.set(id);
    const bench = await this.store.measureSkillProposal(id);
    this.measuring.set(null);
    if (bench) this.benches.update((all) => ({ ...all, [id]: bench }));
  }

  protected async accept(proposal: SkillProposal): Promise<void> {
    const bench = this.benches()[proposal.id];
    if (!bench) return;

    const done = await this.store.acceptSkillProposal(proposal.id, summary(bench));
    if (done) await this.load();
  }

  protected async refuse(proposal: SkillProposal): Promise<void> {
    const reason = this.reason().trim();
    if (!reason) return;

    const done = await this.store.refuseSkillProposal(proposal.id, reason);
    this.refusing.set(null);
    this.reason.set('');
    if (done) await this.load();
  }

  protected async exportSkills(): Promise<void> {
    const file = await this.store.exportSkills();
    if (file) await this.load();
  }

  protected label(status: SkillProposal['status']): string {
    const labels = {
      pending: 'En attente',
      accepted: 'Acceptée',
      refused: 'Refusée',
      exported: 'Exportée',
    };

    return t(labels[status]);
  }

  /** Libellés des contrôles du banc d’essai dans la langue de l’interface. */
  protected controls(names: string[]): string {
    const labels: Record<string, string> = {
      timeline: t('Chronologie'),
      pace: t('Rythme'),
      audio_edges: t('Coupes audio'),
      finish: t('Finition'),
      scene_rules: t('Règles de scène'),
      mix: t('Mixage'),
      loudness: t('Niveau sonore'),
      rendered_backdrops: t('Fonds rendus'),
      sampled_backdrops: t('Fonds échantillonnés'),
    };
    return names.map((name) => labels[name] ?? name).join(', ');
  }

  /** Note d'un projet après le changement, à côté de celle d'avant. */
  protected after(bench: Bench, name: string): number | undefined {
    return bench.after.find((s) => s.name === name)?.score;
  }
}

/** En attente d'abord, puis les plus récentes. */
function byStatus(a: SkillProposal, b: SkillProposal): number {
  const waiting = Number(b.status === 'pending') - Number(a.status === 'pending');
  return waiting || b.id - a.id;
}

/** Notes du banc d'essai, gardées avec la décision : « démo 84 → 88, tuto 92 → 92 ». */
function summary(bench: Bench): string {
  if (bench.before.length === 0) return 'no bench project';

  return bench.before
    .map((before) => {
      const after = bench.after.find((s) => s.name === before.name);
      return `${before.name} ${before.score} → ${after?.score ?? '?'}`;
    })
    .join(', ');
}
