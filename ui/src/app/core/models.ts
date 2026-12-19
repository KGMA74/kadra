/** Miroir des types de `kadra-core`. Tous les temps sont en secondes. */

export type TrackKind = 'video' | 'audio' | 'text';
export type TrackRole = 'main' | 'voice' | 'music' | 'captions';

export type Animation = 'none' | 'pop' | 'slide' | 'highlight' | 'word' | 'reveal';

export type StylePreset =
  | 'classic'
  | 'karaoke'
  | 'one_word'
  | 'bold'
  | 'boxed'
  | 'subtle'
  | 'headline'
  | 'comic'
  | 'marker'
  | 'typewriter';

/** Polices proposées : celles de `fonts.rs`. */
export const FONTS = [
  'Arial',
  'Poppins',
  'Montserrat',
  'Inter',
  'Archivo Black',
  'Bebas Neue',
  'Russo One',
  'Titan One',
  'Lilita One',
  'Luckiest Guy',
  'Abril Fatface',
  'Permanent Marker',
  'Caveat Brush',
  'Special Elite',
];

export type TransitionKind =
  | 'crossfade'
  | 'slide_left'
  | 'slide_right'
  | 'slide_up'
  | 'slide_down'
  | 'flash'
  | 'black'
  | 'zoom'
  | 'wipe_left'
  | 'wipe_right'
  | 'wipe_up'
  | 'wipe_down'
  | 'circle';

export interface Transition {
  kind: TransitionKind;
  duration: number;
}

export interface TextStyle {
  content: string;
  size: number;
  color: string;
  background: string | null;
  outline: number;
  outline_color: string;
  x: number;
  y: number;
  animation: Animation;
  /** Couleur du mot prononcé et des mots entre astérisques. */
  highlight_color: string;
  font: string;

  /** Décalage de l'ombre, en pixels. */
  shadow: number;

  /** Début de chaque mot ; ignoré s'il n'y en a pas autant que de mots. */
  word_times: number[];
}

export type Fit = 'cover' | 'contain' | 'blur' | 'overlay';

/** Place et taille de l'image, par rapport à sa position normale. */
export interface Transform {
  x: number;
  y: number;
  scale: number;
  rotation: number;
  opacity: number;
}

export type Property = keyof Transform | 'volume';
/** Façon d'aller d'une image clé à la suivante. */
export type Easing =
  'linear' | 'ease' | 'hold' | 'expo_out' | { cubic_bezier: [number, number, number, number] };

export interface Keyframe {
  property: Property;

  /** Depuis le début du clip. */
  time: number;
  value: number;
  easing: Easing;
}

export interface Effects {
  brightness: number;
  contrast: number;
  saturation: number;
  warmth: number;
  blur: number;
}

export interface Framing {
  fit: Fit;
  zoom: number;
  zoom_end: number;
  x: number;
  y: number;
}

export interface Clip {
  id: string;
  media_id: string | null;
  start: number;
  in_point: number;
  out_point: number;
  volume_db: number;
  fade_in: number;
  fade_out: number;
  speed: number;
  framing: Framing;
  transform: Transform;
  keyframes: Keyframe[];
  effects: Effects;
  transition: Transition | null;
  text: TextStyle | null;
}

export interface Track {
  id: string;
  kind: TrackKind;
  role: TrackRole;
  name: string;
  muted: boolean;
  locked: boolean;

  /** Piste vidéo : images masquées, le son reste. */
  hidden?: boolean;

  /** Piste musique : baisse sous la voix, en dB. Absent : automatique. */
  duck_db?: number;
  clips: Clip[];
}

export interface MediaItem {
  id: string;
  path: string;
  duration: number;
  width: number;
  height: number;
  fps: number;
  has_audio: boolean;

  /** Image fixe : `duration` n'est qu'une proposition. */
  still: boolean;

  /** Vidéo en partie transparente. */
  transparent?: boolean;

  /** Description de la scène que cette vidéo dessine. */
  scene?: SceneRecipe;
  proxy_path: string | null;
  thumbnail_path: string | null;
}

export type SoundEffect = 'whoosh' | 'pop' | 'ding' | 'boom' | 'rise' | 'click' | 'glitch' | 'coin';

export type MusicStyle =
  'chill' | 'upbeat' | 'tech' | 'ambient' | 'afrobeat' | 'amapiano' | 'coupe_decale';

/** Son fabriqué par Kadra. */
export type Sound =
  | { type: 'effect'; effect: SoundEffect }
  | { type: 'music'; style: MusicStyle; duration: number; seed: number };

