import {
  Component,
  computed,
  DestroyRef,
  effect,
  ElementRef,
  inject,
  signal,
  untracked,
  viewChild,
} from '@angular/core';

import { ClipArt } from './core/clip-art';
import { Icon, IconName } from './core/icon';
import {
  accepts,
  Clip,
  clipDuration,
  clipEnd,
  clipName,
  formatTime,
  Marker,
  MediaItem,
  sourceAt,
  Track,
} from './core/models';
import { Playback } from './core/playback';
import { EditorStore, MenuItem } from './core/store';
import {
  clamp,
  clipToSplit,
  ellipsis,
  groupShift,
  nearestFree,
  rulerStep,
  sceneAt,
  snap,
  snapMove,
  snapTargets,
  trimBounds,
} from './core/timeline-math';
import { engineText, t, T } from './core/i18n';

const RULER = 24;
const LABEL = 15;
const HANDLE = 8;

/** Largeur saisissable d'un repère, à droite de son trait. */
const FLAG = 14;
const SNAP_PX = 8;
const MIN_ZOOM = 4;
const MAX_ZOOM = 400;

/** Crêtes par seconde d'une forme d'onde. */
const PEAK_RATE = 50;

const FONT = '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';

/** Couleur de Claude, et durée de la mise en évidence de ses modifications, en ms. */
const CLAUDE = '#d97757';
const GLOW_MS = 2200;

/** Aspect des clips : une couleur par nature de contenu. */
interface Look {
  height: number;
  fill: string;
  wave: string;
}

const LOOKS = {
  video: { height: 84, fill: '#2f4869', wave: '' },
  voice: { height: 62, fill: '#1f4d42', wave: '#62bd9d' },
  music: { height: 50, fill: '#364524', wave: '#93b05a' },
  text: { height: 32, fill: '#4f4170', wave: '' },
  captions: { height: 32, fill: '#613f5d', wave: '' },
} satisfies Record<string, Look>;

function lookOf(track: Track): Look {
  if (track.kind === 'video') return LOOKS.video;
  if (track.kind === 'audio') return track.role === 'music' ? LOOKS.music : LOOKS.voice;

  return track.role === 'captions' ? LOOKS.captions : LOOKS.text;
}

interface Row {
  track: Track;
  look: Look;
  top: number;
  height: number;
}

interface Target {
  trackId: string;
  start: number;
}

type Drag =
  | { kind: 'scrub' }
  | { kind: 'marker'; marker: Marker; time: number }
  | { kind: 'move'; clip: Clip; grab: number; x: number; target: Target | null }
  | { kind: 'group'; clip: Clip; grab: number; x: number; shift: number; moved: boolean }
  | { kind: 'marquee'; time: number; from: number; x: number; y: number; kept: readonly string[] }
  | { kind: 'trim'; clip: Clip; edge: 'start' | 'end'; start: number; end: number }
  | { kind: 'drop'; media: MediaItem; target: Target | null };

interface Hit {
  track: Track;
  clip: Clip;
  edge: 'start' | 'end' | null;
}

/** Rectangle d'un clip à l'écran. */
interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

@Component({
  selector: 'k-timeline',
  imports: [T, Icon],
  templateUrl: './timeline.html',
  styleUrl: './timeline.css',
})
export class Timeline {
  protected readonly store = inject(EditorStore);
  protected readonly engineText = engineText;
  private readonly playback = inject(Playback);
  private readonly art = inject(ClipArt);

  private readonly viewport = viewChild.required<ElementRef<HTMLElement>>('viewport');
  private readonly body = viewChild.required<ElementRef<HTMLElement>>('body');
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');

  /** Pixels par seconde. */
  private readonly zoom = signal(40);

  /** Décalage horizontal en pixels. */
  private readonly scroll = signal(0);

  private readonly width = signal(0);

  /** Les pistes s'agrandissent avec la fenêtre. */
  private readonly scale = signal(1);

  protected readonly magnet = signal(true);
  protected readonly drag = signal<Drag | null>(null);
  protected readonly cursor = signal('default');

  protected readonly rows = computed<Row[]>(() => {
    let top = RULER;

    return this.store.tracks().map((track) => {
      const look = lookOf(track);
      const row = { track, look, top, height: Math.round(look.height * this.scale()) };
      top += row.height;

      return row;
    });
  });

  private readonly height = computed(() => {
    const last = this.rows().at(-1);
    return last ? last.top + last.height : RULER;
  });

  protected readonly playheadX = computed(() => Math.round(this.xOf(this.playback.playhead())));

  /** Le curseur de zoom est logarithmique. */
  protected readonly zoomRange = { min: Math.log(MIN_ZOOM), max: Math.log(MAX_ZOOM) };
  protected readonly zoomLevel = computed(() => Math.log(this.zoom()));

  /** Barre de défilement, en pourcentage de la largeur visible. */
  protected readonly thumb = computed(() => {
    const extent = this.extent();
    const visible = extent > this.width() || this.scroll() > 0;

    return {
      left: (this.scroll() / extent) * 100,
      width: visible ? (this.width() / extent) * 100 : 0,
    };
  });

  protected thumbGrab: { x: number; scroll: number } | null = null;

  protected readonly splittable = computed(() =>
    clipToSplit(
      this.store.tracks(),
      this.store.selection()?.clip.id ?? null,
      this.playback.playhead(),
    ),
  );

  protected readonly removable = computed(() =>
    this.store.selections().some(({ track }) => !track.locked),
  );

