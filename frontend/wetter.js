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

const WETTER_LAENDER = [['DE', 'Deutschland'], ['AT', 'Österreich'], ['CH', 'Schweiz'], ['LI', 'Liechtenstein'], ['LU', 'Luxemburg'], ['', 'Anderes Land']];
const ortText = (o) => [[o.plz, o.name].filter(Boolean).join(' '), o.region].filter(Boolean).join(', ');

async function waehleOrt(o) {
  await invoke('weather_set', { place: o });
  await ladeWetterKarte();
  melde(`Das Wetter für ${ortText(o)} ist eingeschaltet. Bei Hitze steht ein Hinweis bei deiner Einheit.`, false, async () => { await invoke('weather_set', { place: null }); await ladeWetterKarte(); });
}

async function ladeWetterKarte() {
  wetter = await invoke('weather_get');
  const box = $('#wetter-karte'), o = wetter.ort;
  if (!o) return ortSuche(box);
  box.replaceChildren(el('p', {}, 'Dein Ort: ', el('b', {}, [o.plz, o.name].filter(Boolean).join(' ')), o.region ? `, ${o.region}` : ''), wetter.fehler ? el('p', { className: 'warnung' }, 'Die Vorhersage ist gerade nicht erreichbar. Sportpult versucht es später noch einmal.') : '',
    el('div', { className: 'zeile links' }, planKnopf('Anderen Ort wählen', async () => ortSuche(box), 'leise'),
      planKnopf('Ausschalten', async () => {
        await invoke('weather_set', { place: null });
        await ladeWetterKarte();
        melde('Das Wetter ist ausgeschaltet.', false, async () => { await invoke('weather_set', { place: o }); await ladeWetterKarte(); });
      }, 'leise')));
}

/// Land und Postleitzahl oder Ort. Beim Tippen erscheinen die Treffer, sofern
/// die Suche auf dem PC laeuft. Fuer andere Laender erst auf Knopfdruck.
function ortSuche(box) {
  const land = el('select', { id: 'wetter-land' }, ...WETTER_LAENDER.map(([k, t]) => el('option', { value: k }, t)));
  const feld = el('input', { id: 'wetter-ort', required: true, maxLength: 60, autocomplete: 'off' });
  const liste = el('div', { className: 'ort-liste', 'aria-live': 'polite' }), titel = el('label', { htmlFor: 'wetter-ort' });
  const suchen = el('button', { type: 'submit', className: 'leise' }, 'Ort suchen');
  let lauf = 0;
  const zeige = (orte) => {
    const mehr = orte.length > 20;
    liste.replaceChildren(...orte.slice(0, 20).map((x) => planKnopf(ortText(x), () => waehleOrt(x), 'leise')),
      mehr ? el('p', { className: 'hinweis' }, 'Es gibt noch mehr Treffer. Mit der Postleitzahl findest du deinen Ort sofort.') : '');
    if (!orte.length) liste.replaceChildren(el('p', {}, land.value ? `Zu „${feld.value.trim()}“ gibt es in diesem Land keinen Ort. Prüfe die Postleitzahl und das Land.` : `Zu „${feld.value.trim()}“ wurde kein Ort gefunden. Versuch es mit dem nächstgrößeren Ort, ohne Postleitzahl.`));
  };
  const suche = () => invoke('weather_search', { country: land.value, text: feld.value });
  feld.oninput = async () => {
    const nr = ++lauf;
    // Eine alte Antwort passt nicht mehr zum neuen Text.
    liste.replaceChildren();
    if (!land.value || feld.value.trim().length < 3) return;
    const orte = await suche().catch(() => []);
    if (nr === lauf && orte.length) zeige(orte);
  };
  land.onchange = () => {
    titel.textContent = land.value ? 'Postleitzahl oder Ort' : 'Ort';
    feld.oninput();
  };
  const form = el('form', {}, el('p', {}, 'Wo trainierst du meistens?'),
    el('div', { className: 'ort-wahl' }, el('div', {}, el('label', { htmlFor: 'wetter-land' }, 'Land'), land), el('div', {}, titel, feld), suchen), liste);
  form.onsubmit = (ev) => {
    ev.preventDefault();
    lauf++;
    tue(suchen, async () => {
      const orte = await suche();
      if (orte.length === 1) await waehleOrt(orte[0]);
      else zeige(orte);
    });
  };
  land.onchange();
  box.replaceChildren(form);
}
