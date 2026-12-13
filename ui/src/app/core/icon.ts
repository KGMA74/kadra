import { Component, computed, input } from '@angular/core';

/** Tracés 20×20, trait de 1,4. */
const PATHS = {
  play: 'M6 4l10 6-10 6z',
  pause: 'M6 4h3v12H6zM11 4h3v12h-3z',
  start: 'M4 4h2v12H4zM16 4v12l-9-6z',
  back: 'M12 5l-5 5 5 5',
  next: 'M8 5l5 5-5 5',
  down: 'M6 8l4 4 4-4',
  undo: 'M8 5L4 9l4 4M4 9h7a4 4 0 0 1 0 8H9',
  redo: 'M12 5l4 4-4 4M16 9H9a4 4 0 0 0 0 8h2',
  split: 'M10 2v16M7 6H2v8h5M13 6h5v8h-5',
  trash: 'M4 6h12M8 6V4h4v2M6 6l1 11h6l1-11',
  text: 'M5 6V4h10v2M10 4v12M8 16h4',
  mic: 'M8 3h4v8H8zM5 9a5 5 0 0 0 10 0M10 14v3M7 17h6',
  note: 'M8 15V4l8-1.5V13M8 15a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM16 13a2 2 0 1 1-4 0 2 2 0 0 1 4 0z',
  emoji: 'M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14M7 11.5a3.4 3.4 0 0 0 6 0M7.5 8h.01M12.5 8h.01',
  scene: 'M3 4h8v13H3zM6 14.5h2M15 3v5M12.5 5.5h5M15 11v3M13.5 12.5h3',
  magnet: 'M5 3v7a5 5 0 0 0 10 0V3h-3v7a2 2 0 0 1-4 0V3zM5 6h3M12 6h3',
  minus: 'M5 10h10',
  plus: 'M5 10h10M10 5v10',
  fit: 'M3 6v8M17 6v8M5 10h10M7 8l-2 2 2 2M13 8l2 2-2 2',
  sound: 'M4 8v4h3l4 3V5L7 8zM14 8a3 3 0 0 1 0 4',
  mute: 'M4 8v4h3l4 3V5L7 8zM14 8l3 4M17 8l-3 4',
  eye: 'M2 10s3-5 8-5 8 5 8 5-3 5-8 5-8-5-8-5zM10 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
  hidden: 'M2 10s3-5 8-5 8 5 8 5-3 5-8 5-8-5-8-5zM4 16L16 4',
  lock: 'M5 9h10v8H5zM7 9V6a3 3 0 0 1 6 0v3',
  unlock: 'M5 9h10v8H5zM7 9V6a3 3 0 0 1 5.8-1',
  folder: 'M3 5h5l2 2h7v9H3z',
  close: 'M5 5l10 10M15 5L5 15',
  more: 'M4.5 10h.01M10 10h.01M15.5 10h.01',
  track: 'M3 5h14M3 10h7M3 15h7M15 10v7M11.5 13.5h7',
  frame: 'M6 3h8v14H6zM6 6h8M6 13h8',
} as const;

/** Icônes pleines plutôt qu'au trait. */
const FILLED: readonly string[] = ['play', 'pause', 'start'];

export type IconName = keyof typeof PATHS;

@Component({
  selector: 'k-icon',
  template: `
    <svg viewBox="0 0 20 20" [attr.width]="size()" [attr.height]="size()" aria-hidden="true">
      <path
        [attr.d]="path()"
        [attr.fill]="filled() ? 'currentColor' : 'none'"
        [attr.stroke]="filled() ? 'none' : 'currentColor'"
        stroke-width="1.4"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  `,
  styles: `
    :host {
      display: inline-flex;
      flex: none;
    }
  `,
})
export class Icon {
  readonly name = input.required<IconName>();
  readonly size = input(16);

  protected readonly path = computed(() => PATHS[this.name()]);
  protected readonly filled = computed(() => FILLED.includes(this.name()));
}
