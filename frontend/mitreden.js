// Beim Plan mitreden: Uebungen tauschen und aendern, ein neuer Plan erst als
// Vorschlag, Urlaub und Wiedereinstieg. Jede Aenderung laesst sich zuruecknehmen.

/// Zeichnet den offenen Dialog einer Einheit neu, sonst null.
let offeneEinheit = null;

/// Aendert etwas und bietet danach "Rueckgaengig" an. `text` darf eine
/// Funktion sein, die das Ergebnis in einen Satz fasst.
async function aendere(fn, text, laden = () => ansichten[aktuelleAnsicht()]()) {
  await invoke('undo_mark');
  const r = await fn();
  await laden();
  if (offeneEinheit) await offeneEinheit();
  melde(typeof text === 'function' ? text(r) : text, false, true);
  return r;
}

async function nimmZurueck() {
  const da = await invoke('undo');
  await ansichten[aktuelleAnsicht()]();
  if (offeneEinheit) await offeneEinheit();
  melde(da ? 'Rückgängig gemacht. Alles ist wieder wie vorher.' : 'Das lässt sich nicht mehr rückgängig machen.');
}

// --- Uebungen einer Einheit ------------------------------------------------------

const kiloText = (k) => (k ? `${zahl(k, k % 1 ? 1 : 0)} kg` : '');
const pauseText = (s) => (s ? (s < 90 ? `${zahl(s)} Sekunden Pause` : `${zahl(s / 60, s % 60 ? 1 : 0)} Minuten Pause`) : '');
const mengeText = (u) => [[u.saetze ? `${u.saetze} ×` : '', u.wiederholungen].filter(Boolean).join(' '), kiloText(u.gewicht_kg), pauseText(u.pause_s)].filter(Boolean).join(' · ');

/// Liste zum Aendern. `wo`: { unit, proposal } wie im Command exercise_change.
function uebungsKarten(uebungen, wo) {
  const namen = uebungen.map((u) => u.name);
  const liste = el('ul', { className: 'uebungen' }, ...uebungen.map((u, nr) => uebungsKarte(u, nr, namen, wo)));
  const neu = planKnopf('Übung hinzufügen', async () => {
    neu.hidden = true;
    liste.append(el('li', {}, uebungsFormular({ name: '', wiederholungen: '' }, uebungen.length, namen, wo, [])));
    liste.lastElementChild.querySelector('input').focus();
  }, 'text');
  return el('div', {}, liste, neu, uebungen.some((u) => u.reserve != null) ? el('p', { className: 'hinweis' }, '„In Reserve“ heißt: So viele Wiederholungen würdest du am Ende des Satzes noch schaffen. So findest du das passende Gewicht.') : null);
}

function uebungsKarte(u, nr, namen, wo) {
  const platz = el('div', { hidden: true, className: 'uebung-auf' });
  const knopf = el('button', { type: 'button', className: 'leise', 'aria-expanded': 'false', 'aria-label': `${u.name} ansehen oder ändern` }, 'Ändern');
  knopf.onclick = () => tue(knopf, async () => {
    const auf = platz.hidden;
    if (auf && !platz.children.length) {
      const o = await invoke('exercise_options', { name: u.name, unit: namen });
      platz.append(...(o.uebung ? [el('details', { className: 'anleitung' }, el('summary', {}, 'So geht die Übung'), ...anleitung(o.uebung))] : []), uebungsFormular(u, nr, namen, wo, o.andere));
    }
    platz.hidden = !auf;
    knopf.textContent = auf ? 'Zuklappen' : 'Ändern';
    knopf.setAttribute('aria-expanded', auf);
  });
  const reserve = u.reserve != null ? `${zahl(u.reserve, u.reserve % 1 ? 1 : 0)} in Reserve` : '';
  return el('li', {}, el('div', { className: 'zeile' }, el('div', {}, el('b', {}, u.name), el('small', {}, [mengeText(u), reserve].filter(Boolean).join(' · ')), u.hinweis ? el('small', {}, u.hinweis) : null), knopf), platz);
}

