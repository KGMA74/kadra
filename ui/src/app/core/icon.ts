import { Component, computed, input } from '@angular/core';

/** Tracés 20×20, trait de 1,5. */
const PATHS = {
  play: 'M6 4l10 6-10 6z',
  pause: 'M7 4v12M13 4v12',
  start: 'M5 4v12M16 4l-8 6 8 6z',
  undo: 'M8 5L4 9l4 4M4 9h7a4 4 0 0 1 0 8H9',
  redo: 'M12 5l4 4-4 4M16 9H9a4 4 0 0 0 0 8h2',
  split: 'M10 2v16M3 7h4v6H3M17 7h-4v6h4',
  trash: 'M4 6h12M8 6V4h4v2M6 6l1 11h6l1-11',
  text: 'M5 6V4h10v2M10 4v12M8 16h4',
  magnet: 'M5 3v7a5 5 0 0 0 10 0V3M5 6h3V3M15 6h-3V3M8 6v4a2 2 0 0 0 4 0V6',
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
  frame: 'M6 3h8v14H6zM6 6h8M6 13h8',
  check: 'M4 10l4 4 8-8',
  captions: 'M2 5h16v10H2zM5 11h4M11 11h4M5 8h2M9 8h6',
  voice: 'M10 3a2 2 0 0 1 2 2v4a2 2 0 0 1-4 0V5a2 2 0 0 1 2-2zM5 9a5 5 0 0 0 10 0M10 14v3',
  silence: 'M2 10h3M15 10h3M7 6v8M13 6v8M10 9v2',
} as const;

export type IconName = keyof typeof PATHS;

@Component({
  selector: 'k-icon',
  template: `
    <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
      <path
        [attr.d]="path()"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  `,
  styles: `
    :host {
      display: inline-flex;
    }
  `,
})
export class Icon {
  readonly name = input.required<IconName>();
  protected readonly path = computed(() => PATHS[this.name()]);
}
