// Training ohne Uhr: Aktivitaeten selbst eintragen, aendern und loeschen,
// geplante Einheiten abhaken und die Seiten ausblenden, die Messwerte brauchen.

/// Hat der Nutzer beim Start gesagt, dass er ohne Uhr trainiert?
let ohneUhr = false;
const istVerbunden = () => Object.keys(QUELLEN).some((q) => verbindungen[q]?.connected);
const ohneUhrAktiv = () => ohneUhr && !istVerbunden();

const EMPFINDEN = [['leicht', 'Leicht'], ['passend', 'Passend'], ['hart', 'Zu hart']];
const empfundenText = (w) => EMPFINDEN.find(([k]) => k === w)?.[1] || '';

/// Genaue Sportarten wie bei Garmin, damit Radtypen getrennt bleiben.
const EINTRAGBAR = [['running', 'Laufen'], ['strength', 'Krafttraining'], ['yoga', 'Yoga'], ['cycling', 'Radfahren'], ['road_biking', 'Rennrad'], ['gravel_cycling', 'Gravel'], ['mountain_biking', 'Mountainbike'], ['swimming', 'Schwimmen'], ['walking', 'Gehen'], ['hiking', 'Wandern'], ['rowing', 'Rudern'], ['sup', 'SUP'], ['other', 'Andere Sportart']];
/// Grobe Sportart im Kalender zur genauen im Formular.
const GROB = { road_biking: 'cycling', gravel_cycling: 'cycling', mountain_biking: 'cycling' };
const OHNE_STRECKE = ['strength', 'yoga'];
const UEBUNGEN = ['Kniebeuge', 'Ausfallschritt', 'Liegestütz', 'Klimmzug', 'Rudern', 'Schulterdrücken', 'Bankdrücken', 'Kreuzheben', 'Hüftheben', 'Beckenheben', 'Unterarmstütz', 'Seitstütz', 'Crunch', 'Bizepscurl', 'Trizepsdrücken'];

/// Tag und Uhrzeit, die Uhrzeit nur, wenn es eine gibt.
const wannText = (a, ohneJahr = false) => new Date(a.start_time).toLocaleString('de-DE', { weekday: 'short', day: 'numeric', month: 'long', ...(ohneJahr ? {} : { year: 'numeric' }), ...(a.ohne_uhrzeit ? {} : { hour: '2-digit', minute: '2-digit' }) });

async function ladeOhneUhr() {
  ohneUhr = await invoke('watchless_get');
  const aktiv = ohneUhrAktiv();
  document.body.classList.toggle('ohne-uhr', aktiv);
  $('#v-ohne-uhr').hidden = istVerbunden();
  $('#ohne-uhr').checked = ohneUhr;
  // Bestleistungen und Analyse erst, wenn etwas darin steht.
  const [rekorde, da] = aktiv ? await Promise.all([invoke('records_list'), invoke('activities_list', { filter: { limit: 1 } })]) : [[1], { total: 1 }];
  leereSeiten.clear();
  if (!rekorde.length) leereSeiten.add('bestleistungen');
  if (!da.total) for (const n of ['analyse', 'teilen', 'rueckblick']) leereSeiten.add(n);
  zeigeReiter(aktuelleAnsicht() === 'aktivitaet' ? 'aktivitaeten' : aktuelleAnsicht());
}

async function setzeOhneUhr(an) {
  await invoke('watchless_set', { on: an });
  await ladeStand();
}

/// Knopf, der das Formular leer oeffnet.
function eintragenKnopf(klasse = 'leise', vorlage = {}) {
  const b = el('button', { type: 'button', className: klasse }, 'Aktivität eintragen');
  b.onclick = () => oeffneAktivitaet(vorlage);
  return b;
}

// --- Formular ------------------------------------------------------------------

