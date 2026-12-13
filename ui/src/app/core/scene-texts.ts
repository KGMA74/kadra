/** Textes d'une scène composée par Claude, pour les corriger sans toucher au reste. */

type Json = Record<string, unknown>;
type Path = (string | number)[];

export interface SceneText {
  /** Chemin du texte dans la description, tel quel. */
  id: string;
  path: Path;
  value: string;
}

/** Réglages que l'on lit à l'image. Les autres textes sont des couleurs, des mots à attendre… */
const SHOWN = new Set([
  'text',
  'subtext',
  'title',
  'subtitle',
  'label',
  'name',
  'value',
  'amount',
  'initial',
  'letter',
  'number',
  'prefix',
  'suffix',
  'brand',
  'number_last4',
  'expiry',
  'currency',
  'then',
]);

/** Mouvements et instants : rien à y lire. */
const SKIPPED = new Set(['anim', 'animate', 'at', 'until', 'theme', 'background', 'shake']);

export function sceneTexts(scene: Json): SceneText[] {
  const found: SceneText[] = [];

  const walk = (value: unknown, path: Path): void => {
    if (Array.isArray(value)) {
      value.forEach((item, i) => walk(item, [...path, i]));
      return;
    }
    if (value === null || typeof value !== 'object') return;

    for (const [key, field] of Object.entries(value)) {
      const here = [...path, key];
      if (typeof field === 'string' && SHOWN.has(key)) {
        if (field.trim()) found.push({ id: here.join('/'), path: here, value: field });
      } else if (!SKIPPED.has(key)) {
        walk(field, here);
      }
    }
  };

  walk(scene, []);
  return found;
}

/** La même scène avec d'autres textes, donnés par leur identifiant. */
export function withTexts(scene: Json, written: Record<string, string>): Json {
  const copy = structuredClone(scene);

  for (const { id, path } of sceneTexts(scene)) {
    if (!(id in written)) continue;

    const holder = path
      .slice(0, -1)
      .reduce<unknown>((at, key) => (at as Record<string | number, unknown>)[key], copy);
    (holder as Json)[path[path.length - 1]] = written[id];
  }

  return copy;
}
