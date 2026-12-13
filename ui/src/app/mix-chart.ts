import { Component, computed, input, output, signal } from '@angular/core';

import { T } from './core/i18n';
import { FLOOR } from './core/mix';
import { formatTime, MixReport } from './core/models';

const WIDTH = 600;
const HEIGHT = 150;

/** Niveaux de la voix et de la musique au fil du montage. Un clic y mène la lecture. */
@Component({
  selector: 'k-mix-chart',
  imports: [T],
  template: `
    <div class="legend">
      <span><i class="voice"></i>{{ 'Voix' | t }}</span>
      <span><i class="music"></i>{{ 'Musique' | t }}</span>
      @if (report().masked.length > 0) {
        <span><i class="masked"></i>{{ 'La musique couvre la voix' | t }}</span>
      }
    </div>

    <div class="plot">
      <svg
        role="img"
        preserveAspectRatio="none"
        [attr.aria-label]="'Niveaux de la voix et de la musique' | t"
        [attr.viewBox]="box"
        (pointermove)="follow($event)"
        (pointerleave)="index.set(null)"
        (click)="pick()"
      >
        @for (m of report().masked; track m.start) {
          <rect
            class="masked"
            y="0"
            [attr.x]="x(m.start)"
            [attr.width]="x(m.end) - x(m.start)"
            [attr.height]="height"
          />
        }
        @for (level of grid; track level) {
          <line class="grid" x1="0" [attr.x2]="width" [attr.y1]="y(level)" [attr.y2]="y(level)" />
        }
        <path class="music" [attr.d]="music()" />
        <path class="voice" [attr.d]="voice()" />
        @if (at(); as point) {
          <line class="cross" y1="0" [attr.x1]="point.x" [attr.x2]="point.x" [attr.y2]="height" />
        }
      </svg>

      @for (level of grid; track level) {
        <span class="tick num" [style.top.%]="(y(level) / height) * 100">{{ level }} dB</span>
      }

      @if (at(); as point) {
        <div class="tip num" [class.left]="point.x > width / 2" [style.left.%]="point.percent">
          <span class="muted">{{ time(point.time) }}</span>
          <span
            ><i class="voice"></i><b>{{ decibels(point.voice) }}</b> {{ 'Voix' | t }}</span
          >
          <span
            ><i class="music"></i><b>{{ decibels(point.music) }}</b> {{ 'Musique' | t }}</span
          >
        </div>
      }
    </div>

    <div class="times num muted">
      <span>{{ time(0) }}</span>
      <span>{{ time(duration()) }}</span>
    </div>
  `,
  styles: `
    :host {
      --voice: #199e70;
      --music: #9085e9;
      display: block;
    }

    .legend {
      display: flex;
      gap: 16px;
      margin-bottom: 8px;
    }

    .legend span,
    .tip span {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    i {
      width: 12px;
      height: 2px;
    }

    i.voice {
      background: var(--voice);
    }

    i.music {
      background: var(--music);
    }

    i.masked {
      height: 10px;
      background: rgb(255 122 107 / 0.3);
    }

    /* Marge des niveaux, hors des courbes. */
    .plot,
    .times {
      margin-left: 42px;
    }

    .plot {
      position: relative;
      border-radius: var(--radius);
      background: var(--well);
    }

    svg {
      display: block;
      width: 100%;
      height: 150px;
      cursor: pointer;
    }

    path {
      fill: none;
      stroke-width: 2;
      stroke-linecap: round;
      stroke-linejoin: round;
      vector-effect: non-scaling-stroke;
    }

    path.voice {
      stroke: var(--voice);
    }

    path.music {
      stroke: var(--music);
    }

    rect {
      fill: rgb(255 122 107 / 0.22);
    }

    line {
      vector-effect: non-scaling-stroke;
    }

    .grid {
      stroke: var(--line);
    }

    .cross {
      stroke: var(--muted);
    }

    .tick {
      position: absolute;
      right: calc(100% + 6px);
      translate: 0 -50%;
      white-space: nowrap;
      color: var(--muted);
      font-size: 10px;
      pointer-events: none;
    }

    .tip {
      position: absolute;
      top: 6px;
      display: grid;
      gap: 2px;
      margin-left: 8px;
      padding: 6px 8px;
      border: 1px solid #3a3a3a;
      border-radius: var(--radius);
      background: #232323;
      white-space: nowrap;
      pointer-events: none;
    }

    .tip.left {
      margin-left: -8px;
      translate: -100%;
    }

    .times {
      display: flex;
      justify-content: space-between;
      margin-top: 4px;
      font-size: 11px;
    }
  `,
})
export class MixChart {
  readonly report = input.required<MixReport>();
  readonly duration = input.required<number>();
  readonly seek = output<number>();

  protected readonly width = WIDTH;
  protected readonly height = HEIGHT;
  protected readonly box = `0 0 ${WIDTH} ${HEIGHT}`;
  protected readonly grid = [-20, -40];
  protected readonly time = formatTime;

  protected readonly index = signal<number | null>(null);

  /** Instant sous la souris, et ses niveaux. */
  protected readonly at = computed(() => {
    const index = this.index();
    if (index === null) return null;

    const { step, voice_db = [], music_db = [] } = this.report();
    const time = Math.min((index + 0.5) * step, this.duration());

    return {
      time: index * step,
      x: this.x(time),
      percent: (time / this.duration()) * 100,
      voice: voice_db[index] ?? FLOOR,
      music: music_db[index] ?? FLOOR,
    };
  });

  protected readonly voice = computed(() => this.path(this.report().voice_db ?? []));
  protected readonly music = computed(() => this.path(this.report().music_db ?? []));

  protected x(time: number): number {
    return (time / this.duration()) * WIDTH;
  }

  protected y(level: number): number {
    return (level / FLOOR) * HEIGHT;
  }

  /** Un silence coupe la ligne : il n'a pas de niveau. */
  private path(levels: readonly number[]): string {
    const { step } = this.report();
    let drawing = false;

    return levels
      .map((level, i) => {
        if (level <= FLOOR) {
          drawing = false;
          return '';
        }

        const command = drawing ? 'L' : 'M';
        drawing = true;
        const time = Math.min((i + 0.5) * step, this.duration());

        // Un point isolé reste visible grâce aux bouts arrondis.
        return `${command}${this.x(time).toFixed(1)} ${this.y(level).toFixed(1)}h0`;
      })
      .join('');
  }

  protected follow(event: PointerEvent): void {
    const { left, width } = (event.currentTarget as Element).getBoundingClientRect();
    const time = ((event.clientX - left) / width) * this.duration();

    this.index.set(Math.max(0, Math.floor(time / this.report().step)));
  }

  protected pick(): void {
    const point = this.at();
    if (point) this.seek.emit(point.time);
  }

  protected decibels(level: number): string {
    return level <= FLOOR ? '—' : `${Math.round(level)} dB`;
  }
}