/// Oeffnet das Formular. `v` fuellt es vor: eine eingetragene Aktivitaet (mit
/// id) oder ein Tag. `plan` ist die geplante Einheit, die damit erledigt ist.
function oeffneAktivitaet(v = {}, plan = null) {
  const f = $('#akt-form'), heute = tagText(new Date());
  f.reset();
  f.alt = v;
  f.plan = plan;
  $('#akt-dialog-titel').textContent = plan ? `Erledigt: ${plan.titel}` : v.id ? 'Aktivität ändern' : 'Aktivität eintragen';
  const wahl = $('#a-art');
  wahl.replaceChildren(...EINTRAGBAR.map(([k, n]) => el('option', { value: k }, n)));
  wahl.value = EINTRAGBAR.some(([k]) => k === v.art) ? v.art : v.art ? 'other' : merker.lesen('eintragen-art') || 'running';
  $('#a-datum').max = heute;
  $('#a-datum').value = v.datum || heute;
  $('#a-minuten').value = v.dauer_min ? Math.round(v.dauer_min) : '';
  for (const r of f.querySelectorAll('[name=empfinden]')) r.checked = r.value === v.empfinden;
  $('#a-uhrzeit').value = v.uhrzeit || '';
  $('#a-name').value = v.name || '';
  $('#a-km').value = v.distanz_m ? v.distanz_m / 1000 : '';
  $('#a-hm').value = v.hoehenmeter ?? '';
  $('#a-notiz').value = v.notiz || '';
  $('#a-saetze').replaceChildren(...(v.uebungen || []).map(satzZeile));
  $('#a-aus-plan').hidden = !(plan && v.uebungen?.length);
  $('#a-mehr').open = !!v.id && !!(v.uhrzeit || v.name || v.distanz_m || v.hoehenmeter || v.notiz || v.uebungen?.length);
  aktivitaetFelder();
  $('#akt-dialog').showModal();
  (plan ? f.querySelector('[name=empfinden]') : v.id || v.art ? $('#a-minuten') : wahl).focus();
}

/// Zeigt nur, was zur Sportart passt.
function aktivitaetFelder() {
  const art = $('#a-art').value;
  for (const e of document.querySelectorAll('#akt-form .mit-strecke')) e.hidden = OHNE_STRECKE.includes(art);
  $('#a-uebungen').hidden = art !== 'strength';
  $('#a-name').placeholder = art === 'other' ? 'z. B. Klettern oder Tanzen' : 'z. B. Runde im Park';
  if (art === 'other' && !$('#a-name').value) $('#a-mehr').open = true;
}

function satzZeile(u = {}) {
  const feld = (name, wert, mehr) => el('input', { type: 'number', className: name, value: wert ?? '', min: 0, ...mehr });
  const weg = el('button', { type: 'button', className: 'text', 'aria-label': 'Übung entfernen' }, '×');
  const li = el('li', {}, el('input', { className: 'name', value: u.uebung || '', placeholder: 'Übung', maxLength: 60, 'aria-label': 'Übung' }),
    el('label', {}, feld('anzahl', u.saetze ?? 3, { min: 1, max: 50 }), ' Sätze mit'),
    u.sekunden ? el('label', {}, feld('sek', u.sekunden, { min: 1, max: 7200 }), ' Sekunden') : el('label', {}, feld('wdh', u.wiederholungen, { min: 1, max: 1000 }), ' Wiederholungen'), el('label', {}, feld('kg', u.kg, { max: 1000, step: 0.5 }), ' kg'), weg);
  // Das Attribut "list" laesst sich nicht als Eigenschaft setzen.
  li.querySelector('.name').setAttribute('list', 'a-uebung-namen');
  weg.onclick = () => { li.remove(); $('#a-uebung-neu').focus(); };
  return li;
}

