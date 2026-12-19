import { TestBed } from '@angular/core/testing';

import { App } from './app';
import { Backend, Events } from './core/backend';
import {
  DEFAULT_FINISH,
  EditIntent,
  ExportOptions,
  Finish,
  Hints,
  MediaItem,
  MixReport,
  ProjectState,
  Rewording,
  SceneChange,
  SceneOrder,
  SceneRecipe,
  TextStyle,
} from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';

function state(revision: number, start = 0): ProjectState {
  const clip = {
    id: 'c1',
    media_id: null,
    start,
    in_point: 0,
    out_point: 2,
    volume_db: 0,
    fade_in: 0,
    fade_out: 0,
    speed: 1,
    framing: { fit: 'cover' as const, zoom: 1, zoom_end: 1, x: 0.5, y: 0.5 },
    transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
    keyframes: [],
    effects: { brightness: 1, contrast: 1, saturation: 1, warmth: 0, blur: 0 },
    transition: null,
    text: {
      animation: 'none' as const,
      highlight_color: '#FFD400',
      font: 'Arial',
      shadow: 0,
      word_times: [],
      content: 'Bonjour',
      size: 84,
      color: '#FFFFFF',
      background: null,
      outline: 6,
      outline_color: '#000000',
      x: 0.5,
      y: 0.6,
    },
  };

  const track = { role: 'main' as const, muted: false, locked: false };
  return {
    revision,
    dir: 'C:\\projet',
    duration: start + 2,
    dirty: false,
    undo_label: null,
    redo_label: null,
    mcp_edits: 0,
    project: {
      id: 'p1',
      name: 'Mon short',
      fps: 30,
      width: 1080,
      height: 1920,
      media: [],
      script: '',
      publish: { title: '', description: '', hashtags: ['cuisine'], link: '' },
      markers: [{ id: 'm1', time: 1, name: 'Scène 1' }],
      tracks: [
        { ...track, id: 't1', kind: 'text', name: 'Texte', clips: [clip] },
        { ...track, id: 't2', kind: 'video', name: 'Vidéo', clips: [] },
      ],
    },
  };
}

class FakeBackend {
  readonly handlers = new Map<string, (payload: never) => void>();
  readonly edits: EditIntent[] = [];
  readonly finishes: (Finish | null)[] = [];
  readonly batches: EditIntent[][] = [];
  readonly answers: [string, boolean][] = [];
  undone = 0;

  on = (event: string, handler: (payload: never) => void) => {
    this.handlers.set(event, handler);
    return Promise.resolve();
  };

  emit<K extends keyof Events>(event: K, payload: Events[K]): void {
    this.handlers.get(event)?.(payload as never);
  }

  readonly messages: string[] = [];
  chatSend = (text: string) => {
    this.messages.push(text);
    return Promise.resolve();
  };
  chatStop = () => Promise.resolve();
  listShorts = () => Promise.resolve({ shorts: [], parent: null });

  readonly scenes: SceneOrder[] = [];
  reelError: string | null = null;
  sceneThemes = () => Promise.resolve(['Essai']);
  sceneReel = () =>
    this.reelError ? Promise.reject(this.reelError) : Promise.resolve(new ArrayBuffer(16));
  createScene = (_: string, order: SceneOrder) => {
    this.scenes.push(order);
    return Promise.resolve({ media: {}, clip_id: 'c1' });
  };

  readonly redrawn: [string, SceneChange][] = [];
  updateScene = (clipId: string, change: SceneChange) => {
    this.redrawn.push([clipId, change]);
    return Promise.resolve({ media: {}, clip_id: clipId });
  };

  readonly created: string[] = [];
  readonly savedTemplates: string[] = [];
  update: { version: string; notes: string | null } | null = null;
  installs = 0;
  checkUpdate = () => Promise.resolve(this.update);
  installUpdate = () => {
    this.installs++;
    return Promise.resolve();
  };
  listTemplates = () =>
    Promise.resolve([
      {
        id: 'tutorial',
        name: 'Tutoriel',
        description: 'Accroche en haut',
        built_in: true,
        width: 1080,
        height: 1920,
        texts: 1,
      },
    ]);
  newFromTemplate = (id: string) => {
    this.created.push(id);
    return Promise.resolve(true);
  };
  saveTemplate = (name: string) => {
    this.savedTemplates.push(name);
    return Promise.resolve({
      id: `user:${name}`,
      name,
      description: '',
      built_in: false,
      width: 1080,
      height: 1920,
      texts: 0,
    });
  };
  chatReset = () => Promise.resolve();