/** Scène décrite au moteur, son thème (nom ou description) et sa place. */
export interface SceneOrder {
  scene: Record<string, unknown>;
  theme: string | Record<string, unknown> | null;
  start: number | null;

  /** Champs remplis dans la fenêtre, pour la rouvrir telle quelle. */
  form?: SceneForm;
}

/** Scène gardée avec son média, de quoi la redessiner. */
export interface SceneRecipe {
  name: string;
  scene: Record<string, unknown>;
  theme?: string | Record<string, unknown>;
  form?: SceneForm;
}

/** Ce qui change dans une scène posée ; un champ absent reste. */
export type SceneChange = Partial<Pick<SceneOrder, 'scene' | 'theme' | 'form'>>;

export interface SceneForm {
  model: string;
  values: Record<string, string>;
  word: string;
  look: SceneLook;
}

/** Couleurs choisies dans la fenêtre, ou thème enregistré. */
export interface SceneLook {
  theme: string;
  brand: string;
  accent: string;
  card: string;
  keep: boolean;
  background: 'transparent' | 'theme';
}

export interface SceneMade {
  media: MediaItem;
  clip_id?: string;
}

/** Short tiré d'une vidéo longue : un projet dans `shorts/`. */
export interface ShortProject {
  name: string;
  folder: string;
  duration: number;
}

/** Modèle de projet : livré avec Kadra, ou enregistré par l'utilisateur. */
export interface TemplateInfo {
  id: string;
  name: string;
  description: string;
  built_in: boolean;
  width: number;
  height: number;
  texts: number;
}

export interface Shorts {
  shorts: ShortProject[];

  /** Nom du projet d'origine, si celui-ci est un short. */
  parent: string | null;
}

export interface Project {
  id: string;
  name: string;
  fps: number;
  width: number;
  height: number;
  tracks: Track[];
  media: MediaItem[];

  /** Texte à lire au prompteur. */
  script: string;
  publish: Publish;

  /** Repères de la timeline, par ordre de temps. */
  markers: Marker[];

  /** Finition appliquée au rendu ; absente : le montage tel quel. */
  finish?: Finish | null;
}

/** Push-in, punch-in, grain, vignettage et whooshs, posés par `set_project`. */
export interface Finish {
  push_in: boolean;
  punch_words: string[];
  grain: number;
  vignette: number;
  whoosh: boolean;
}

/** Réglages de la finition d'un nouveau projet. */
export const DEFAULT_FINISH: Finish = {
  push_in: true,
  punch_words: [],
  grain: 0.03,
  vignette: 0.15,
  whoosh: true,
};

/** Début d'une scène. */
export interface Marker {
  id: string;
  time: number;
  name: string;
}

/** Version de Kadra plus récente que celle-ci. */
export interface UpdateInfo {
  version: string;
  notes: string | null;
}

/** Ce qu'on colle sur YouTube et TikTok. Hashtags sans `#`. */
export interface Publish {
  title: string;
  description: string;
  hashtags: string[];
  link: string;
}

export interface ProjectState {
  revision: number;
  dir: string;
  project: Project;
  duration: number;
  dirty: boolean;
  undo_label: string | null;
  redo_label: string | null;
  mcp_edits: number;
}

export interface Word {
  start: number;
  end: number;
  text: string;
}

/** Place d'un mot dans la transcription de son média. */
export interface WordSource {
  media_id: string;
  index: number;
}

/** Ce qu'on sait déjà de la voix, pour aider la transcription. */
export interface Hints {
  /** Absente : détectée. */
  language: string | null;

  /** Noms propres et marques. */
  vocabulary: string[];

  /** Texte lu : il remplace ce qui a été entendu. */
  script: string | null;
}

/** Mots à réécrire, à partir de celui désigné. */
export interface Rewording extends WordSource {
  count: number;
  text: string;

  /** Corriger aussi la même expression ailleurs. */
  everywhere: boolean;
}

/** Niveaux du montage, en dB. Une liste absente est muette. */
export interface MixReport {
  /** Secondes entre deux valeurs. */
  step: number;
  voice_db?: number[];
  music_db?: number[];
  effects_db?: number[];

  /** Absent si personne ne parle. */
  while_speaking?: { voice_db: number; music_db: number; margin_db: number };

  /** Passages où la musique gêne la voix. */
  masked: { start: number; end: number; margin_db: number }[];
}

/** Problème relevé par la vérification du montage. Le message est en anglais, pour Claude. */
export interface ReviewIssue {
  code: ReviewCode;
  at?: [number, number];
  target?: string;
  message: string;
}