function aktivitaetWerte() {
  const f = $('#akt-form'), art = $('#a-art').value, z = (e) => (!e || e.value === '' ? null : Number(e.value));
  const strecke = !OHNE_STRECKE.includes(art);
  return {
    id: f.alt.id ?? null, art: art === 'other' && f.alt.id && !EINTRAGBAR.some(([k]) => k === f.alt.art) ? f.alt.art : art,
    datum: $('#a-datum').value, uhrzeit: $('#a-uhrzeit').value || null, dauer_min: z($('#a-minuten')) || 0,
    empfinden: f.querySelector('[name=empfinden]:checked')?.value || null, name: $('#a-name').value.trim() || null,
    distanz_m: strecke && z($('#a-km')) ? Math.round(z($('#a-km')) * 1000) : null, hoehenmeter: strecke ? z($('#a-hm')) : null, notiz: $('#a-notiz').value.trim() || null,
    // Eine ganz leere Zeile zaehlt nicht als Uebung.
    uebungen: art !== 'strength' ? [] : [...$('#a-saetze').children].map((li) => ({ uebung: li.querySelector('.name').value.trim(), saetze: z(li.querySelector('.anzahl')) || 1, wiederholungen: z(li.querySelector('.wdh')), sekunden: z(li.querySelector('.sek')), kg: z(li.querySelector('.kg')) }))
      .filter((u) => u.uebung || u.wiederholungen || u.sekunden || u.kg),
  };
}

/// Liegt an dem Tag schon etwas Gleiches? Dann lieber fragen als doppelt zaehlen.
async function schonDa(e) {
  if (e.id && e.datum === $('#akt-form').alt.datum) return true;
  const sport = GROB[e.art] || e.art;
  const { done } = await invoke('calendar_range', { from: e.datum, to: e.datum });
  const x = done.find((d) => d.id !== e.id && d.sport === sport && d.zeit_s / 60 < e.dauer_min * 2 && d.zeit_s / 60 > e.dauer_min / 2);
  return !x || frage('Schon eingetragen?', `Für ${tagLang(e.datum)} gibt es schon: ${x.art}, ${dauer(x.zeit_s)}. Trag die Aktivität nur ein, wenn du zweimal trainiert hast.`, 'Trotzdem eintragen');
}

async function speichereAktivitaet() {
  const f = $('#akt-form'), e = aktivitaetWerte(), plan = f.plan;
  if (!(await schonDa(e))) return;
  const id = await invoke('activity_manual_save', { entry: e, plan: plan?.id ?? null });
  if (!plan && !e.id) merker.merken('eintragen-art', $('#a-art').value);
  $('#akt-dialog').close();
  await ladeStand();
  await ansichten[aktuelleAnsicht()]();
  if (e.id) return melde('Änderungen gespeichert.');
  // Ohne Plan-Bezug schaut die App selbst, ob an dem Tag etwas Passendes geplant war.
  const passt = plan || (await invoke('calendar_range', { from: tagText(plusTage(alsTag(e.datum), -6)), to: tagText(plusTage(alsTag(e.datum), 6)) })).planned.find((p) => p.activity_id === id);
  melde(passt ? `Eingetragen. „${passt.titel}“ ist damit erledigt.` : 'Eingetragen. Die Aktivität zählt jetzt überall mit.');
}

/// Geplante Einheit abhaken: das Formular ist schon ausgefuellt, meist fehlt
/// nur noch, wie es war.
function hakeAb(x) {
  const heute = tagText(new Date());
  // "8-10" heisst im Formular 8; Angaben in Sekunden sind keine Wiederholungen.
  const wdh = (t) => (/^\s*\d+(\s*(-|–|bis)\s*\d+)?\s*$/.test(t || '') ? parseInt(t, 10) : null);
  const sek = (t) => { const m = /^\s*(\d+)(?:\s*(?:-|–|bis)\s*\d+)?\s*(s|sek|sekunden|min|minuten?)\.?\s*$/i.exec(t || ''); return m ? m[1] * (/^m/i.test(m[2]) ? 60 : 1) : null; };
  oeffneAktivitaet({
    art: x.sport, datum: x.datum > heute ? heute : x.datum, dauer_min: x.dauer_s ? x.dauer_s / 60 : null,
    uebungen: (x.einheit?.uebungen || []).map((u) => ({ uebung: u.name, saetze: u.saetze || 1, wiederholungen: wdh(u.wiederholungen), sekunden: sek(u.wiederholungen), kg: null })),
  }, x);
}

