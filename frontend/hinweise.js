// Benachrichtigungen einstellen. Gezeigt werden sie von Windows, siehe
// src-tauri/src/benachrichtigung.rs.

const HINWEISE = [['einheit', 'Was morgen ansteht'], ['bestleistung', 'Neue Bestleistung'], ['auswertung', 'Neue Auswertung nach dem Training'], ['uebung', 'Neue Übung der Woche, montags'], ['woche', 'Rückblick auf die Woche, sonntags']];

async function ladeHinweise() {
  const { einstellung: e, autostart } = await invoke('notify_get');
  const sichern = (knopf) => tue(knopf, () => invoke('notify_set', { settings: e })).then(() => ladeHinweise());
  const schalter = (an, text, fn) => {
    const b = el('input', { type: 'checkbox', checked: an });
    b.onchange = () => fn(b);
    return el('label', { className: 'schalter' }, b, ' ' + text);
  };
  const zeit = el('input', { type: 'time', id: 'hinweis-zeit', value: e.uhrzeit, min: '06:00', max: '20:59', required: true });
  // Erst nach dem Tippen, sonst zaehlt schon die halbe Uhrzeit.
  zeit.onchange = () => { if (zeit.value) { e.uhrzeit = zeit.value; sichern(zeit); } };
  $('#hinweis-karte').replaceChildren(
    ...HINWEISE.map(([k, t]) => schalter(e[k], t, (b) => { e[k] = b.checked; sichern(b); })),
    el('div', { className: 'zeile links' }, el('label', { htmlFor: 'hinweis-zeit' }, 'Uhrzeit'), zeit, planKnopf('Ausprobieren', () => invoke('notify_test'), 'leise')),
    el('details', { open: !!$('#hinweis-karte details')?.open }, el('summary', {}, 'Im Hintergrund laufen lassen'),
      schalter(e.hintergrund, 'Beim Schließen neben der Uhr weiterlaufen', (b) => { e.hintergrund = b.checked; sichern(b); }),
      schalter(autostart, 'Beim Anmelden in Windows unauffällig mitstarten', (b) => tue(b, () => invoke('notify_autostart', { on: b.checked })).then(ladeHinweise)),
      el('p', { className: 'hinweis' }, 'Hinweise kommen nur, solange Sportpult läuft. Ganz beenden kannst du es mit der rechten Maustaste auf dem Symbol neben der Uhr.')));
}
