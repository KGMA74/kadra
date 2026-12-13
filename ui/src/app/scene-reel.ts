import { Component, DestroyRef, effect, ElementRef, inject, input, viewChild } from '@angular/core';

/** Arrêt sur la dernière image avant de recommencer, en millisecondes. */
const REST = 700;

interface Film {
  width: number;
  height: number;
  fps: number;
  frames: ImageData[];
}

/** Lit l'en-tête du moteur (largeur, hauteur, cadence, nombre), puis les images. */
export function readReel(buffer: ArrayBuffer): Film {
  const head = new DataView(buffer);
  const [width, height, fps, count] = [0, 4, 8, 12].map((at) => head.getUint32(at, true));
  const size = width * height * 4;

  return {
    width,
    height,
    fps,
    frames: Array.from(
      { length: count },
      (_, i) => new ImageData(new Uint8ClampedArray(buffer, 16 + i * size, size), width, height),
    ),
  };
}

/** Joue en boucle l'aperçu d'une scène. */
@Component({
  selector: 'k-scene-reel',
  template: `<canvas #canvas></canvas>`,
  styles: `
    canvas {
      display: block;
      width: 100%;
      max-height: 100%;
      object-fit: contain;
    }
  `,
})
export class SceneReel {
  readonly reel = input.required<ArrayBuffer>();

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private request = 0;

  constructor() {
    effect(() => this.play(this.reel()));
    inject(DestroyRef).onDestroy(() => cancelAnimationFrame(this.request));
  }

  private play(reel: ArrayBuffer): void {
    cancelAnimationFrame(this.request);

    const canvas = this.canvas().nativeElement;
    const context = canvas.getContext('2d');
    if (!context) return;

    const { width, height, fps, frames } = readReel(reel);
    canvas.width = width;
    canvas.height = height;

    const length = (frames.length * 1000) / fps + REST;
    const from = performance.now();
    let shown = -1;

    const step = (now: number) => {
      const elapsed = Math.max(0, now - from) % length;
      const index = Math.min(frames.length - 1, Math.floor((elapsed * fps) / 1000));
      if (index !== shown && frames[index]) context.putImageData(frames[index], 0, 0);

      shown = index;
      this.request = requestAnimationFrame(step);
    };
    step(from);
  }
}