/// Aus dem Katalog, mit den Saetzen der bisherigen Uebung.
const ausKatalog = (e, alt = {}) => ({ name: e.name, saetze: alt.saetze || e.saetze, wiederholungen: e.wiederholungen + (e.je_seite ? ' je Seite' : ''), pause_s: e.pause_s, hinweis: e.schritte[1] });

function uebungsFormular(u, nr, namen, wo, andere) {
  const neu = !u.name;
  const gruppe = `gilt-${nr}`;
  const gilt = el('fieldset', { className: 'wahl' }, el('legend', {}, 'Wofür gilt das?'),
    el('label', {}, el('input', { type: 'radio', name: gruppe, value: '', checked: true }), ' Nur dieses Mal'), el('label', {}, el('input', { type: 'radio', name: gruppe, value: 'immer' }), ' Ab jetzt immer'));
  const immer = () => !!gilt.querySelector('[value=immer]').checked;
  const setze = (wert, text) => aendere(() => invoke('exercise_change', { unit: wo.unit, nr, exercise: wert, always: !neu && immer(), proposal: !!wo.proposal }), text + (!neu && immer() ? ' Das gilt ab jetzt für jeden Plan.' : ''));
  const feld = (text, props) => { const f = el('input', props); return [f, el('label', {}, text, f)]; };
  const [name, nameL] = feld('Übung', { value: u.name, maxLength: 60, required: true, className: 'name' });
  name.setAttribute('list', 'a-uebung-namen');
  const [saetze, saetzeL] = feld('Sätze', { type: 'number', min: 1, max: 20, value: u.saetze ?? (neu ? 3 : '') });
  const [wdh, wdhL] = feld('Wiederholungen', { value: u.wiederholungen, maxLength: 40, placeholder: 'z. B. 8 bis 10' });
  const [kg, kgL] = feld('Gewicht in kg', { type: 'number', min: 0, max: 1000, step: 0.5, value: u.gewicht_kg ?? '', placeholder: 'freiwillig' });
  const form = el('form', { className: 'uebung-werte' }, nameL, saetzeL, wdhL, kgL);
  const speichern = el('button', { type: 'submit' }, neu ? 'Übung hinzufügen' : 'Speichern');
  form.append(el('div', { className: 'zeile links' }, speichern,
    neu ? null : planKnopf('Mag ich nicht', () => aendere(() => invoke('exercise_dislike', { name: u.name }), `„${u.name}“ kommt in keinen Plan mehr. Erlauben kannst du die Übung wieder unter „Training“, „Übungen“.`), 'leise'),
    neu ? null : planKnopf('Streichen', () => setze(null, `„${u.name}“ ist gestrichen.`), 'leise')));
  form.onsubmit = (ev) => {
    ev.preventDefault();
    tue(speichern, () => {
      const gleich = name.value.trim() === u.name;
      // Bei einer anderen Uebung passen Hinweis und Reserve der alten nicht mehr.
      const wert = { ...(gleich ? u : { pause_s: u.pause_s ?? null }), name: name.value.trim(), saetze: saetze.value ? Number(saetze.value) : null, wiederholungen: wdh.value.trim(), gewicht_kg: kg.value ? Number(kg.value) : null };
      return setze(wert, neu ? `„${wert.name}“ ist dabei.` : gleich ? `„${u.name}“ ist geändert.` : `Statt „${u.name}“ machst du „${wert.name}“.`);
    });
  };
  return el('div', {}, neu ? null : gilt,
    andere.length ? el('div', { className: 'tausch' }, el('p', {}, el('b', {}, 'Tauschen gegen'), ' eine Übung für dieselben Muskeln:'), el('div', { className: 'zeile links' }, ...andere.map((e) => planKnopf(e.name, () => setze(ausKatalog(e, u), `Statt „${u.name}“ machst du „${e.name}“.`), 'leise')))) : null,
    neu ? null : el('p', {}, el('b', {}, 'Oder selbst anpassen:')), form);
}

// --- Vorschlag fuer einen neuen Plan ------------------------------------------------

