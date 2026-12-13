import { t } from './i18n';
import { SceneLook, SceneOrder } from './models';

type Json = Record<string, unknown>;

export type SceneModelId =
  'title' | 'list' | 'counter' | 'card' | 'phone' | 'relief' | 'coin' | 'action';

export interface SceneField {
  key: string;
  label: string;
  value: string;

  /** Texte sur plusieurs lignes. */
  long?: boolean;
}

/** Où et quand la scène se joue. */
interface Stage {
  /** Image nettement plus haute que large. */
  tall: boolean;

  /** Instant d'un élément, tant de secondes après le début ou après le mot choisi. */
  when: (seconds: number) => unknown;
}

export interface SceneModel {
  id: SceneModelId;
  name: string;
  hint: string;

  /** Ce que déclenche le mot choisi. */
  cue: string;
  fields: SceneField[];
  build: (values: Record<string, string>, stage: Stage) => Json;
}

/** Taille qui fait tenir la ligne la plus longue dans l'image. */
function fit(text: string, largest: number): number {
  const longest = Math.max(1, ...text.split('\n').map((line) => line.length));
  return Math.round(Math.min(largest, 1550 / longest));
}

function lines(text: string, most: number): string[] {
  return text
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '')
    .slice(0, most);
}

/** Texte, ou rien s'il est vide. */
function text(content: string, largest: number, settings: Json): Json[] {
  const trimmed = content.trim();
  return trimmed ? [{ type: 'text', text: trimmed, size: fit(trimmed, largest), ...settings }] : [];
}

/** « 12 500,5 » → 12500.5, avec une décimale. */
export function readNumber(content: string): { value: number; decimals: number } {
  const clean = content.replace(/\s/g, '').replace(',', '.');
  const value = Number(clean);
  if (!Number.isFinite(value)) return { value: 0, decimals: 0 };

  return { value, decimals: Math.min(6, clean.split('.')[1]?.length ?? 0) };
}

/** « Netflix : -15,99 $ » → une ligne de liste. */
function operation(line: string): Json {
  const cut = line.lastIndexOf(':');
  const title = (cut < 0 ? line : line.slice(0, cut)).trim();
  const amount = cut < 0 ? '' : line.slice(cut + 1).trim();
  const row: Json = { type: 'list_row', title, initial: title.charAt(0).toUpperCase() };
  if (!amount) return row;

  const color = /^[-−–]/.test(amount) ? 'bad' : amount.startsWith('+') ? 'good' : 'ink';
  return { ...row, amount, amount_color: color };
}

