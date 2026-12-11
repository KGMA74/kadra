import { Directive, ElementRef, inject, output } from '@angular/core';

/** Ouvre un `<dialog>` en modal dès son affichage. */
@Directive({
  selector: 'dialog[kModal]',
  host: { '(close)': 'closed.emit()' },
})
export class Modal {
  readonly closed = output();

  constructor() {
    const dialog = inject<ElementRef<HTMLDialogElement>>(ElementRef).nativeElement;
    queueMicrotask(() => {
      if (dialog.isConnected && !dialog.open) dialog.showModal();
    });
  }
}
