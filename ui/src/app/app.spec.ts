import { TestBed } from '@angular/core/testing';

import { App } from './app';
import { Backend, Events } from './core/backend';
import { EditIntent, ProjectState } from './core/models';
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
    transition: null,
    text: {
      animation: 'none' as const,
      highlight_color: '#FFD400',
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
  readonly answers: [string, boolean][] = [];
  undone = 0;

  on = (event: string, handler: (payload: never) => void) => {
    this.handlers.set(event, handler);
    return Promise.resolve();
  };

  emit<K extends keyof Events>(event: K, payload: Events[K]): void {
    this.handlers.get(event)?.(payload as never);
  }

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

  undo = () => {
    this.undone++;
    return Promise.resolve('');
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
    expect(element.querySelector('k-inspector')?.textContent).toContain('1080×1920 · 30 i/s');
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

  it('supprime la sélection avec Suppr, sans toucher à l’état local', async () => {
    store.selectedId.set('c1');
    await settle();
    key('Delete');
    expect(backend.edits).toEqual([{ type: 'remove_clip', clip_id: 'c1' }]);
    expect(store.tracks()[0].clips.length).toBe(1);
  });

  it('n’annule que s’il y a quelque chose à annuler', async () => {
    key('z', { ctrlKey: true });
    expect(backend.undone).toBe(0);
    backend.emit('project-changed', { ...state(2), undo_label: 'Couper' });
    key('z', { ctrlKey: true });
    expect(backend.undone).toBe(1);
  });

  it('ne réagit pas aux raccourcis pendant la saisie', async () => {
    store.selectedId.set('c1');
    await settle();
    element
      .querySelector('textarea')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    expect(backend.edits).toEqual([]);
  });

  it('modifie un texte depuis l’inspecteur', async () => {
    store.selectedId.set('c1');
    await settle();
    const area = element.querySelector('textarea') as HTMLTextAreaElement;
    area.value = 'Salut';
    area.dispatchEvent(new Event('change'));
    expect(backend.edits).toEqual([{ type: 'update_text', clip_id: 'c1', content: 'Salut' }]);
  });

  const sizeField = () =>
    element.querySelector('input[aria-label="Taille du texte"]') as HTMLInputElement;

  it('règle un nombre en le faisant glisser, en une seule modification', async () => {
    store.selectedId.set('c1');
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
    store.selectedId.set('c1');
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
    const tab = Array.from(element.querySelectorAll<HTMLElement>('[role=tab]'))[1];
    tab.click();
    await settle();
    expect(element.querySelector('k-mcp-journal')).not.toBeNull();

    store.selectedId.set('c1');
    await settle();
    expect(element.querySelector('k-inspector')).not.toBeNull();
  });

  it('transmet la réponse à une demande de confirmation', async () => {
    backend.emit('confirm-request', { id: 'r1', title: 'Exporter ?', detail: 'Shorts' });
    await settle();
    expect(element.querySelector('dialog')?.textContent).toContain('Exporter ?');
    (element.querySelector('dialog .primary') as HTMLButtonElement).click();
    await settle();
    expect(backend.answers).toEqual([['r1', true]]);
    expect(element.querySelector('dialog')).toBeNull();
  });

  it('donne la configuration de Claude avec le jeton', async () => {
    store.dialog.set('mcp');
    await settle();
    const text = element.querySelector('k-mcp-dialog')?.textContent ?? '';
    expect(text).toContain('"KADRA_AUTH": "Bearer T"');
    expect(text).toContain('claude mcp add --transport http kadra http://127.0.0.1:7717/mcp');
  });
});
