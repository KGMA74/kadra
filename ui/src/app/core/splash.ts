/** Retire en fondu l'écran de chargement d'`index.html`. */
export function hideSplash(): void {
  const splash = document.getElementById('splash');
  if (!splash) return;

  splash.classList.add('done');
  setTimeout(() => splash.remove(), 300);
}