export const SCENE_MODELS: SceneModel[] = [
  {
    id: 'title',
    name: 'Titre',
    hint: 'Une accroche et son trait',
    cue: 'Apparaît quand la voix dit…',
    fields: [
      { key: 'title', label: 'Titre', value: 'Payer en ligne\nsans se tromper', long: true },
      { key: 'sub', label: 'Sous-titre', value: 'En trois étapes' },
    ],
    build: (v, { when }) => ({
      layout: 'stack',
      gap: 50,
      children: [
        ...text(v['title'], 110, { anim: 'pop', at: when(0) }),
        { type: 'line', width: 380, color: 'accent', anim: 'draw_line', at: when(0.3) },
        ...text(v['sub'], 54, { bold: false, anim: 'fade_in', at: when(0.5) }),
      ],
    }),
  },
  {
    id: 'list',
    name: 'Liste cochée',
    hint: 'Des points qui arrivent un à un',
    cue: 'Les points arrivent quand la voix dit…',
    fields: [
      { key: 'title', label: 'Titre', value: 'Ce que vous gagnez' },
      {
        key: 'items',
        label: 'Points, un par ligne (✗ devant pour une croix)',
        value: 'Sans frais cachés\nSans attente\n✗ Carte refusée',
        long: true,
      },
    ],
    build: (v, { when }) => ({
      layout: 'stack',
      gap: 44,
      children: [
        ...text(v['title'], 72, { anim: 'fade_in' }),
        ...lines(v['items'], 7).map((line, i) => ({
          type: 'chip',
          text: line.replace(/^[✗✘xX]\s+/, ''),
          ok: !/^[✗✘xX]\s+/.test(line),
          size: fit(line, 50),
          anim: { slide_in: { from: 'left', distance: 250 } },
          at: when(0.4 + i * 0.5),
        })),
      ],
    }),
  },
  {
    id: 'counter',
    name: 'Compteur',
    hint: 'Un nombre qui défile',
    cue: 'Démarre quand la voix dit…',
    fields: [
      { key: 'to', label: 'Nombre', value: '2500' },
      { key: 'prefix', label: 'Avant le nombre', value: '' },
      { key: 'suffix', label: 'Après le nombre', value: ' €' },
      { key: 'label', label: 'Texte dessous', value: 'économisés en un an', long: true },
    ],
    build: (v, { when }) => {
      const { value, decimals } = readNumber(v['to']);
      const shown = `${v['prefix']}${v['to']} ${v['suffix']}`;
      return {
        layout: 'stack',
        gap: 40,
        children: [
          {
            type: 'counter',
            from: 0,
            to: value,
            decimals,
            prefix: v['prefix'],
            suffix: v['suffix'],
            size: fit(shown, 210),
            color: 'accent',
            enter: 'pop',
            at: when(0),
          },
          ...text(v['label'], 60, { anim: 'fade_in', at: when(0.4) }),
        ],
      };
    },
  },
  {
    id: 'card',
    name: 'Carte bancaire 3D',
    hint: 'Elle arrive en tournant, puis se retourne',
    cue: 'Se retourne quand la voix dit…',
    fields: [
      { key: 'title', label: 'Titre', value: 'Votre carte\nen quelques secondes', long: true },
      { key: 'last4', label: 'Quatre derniers chiffres', value: '4821' },
      { key: 'currency', label: 'Devise', value: 'EUR' },
      { key: 'label', label: 'Mention sur la carte', value: 'CARTE VIRTUELLE' },
    ],
    build: (v, { tall, when }) => ({
      children: [
        {
          type: 'card',
          size: 'large',
          number_last4: v['last4'],
          currency: v['currency'],
          label: v['label'],
          y: tall ? 0.38 : 0.36,
          anim: [
            { type: 'swing_in', from: -55, duration: 0.7 },
            { type: 'tilt', amount: 7 },
            { type: 'flip', at: when(1.9), duration: 0.9 },
          ],
          transform3d: { back: { type: 'card_back', cvv: true, label: v['label'] } },
        },
        ...text(v['title'], 66, { y: tall ? 0.62 : 0.84, anim: 'fade_in', at: 0.5 }),
      ],
    }),
  },
  {
    id: 'phone',
    name: 'Téléphone 3D',
    hint: 'Un solde et ses opérations',
    cue: 'Les opérations arrivent quand la voix dit…',
    fields: [
      { key: 'screen', label: "Titre de l'écran", value: 'Activité' },
      { key: 'caption', label: 'Nom de la valeur', value: 'Solde' },
      { key: 'balance', label: 'Valeur', value: '42,50 €' },
      {
        key: 'rows',
        label: 'Opérations, une par ligne',
        value: 'Abonnement : -15,99 €\nRecharge : +20,00 €\nCourses : -23,40 €',
        long: true,
      },
    ],
    build: (v, { tall, when }) => ({
      children: [
        {
          type: 'phone',
          y: tall ? 0.45 : 0.5,
          scale: tall ? 1 : 0.84,
          anim: [
            { type: 'swing_in', from: -50, duration: 0.8 },
            { type: 'tilt', amount: 9 },
          ],
          transform3d: { rotate_y: -14, rotate_x: 6 },
          screens: [
            {
              title: v['screen'],
              content: [
                ...(v['balance'].trim()
                  ? [{ type: 'panel', title: v['caption'], value: v['balance'], dark: true }]
                  : []),
                ...lines(v['rows'], 6).map((line, i) => ({
                  ...operation(line),
                  at: when(0.9 + i * 0.5),
                })),
              ],
            },
          ],
        },
      ],
    }),
  },
  {
    id: 'relief',
    name: 'Titre en relief',
    hint: 'Des lettres épaisses qui pivotent',
    cue: 'Apparaît quand la voix dit…',
    fields: [
      { key: 'title', label: 'Titre', value: 'Nouveau', long: true },
      { key: 'sub', label: 'Sous-titre', value: "Disponible aujourd'hui" },
    ],
    build: (v, { tall, when }) => ({
      children: [
        ...(v['title'].trim()
          ? [
              {
                type: 'extrude_text',
                text: v['title'].trim(),
                // La perspective élargit les lettres les plus proches.
                size: Math.round(fit(v['title'], 210) * 0.85),
                color: 'accent',
                y: tall ? 0.4 : 0.42,
                at: when(0),
                anim: [
                  { type: 'swing_in', from: -65, duration: 0.9 },
                  { type: 'tilt', amount: 12 },
                ],
                transform3d: { rotate_x: -8 },
              },
            ]
          : []),
        ...text(v['sub'], 56, {
          bold: false,
          y: tall ? 0.55 : 0.72,
          anim: 'fade_in',
          at: when(0.6),
        }),
      ],
    }),
  },
  {
    id: 'coin',
    name: 'Pièce 3D',
    hint: 'Elle tourne sur elle-même',
    cue: 'Se retourne quand la voix dit…',
    fields: [
      { key: 'sign', label: 'Signe frappé dessus', value: '€' },
      { key: 'title', label: 'Titre', value: 'Gagnez de l’argent', long: true },
    ],
    build: (v, { tall, when }) => ({
      children: [
        {
          type: 'coin',
          text: v['sign'].trim(),
          size: 420,
          y: 0.38,
          anim: [
            { type: 'swing_in', from: -180, duration: 1 },
            { type: 'tilt', amount: 14 },
            { type: 'flip', at: when(1.9), duration: 1 },
          ],
        },
        ...text(v['title'], 76, { y: tall ? 0.6 : 0.84, anim: 'fade_in', at: 0.6 }),
      ],
    }),
  },
  {
    id: 'action',
    name: "Appel à l'action",
    hint: 'Un bouton qui bat, pour la fin',
    cue: 'Le bouton arrive quand la voix dit…',
    fields: [
      { key: 'title', label: 'Titre', value: 'À vous de jouer', long: true },
      { key: 'button', label: 'Bouton', value: "Télécharger l'app" },
      { key: 'sub', label: 'Sous le bouton', value: 'Lien en bio' },
    ],
    build: (v, { when }) => ({
      layout: 'stack',
      gap: 70,
      children: [
        ...text(v['title'], 100, { anim: 'pop' }),
        ...(v['button'].trim()
          ? [
              {
                type: 'button',
                text: v['button'].trim(),
                size: fit(v['button'], 60),
                anim: ['pop', 'pulse'],
                at: when(0.6),
              },
            ]
          : []),
        ...text(v['sub'], 46, { bold: false, anim: 'fade_in', at: when(1) }),
      ],
    }),
  },
];