  /** Piste en train d'être renommée. */
  protected readonly renaming = signal<string | null>(null);

  /** Repère en train d'être renommé, et sa position à l'écran. */
  private readonly markerId = signal<string | null>(null);
  protected readonly renamedMarker = computed(() => {
    const marker = this.store.markers().find((m) => m.id === this.markerId());
    return marker && { ...marker, x: clamp(this.xOf(marker.time), 0, this.width() - 130) };
  });

  protected readonly captionsLabel = computed(() => {
    if (this.store.busy() !== 'captions') return t('Sous-titres');

    const job = this.store.jobs().find((j) => j.kind === 'transcribe' && j.status === 'running');

    return job
      ? t('Transcription {p} %', { p: Math.round(job.progress * 100) })
      : t('Transcription…');
  });

  protected readonly cleanLabel = computed(() => {
    if (this.store.busy() !== 'clean') return t('Nettoyer la voix');

    const job = this.store.jobs().find((j) => j.kind === 'clean' && j.status === 'running');

    return t('Nettoyage {p} %', { p: Math.round((job?.progress ?? 0) * 100) });
  });

  private readonly textTrack = computed(() =>
    this.store.tracks().find((t) => t.kind === 'text' && t.role !== 'captions'),
  );

  protected readonly textLocked = computed(() => this.textTrack()?.locked ?? true);

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

    const observer = new ResizeObserver(() =>
      this.width.set(this.viewport().nativeElement.clientWidth),
    );
    observer.observe(host);

