import {
  Component,
  computed,
  DestroyRef,
  ElementRef,
  inject,
  signal,
  viewChild,
} from '@angular/core';

import { formatTime } from './core/models';
import { Playback } from './core/playback';
import { EditorStore } from './core/store';
import { nearestFree } from './core/timeline-math';
import { Modal } from './modal';
import { t, T } from './core/i18n';

const SPEED = 'kadra.prompter-speed';

type Phase = 'ready' | 'count' | 'recording' | 'saving';

/** Enregistrement de la voix, texte au prompteur. */
@Component({
  selector: 'k-recorder',
  imports: [T, Modal],
  templateUrl: './recorder.html',
  styleUrl: './recorder.css',
})
export class Recorder {
  protected readonly store = inject(EditorStore);
  private readonly playback = inject(Playback);
  private readonly prompter = viewChild<ElementRef<HTMLElement>>('prompter');

  protected readonly phase = signal<Phase>('ready');
  protected readonly count = signal(3);
  protected readonly elapsed = signal(0);
  protected readonly level = signal(0);
  protected readonly error = signal<string | null>(null);

  protected readonly script = signal(this.store.project()?.script ?? '');
  protected readonly speed = signal(Number(localStorage.getItem(SPEED)) || 140);
  protected readonly withVideo = signal(this.store.duration() > 0);

  protected readonly time = formatTime;
  protected readonly paragraphs = computed(() =>
    this.script()
      .split(/\n\s*\n/)
      .map((p) => p.trim())
      .filter(Boolean),
  );

  private stream: MediaStream | null = null;
  private audio: AudioContext | null = null;
  private recorder: MediaRecorder | null = null;
  private chunks: Blob[] = [];
  private frame = 0;
  private started = 0;
  private start = 0;

  /** Défilement du prompteur, en pixels. */
  private offset = 0;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.release());
  }

  protected setSpeed(value: number): void {
    this.speed.set(value);
    localStorage.setItem(SPEED, String(value));
  }

  /** Le texte appartient au projet : Claude peut l'écrire, et il est sauvegardé. */
  protected saveScript(): void {
    if (this.script() !== (this.store.project()?.script ?? '')) {
      void this.store.edit({ type: 'set_script', script: this.script() });
    }
  }

  protected async begin(): Promise<void> {
    this.saveScript();
    this.error.set(null);

    try {
      this.stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
    } catch {
      this.error.set(t('Micro introuvable ou refusé : vérifiez les réglages de confidentialité.'));
      return;
    }

    this.listen(this.stream);
    this.phase.set('count');

    for (const n of [3, 2, 1]) {
      this.count.set(n);
      await new Promise((done) => setTimeout(done, 800));
      if (this.phase() !== 'count') return;
    }

    this.record(this.stream);
  }

  private record(stream: MediaStream): void {
    this.chunks = [];
    this.recorder = new MediaRecorder(stream, { mimeType: 'audio/webm;codecs=opus' });
    this.recorder.ondataavailable = (event) => this.chunks.push(event.data);
    this.recorder.start(1000);

    this.start = this.playback.playhead();
    this.started = performance.now();
    this.phase.set('recording');

    if (this.withVideo()) this.playback.play();
    else this.playback.pause();
  }

  /** Niveau du micro et défilement du texte, à chaque image. */
  private listen(stream: MediaStream): void {
    this.audio = new AudioContext();
    const analyser = this.audio.createAnalyser();
    analyser.fftSize = 1024;
    this.audio.createMediaStreamSource(stream).connect(analyser);

    const samples = new Float32Array(analyser.fftSize);
    let last = performance.now();

    const tick = (now: number) => {
      analyser.getFloatTimeDomainData(samples);
      const peak = samples.reduce((max, v) => Math.max(max, Math.abs(v)), 0);
      this.level.set(Math.max(peak, this.level() * 0.9));

      if (this.phase() === 'recording') {
        this.elapsed.set((now - this.started) / 1000);
        this.scroll((now - last) / 1000);
      }

      last = now;
      this.frame = requestAnimationFrame(tick);
    };

    this.frame = requestAnimationFrame(tick);
  }

  /** Le texte défile à la vitesse de lecture choisie, en mots par minute. */
  private scroll(seconds: number): void {
    const el = this.prompter()?.nativeElement;
    const words = this.script().split(/\s+/).filter(Boolean).length;
    if (!el || words === 0) return;

    const reading = (words / this.speed()) * 60;
    const distance = el.scrollHeight - el.clientHeight;
    this.offset = Math.min(distance, this.offset + (distance / reading) * seconds);
    el.scrollTop = this.offset;
  }

  protected wheel(event: WheelEvent): void {
    const el = this.prompter()?.nativeElement;
    if (el) this.offset = Math.max(0, Math.min(el.scrollHeight, this.offset + event.deltaY));
  }

  protected async stop(): Promise<void> {
    const recorder = this.recorder;
    if (!recorder) return;

    this.phase.set('saving');
    this.playback.pause();

    const done = new Promise((resolve) => (recorder.onstop = resolve));
    recorder.stop();
    await done;

    const blob = new Blob(this.chunks, { type: 'audio/webm' });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    this.release();

    const media = await this.store.addRecording(bytes);
    if (media) await this.place(media.id, media.duration);
    this.close();
  }

  /** Là où l'enregistrement a commencé, sur une piste voix libre à cet endroit. */
  private async place(mediaId: string, duration: number): Promise<void> {
    const start = this.start;
    const voice = () =>
      this.store
        .tracks()
        .find(
          (t) =>
            t.kind === 'audio' &&
            t.role === 'voice' &&
            !t.locked &&
            nearestFree(t.clips, null, start, duration) === start,
        );

    if (!voice()) {
      const added = await this.store.edit({ type: 'add_track', kind: 'audio', role: 'voice' });
      if (added) await this.store.reach(added.revision);
    }

    const track = voice();
    if (!track) return;

    const outcome = await this.store.edit({
      type: 'add_clip',
      media_id: mediaId,
      track_id: track.id,
      start,
    });

    if (outcome?.clip_id) this.store.select(outcome.clip_id);
    this.playback.seek(start);
  }

  protected cancel(): void {
    if (this.phase() === 'saving') return;

    this.recorder?.stop();
    this.playback.pause();
    this.close();
  }

  private close(): void {
    this.release();
    this.store.dialog.set(null);
  }

  private release(): void {
    cancelAnimationFrame(this.frame);
    this.stream?.getTracks().forEach((track) => track.stop());
    void this.audio?.close().catch(() => undefined);
    this.stream = null;
    this.audio = null;
  }
}