/// Aendern und Loeschen auf der Seite einer selbst eingetragenen Aktivitaet.
function eigeneKnoepfe(a) {
  if (a.quelle !== 'manual') return [];
  const aendern = el('button', { className: 'leise' }, 'Ändern');
  aendern.onclick = () => tue(aendern, async () => oeffneAktivitaet(await invoke('activity_manual_get', { id: a.id })));
  const weg = el('button', { className: 'leise' }, 'Löschen');
  weg.onclick = () => tue(weg, async () => {
    if (!(await frage('Aktivität löschen?', 'Sie zählt dann nirgends mehr mit. War damit eine geplante Einheit erledigt, ist diese wieder offen.', 'Aktivität löschen'))) return;
    await invoke('activity_manual_delete', { id: a.id });
    // Die Liste ist sonst noch die von vorhin.
    $('#akt-liste').replaceChildren();
    await ladeStand();
    location.hash = '#aktivitaeten';
    await new Promise((ok) => setTimeout(ok));
    melde('Aktivität gelöscht.');
  });
  return [aendern, weg];
}

/// Die drei Antworten auf "Wie war es?" als Auswahlfelder.
const empfindenWahl = (name, wert) => EMPFINDEN.map(([k, n]) => el('label', {}, el('input', { type: 'radio', name, value: k, checked: k === wert }), ' ' + n));

function verdrahteEintragen() {
  $('#a-empfinden').append(...empfindenWahl('empfinden'));
  $('#a-uebung-namen').append(...UEBUNGEN.map((n) => el('option', { value: n })));
  $('#a-art').onchange = aktivitaetFelder;
  $('#a-uebung-neu').onclick = () => {
    const z = satzZeile();
    $('#a-saetze').append(z);
    z.querySelector('.name').focus();
  };
  $('#akt-form').onsubmit = (ev) => { ev.preventDefault(); tue(ev.submitter, speichereAktivitaet); };
  $('#btn-eintragen').onclick = () => oeffneAktivitaet();
  $('#kal-eintragen').onclick = () => oeffneAktivitaet();
  $('#ohne-uhr').onchange = (ev) => tue(null, async () => {
    await setzeOhneUhr(ev.target.checked);
    melde(ev.target.checked ? 'Du trägst deine Trainings selbst ein. Seiten, die eine Uhr brauchen, sind ausgeblendet.' : 'Alle Seiten sind wieder da.');
  });
}

// --- Wochenziel ------------------------------------------------------------------

/// Karte "Diese Woche". Mit Plan zaehlt, was geplant war, sonst das Wochenziel.
function wochenziel(fertig, soll, zeit, geplanteZeit) {
  const geschafft = fertig >= soll;
  return [el('strong', {}, `${fertig} von ${soll}`),
    el('p', { className: geschafft ? 'geschafft' : 'hinweis' }, geschafft ? symbol('haken') : null, `${geschafft ? 'Wochenziel geschafft' : 'Einheiten geschafft'}, ${zeit ? dauer(zeit) : '0 h'}${geplanteZeit && !geschafft ? ` von ${dauer(geplanteZeit)}` : ''} trainiert`),
    el('progress', { max: soll, value: Math.min(fertig, soll), 'aria-label': 'Geschaffte Einheiten diese Woche' })];
}

/// Auswahl, solange es weder Plan noch Wochenziel gibt.
function wochenzielWahl(profil) {
  const wahl = el('select', { 'aria-label': 'Wochenziel festlegen' }, el('option', { value: '' }, 'Ziel festlegen'), ...[1, 2, 3, 4, 5, 6, 7].map((n) => el('option', { value: n }, n === 1 ? 'Eine Einheit' : `${n} Einheiten`)));
  wahl.onchange = () => tue(wahl, async () => {
    await invoke('profile_save', { profile: { ...profil, einheiten: Number(wahl.value) } });
    await ladeUebersicht();
    melde('Wochenziel gespeichert. Ändern kannst du es unter „Ich“, „Ziel und Zeit“.');
  });
  return wahl;
}
