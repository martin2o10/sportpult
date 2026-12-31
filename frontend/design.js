// Laeuft im <head> vor dem ersten Zeichnen: wer Sportpult gerade benutzt und in
// welchem Design, damit die App nicht erst falsch erscheint. Voreinstellung ist Dunkel.

/// Was sich die Oberflaeche merkt, je Benutzer getrennt. Beim ersten Benutzer
/// heissen die Eintraege wie vor der Benutzerverwaltung.
const merker = {
  nutzer: Number(localStorage.getItem('benutzer')) || 1,
  name: (k, id = merker.nutzer) => (id === 1 ? k : `b${id}-${k}`),
  lesen: (k) => localStorage.getItem(merker.name(k)),
  merken: (k, wert) => localStorage.setItem(merker.name(k), wert),
  vergessen(id) {
    for (const k of Object.keys(localStorage)) if (id !== 1 && k.startsWith(merker.name('', id))) localStorage.removeItem(k);
  },
};

const istHell = () => document.documentElement.dataset.design === 'hell';

function setzeDesign(hell) {
  document.documentElement.dataset.design = hell ? 'hell' : 'dunkel';
  merker.merken('design', hell ? 'hell' : 'dunkel');
  // Titelleiste des Fensters. Scheitert das, bleibt nur sie im alten Design.
  window.__TAURI__?.window?.getCurrentWindow().setTheme(hell ? 'light' : 'dark').catch(console.warn);
}

setzeDesign(merker.lesen('design') === 'hell');