  onFileDrop = () => Promise.resolve();
  fileUrl = (dir: string, relative: string) => `asset://${dir}/${relative}`;
  getState = () => Promise.resolve({ state: state(1), error: null });
  listJobs = () => Promise.resolve([]);
  mcpJournal = () => Promise.resolve([]);
  mcpInfo = () =>
    Promise.resolve({
      port: 7717,
      url: 'http://127.0.0.1:7717/mcp',
      token: 'T',
      error: null,
      auto_accept: false,
    });
  edit = (intent: EditIntent) => {
    this.edits.push(intent);
    return Promise.resolve({ label: '', clip_id: null, revision: 2 });
  };

  editBatch = (actions: EditIntent[]) => {
    this.batches.push(actions);
    return Promise.resolve({ label: '', clip_ids: ['c9'], revision: 2 });
  };

  undo = () => {
    this.undone++;
    return Promise.resolve('');
  };

  speech = () =>
    Promise.resolve({
      words: [
        { start: 0.2, end: 0.5, text: 'Bon' },
        { start: 0.6, end: 0.9, text: 'euh' },
        { start: 2.5, end: 3, text: 'voilà.' },
      ],
      sources: [0, 1, 2].map((index) => ({ media_id: 'v1', index: index + 4 })),
      findings: [{ kind: 'filler', start: 0.6, end: 0.95, text: 'euh' }],
      complete: true,
      media: 1,
    });

  readonly reworded: Rewording[] = [];
  reword = (wanted: Rewording) => {
    this.reworded.push(wanted);
    return Promise.resolve({ passages: 2, captions: 1 });
  };

  readonly transcribed: [Hints, boolean][] = [];
  transcribeTimeline = (hints: Hints, again: boolean) => {
    this.transcribed.push([hints, again]);
    return Promise.resolve();
  };

  readonly deleted: string[] = [];
  deleteMedia = (id: string) => {
    this.deleted.push(id);
    return Promise.resolve({ label: '', clip_id: null, revision: 2 });
  };

  mix: MixReport = { step: 1, masked: [] };
  analyzeMix = () => Promise.resolve(this.mix);

  readonly accepted: [number, string][] = [];
  skillProposals = () =>
    Promise.resolve([
      {
        id: 1,
        date: '2026-12-17',
        skill: 'typo-color',
        rule: 'Nothing under 42 px',
        change: 'Nothing under 48 px. [BRINGHURST · heuristic]',
        reason: 'Labels too small',
        evidence: '',
        limit: 'min_text_px=48',
        status: 'pending' as const,
        decision: '',
      },
    ]);
  measureSkillProposal = () =>
    Promise.resolve({
      before: [
        {
          name: 'démo',
          score: 92,
          errors: 0,
          warnings: 2,
          checked: ['timeline'],
          unverified: ['mix'],
        },
      ],
      after: [
        {
          name: 'démo',
          score: 80,
          errors: 1,
          warnings: 2,
          checked: ['timeline'],
          unverified: ['mix'],
        },
      ],
      changes_limits: true,
    });
  acceptSkillProposal = (id: number, bench: string) => {
    this.accepted.push([id, bench]);
    return this.skillProposals().then((list) => list[0]);
  };

  setFinish = (finish: Finish | null) => {
    this.finishes.push(finish);
    return Promise.resolve(2);
  };
  reviewEdit = () =>
    Promise.resolve({
      score: 84,
      errors: [
        { code: 'text_too_small' as const, at: [2, 4] as [number, number], message: 'Raise it.' },
      ],
      warnings: [{ code: 'abrupt_cut' as const, message: 'Fade it.' }],
    });

  readonly exports: ExportOptions[] = [];
  export = (options: ExportOptions) => {
    this.exports.push(options);
    return Promise.resolve(null);
  };

  captioned = 0;
  captionTimeline = () => Promise.resolve(++this.captioned);
  readonly redone: [number, number][] = [];
  redoCaptions = (start: number, end: number) => {
    this.redone.push([start, end]);
    return Promise.resolve(1);
  };

  readonly looks: { name: string; style: TextStyle }[] = [];
  readonly restyled: TextStyle[] = [];
  captionStyles = () => Promise.resolve([...this.looks]);
  saveCaptionStyle = (name: string, style: TextStyle) => {
    this.looks.push({ name, style });
    return Promise.resolve({ name, style });
  };
  restyleCaptions = (style: TextStyle) => {
    this.restyled.push(style);
    return Promise.resolve(1);
  };

  resolveConfirmation = (id: string, accepted: boolean) => {
    this.answers.push([id, accepted]);
    return Promise.resolve();
  };
}