/// Der neue Plan zum Ansehen. Erst "Plan uebernehmen" traegt ihn ein.
function vorschlagSchritt() {
  const v = planStand.vorschlag, wochen = [...new Set(v.einheiten.map((e) => tagText(montagVon(alsTag(e.datum)))))];
  const annehmen = planKnopf('Plan übernehmen', async () => {
    await aendere(() => invoke('proposal_accept'), (r) => `Dein Plan gilt: ${r.einheiten} ${r.einheiten === 1 ? 'Einheit steht' : 'Einheiten stehen'} im Kalender.`);
    window.scrollTo(0, 0);
  });
  const weg = planKnopf('Nicht übernehmen', () => aendere(() => invoke('proposal_discard'), 'Der Vorschlag ist weg. An deinem Plan hat sich nichts geändert.'), 'leise');
  const achtung = v.hinweise.filter((h) => h.ton === 'achtung');
  return [titel('Dein neuer Plan ist fertig. Passt er so?'),
    el('p', {}, v.kurzfassung || '', ' Klick auf eine Einheit, wenn du etwas ändern möchtest. Er gilt erst, wenn du ihn übernimmst.'),
    v.angepasst.length ? el('ul', { className: 'geprueft' }, ...v.angepasst.map((t) => el('li', {}, symbol('haken', 'ok'), el('span', {}, t)))) : '',
    achtung.length ? el('ul', { className: 'geprueft' }, ...achtung.map((h) => el('li', {}, symbol('achtung', 'warnung'), el('span', {}, h.text)))) : '',
    ...wochen.map((m, w) => {
      const zeilen = v.einheiten.map((e, i) => [e, v.ansicht[i], i]).filter(([e]) => tagText(montagVon(alsTag(e.datum))) === m);
      const motto = v.wochen.find((x) => x.montag === m)?.motto;
      return el('details', { className: 'vorschlagwoche', open: w === 0 }, el('summary', {}, el('b', {}, `Woche ab ${tagMonat(alsTag(m))}`), ` ${zeilen.length} ${zeilen.length === 1 ? 'Einheit' : 'Einheiten'}${motto ? `, ${motto}` : ''}`),
        el('ul', { className: 'termine knoepfe' }, ...zeilen.map(([, x, i]) => {
          const b = el('button', { type: 'button' }, sportzeichen(x.sport), el('span', { className: 'tag' }, el('b', {}, tagName(x.datum)), el('small', {}, tagMonat(alsTag(x.datum)))), el('span', {}, el('b', {}, x.titel), el('small', {}, x.kurz || x.einheit?.zweck || SPORTNAME[x.sport] || 'Andere')), el('span', { className: 'menge' }, umfang(x), stufe(x.einheit?.intensitaet)));
          b.onclick = () => zeigeVorschlagEinheit(i);
          return el('li', {}, b);
        })));
    }),
    el('div', { className: 'zeile links' }, annehmen, weg)];
}

/// Eine Einheit des Vorschlags im Dialog: ansehen, Tag wechseln, streichen.
function zeigeVorschlagEinheit(i) {
  const v = planStand.vorschlag, x = v?.ansicht[i], e = v?.einheiten[i], dialog = $('#einheit-dialog');
  if (!x) return dialog.close();
  const schreibe = (liste, text) => aendere(() => invoke('proposal_change', { units: liste }), text);
  const tage = TAGE.map((name, t) => {
    const k = tagText(plusTage(montagVon(alsTag(x.datum)), t));
    const b = planKnopf(name.slice(0, 2), async () => { dialog.close(); await schreibe(v.einheiten.map((y, j) => (j === i ? { ...y, datum: k } : y)), `„${x.titel}“ steht im Vorschlag jetzt am ${tagLang(k)}.`); }, 'leise');
    b.setAttribute('aria-label', `Auf ${tagLang(k)} verschieben`);
    b.disabled = k === x.datum || k < tagText(new Date());
    if (k === x.datum) b.setAttribute('aria-current', 'date');
    return b;
  });
  $('#einheit-inhalt').replaceChildren(...einheitTeile(x, tagLang(x.datum)),
    ...(x.sport === 'strength' ? [el('h3', {}, 'Übungen'), uebungsKarten(e.uebungen, { unit: i, proposal: true })] : []),
    el('h3', {}, 'Anderer Tag'), el('div', { className: 'zeile links tagwahl' }, ...tage),
    el('div', { className: 'zeile links aktionen' }, planKnopf('Fertig', async () => dialog.close()), planKnopf('Einheit streichen', async () => { dialog.close(); await schreibe(v.einheiten.filter((_, j) => j !== i), `„${x.titel}“ ist gestrichen.`); }, 'leise')));
  oeffneEinheitDialog(async () => zeigeVorschlagEinheit(i));
}

