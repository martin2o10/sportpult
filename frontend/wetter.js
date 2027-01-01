// Wetter: Ort in den Einstellungen, Rat bei Hitze auf "Heute" und in der Einheit.
// Gerechnet wird in crates/plan/src/hitze.rs.

/// Letzte Antwort von weather_get. Ohne Ort bleibt alles leer.
let wetter = { ort: null, raten: [] };

const wetterRat = (x) => (x.status === 'planned' ? wetter.raten.find((r) => r.id === x.id) : null);
const wetterZeile = (r) => el('p', { className: 'wetterrat' }, symbol(r.heiss ? 'achtung' : 'neutral', r.heiss ? 'warnung' : ''), el('span', {}, el('b', {}, 'Hitze: '), r.text));

/// Karte auf "Heute", nur wenn es heute oder morgen warm wird.
async function zeigeWetterHeute(box, einheiten) {
  try {
    wetter = await invoke('weather_get');
  } catch {
    // Ohne Vorhersage fehlt nur der Hinweis.
  }
  const bald = tagText(plusTage(new Date(), 1));
  const da = einheiten.filter((x) => x.datum <= bald).map((x) => [x, wetterRat(x)]).filter(([, r]) => r);
  box.hidden = !da.length;
  box.replaceChildren(...da.slice(0, 2).map(([x, r]) => el('div', {}, el('h2', {}, `${x.datum === bald ? 'Morgen' : 'Heute'}: ${x.titel}`), wetterZeile(r))));
}

async function ladeWetterKarte() {
  wetter = await invoke('weather_get');
  const box = $('#wetter-karte'), o = wetter.ort;
  if (o) {
    box.replaceChildren(el('p', {}, 'Dein Ort: ', el('b', {}, o.name), o.region ? `, ${o.region}` : ''), wetter.fehler ? el('p', { className: 'warnung' }, 'Die Vorhersage ist gerade nicht erreichbar. Sportpult versucht es später noch einmal.') : '',
      planKnopf('Ausschalten', async () => {
        await invoke('weather_set', { place: null });
        await ladeWetterKarte();
        melde('Das Wetter ist ausgeschaltet.', false, async () => { await invoke('weather_set', { place: o }); await ladeWetterKarte(); });
      }, 'leise'));
    return;
  }
  const feld = el('input', { id: 'wetter-ort', required: true, maxLength: 60, autocomplete: 'off' }), liste = el('div', { className: 'zeile links', 'aria-live': 'polite' });
  const suchen = el('button', { type: 'submit', className: 'leise' }, 'Ort suchen');
  const form = el('form', {}, el('label', { htmlFor: 'wetter-ort' }, 'In welchem Ort trainierst du meistens?'), el('div', { className: 'zeile links' }, feld, suchen), liste);
  form.onsubmit = (ev) => {
    ev.preventDefault();
    tue(suchen, async () => {
      const orte = await invoke('weather_search', { name: feld.value });
      liste.replaceChildren(...(orte.length ? orte.map((x) => planKnopf([x.name, x.region].filter(Boolean).join(', '), async () => {
        await invoke('weather_set', { place: x });
        await ladeWetterKarte();
        melde(`Das Wetter für ${x.name} ist eingeschaltet. Bei Hitze steht ein Hinweis bei deiner Einheit.`);
      }, 'leise')) : [el('p', {}, 'Diesen Ort gibt es in der Suche nicht. Versuch es mit dem nächstgrößeren Ort.')]));
    });
  };
  box.replaceChildren(form);
}