/** Textes d'un modèle au départ, dans la langue de l'interface. */
export function sceneDefaults(model: SceneModel): Record<string, string> {
  return Object.fromEntries(model.fields.map((f) => [f.key, f.value && t(f.value)]));
}

function channels(color: string): number[] {
  return [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
}

/** Thème tiré des couleurs choisies. Avec un nom, le moteur l'enregistre. */
function theme(look: SceneLook, save: boolean): Json {
  const brand = look.brand.trim();
  const [r, g, b] = channels(look.accent);
  const light = 0.299 * r + 0.587 * g + 0.114 * b > 140;

  return {
    ...(save && look.keep && brand ? { name: brand } : {}),
    ...(brand ? { brand } : {}),
    colors: { accent: look.accent, on_accent: light ? '#14161F' : '#FFFFFF' },
    card: { from: channels(look.card).map((c) => Math.round(c * 0.5)), to: channels(look.card) },
  };
}

/** Scène à demander au moteur. `save` : elle est gardée, pas seulement regardée. */
export function sceneOrder(
  model: SceneModel,
  values: Record<string, string>,
  look: SceneLook,
  at: { start: number; word: string; tall: boolean; save: boolean },
): SceneOrder {
  const word = at.word.trim();
  const when = (seconds: number) =>
    word ? { word, offset: Math.round((seconds - 0.1) * 100) / 100 } : seconds;

  return {
    scene: { ...model.build(values, { tall: at.tall, when }), background: look.background },
    theme: look.theme || theme(look, at.save),
    start: at.start,
    form: { model: model.id, values, word, look },
  };
}