/// Oeffnet den Dialog oder laesst ihn beim Auffrischen, wo er ist.
function oeffneEinheitDialog(neuZeichnen) {
  const d = $('#einheit-dialog'), war = d.open;
  offeneEinheit = neuZeichnen;
  if (war) return;
  d.showModal();
  if (!$('#meldung').hidden) d.prepend($('#meldung'));
  $('#einheit-titel').focus();
  d.scrollTop = 0;
}

// --- Ein Rat zur Woche: Wiedereinstieg oder Beine schonen ------------------------------

/// Hoechstens einer auf einmal, und nur, wenn sonst nichts zu tun ist.
function zeigeRat() {
  const box = $('#plan-rat'), { pause: p, beine } = planStand;
  const b = beine.find((x) => merker.lesen('beine-' + x.wege[0].join()) !== 'lassen');
  box.hidden = !!naechsteAufgabe() || !$('#plan-woche').hidden || (!p && !b);
  if (box.hidden) return;
  if (p) {
    return box.replaceChildren(el('h2', {}, `Schön, dass du wieder da bist`), el('p', {}, `Du hast ${p.tage} Tage nicht trainiert. Steig sanft wieder ein: ${p.text}`),
      el('div', { className: 'zeile links' }, planKnopf('Sanft einsteigen', () => aendere(() => invoke('pause_done', { gentle: true }), (n) => `${n} Einheiten sind kürzer und ruhiger.`)),
        planKnopf('Plan so lassen', () => aendere(() => invoke('pause_done', { gentle: false }), 'Der Plan bleibt, wie er ist.'), 'leise')));
  }
  box.replaceChildren(el('h2', {}, 'Schon deine Beine vor dem langen Lauf'), el('p', {}, b.text),
    el('div', { className: 'zeile links' }, planKnopf('Tage tauschen', () => aendere(async () => { for (const [id, to] of b.wege) await invoke('calendar_move', { id, to }); }, 'Getauscht. Vor dem langen Lauf sind deine Beine jetzt frisch.')),
      planKnopf('So lassen', async () => { merker.merken('beine-' + b.wege[0].join(), 'lassen'); zeigeRat(); }, 'leise')));
}

function verdrahteMitreden() {
  $('#meldung-zurueck').onclick = (ev) => tue(ev.currentTarget, meldungZurueck ? async () => { await meldungZurueck(); melde('Rückgängig gemacht. Alles ist wieder wie vorher.'); } : nimmZurueck);
  $('#einheit-dialog').addEventListener('close', () => { offeneEinheit = null; });
  for (const d of document.querySelectorAll('dialog')) d.addEventListener('close', () => $('#reiter').before($('#meldung')));
  const heute = tagText(new Date());
  $('#btn-urlaub').onclick = () => {
    $('#u-von').min = $('#u-bis').min = heute;
    $('#u-von').value = heute;
    $('#u-bis').value = '';
    $('#urlaub-dialog').showModal();
  };
  $('#urlaub-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const daten = { from: $('#u-von').value, to: $('#u-bis').value };
      if (daten.to < daten.from) throw 'Der letzte Tag liegt vor dem ersten.';
      await aendere(() => invoke('holiday_set', daten), (t) => t);
      $('#urlaub-dialog').close();
    });
  };
}