export type ReviewCode =
  | 'too_many_entrances'
  | 'too_many_emphasis'
  | 'too_many_fonts'
  | 'too_many_accents'
  | 'text_too_small'
  | 'outside_safe_zone'
  | 'low_contrast'
  | 'text_overlap'
  | 'static_shot'
  | 'slow_hook'
  | 'dead_time'
  | 'loudness_off'
  | 'voice_masked'
  | 'abrupt_cut'
  | 'whoosh_off';

/** Rapport de `review_edit` : 100 sans rien à redire. */
export interface ReviewReport {
  score: number;
  errors: ReviewIssue[];
  warnings: ReviewIssue[];
}

/** Changement d'un skill proposé par Claude. Les règles sont en anglais, comme les skills. */
export interface SkillProposal {
  id: number;
  date: string;
  skill: string;
  /** Vide : une règle ajoutée. */
  rule: string;
  /** Vide : la règle est retirée. */
  change: string;
  reason: string;
  evidence: string;
  limit?: string;
  status: 'pending' | 'accepted' | 'refused' | 'exported';
  decision: string;
}

/** Note d'un projet du banc d'essai. */
export interface BenchScore {
  checked: string[];
  unverified: string[];
  name: string;
  score: number;
  errors: number;
  warnings: number;
}

export interface Bench {
  before: BenchScore[];
  after: BenchScore[];
  /** La proposition change un seuil de la vérification. */
  changes_limits: boolean;
}

/** Style de sous-titres gardé d'un projet à l'autre. */
export interface SavedStyle {
  name: string;
  style: TextStyle;
}

/** Ce qui est dit dans le montage, en temps de la timeline. */
export interface Speech {
  words: Word[];

  /** D'où vient chaque mot, dans le même ordre. */
  sources: WordSource[];
  findings: { kind: 'filler' | 'repeat' | 'pause'; start: number; end: number; text: string }[];
  complete: boolean;

  /** Nombre de médias où l'on parle. */
  media: number;
}

export interface Startup {
  state: ProjectState;
  error: string | null;
}

/** Images d'une vidéo, rangées en grille dans un seul fichier. */
export interface Filmstrip {
  path: string;
  /** Écart entre deux images. */
  step: number;
  count: number;
  columns: number;
  width: number;
  height: number;
}

export interface Job {
  id: string;
  kind: 'import' | 'proxy' | 'preview' | 'export' | 'transcribe' | 'clean';
  label: string;
  status: 'running' | 'done' | 'failed' | 'cancelled';
  progress: number;
  output: string | null;
  error: string | null;
}

export interface JournalEntry {
  id: string;
  time: number;
  tool: string;
  summary: string;
  ok: boolean;
  edit: boolean;
  /** Clips créés ou modifiés par l'appel. */
  clips?: string[];
}

export interface ConfirmRequest {
  id: string;
  title: string;
  detail: string;

  /** « Toujours accepter » est possible. */
  can_always_accept: boolean;
}

export interface McpInfo {
  port: number;
  url: string;
  token: string;
  error: string | null;

  /** Imports et exports de Claude acceptés sans confirmation. */
  auto_accept: boolean;
}

export type Preset = 'shorts_9x16' | 'youtube_16x9' | 'project' | 'tiktok' | 'reels';

export interface ExportOptions {
  preset: Preset;

  /** Encoder avec la carte graphique. */
  hardware: boolean;

  /** Amener le son au volume attendu par YouTube et TikTok. */
  normalize: boolean;

  /** Débit de l'image, en Mbit/s. Absent : celui du préréglage. */
  bitrate_mbps?: number;
}

export type TextPatch = Partial<Omit<TextStyle, 'background' | 'word_times'>> & {
  background?: string;
  preset?: StylePreset;
};