describe('App', () => {
  let backend: FakeBackend;
  let element: HTMLElement;
  let store: EditorStore;
  let settle: () => Promise<unknown>;

  beforeEach(async () => {
    // jsdom n'a ni canvas, ni ResizeObserver, ni dialogues.
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      },
    );

    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true;
    };

    HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
      this.open = true;
    };

    localStorage.clear();
    // Les tests lisent l'interface en français.
    localStorage.setItem('kadra.lang', 'fr');
    backend = new FakeBackend();
    TestBed.configureTestingModule({
      imports: [App],
      providers: [{ provide: Backend, useValue: backend }],
    });

    store = TestBed.inject(EditorStore);
    const fixture = TestBed.createComponent(App);
    element = fixture.nativeElement as HTMLElement;

    settle = async () => {
      await new Promise((resolve) => setTimeout(resolve));
      await fixture.whenStable();
    };

    await settle();
  });

  const key = (name: string, init: KeyboardEventInit = {}) =>
    document.body.dispatchEvent(
      new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init }),
    );

  it('affiche le projet reçu du backend', () => {
    expect(element.querySelector('k-top-bar')?.textContent).toContain('Mon short');
    const format = element.querySelector('select[aria-label="Format de l\'image"]');
    expect((format as HTMLSelectElement).value).toBe('1080×1920');
    expect(element.querySelector('.text')?.textContent).toBe('Bonjour');
  });

  it('se resynchronise et ignore un état périmé', () => {
    backend.emit('project-changed', state(5, 3));
    expect(store.duration()).toBe(5);
    backend.emit('project-changed', state(4, 0));
    expect(store.duration()).toBe(5);
  });

  it('ne propose plus de connecter Claude une fois qu’il s’est connecté', async () => {
    const pill = () => element.querySelector('k-top-bar .pill')?.textContent?.trim();
    expect(pill()).toBe('Connecter Claude');
    backend.emit('mcp-activity', null as never);
    await settle();
    expect(pill()).toBe('Claude connecté');

    store.mcpActive.set(false);
    await settle();
    expect(pill()).toBe('Claude au repos');
  });

  it('montre que le serveur MCP a fini par démarrer', async () => {
    const info = await backend.mcpInfo();
    const pill = () => element.querySelector('k-top-bar .pill')?.textContent?.trim();
    backend.emit('mcp-info', { ...info, error: 'port pris' as never });
    await settle();
    expect(pill()).toBe('MCP arrêté');

    backend.emit('mcp-info', info);
    await settle();
    expect(pill()).toBe('Connecter Claude');
  });

  it('montre ce que Claude vient de modifier, un message par appel', () => {
    const entry = { time: 0, tool: 'edit_batch', ok: true, edit: true };
    backend.emit('mcp-log', { ...entry, id: 'a', summary: 'Couper', clips: ['c1'] });
    backend.emit('mcp-log', { ...entry, id: 'b', summary: 'Déplacer', clips: ['c1'] });

    expect(store.toasts().map((toast) => toast.message)).toEqual(['Claude : Déplacer']);
    expect(store.touched()?.clips).toEqual(['c1']);
    expect(store.journal().length).toBe(2);

    // Une lecture ou un échec ne s'affiche pas, et ne change pas la sélection.
    backend.emit('mcp-log', { ...entry, id: 'c', summary: 'Lire', edit: false });
    backend.emit('mcp-log', { ...entry, id: 'd', summary: 'Raté', ok: false, edit: false });
    expect(store.toasts().length).toBe(1);
    expect(store.selectedIds()).toEqual([]);
  });

  it('supprime la sélection avec Suppr, sans toucher à l’état local', async () => {
    store.select('c1');
    await settle();
    key('Delete');
    expect(backend.edits).toEqual([{ type: 'remove_clip', clip_id: 'c1' }]);
    expect(store.tracks()[0].clips.length).toBe(1);
  });

  it('colle une copie sans recouvrir l’original', async () => {
    store.select('c1');
    key('c', { ctrlKey: true });
    key('v', { ctrlKey: true });
    await settle();

    const [[action]] = backend.batches;
    expect(action).toMatchObject({ type: 'insert_clip', track_id: 't1', start: 2 });
    expect(store.selectedIds()).toEqual(['c9']);
  });

  it('supprime plusieurs clips en une seule fois', async () => {
    const two = state(2);
    const [clip] = two.project.tracks[0].clips;
    two.project.tracks[0].clips.push({ ...clip, id: 'c2', start: 4 });
    backend.emit('project-changed', two);

    key('a', { ctrlKey: true });
    await settle();
    expect(element.querySelector('k-inspector')?.textContent).toContain('2 clips sélectionnés');

    key('Delete', { shiftKey: true });
    expect(backend.batches).toEqual([
      [
        { type: 'remove_clip', clip_id: 'c2', ripple: true },
        { type: 'remove_clip', clip_id: 'c1', ripple: true },
      ],
    ]);
  });

  it('règle la cadence du projet', async () => {
    const select = element.querySelector('select[aria-label="Cadence"]') as HTMLSelectElement;
    expect(select.value).toBe('30');
    select.value = '60';
    select.dispatchEvent(new Event('change'));
    expect(backend.edits).toEqual([{ type: 'set_project', fps: 60 }]);
  });

  it('active la finition du projet, ses whooshs compris', async () => {
    const box = [
      ...element.querySelectorAll('.finish input[type="checkbox"]'),
    ][0] as HTMLInputElement;
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event('change'));
    expect(backend.finishes).toEqual([DEFAULT_FINISH]);

    const finished = state(2);
    finished.project.finish = { ...DEFAULT_FINISH };
    backend.emit('project-changed', finished);
    await settle();

    const words = element.querySelector('input[aria-label="Mots à punch"]') as HTMLInputElement;
    words.value = 'secret, gratuit ,';
    words.dispatchEvent(new Event('change'));
    expect(backend.finishes[1]?.punch_words).toEqual(['secret', 'gratuit']);
  });

  it('coupe la vidéo depuis ses paroles', async () => {
    const tab = [...element.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
    tab.find((t) => t.textContent?.includes('Paroles'))?.click();
    await settle();

    const page = element.querySelector('k-transcript') as HTMLElement;
    expect(page.textContent).toContain('voilà.');
    const buttons = [...page.querySelectorAll<HTMLButtonElement>('button')];

    buttons.find((b) => b.textContent?.includes('hésitation'))?.click();
    buttons.find((b) => b.textContent?.includes('1,4 s'))?.click();

    expect(backend.edits).toEqual([
      { type: 'cut_ranges', ranges: [{ start: 0.6, end: 0.95 }] },
      { type: 'cut_ranges', ranges: [{ start: 1.02, end: 2.38 }] },
    ]);
  });

  it('corrige des mots mal entendus', async () => {
    const tab = [...element.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
    tab.find((t) => t.textContent?.includes('Paroles'))?.click();
    await settle();

    const page = element.querySelector('k-transcript .page') as HTMLElement;
    const words = [...page.querySelectorAll('.word')];
    const press = (word: Element, shiftKey = false) => {
      document.elementFromPoint = () => word;
      page.dispatchEvent(new PointerEvent('pointerdown', { button: 0, shiftKey }));
      page.dispatchEvent(new PointerEvent('pointerup'));
    };

    press(words[1]);
    press(words[2], true);
    page.dispatchEvent(new MouseEvent('dblclick'));
    await settle();

    const form = element.querySelector('k-transcript form') as HTMLFormElement;
    const [text, all] = [...form.querySelectorAll('input')];
    expect(text.value).toBe('euh voilà.');

    text.value = ' Wave. ';
    all.checked = true;
    form.dispatchEvent(new Event('submit', { cancelable: true }));
    await settle();

    expect(backend.reworded).toEqual([
      { media_id: 'v1', index: 5, count: 2, text: 'Wave.', everywhere: true },
    ]);
    expect(element.querySelector('k-transcript form')).toBeNull();
    expect(store.toasts()[0].message).toBe('2 passages corrigés');
  });

  it('transcrit avec les noms propres, et les retient', async () => {
    store.dialog.set('transcribe');
    await settle();

    const dialog = element.querySelector('k-transcribe-dialog') as HTMLElement;
    expect(dialog.textContent).toContain('seront perdues');

    const [names, script] = [...dialog.querySelectorAll('textarea')];
    names.value = 'Moov Money, Wave';
    names.dispatchEvent(new Event('input'));
    script.value = 'Bonjour à tous';
    script.dispatchEvent(new Event('input'));
    await settle();

    (dialog.querySelector('.primary') as HTMLButtonElement).click();
    await settle();

    const vocabulary = ['Moov Money', 'Wave'];
    expect(backend.transcribed).toEqual([
      [{ language: null, vocabulary, script: 'Bonjour à tous' }, true],
    ]);

    await store.transcribeTimeline();
    expect(backend.transcribed[1]).toEqual([{ language: null, vocabulary, script: null }, false]);
  });

  it('refait les sous-titres d’une scène seulement', async () => {
    const button = [...element.querySelectorAll<HTMLButtonElement>('k-timeline .btn')].find(
      (b) => b.textContent?.trim() === 'Sous-titres',
    );
    button?.click();
    await settle();
    expect(backend.captioned).toBe(1);

    const captioned = state(2, 1);
    captioned.project.tracks[0].role = 'captions';
    backend.emit('project-changed', captioned);
    TestBed.inject(Playback).seek(1.5);
    button?.click();
    await settle();

    const items = [...element.querySelectorAll<HTMLButtonElement>('k-menu-popup button')];
    expect(items[0].disabled).toBe(true);
    items.find((i) => i.textContent?.includes('Scène 1'))?.click();

    expect(backend.redone).toEqual([[1, 3]]);
    expect(backend.captioned).toBe(1);
  });

  it('remplace un clip ou une scène depuis la médiathèque', async () => {
    const full = state(2);
    const film = { id: 'a', path: 'media/a.mp4', duration: 9, width: 1080, height: 1920 };
    const short = { ...film, id: 'b', path: 'media/b.mp4', duration: 0.6 };
    full.project.media = [film, short] as MediaItem[];
    full.project.tracks[1].clips = [
      { ...full.project.tracks[0].clips[0], id: 'c2', media_id: 'a', text: null },
    ];
    backend.emit('project-changed', full);
    TestBed.inject(Playback).seek(1.2);
    store.select('c2');
    await settle();

    const item = (media: number, label: string) => {
      element
        .querySelectorAll('k-media-library li')
        [media].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
      return settle().then(() =>
        [...element.querySelectorAll<HTMLButtonElement>('k-menu-popup button')].find((b) =>
          b.textContent?.includes(label),
        ),
      );
    };

    expect((await item(0, 'Remplacer le clip choisi'))?.disabled).toBe(true);
    (await item(1, 'Remplacer le clip choisi'))?.click();
    (await item(0, 'l’image de la scène « Scène 1 »'))?.click();
    (await item(1, 'au ralenti'))?.click();

    const scene = { type: 'replace_range', start: 1, end: 2 };
    expect(backend.edits).toEqual([
      { type: 'replace_media', clip_id: 'c2', media_id: 'b' },
      { ...scene, media_id: 'a', fit: 'trim' },
      { ...scene, media_id: 'b', fit: 'stretch' },
    ]);

    (await item(1, 'corbeille'))?.click();
    await settle();
    expect(backend.deleted).toEqual([]);
    (element.querySelector('dialog .primary') as HTMLButtonElement).click();
    await settle();
    expect(backend.deleted).toEqual(['b']);
  });

  it('montre où la musique couvre la voix, et la baisse', async () => {
    const loud = state(2);
    const [clip] = loud.project.tracks[0].clips;
    loud.project.tracks[1] = {
      ...loud.project.tracks[1],
      kind: 'audio',
      role: 'music',
      clips: [{ ...clip, id: 'm', text: null, volume_db: -4 }],
    };
    backend.emit('project-changed', loud);
    backend.mix = {
      step: 1,
      voice_db: [-20, -18],
      music_db: [-23, -40],
      while_speaking: { voice_db: -19, music_db: -30, margin_db: 11 },
      masked: [{ start: 0, end: 1, margin_db: 3 }],
    };

    store.dialog.set('mix');
    await settle();
    await settle();

    const dialog = element.querySelector('k-mix-dialog') as HTMLElement;
    expect(dialog.textContent).toContain('à un endroit');
    expect(dialog.textContent).toContain('écart de 3,0 dB');

    backend.mix = { ...backend.mix, masked: [] };
    const lower = dialog.querySelector('.primary') as HTMLButtonElement;
    expect(lower.textContent).toContain('Baisser la musique de 7 dB');
    lower.click();
    await settle();
    await settle();

    expect(backend.edits).toEqual([{ type: 'set_audio', clip_id: 'm', volume_db: -11 }]);
    expect(dialog.textContent).toContain('partout');
    expect(dialog.querySelector('.primary')).toBeNull();
  });

  it('exporte avec le débit choisi', async () => {
    store.dialog.set('export');
    await settle();

    const dialog = element.querySelector('k-export-dialog') as HTMLElement;
    const start = [...dialog.querySelectorAll<HTMLButtonElement>('.primary')].at(-1);
    start?.click();
    await settle();

    const rate = dialog.querySelector('select') as HTMLSelectElement;
    rate.value = '8';
    rate.dispatchEvent(new Event('change'));
    start?.click();
    await settle();

    expect(backend.exports[0].bitrate_mbps).toBeUndefined();
    expect(backend.exports[1].bitrate_mbps).toBe(8);
  });

  it('mesure une règle proposée par Claude sur le banc d’essai avant de l’accepter', async () => {
    const tab = [...element.querySelectorAll<HTMLButtonElement>('[role=tab]')].find((b) =>
      b.textContent?.includes('Skills'),
    );
    tab?.click();
    await settle();

    const panel = element.querySelector('k-skills-panel') as HTMLElement;
    expect(panel.textContent).toContain('Nothing under 48 px');
    const accept = panel.querySelector<HTMLButtonElement>('.actions .primary');
    expect(accept?.disabled).toBe(true);

    panel.querySelector<HTMLButtonElement>('.actions .btn')?.click();
    await settle();
    expect(panel.querySelector('.bench')?.textContent).toContain('80');
    expect(panel.querySelector('.bench')?.textContent).toContain('Non vérifié · Mixage');

    accept?.click();
    await settle();
    expect(backend.accepted).toEqual([[1, 'démo 92 → 80']]);
  });

  it('vérifie le montage avant l’export et mène au passage en cause', async () => {
    store.dialog.set('export');
    await settle();

    const dialog = element.querySelector('k-export-dialog') as HTMLElement;
    const check = [...dialog.querySelectorAll<HTMLButtonElement>('.review .btn')][0];
    check.click();
    await settle();

    expect(dialog.querySelector('.score')?.textContent).toContain('84/100');
    const issues = dialog.querySelectorAll<HTMLButtonElement>('.issue .link');
    expect(issues.length).toBe(2);
    expect(issues[0].textContent).toContain('Texte trop petit');

    issues[0].click();
    expect(TestBed.inject(Playback).playhead()).toBe(2);
  });

  it('garde une allure de sous-titres et la donne à tous', async () => {
    const captioned = state(2);
    captioned.project.tracks[0].role = 'captions';
    backend.emit('project-changed', captioned);
    store.select('c1');
    await settle();

    const section = element.querySelector('k-captions') as HTMLElement;
    const name = section.querySelector('input') as HTMLInputElement;
    name.value = 'Ma chaîne';
    name.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    await settle();
    await settle();

    const saved = section.querySelector('.name') as HTMLButtonElement;
    expect(saved.textContent?.trim()).toBe('Ma chaîne');
    saved.click();
    expect(backend.restyled[0]).toMatchObject({ size: 84, color: '#FFFFFF' });
  });

  it('discute avec Claude', async () => {
    const tab = [...element.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
    tab.find((t) => t.textContent?.includes('Claude'))?.click();
    await settle();

    const field = element.querySelector('k-chat textarea') as HTMLTextAreaElement;
    field.value = 'Coupe les silences';
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    await settle();
    expect(backend.messages).toEqual(['Coupe les silences']);
    expect(field.value).toBe('');

    backend.emit('chat-event', { kind: 'tool', name: 'detect_silences' });
    backend.emit('chat-event', { kind: 'tool', name: 'cut_ranges' });
    backend.emit('chat-event', { kind: 'tool', name: 'cut_ranges' });
    backend.emit('chat-event', { kind: 'text', text: 'Trois silences coupés.' });
    backend.emit('chat-event', { kind: 'done', error: null });
    await settle();

    const page = element.querySelector('k-chat') as HTMLElement;
    expect(page.textContent).toContain('detect_silences, cut_ranges ×2');
    expect(page.textContent).toContain('Trois silences coupés.');
    expect(page.textContent).not.toContain('Claude travaille');
  });

  it('pose une image clé à la tête de lecture', async () => {
    store.select('c1');
    await settle();
    (element.querySelector('[aria-label="Image clé : Opacité"]') as HTMLButtonElement).click();

    expect(backend.edits).toEqual([
      {
        type: 'set_keyframes',
        clip_id: 'c1',
        property: 'opacity',
        keyframes: [{ time: 0, value: 1, easing: 'ease' }],
      },
    ]);
  });

  it('demande avant de retirer un média utilisé', async () => {
    const media = { id: 'm1', path: 'media/a.mp4' } as MediaItem;
    const used = state(2);
    used.project.tracks[0].clips[0].media_id = 'm1';
    backend.emit('project-changed', used);

    store.removeMedia(media);
    expect(backend.edits).toEqual([]);

    await settle();
    (element.querySelector('dialog .primary') as HTMLButtonElement).click();
    expect(backend.edits).toEqual([{ type: 'remove_media', media_id: 'm1', remove_clips: true }]);
  });

  it('n’annule que s’il y a quelque chose à annuler', async () => {
    key('z', { ctrlKey: true });
    expect(backend.undone).toBe(0);
    backend.emit('project-changed', { ...state(2), undo_label: 'Couper' });
    key('z', { ctrlKey: true });
    expect(backend.undone).toBe(1);
  });

  it('ne réagit pas aux raccourcis pendant la saisie', async () => {
    store.select('c1');
    await settle();
    element
      .querySelector('textarea')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    expect(backend.edits).toEqual([]);
  });

  it('modifie un texte depuis l’inspecteur', async () => {
    store.select('c1');
    await settle();
    const area = element.querySelector('textarea') as HTMLTextAreaElement;
    area.value = 'Salut';
    area.dispatchEvent(new Event('change'));
    expect(backend.edits).toEqual([{ type: 'update_text', clip_id: 'c1', content: 'Salut' }]);
  });

  const sizeField = () =>
    element.querySelector('input[aria-label="Taille du texte"]') as HTMLInputElement;

  it('règle un nombre en le faisant glisser, en une seule modification', async () => {
    store.select('c1');
    await settle();

    const field = sizeField();
    field.setPointerCapture = () => undefined;
    const pointer = (type: string, clientX: number) =>
      field.dispatchEvent(new PointerEvent(type, { clientX, button: 0, bubbles: true }));

    pointer('pointerdown', 100);
    pointer('pointermove', 115);
    pointer('pointermove', 130);
    expect(backend.edits).toEqual([]);

    pointer('pointerup', 130);
    expect(backend.edits).toEqual([{ type: 'update_text', clip_id: 'c1', size: 94 }]);
  });

  it('borne un nombre saisi et refuse ce qui n’en est pas un', async () => {
    store.select('c1');
    await settle();

    const type = (text: string) => {
      const field = sizeField();
      field.value = text;
      field.dispatchEvent(new Event('change'));
    };

    type('gros');
    expect(sizeField().value).toBe('84');
    expect(backend.edits).toEqual([]);

    type('61,5');
    type('9999');
    expect(backend.edits).toEqual([
      { type: 'update_text', clip_id: 'c1', size: 61.5 },
      { type: 'update_text', clip_id: 'c1', size: 400 },
    ]);
  });

  it('montre les réglages dès qu’un clip est sélectionné', async () => {
    const tab = Array.from(element.querySelectorAll<HTMLElement>('[role=tab]'))[2];
    tab.click();
    await settle();
    expect(element.querySelector('k-mcp-journal')).not.toBeNull();

    store.select('c1');
    await settle();
    expect(element.querySelector('k-inspector')).not.toBeNull();
  });

  it('transmet la réponse à une demande de confirmation', async () => {
    backend.emit('confirm-request', {
      id: 'r1',
      title: 'Exporter ?',
      detail: 'Shorts',
      can_always_accept: false,
    });
    await settle();
    expect(element.querySelector('dialog')?.textContent).toContain('Exporter ?');
    expect(element.querySelector('dialog')?.textContent).not.toContain('Toujours accepter');
    (element.querySelector('dialog .primary') as HTMLButtonElement).click();
    await settle();
    expect(backend.answers).toEqual([['r1', true]]);
    expect(element.querySelector('dialog')).toBeNull();
  });

  it('crée un projet à partir d’un modèle et enregistre le sien', async () => {
    (element.querySelector('k-top-bar button') as HTMLButtonElement).click();
    await settle();

    const page = element.querySelector('k-project-dialog') as HTMLElement;
    expect(page.textContent).toContain('Tutoriel');

    const input = page.querySelector('.save input') as HTMLInputElement;
    input.value = 'Mes recettes';
    (page.querySelector('.save button') as HTMLButtonElement).click();
    await settle();
    expect(backend.savedTemplates).toEqual(['Mes recettes']);

    (page.querySelector('.template') as HTMLButtonElement).click();
    await settle();
    expect(backend.created).toEqual(['tutorial']);
    expect(element.querySelector('k-project-dialog')).toBeNull();
  });

  it('propose la nouvelle version et l’installe après confirmation', async () => {
    backend.update = { version: '0.2.0', notes: 'Plus rapide.' };
    await store.init();
    await settle();

    const button = element.querySelector('k-top-bar .update') as HTMLButtonElement;
    expect(button.textContent).toContain('Kadra 0.2.0 est disponible');

    button.click();
    await settle();
    expect(store.question()?.detail).toBe('Plus rapide.');

    store.question()?.action();
    await settle();
    expect(backend.installs).toBe(1);
  });

  it('prépare la publication et vérifie la vidéo', async () => {
    store.dialog.set('publish');
    await settle();

    const page = element.querySelector('k-publish-dialog') as HTMLElement;
    expect(page.textContent).toContain('Format vertical 9:16');
    expect(page.textContent).toContain('Pas encore de titre');
    expect(page.textContent).toContain('Exportez d’abord la vidéo.');

    const title = page.querySelector('input') as HTMLInputElement;
    title.value = '  Trois astuces  ';
    title.dispatchEvent(new Event('blur'));
    await settle();
    expect(backend.edits.at(-1)).toEqual({ type: 'set_publish', title: '  Trois astuces  ' });
  });

  it('donne la configuration de Claude avec le jeton', async () => {
    store.dialog.set('mcp');
    await settle();
    const text = element.querySelector('k-mcp-dialog')?.textContent ?? '';
    expect(text).toContain('"KADRA_AUTH": "Bearer T"');
    expect(text).toContain('claude mcp add --transport http kadra http://127.0.0.1:7717/mcp');
  });

  it('pose une scène remplie dans la fenêtre', async () => {
    const button = [...element.querySelectorAll<HTMLButtonElement>('k-timeline .btn')].find((b) =>
      b.textContent?.includes('Scène'),
    );
    button?.click();
    await settle();

    const dialog = element.querySelector('k-scene-dialog') as HTMLElement;
    const title = dialog.querySelector('textarea') as HTMLTextAreaElement;
    title.value = 'Mon titre';
    title.dispatchEvent(new Event('input'));

    const theme = dialog.querySelector('select') as HTMLSelectElement;
    expect([...theme.options].map((o) => o.value)).toEqual(['', 'Essai']);
    theme.value = 'Essai';
    theme.dispatchEvent(new Event('change'));
    await settle();

    (dialog.querySelector('.primary') as HTMLButtonElement).click();
    await settle();

    expect(JSON.stringify(backend.scenes[0].scene)).toContain('Mon titre');
    expect(backend.scenes[0]).toMatchObject({ theme: 'Essai', start: 0 });
    expect(store.selectedIds()).toEqual(['c1']);
    expect(store.dialog()).toBeNull();
  });

  /** Montage dont le clip c1 montre cette scène. */
  function withScene(recipe: SceneRecipe): void {
    const next = state(50, 2);
    next.project.media = [{ id: 'm', path: 'media/scene.mov', scene: recipe } as MediaItem];
    Object.assign(next.project.tracks[0].clips[0], { text: null, media_id: 'm' });
    backend.emit('project-changed', next);
  }

  async function redraw(): Promise<HTMLElement> {
    const dialog = element.querySelector('k-scene-dialog') as HTMLElement;
    (dialog.querySelector('.primary') as HTMLButtonElement).click();
    await settle();
    return dialog;
  }

  it('rouvre une scène posée avec ses champs', async () => {
    const look = { theme: 'Essai', brand: '', accent: '#ffb454', card: '#545c82', keep: false };
    withScene({
      name: 'list',
      scene: {},
      form: {
        model: 'list',
        values: { title: 'Mes points', items: 'Un' },
        word: 'banque',
        look: { ...look, background: 'theme' },
      },
    });
    store.openScenes('c1');
    await settle();

    const items = element.querySelector('k-scene-dialog textarea') as HTMLTextAreaElement;
    expect(items.value).toBe('Un');
    items.value = 'Un\nDeux';
    items.dispatchEvent(new Event('input'));
    await redraw();

    const [id, change] = backend.redrawn[0];
    expect(id).toBe('c1');
    expect(change).toMatchObject({ theme: 'Essai', form: { model: 'list', word: 'banque' } });
    expect(JSON.stringify(change.scene)).toContain('Deux');
    expect(store.editedScene()).toBeNull();
  });

  it('corrige les textes d’une scène de Claude', async () => {
    withScene({ name: 'x', scene: { children: [{ type: 'text', text: 'Bonjor', size: 90 }] } });
    store.openScenes('c1');
    await settle();

    expect(element.querySelector('k-scene-dialog .models')).toBeNull();
    const text = element.querySelector('k-scene-dialog textarea') as HTMLTextAreaElement;
    text.value = 'Bonjour';
    text.dispatchEvent(new Event('input'));
    await redraw();

    const children = [{ type: 'text', text: 'Bonjour', size: 90 }];
    expect(backend.redrawn[0][1]).toMatchObject({ scene: { children }, theme: null });
  });

  it("dit dans l'aperçu qu'un mot n'est pas prononcé", async () => {
    backend.reelError = "« banque » n'est pas dit pendant la scène (voir get_transcript)";
    store.dialog.set('scenes');
    await settle();
    await new Promise((done) => setTimeout(done, 350));
    await settle();

    const dialog = element.querySelector('k-scene-dialog') as HTMLElement;
    const problem = dialog.querySelector('.problem')?.textContent;
    expect(problem).toBe("« banque » n'est pas dit pendant la scène");
    expect((dialog.querySelector('.primary') as HTMLButtonElement).disabled).toBe(true);
    expect(store.toasts()).toEqual([]);
  });
});
