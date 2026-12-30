// Design Dunkel oder Hell. Laeuft im <head> vor dem ersten Zeichnen, damit die
// App nicht erst im falschen Design erscheint. Voreinstellung ist Dunkel.

const istHell = () => document.documentElement.dataset.design === 'hell';

function setzeDesign(hell) {
  document.documentElement.dataset.design = hell ? 'hell' : 'dunkel';
  localStorage.setItem('design', hell ? 'hell' : 'dunkel');
  // Titelleiste des Fensters. Scheitert das, bleibt nur sie im alten Design.
  window.__TAURI__?.window?.getCurrentWindow().setTheme(hell ? 'light' : 'dark').catch(console.warn);
}

setzeDesign(localStorage.getItem('design') === 'hell');