export type EditIntent =
  | {
      type: 'add_clip';
      media_id: string;
      track_id?: string;
      start?: number;
      in_point?: number;
      out_point?: number;
    }
  | { type: 'insert_clip'; clip: Clip; track_id: string; start: number }
  | { type: 'remove_clip'; clip_id: string; ripple?: boolean }
  | { type: 'remove_media'; media_id: string; remove_clips?: boolean }
  | { type: 'replace_media'; clip_id: string; media_id: string; in_point?: number }
  | {
      type: 'replace_range';
      start: number;
      end: number;
      media_id: string;
      /** Que faire d'un média plus court ou plus long que le passage. */
      fit?: RangeFit;
    }
  | { type: 'move_clip'; clip_id: string; track_id?: string; start: number }
  | { type: 'trim_clip'; clip_id: string; start?: number; in_point?: number; out_point?: number }
  | { type: 'split_clip'; clip_id: string; at: number }
  | ({ type: 'add_text'; track_id?: string; start: number; duration: number } & TextPatch)
  | ({ type: 'update_text'; clip_id: string } & TextPatch)
  | { type: 'set_audio'; clip_id: string; volume_db?: number; fade_in?: number; fade_out?: number }
  | ({ type: 'set_framing'; clip_id: string } & Partial<Framing>)
  | ({ type: 'set_transform'; clip_id: string } & Partial<Transform>)
  | {
      type: 'set_keyframes';
      clip_id: string;
      property: Property;
      keyframes: { time: number; value: number; easing: Easing }[];
    }
  | ({ type: 'set_effects'; clip_id: string } & Partial<Effects>)
  | { type: 'set_transition'; clip_id: string; kind?: TransitionKind; duration?: number }
  | { type: 'set_speed'; clip_id: string; speed: number; ripple?: boolean }
  | {
      type: 'set_track';
      track_id: string;
      muted?: boolean;
      locked?: boolean;
      hidden?: boolean;
      name?: string;
      role?: TrackRole;
      duck_db?: number;
    }
  | { type: 'add_track'; kind: TrackKind; role?: TrackRole; name?: string; index?: number }
  | { type: 'remove_track'; track_id: string }
  | { type: 'move_track'; track_id: string; index: number }
  | { type: 'set_project'; name?: string; fps?: number; width?: number; height?: number }
  | { type: 'set_script'; script: string }
  | {
      type: 'set_publish';
      title?: string;
      description?: string;
      hashtags?: string[];
      link?: string;
    }
  | { type: 'add_marker'; time: number; name?: string }
  | { type: 'update_marker'; marker_id: string; time?: number; name?: string }
  | { type: 'remove_marker'; marker_id: string }
  | { type: 'cut_ranges'; ranges: { start: number; end: number }[] };

/** Changer sa vitesse, n'en garder que le début, ou décaler la suite du montage. */
export type RangeFit = 'stretch' | 'trim' | 'ripple';

export interface EditOutcome {
  label: string;
  clip_id: string | null;
  /** Piste créée. */
  track_id?: string;
  revision: number;
}

export interface BatchOutcome {
  label: string;

  /** Clip créé ou modifié par chaque action. */
  clip_ids: (string | null)[];
  /** Pistes créées. */
  track_ids?: string[];
  revision: number;
}

export function clipDuration(clip: Clip): number {
  return (clip.out_point - clip.in_point) / clip.speed;
}

/** Instant de la source joué à cet instant de la timeline. */
export function sourceAt(clip: Clip, time: number): number {
  return clip.in_point + (time - clip.start) * clip.speed;
}

/** Zoom du cadrage à cet instant de la timeline. */
export function zoomAt(clip: Clip, time: number): number {
  const { zoom, zoom_end } = clip.framing;
  const progress = (time - clip.start) / clipDuration(clip);

  return zoom + (zoom_end - zoom) * Math.max(0, Math.min(progress, 1));
}

export function clipEnd(clip: Clip): number {
  return clip.start + clipDuration(clip);
}

export function hasVideo(media: MediaItem): boolean {
  return media.width > 0 && media.height > 0;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Une piste accepte-t-elle ce média ? */
export function accepts(track: Track, media: MediaItem): boolean {
  if (track.locked) return false;
  if (track.kind === 'video') return hasVideo(media);

  return track.kind === 'audio' && media.has_audio;
}

/** Passage entre astérisques, à colorer. */
export const MARKED = /\*([^\s*](?:[^*]*[^\s*])?)\*/g;

export function clipName(clip: Clip, media: MediaItem | undefined): string {
  if (clip.text) return clip.text.content.replace(/\n/g, ' ').replace(MARKED, '$1');

  return media ? fileName(media.path) : 'Clip';
}

/** `75.5` à 30 images par seconde → `01:15:15`. */
export function timecode(seconds: number, fps: number): string {
  const frames = Math.max(0, Math.floor(seconds * fps + 1e-6));
  const whole = Math.floor(frames / fps);
  const parts = [Math.floor(whole / 60), whole % 60, Math.floor(frames - whole * fps)];

  return parts.map((part) => String(part).padStart(2, '0')).join(':');
}

/** `75.34` → `1:15.3`. */
export function formatTime(seconds: number): string {
  const tenths = Math.max(0, Math.round(seconds * 10));
  const minutes = Math.floor(tenths / 600);
  const rest = ((tenths % 600) / 10).toFixed(1).padStart(4, '0');

  return `${minutes}:${rest}`;
}