    // Angular déclare ses écouteurs `wheel` passifs : preventDefault y serait sans effet.
    const wheel = (event: WheelEvent) => this.wheel(event);
    host.addEventListener('wheel', wheel, { passive: false });

    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') this.drag.set(null);
    };
    document.addEventListener('keydown', escape);

    const resize = () => this.scale.set(clamp(innerHeight / 780, 1, 1.5));
    window.addEventListener('resize', resize);
    resize();

    inject(DestroyRef).onDestroy(() => {
      observer.disconnect();
      window.removeEventListener('resize', resize);
      host.removeEventListener('wheel', wheel);
      document.removeEventListener('keydown', escape);
    });

    effect(() => this.draw());

    effect(() => {
      const drag = this.store.mediaDrag();
      untracked(() => this.followMediaDrag(drag));
    });

    // Ce que Claude vient de modifier s'allume, puis s'éteint ; la tête de lecture ne bouge pas.
    effect(() => {
      const touch = this.store.touched();
      if (touch) untracked(() => this.showTouch(touch.clips));
    });
    inject(DestroyRef).onDestroy(() => this.stopGlow());

    // La vue suit la tête de lecture pendant la lecture.
    effect(() => {
      if (!this.playback.playing()) return;

      const x = this.playback.playhead() * this.zoom();
      const scroll = untracked(this.scroll);
      const width = this.width();

      if (x < scroll || x > scroll + width * 0.9) this.setScroll(x - width * 0.1);
    });
  }

  // --- Actions ------------------------------------------------------------

  split(): void {
    const clip = this.splittable();
    if (!clip) return;

    const at = this.playback.playhead();
    void this.store.edit({ type: 'split_clip', clip_id: clip.id, at });
  }

  protected async addText(): Promise<void> {
    const track = this.textTrack();
    if (!track) return;

    const duration = 2;
    const start = nearestFree(track.clips, null, this.playback.playhead(), duration);

    const outcome = await this.store.edit({
      type: 'add_text',
      track_id: track.id,
      start,
      duration,
      content: t('Votre texte'),
    });

    if (outcome?.clip_id) {
      this.store.select(outcome.clip_id);
      this.playback.pause();
      this.playback.seek(start);
    }
  }

  protected zoomBy(factor: number, x = this.width() / 2): void {
    const time = this.timeAt(x);
    this.zoom.update((z) => clamp(z * factor, MIN_ZOOM, MAX_ZOOM));
    this.setScroll(time * this.zoom() - x);
  }

  protected zoomTo(level: number): void {
    this.zoomBy(Math.exp(level) / this.zoom());
  }

  protected fit(): void {
    const duration = this.store.duration();
    if (duration === 0) return;

    this.zoom.set(clamp((this.width() - 48) / duration, MIN_ZOOM, MAX_ZOOM));
    this.setScroll(0);
  }

  protected rename(track: Track, event: Event): void {
    const name = (event.target as HTMLInputElement).value.trim();
    this.renaming.set(null);

    if (name && name !== track.name) {
      void this.store.edit({ type: 'set_track', track_id: track.id, name });
    }
  }

  /** Le champ qui apparaît prend le focus, texte sélectionné. */
  protected focus(input: HTMLInputElement): void {
    queueMicrotask(() => input.select());
  }

  protected trackMenu(event: MouseEvent, track: Track): void {
    const index = this.store.tracks().indexOf(track);
    const last = this.store.tracks().length - 1;
    const move = (to: number) => () =>
      void this.store.edit({ type: 'move_track', track_id: track.id, index: to });

    const role = (label: string, value: Track['role']): MenuItem => ({
      label,
      disabled: track.role === value,
      action: () => void this.store.edit({ type: 'set_track', track_id: track.id, role: value }),
    });

    const roles =
      track.kind === 'audio'
        ? [
            role('Utiliser pour la voix', 'voice'),
            role('Utiliser pour la musique', 'music'),
            role('Utiliser pour les bruitages', 'main'),
          ]
        : [];

    const duck = (label: string, value: number): MenuItem => ({
      label,
      disabled: track.duck_db === value,
      action: () => void this.store.edit({ type: 'set_track', track_id: track.id, duck_db: value }),
    });

    const ducking =
      track.role === 'music'
        ? [
            duck('Baisser un peu sous la voix', 6),
            duck('Baisser beaucoup sous la voix', 15),
            duck('Ne pas baisser sous la voix', 0),
          ]
        : [];

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        { label: 'Renommer', action: () => this.renaming.set(track.id) },
        { label: 'Monter', action: move(index - 1), disabled: index === 0 },
        { label: 'Descendre', action: move(index + 1), disabled: index === last },
        ...roles,
        ...ducking,
        {
          label: 'Supprimer la piste',
          danger: true,
          disabled: track.locked,
          action: () => this.removeTrack(track),
        },
      ],
    });
  }

  private removeTrack(track: Track): void {
    const remove = () => void this.store.edit({ type: 'remove_track', track_id: track.id });
    const count = track.clips.length;
    if (count === 0) return remove();

    this.store.question.set({
      title: t('Supprimer la piste « {name} » ?', { name: engineText(track.name) }),
      detail:
        count === 1
          ? t('Son clip sera supprimé.')
          : t('Ses {n} clips seront supprimés.', { n: count }),
      ok: t('Supprimer'),
      action: remove,
    });
  }

  protected addTrackMenu(event: MouseEvent): void {
    const add = (label: string, kind: Track['kind'], role: Track['role']): MenuItem => ({
      label,
      action: () => void this.store.edit({ type: 'add_track', kind, role }),
    });

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        add('Texte', 'text', 'main'),
        add('Vidéo ou image', 'video', 'main'),
        add('Voix', 'audio', 'voice'),
        add('Musique', 'audio', 'music'),
        add('Bruitages', 'audio', 'main'),
      ],
    });
  }

  /** Sous-titre le montage, ou demande quoi refaire s'il l'est déjà. */
  protected caption(event: MouseEvent): void {
    const captioned = this.store
      .tracks()
      .some((track) => track.role === 'captions' && track.clips.length > 0);

    if (!captioned) {
      void this.store.captionTimeline();
      return;
    }

    const scene = sceneAt(this.store.markers(), this.playback.playhead(), this.store.duration());
    const chosen = this.store.selections().filter(({ track }) => track.role === 'captions');
    const from = Math.min(...chosen.map(({ clip }) => clip.start));
    const to = Math.max(...chosen.map(({ clip }) => clipEnd(clip)));

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        {
          label: t('Refaire ceux choisis, de {from} à {to}', {
            from: chosen.length > 0 ? formatTime(from) : '…',
            to: chosen.length > 0 ? formatTime(to) : '…',
          }),
          disabled: chosen.length === 0,
          action: () => void this.store.redoCaptions(from, to),
        },
        {
          label: t('Refaire ceux de la scène « {name} »', { name: scene?.name ?? '…' }),
          disabled: !scene,
          action: () => {
            if (scene) void this.store.redoCaptions(scene.start, scene.end);
          },
        },
        {
          label: 'Trouver une place libre',
          action: () => void this.store.clearCaptions(),
        },
        {
          label: 'Tout refaire, retouches comprises',
          danger: true,
          action: () => void this.store.captionTimeline(),
        },
      ],
    });
  }

  protected renameMarker(marker: Marker, event: Event): void {
    const name = (event.target as HTMLInputElement).value.trim();
    this.markerId.set(null);

    if (name && name !== marker.name) {
      void this.store.edit({ type: 'update_marker', marker_id: marker.id, name });
    }
  }

  /** Clic droit sur la règle. */
  private markerMenu(event: MouseEvent): void {
    const marker = this.markerAt(event.offsetX);
    const time = Math.max(0, this.timeAt(event.offsetX));

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        {
          label: 'Ajouter un repère ici',
          action: () => void this.store.edit({ type: 'add_marker', time }),
        },
        {
          label: 'Renommer le repère',
          disabled: !marker,
          action: () => this.markerId.set(marker?.id ?? null),
        },
        {
          label: 'Supprimer le repère',
          danger: true,
          disabled: !marker,
          action: () => {
            if (marker) void this.store.edit({ type: 'remove_marker', marker_id: marker.id });
          },
        },
      ],
    });
  }

  /** Clic droit sur la timeline. */
  protected clipMenu(event: MouseEvent): void {
    if (event.offsetY < RULER) {
      this.markerMenu(event);
      return;
    }

    const hit = this.hit(event.offsetX, event.offsetY);
    if (hit && !this.store.selectedIds().includes(hit.clip.id)) this.store.select(hit.clip.id);

    const none = !hit;
    const locked = !this.removable();
    const media = this.store.mediaById().get(hit?.clip.media_id ?? '');

    this.store.menu.set({
      x: event.clientX,
      y: event.clientY,
      items: [
        {
          label: 'Couper',
          keys: 'Ctrl+X',
          disabled: none || locked,
          action: () => void this.store.cut(),
        },
        { label: 'Copier', keys: 'Ctrl+C', disabled: none, action: () => this.store.copy() },
        {
          label: 'Coller',
          keys: 'Ctrl+V',
          disabled: this.store.clipboard().length === 0,
          action: () => void this.store.paste(this.playback.playhead()),
        },
        {
          label: 'Dupliquer',
          keys: 'Ctrl+D',
          disabled: none,
          action: () => void this.store.duplicate(),
        },
        ...(hit && media?.scene
          ? [
              {
                label: 'Modifier la scène…',
                disabled: locked || this.store.selectedIds().length !== 1,
                action: () => this.store.openScenes(hit.clip.id),
              },
            ]
          : []),
        {
          label: 'Remplacer par un fichier…',
          disabled: locked || !hit?.clip.media_id || this.store.selectedIds().length !== 1,
          action: () => {
            if (hit) void this.store.replaceWithFile(hit.clip);
          },
        },
        {
          label: 'Supprimer',
          keys: 'Suppr',
          danger: true,
          disabled: none || locked,
          action: () => void this.store.removeSelected(),
        },
        {
          label: 'Supprimer et resserrer',
          keys: 'Maj+Suppr',
          danger: true,
          disabled: none || locked,
          action: () => void this.store.removeSelected(true),
        },
      ],
    });
  }

  protected muteLabel(track: Track): string {
    if (track.kind === 'text') return t(track.muted ? 'Afficher' : 'Masquer');

    return t(track.muted ? 'Rétablir le son' : 'Couper le son');
  }

  protected muteIcon(track: Track): IconName {
    if (track.kind === 'text') return track.muted ? 'hidden' : 'eye';

    return track.muted ? 'mute' : 'sound';
  }

  // --- Géométrie ----------------------------------------------------------

  private timeAt(x: number): number {
    return (x + this.scroll()) / this.zoom();
  }

  private xOf(time: number): number {
    return time * this.zoom() - this.scroll();
  }

  private rowAt(y: number): Row | undefined {
    return this.rows().find((row) => y >= row.top && y < row.top + row.height);
  }

  /** Largeur du montage, marge de fin comprise. */
  private extent(): number {
    const end = Math.max(this.store.duration() * this.zoom(), this.scroll() + this.width() * 0.4);

    return Math.max(1, end + this.width() * 0.6);
  }

  private setScroll(x: number): void {
    const end = Math.max(this.store.duration(), this.playback.playhead()) * this.zoom();
    this.scroll.set(clamp(x, 0, Math.max(0, end - this.width() * 0.4)));
  }

  private hit(x: number, y: number): Hit | null {
    const track = this.rowAt(y)?.track;
    if (!track) return null;

    const time = this.timeAt(x);
    const clip = track.clips.find((c) => time >= c.start && time < clipEnd(c));
    if (!clip) return null;

    const left = x - this.xOf(clip.start);
    const right = this.xOf(clipEnd(clip)) - x;
    // Sur un clip étroit, le centre reste saisissable.
    const handle = Math.min(HANDLE, (left + right) / 3);
    const edge = left < handle ? 'start' : right < handle ? 'end' : null;

    return { track, clip, edge: track.locked ? null : edge };
  }

  private targets(...except: readonly string[]): number[] {
    if (!this.magnet()) return [];

    return [
      ...snapTargets(this.store.tracks(), except, this.playback.playhead()),
      ...this.store.markers().map((marker) => marker.time),
    ];
  }

  /** Repère dont le drapeau est sous le pointeur. Le dernier dessiné est au-dessus. */
  private markerAt(x: number): Marker | undefined {
    return [...this.store.markers()].reverse().find((marker) => {
      const left = this.xOf(marker.time);
      return x >= left - 3 && x < left + FLAG;
    });
  }

  /** Destination d'un clip posé sur la ligne `y`, ou `null` si elle ne convient pas. */
  private target(
    y: number,
    start: number,
    duration: number,
    exceptId: string | null,
    fits: (track: Track) => boolean,
    fallback: Track | null,
  ): Target | null {
    const under = this.rowAt(y)?.track;
    const track = under && fits(under) ? under : fallback;
    if (!track) return null;

    const targets = exceptId ? this.targets(exceptId) : this.targets();
    const snapped = snapMove(start, duration, targets, SNAP_PX / this.zoom());

    return {
      trackId: track.id,
      start: nearestFree(track.clips, exceptId, Math.max(0, snapped), duration),
    };
  }

  // --- Pointeur -----------------------------------------------------------

  protected down(event: PointerEvent): void {
    if (event.button !== 0) return;

    const { offsetX: x, offsetY: y } = event;
    this.canvas().nativeElement.setPointerCapture(event.pointerId);
    const hit = this.hit(x, y);
    const adding = event.ctrlKey || event.metaKey || event.shiftKey;

    const marker = y < RULER ? this.markerAt(x) : undefined;
    if (marker) {
      this.playback.pause();
      this.playback.seek(marker.time);
      this.drag.set({ kind: 'marker', marker, time: marker.time });
      return;
    }

    if (!hit) {
      this.scrub(x);

      if (y < RULER) {
        this.drag.set({ kind: 'scrub' });
        return;
      }

      const kept = adding ? this.store.selectedIds() : [];
      this.store.selectedIds.set(kept);
      this.drag.set({ kind: 'marquee', time: this.timeAt(x), from: y, x, y, kept });
      return;
    }

    const { clip, track, edge } = hit;
    if (adding) {
      this.store.toggle(clip.id);
      return;
    }

    const ids = this.store.selectedIds();
    if (ids.length > 1 && ids.includes(clip.id)) {
      const grab = this.timeAt(x) - clip.start;
      this.drag.set({ kind: 'group', clip, grab, x, shift: 0, moved: false });
      return;
    }

    this.store.select(clip.id);
    if (track.locked) return;

    this.drag.set(
      edge
        ? { kind: 'trim', clip, edge, start: clip.start, end: clipEnd(clip) }
        : { kind: 'move', clip, grab: this.timeAt(x) - clip.start, x, target: null },
    );
  }

  protected move(event: PointerEvent): void {
    const { offsetX: x, offsetY: y } = event;
    const drag = this.drag();

    switch (drag?.kind) {
      case 'scrub':
        this.scrub(x);
        break;

      case 'marker': {
        const edges = this.magnet() ? snapTargets(this.store.tracks(), [], 0) : [];
        const time = snap(Math.max(0, this.timeAt(x)), edges, SNAP_PX / this.zoom());
        this.drag.set({ ...drag, time });
        break;
      }

      case 'move': {
        if (!drag.target && Math.abs(x - drag.x) < 4) break;

        const { clip } = drag;
        const media = this.store.mediaById().get(clip.media_id ?? '');
        const origin = this.store.tracks().find((t) => t.clips.some((c) => c.id === clip.id));
        const fits = (t: Track) =>
          clip.text
            ? t.kind === 'text' && !t.locked
            : !!media && t.kind === origin?.kind && accepts(t, media);

        const start = this.timeAt(x) - drag.grab;
        const target = this.target(y, start, clipDuration(clip), clip.id, fits, origin ?? null);
        this.drag.set({ ...drag, target });
        break;
      }

      case 'trim': {
        const { clip, edge } = drag;
        const track = this.store.tracks().find((t) => t.clips.some((c) => c.id === clip.id));
        const media = this.store.mediaById().get(clip.media_id ?? '');
        const time = snap(this.timeAt(x), this.targets(clip.id), SNAP_PX / this.zoom());
        const limit = media && !media.still ? media.duration : null;
        const bounds = trimBounds(clip, edge, time, track?.clips ?? [], limit);
        this.drag.set({ ...drag, ...bounds });
        break;
      }

      case 'group':
        this.moveGroup(drag, x);
        break;

      case 'marquee':
        this.drag.set({ ...drag, x, y });
        this.selectInside(drag.time, this.timeAt(x), drag.from, y, drag.kept);
        break;

      case 'drop':
        break;

      default: {
        const hit = this.hit(x, y);
        this.cursor.set(hit?.edge ? 'ew-resize' : hit ? 'grab' : 'default');
      }
    }
  }

  private moveGroup(drag: Extract<Drag, { kind: 'group' }>, x: number): void {
    if (!drag.moved && Math.abs(x - drag.x) < 4) return;

    const { clip } = drag;
    const ids = this.store.selections().map((s) => s.clip.id);
    const wanted = this.timeAt(x) - drag.grab;
    const tolerance = SNAP_PX / this.zoom();
    const snapped = snapMove(wanted, clipDuration(clip), this.targets(...ids), tolerance);
    const shift = groupShift(this.store.tracks(), ids, snapped - clip.start);

    this.drag.set({ ...drag, shift, moved: true });
  }

  /** Sélectionne les clips touchés par le rectangle tracé à la souris. */
  private selectInside(
    time: number,
    toTime: number,
    top: number,
    bottom: number,
    kept: readonly string[],
  ): void {
    const [from, to] = [Math.min(time, toTime), Math.max(time, toTime)];
    const [high, low] = [Math.min(top, bottom), Math.max(top, bottom)];

    const inside = this.rows()
      .filter((row) => row.top < low && row.top + row.height > high)
      .flatMap((row) => row.track.clips)
      .filter((clip) => clip.start < to && clipEnd(clip) > from)
      .map((clip) => clip.id);

    this.store.selectedIds.set([...new Set([...kept, ...inside])]);
  }

  private dropGroup({ clip, shift, moved }: Extract<Drag, { kind: 'group' }>): void {
    if (!moved) {
      this.store.select(clip.id);
      return;
    }

    if (shift === 0) return;

    const actions = this.store.selections().map(({ clip: c }) => ({
      type: 'move_clip' as const,
      clip_id: c.id,
      start: c.start + shift,
    }));

    void this.store.editBatch(actions, t('Déplacer {n} clips', { n: actions.length }));
  }

  protected up(): void {
    const drag = this.drag();
    this.drag.set(null);
    if (drag?.kind === 'group') this.dropGroup(drag);

    if (drag?.kind === 'marker' && drag.time !== drag.marker.time) {
      const { marker, time } = drag;
      void this.store.edit({ type: 'update_marker', marker_id: marker.id, time });
    }

    if (drag?.kind === 'move' && drag.target) {
      const { trackId: track_id, start } = drag.target;
      const unchanged =
        start === drag.clip.start &&
        this.store
          .tracks()
          .find((t) => t.id === track_id)
          ?.clips.includes(drag.clip);

      if (!unchanged) {
        void this.store.edit({ type: 'move_clip', clip_id: drag.clip.id, track_id, start });
      }
    } else if (drag?.kind === 'trim') {
      const { clip, edge, start, end } = drag;

      if (edge === 'start' && start !== clip.start) {
        const in_point = sourceAt(clip, start);
        void this.store.edit({ type: 'trim_clip', clip_id: clip.id, start, in_point });
      } else if (edge === 'end' && end !== clipEnd(clip)) {
        const out_point = sourceAt(clip, end);
        void this.store.edit({ type: 'trim_clip', clip_id: clip.id, out_point });
      }
    }
  }

  private scrub(x: number): void {
    this.playback.pause();
    this.playback.seek(this.timeAt(x));
  }

  private wheel(event: WheelEvent): void {
    event.preventDefault();

    if (event.ctrlKey) {
      const x = event.clientX - this.canvas().nativeElement.getBoundingClientRect().left;
      this.zoomBy(Math.exp(-event.deltaY * 0.002), Math.max(0, x));
    } else if (event.shiftKey || event.clientX < this.left()) {
      // Sur les noms des pistes, ou avec Maj : de haut en bas.
      this.body().nativeElement.scrollTop += event.deltaX + event.deltaY;
    } else {
      this.setScroll(this.scroll() + event.deltaX + event.deltaY);
    }
  }

  /** Bord gauche de la zone des clips, dans la fenêtre. */
  private left(): number {
    return this.viewport().nativeElement.getBoundingClientRect().left;
  }

  protected grabThumb(event: PointerEvent): void {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    this.thumbGrab = { x: event.clientX, scroll: this.scroll() };
  }

  protected dragThumb(event: PointerEvent): void {
    const from = this.thumbGrab;
    if (!from) return;

    const scale = this.extent() / this.width();
    this.setScroll(from.scroll + (event.clientX - from.x) * scale);
  }

  /** Média glissé depuis la bibliothèque. */
  private followMediaDrag(drag: ReturnType<typeof this.store.mediaDrag>): void {
    if (!drag) {
      if (this.drag()?.kind === 'drop') this.drag.set(null);
      return;
    }

    const box = this.canvas().nativeElement.getBoundingClientRect();
    const inside =
      drag.x >= box.left && drag.x < box.right && drag.y >= box.top && drag.y < box.bottom;

    const { media } = drag;
    const fits = (t: Track) => accepts(t, media);
    const target = inside
      ? this.target(
          drag.y - box.top,
          this.timeAt(drag.x - box.left),
          media.duration,
          null,
          fits,
          this.store.tracks().find(fits) ?? null,
        )
      : null;

    if (drag.phase === 'move') {
      this.drag.set({ kind: 'drop', media, target });
      return;
    }

    this.drag.set(null);
    this.store.mediaDrag.set(null);

    if (target) {
      void this.store.edit({
        type: 'add_clip',
        media_id: media.id,
        track_id: target.trackId,
        start: target.start,
      });
    }
  }

  // --- Modifications de Claude ----------------------------------------------

  /** Clips mis en évidence, et l'intensité de leur halo, de 1 à 0. */
  private readonly glow = signal<{ clips: readonly string[]; level: number } | null>(null);
  private glowFrame = 0;
  private glowTimer: ReturnType<typeof setTimeout> | undefined;

  private showTouch(clips: readonly string[]): void {
    this.stopGlow();

    // Amène le premier clip touché dans la vue s'il en est sorti.
    const starts = this.store
      .tracks()
      .flatMap((track) => track.clips)
      .filter((clip) => clips.includes(clip.id))
      .map((clip) => clip.start * this.zoom());
    if (starts.length) {
      const x = Math.min(...starts);
      const width = this.width();
      if (x < this.scroll() || x > this.scroll() + width * 0.9) this.setScroll(x - width * 0.1);
    }

    this.glow.set({ clips, level: 1 });

    // Sans animation, le cadre reste fixe puis disparaît d'un coup.
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
      this.glowTimer = setTimeout(() => this.glow.set(null), GLOW_MS);
      return;
    }

    const begin = performance.now();
    const step = (now: number) => {
      const level = 1 - (now - begin) / GLOW_MS;
      if (level <= 0) {
        this.glow.set(null);
        return;
      }
      this.glow.set({ clips, level });
      this.glowFrame = requestAnimationFrame(step);
    };
    this.glowFrame = requestAnimationFrame(step);
  }

  private stopGlow(): void {
    cancelAnimationFrame(this.glowFrame);
    clearTimeout(this.glowTimer);
  }

  /** Halo et étiquette « Claude » autour d'un clip qu'il vient de modifier. */
  private drawTouch(ctx: CanvasRenderingContext2D, box: Box, level: number): void {
    const { x, y, width, height } = box;

    ctx.save();
    ctx.globalAlpha = Math.min(1, level * 1.6);
    ctx.strokeStyle = CLAUDE;
    ctx.lineWidth = 2;
    ctx.shadowColor = CLAUDE;
    ctx.shadowBlur = 12 * level;
    this.outline(ctx, { x: x + 1, y: y + 1, width: width - 2, height: height - 2 });
    ctx.stroke();
    ctx.shadowBlur = 0;

    // L'étiquette tient dans le clip, à droite du nom.
    ctx.font = `600 9px ${FONT}`;
    const label = t('Claude');
    const tag = ctx.measureText(label).width + 8;
    if (width > tag + 30) {
      const left = x + width - tag - 3;
      ctx.fillStyle = CLAUDE;
      ctx.beginPath();
      ctx.roundRect(left, y + 2, tag, 11, 3);
      ctx.fill();
      ctx.fillStyle = '#1b1b1b';
      ctx.fillText(label, left + 4, y + 8);
    }
    ctx.restore();
  }

  // --- Dessin -------------------------------------------------------------

  private draw(): void {
    const canvas = this.canvas().nativeElement;
    const width = this.width();
    const height = this.height();
    const ratio = devicePixelRatio;
    const pixelWidth = Math.round(width * ratio);
    const pixelHeight = Math.round(height * ratio);

    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
    }

    const ctx = canvas.getContext('2d');
    if (!ctx || width === 0) return;

    // En pixels réels : arrondie, la largeur laisserait une colonne jamais effacée.
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, pixelWidth, pixelHeight);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.textBaseline = 'middle';

    this.drawRuler(ctx, width);
    this.drawMarkers(ctx);
    ctx.font = `11px ${FONT}`;

    const drag = this.drag();
    const selected = this.store.selectedIds();
    const empty = this.store.tracks().every((t) => t.clips.length === 0);

    for (const row of this.rows()) {
      const { track, top } = row;
      ctx.fillStyle = '#0a0a0a';
      ctx.fillRect(0, top, width, 1);

      if (empty && track.kind === 'video' && !drag) {
        ctx.fillStyle = '#929292';
        ctx.fillText('Glissez un média ici', 12, top + row.height / 2);
      }

      for (const clip of track.clips) {
        let { start } = clip;
        let end = clipEnd(clip);

        if (drag?.kind === 'move' && drag.clip.id === clip.id && drag.target) continue;
        if (drag?.kind === 'trim' && drag.clip.id === clip.id) ({ start, end } = drag);

        let origin = clip.start;
        if (drag?.kind === 'group' && selected.includes(clip.id)) {
          start += drag.shift;
          end += drag.shift;
          origin = start;
        }

        this.drawClip(ctx, row, clip, start, end, origin);
      }

      if (drag?.kind === 'move' && drag.target?.trackId === track.id) {
        const { start } = drag.target;
        this.drawClip(ctx, row, drag.clip, start, start + clipDuration(drag.clip), start);
      }

      if (drag?.kind === 'drop' && drag.target?.trackId === track.id) {
        const { start } = drag.target;
        this.outline(ctx, this.box(row, start, start + drag.media.duration));
        ctx.globalAlpha = 0.6;
        ctx.fillStyle = row.look.fill;
        ctx.fill();
        ctx.globalAlpha = 1;
      }
    }

    if (drag?.kind === 'marquee') {
      const left = this.xOf(drag.time);
      ctx.fillStyle = 'rgb(242 194 26 / 0.12)';
      ctx.strokeStyle = '#f2c21a';
      ctx.lineWidth = 1;
      ctx.fillRect(left, drag.from, drag.x - left, drag.y - drag.from);
      ctx.strokeRect(left + 0.5, drag.from + 0.5, drag.x - left, drag.y - drag.from);
    }
  }

  private drawRuler(ctx: CanvasRenderingContext2D, width: number): void {
    ctx.fillStyle = '#1b1b1b';
    ctx.fillRect(0, 0, width, RULER);
    ctx.font = `10px ${FONT}`;

    const step = rulerStep(this.zoom());
    const first = Math.floor(this.timeAt(0) / step);
    const last = Math.ceil(this.timeAt(width) / step);

    for (let i = first; i <= last; i++) {
      const x = Math.round(this.xOf(i * step));
      const label = formatTime(i * step);

      ctx.fillStyle = '#929292';
      ctx.fillText(step < 1 ? label : label.slice(0, -2), x + 4, 9);

      ctx.fillStyle = '#555';
      ctx.fillRect(x, 5, 1, RULER - 5);

      for (let sub = 1; sub < 5; sub++) {
        ctx.fillRect(Math.round(this.xOf((i + sub / 5) * step)), RULER - 4, 1, 4);
      }
    }
  }

  /** Un drapeau dans le bas de la règle, et le nom de la scène jusqu'au repère suivant. */
  private drawMarkers(ctx: CanvasRenderingContext2D): void {
    const drag = this.drag();
    const markers = this.store.markers();
    ctx.font = `10px ${FONT}`;

    markers.forEach((marker, i) => {
      const moved = drag?.kind === 'marker' && drag.marker.id === marker.id;
      const x = Math.round(this.xOf(moved ? drag.time : marker.time));
      const next = markers[i + 1];
      const room = next ? this.xOf(next.time) - x - 8 : 160;
      const name =
        room > 16
          ? ellipsis(marker.name, Math.min(room, 160), (text) => ctx.measureText(text).width)
          : '';
      const width = Math.max(6, name ? ctx.measureText(name).width + 7 : 0);

      ctx.fillStyle = '#e0a63a';
      ctx.fillRect(x, RULER - 12, width, 12);
      ctx.fillStyle = '#1b1b1b';
      ctx.fillText(name, x + 3, RULER - 5.5);
    });
  }

  /** Emplacement d'un clip : un pixel le sépare du suivant. */
  private box(row: Row, start: number, end: number): Box {
    return {
      x: this.xOf(start),
      y: row.top + 2,
      width: Math.max((end - start) * this.zoom() - 1, 2),
      height: row.height - 3,
    };
  }

  private outline(ctx: CanvasRenderingContext2D, { x, y, width, height }: Box): void {
    ctx.beginPath();
    ctx.roundRect(x, y, width, height, 2);
  }

  /** `origin` : instant de la timeline où commence la source du clip. */
  private drawClip(
    ctx: CanvasRenderingContext2D,
    row: Row,
    clip: Clip,
    start: number,
    end: number,
    origin: number,
  ): void {
    const box = this.box(row, start, end);
    if (box.x > this.width() || box.x + box.width < 0) return;

    const { track, look } = row;
    const media = this.store.mediaById().get(clip.media_id ?? '');
    const selected = this.store.selectedIds().includes(clip.id);

    ctx.save();
    ctx.globalAlpha = track.muted || track.hidden || track.locked ? 0.4 : 1;

    ctx.save();
    this.outline(ctx, box);
    ctx.fillStyle = look.fill;
    ctx.fill();
    ctx.clip();

    if (media) {
      const art = { ...box, y: box.y + LABEL, height: box.height - LABEL };
      const placed = { ...clip, start: origin };

      if (track.kind === 'video') this.drawStrip(ctx, art, placed, media);
      else this.drawWave(ctx, art, placed, media, look);
    }

    this.drawFades(ctx, box, clip);
    this.drawKeys(ctx, box, clip, selected);
    this.drawLabel(ctx, box, clip, media);
    ctx.restore();

    if (selected) {
      const { x, y, width, height } = box;
      ctx.strokeStyle = '#f2c21a';
      ctx.lineWidth = 2;
      this.outline(ctx, { x: x + 1, y: y + 1, width: width - 2, height: height - 2 });
      ctx.stroke();
    }

    const glow = this.glow();
    if (glow?.clips.includes(clip.id)) this.drawTouch(ctx, box, glow.level);

    ctx.restore();
  }

  private drawLabel(
    ctx: CanvasRenderingContext2D,
    { x, y, width, height }: Box,
    clip: Clip,
    media: MediaItem | undefined,
  ): void {
    const speed = Math.round(clip.speed * 100);
    const name = clipName(clip, media) + (speed === 100 ? '' : `  ${speed} %`);

    // Le nom reste visible quand le début du clip sort de l'écran.
    const left = Math.max(x, 0) + 6;
    const room = x + width - 5 - left;
    const label = ellipsis(name, room, (text) => ctx.measureText(text).width);

    ctx.fillStyle = '#e4e4e4';
    ctx.fillText(label, left, media ? y + LABEL / 2 + 0.5 : y + height / 2 + 0.5);
  }

  private drawFades(ctx: CanvasRenderingContext2D, { x, y, width, height }: Box, clip: Clip): void {
    const bottom = y + height;

    const wedge = (from: number, to: number) => {
      ctx.beginPath();
      ctx.moveTo(from, y);
      ctx.lineTo(to, y);
      ctx.lineTo(from, bottom);
      ctx.fill();
    };

    ctx.fillStyle = 'rgb(0 0 0 / 0.5)';
    if (clip.fade_in > 0) wedge(x, x + clip.fade_in * this.zoom());
    if (clip.fade_out > 0) wedge(x + width, x + width - clip.fade_out * this.zoom());

    if (clip.transition) {
      const to = x + clip.transition.duration * this.zoom();

      ctx.fillStyle = 'rgb(255 255 255 / 0.16)';
      ctx.fillRect(x, y, to - x, height);

      ctx.strokeStyle = 'rgb(255 255 255 / 0.65)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(x, bottom);
      ctx.lineTo(to, y);
      ctx.stroke();
    }
  }

  /** Un losange par image clé. */
  private drawKeys(ctx: CanvasRenderingContext2D, box: Box, clip: Clip, selected: boolean): void {
    const times = new Set(clip.keyframes.map((k) => Math.round(k.time * 100)));
    const y = box.y + box.height - 6;
    ctx.fillStyle = selected ? '#f2c21a' : 'rgb(255 255 255 / 0.75)';

    for (const time of times) {
      const x = box.x + (time / 100) * this.zoom();

      ctx.beginPath();
      ctx.moveTo(x, y - 4);
      ctx.lineTo(x + 4, y);
      ctx.lineTo(x, y + 4);
      ctx.lineTo(x - 4, y);
      ctx.fill();
    }
  }

  private drawWave(
    ctx: CanvasRenderingContext2D,
    { x, y, width, height }: Box,
    clip: Clip,
    media: MediaItem,
    look: Look,
  ): void {
    const peaks = this.art.wave(media);
    if (!peaks) return;

    const gain = 10 ** (clip.volume_db / 20) / 255;
    const peakAt = (px: number) => Math.floor(sourceAt(clip, this.timeAt(px)) * PEAK_RATE);
    const from = Math.max(Math.floor(x), 0);
    const to = Math.min(x + width, this.width());

    ctx.fillStyle = look.wave;

    for (let px = from; px < to; px++) {
      const first = peakAt(px);
      const last = Math.max(first + 1, peakAt(px + 1));
      let loudest = 0;
      for (let i = first; i < last; i++) loudest = Math.max(loudest, peaks[i] ?? 0);

      // Les passages faibles restent visibles : l'oreille n'entend pas de façon linéaire.
      const level = Math.min(1, (loudest * gain) ** 0.6);
      const bar = Math.max(1, level * (height - 3));
      ctx.fillRect(px, y + (height - bar) / 2, 1, bar);
    }
  }

  private drawStrip(
    ctx: CanvasRenderingContext2D,
    { x, y, width, height }: Box,
    clip: Clip,
    media: MediaItem,
  ): void {
    const strip = this.art.strip(media);
    if (!strip) return;

    const tile = (height * strip.width) / strip.height;
    const first = Math.max(0, Math.floor(-x / tile));

    for (let i = first; x + i * tile < Math.min(x + width, this.width()); i++) {
      const left = x + i * tile;
      const time = sourceAt(clip, this.timeAt(left));
      const index = clamp(Math.floor(time / strip.step), 0, strip.count - 1);
      const column = index % strip.columns;
      const line = Math.floor(index / strip.columns);

      ctx.drawImage(
        strip.image,
        column * strip.width,
        line * strip.height,
        strip.width,
        strip.height,
        left,
        y,
        tile,
        height,
      );
    }
  }
}
