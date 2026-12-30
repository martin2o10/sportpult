// Sportpult Oberflaeche: ohne Build-Schritt. Ruft die Tauri-Commands auf und
// zeigt die Antworten. Texte aus Daten gehen immer ueber textContent.

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const $ = (sel) => document.querySelector(sel);

function el(tag, props = {}, ...kinder) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k in e && k !== 'style' && k !== 'role') e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...kinder.filter((k) => k != null && k !== '' && k !== false));
  return e;
}

function svg(tag, attrs, ...kinder) {
  const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...kinder);
  return e;
}

// --- Formate ---------------------------------------------------------------

const zahl = (n, stellen = 0) =>
  n.toLocaleString('de-DE', { minimumFractionDigits: stellen, maximumFractionDigits: stellen });
const km = (m) => (m ? zahl(m / 1000, m < 100000 ? 1 : 0) + ' km' : '');
const datum = (iso) =>
  new Date(iso).toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' });
const datumLang = (iso) =>
  new Date(iso).toLocaleString('de-DE', { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' });

function dauer(s) {
  const min = Math.round(s / 60);
  return min < 60 ? `${min} min` : `${Math.floor(min / 60)}:${String(min % 60).padStart(2, '0')} h`;
}

function uhrzeit(s) {
  const ganz = Math.round(s);
  const h = Math.floor(ganz / 3600);
  const m = Math.floor(ganz / 60) % 60;
  const sek = String(ganz % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${sek}` : `${m}:${sek}`;
}

function groesse(b) {
  return b < 1e6 ? zahl(b / 1e3) + ' KB' : b < 1e9 ? zahl(b / 1e6) + ' MB' : zahl(b / 1e9, 1) + ' GB';
}

function vor(iso) {
  const min = Math.round((Date.now() - new Date(iso)) / 60000);
  if (min < 2) return 'gerade eben';
  if (min < 60) return `vor ${min} Minuten`;
  if (min < 48 * 60) return min < 90 ? 'vor einer Stunde' : `vor ${Math.round(min / 60)} Stunden`;
  return `vor ${Math.round(min / 1440)} Tagen`;
}

/// Stunden als Zahl: "2 h" oder "1:52 h", grosse Werte gerundet.
const stunden = (h) => (h % 1 && h < 10 ? dauer(h * 3600) : `${zahl(h)} h`);

// --- Meldungen -------------------------------------------------------------

/// Uebersetzt technische Fehler aus dem Kern in das, was zu tun ist.
function verstaendlich(fehler) {
  const text = String(fehler);
  const quelle = text.match(/^(?:Connector-Fehler|Ungueltige Daten vom Connector) \((\w+)\): (.*)$/s);
  if (!quelle) {
    return /^(SQLite-Fehler|SQLite|Datenbankfehler|Dateisystemfehler): /.test(text)
      ? `Sportpult konnte seine Daten nicht lesen oder speichern. Starte die App neu. Bleibt der Fehler, hilft diese Angabe weiter: ${text}`
      : text;
  }
  const name = QUELLEN[quelle[1]] || quelle[1];
  const status = Number(quelle[2].match(/HTTP (\d{3})/)?.[1]);
  if (quelle[2].includes('Transportfehler')) return `${name} ist gerade nicht erreichbar. Prüfe deine Internetverbindung und versuche es noch einmal.`;
  if (status === 401 || status === 403) return quelle[1] === 'concept2' ? 'Concept2 hat den Token nicht angenommen. Kopiere ihn noch einmal vollständig aus dem Logbook oder erzeuge dort einen neuen.' : `${name} hat den Zugang abgelehnt. Melde dich unter „Einstellungen“ neu an.`;
  if (status === 429) return `${name} lässt gerade keine weiteren Abfragen zu. Versuche es in einer Stunde noch einmal.`;
  if (status >= 500) return `Bei ${name} gibt es gerade eine Störung. Versuche es später noch einmal.`;
  return `${name}: ${quelle[2]}`;
}

let meldungTimer;
function melde(text, fehler = false) {
  const m = $('#meldung');
  m.setAttribute('role', fehler ? 'alert' : 'status');
  m.classList.toggle('fehler', fehler);
  $('#meldung-text').textContent = text;
  m.hidden = false;
  clearTimeout(meldungTimer);
  if (!fehler) meldungTimer = setTimeout(() => (m.hidden = true), 6000);
}

/// Fuehrt eine Aktion aus, sperrt solange den Knopf und zeigt Fehler an.
async function tue(knopf, fn) {
  if (knopf) knopf.disabled = true;
  try {
    return await fn();
  } catch (e) {
    melde(verstaendlich(e), true);
    return undefined;
  } finally {
    if (knopf) knopf.disabled = false;
  }
}

// --- Navigation ------------------------------------------------------------

const ansichten = {
  uebersicht: ladeUebersicht,
  kalender: ladeKalender,
  aktivitaet: () => ladeAktivitaet(parameter()),
  analyse: ladeAnalyse,
  gesundheit: ladeGesundheit,
  lexikon: ladeLexikon,
  aktivitaeten: () => ladeAktivitaeten(true),
  bestleistungen: ladeBestleistungen,
  teilen: ladeTeilen,
  plan: ladePlan,
  ziele: () => Promise.all([ladeZiele(), ladeProfil(), zeigeWeiter()]),
  verbindungen: ladeVerbindungen,
};

function aktuelleAnsicht() {
  const n = location.hash.slice(1).split('/')[0];
  return n in ansichten ? n : 'uebersicht';
}

/// Zahl hinter dem Schraegstrich, z. B. 12 in #aktivitaet/12.
const parameter = () => Number(location.hash.split('/')[1]) || 0;

let vorigeAnsicht = null;
const rollorte = {};

async function zeigeAnsicht() {
  const name = aktuelleAnsicht();
  const erste = vorigeAnsicht === null;
  // Zurueck aus einer Aktivitaet: Liste an derselben Stelle, ohne neu zu laden.
  const zurueck = name === 'aktivitaeten' && vorigeAnsicht === 'aktivitaet' && $('#akt-liste').children.length > 0;
  vorigeAnsicht = name;
  for (const s of document.querySelectorAll('main > section')) s.hidden = s.id !== name;
  const menue = name === 'aktivitaet' ? 'aktivitaeten' : name;
  for (const a of document.querySelectorAll('.leiste > a')) {
    if (a.hash === '#' + menue) a.setAttribute('aria-current', 'page');
    else a.removeAttribute('aria-current');
  }
  $('#meldung').hidden = true;
  versteckeTooltip();
  const ueberschrift = $('#' + name + ' h1');
  document.title = `${ueberschrift?.textContent || 'Aktivität'} – Sportpult`;
  if (zurueck) {
    window.scrollTo(0, rollorte.aktivitaeten || 0);
    document.querySelector(`#akt-liste a[href="#aktivitaet/${$('#akt-seite').dataset.id}"]`)?.focus({ preventScroll: true });
    return;
  }
  window.scrollTo(0, 0);
  await tue(null, ansichten[name]);
  // Fokus an den Anfang der neuen Seite, damit Tastatur und Vorleser folgen.
  if (!erste && aktuelleAnsicht() === name) {
    const h = $('#' + name + ' h1');
    if (h) { h.tabIndex = -1; h.focus({ preventScroll: true }); }
  }
}

// --- Abgleich --------------------------------------------------------------

const QUELLEN = { garmin: 'Garmin', concept2: 'Concept2' };
const laufend = new Set();
let abgleichFehler = '';
let verbindungen = {};

async function ladeStand() {
  verbindungen = await invoke('connections');
  const da = Object.keys(QUELLEN).filter((q) => verbindungen[q].connected);
  const box = $('#abgleich-text');
  box.textContent = '';
  $('#btn-abgleich').hidden = da.length === 0;
  $('#btn-abgleich').disabled = laufend.size > 0;
  for (const q of da) {
    const v = verbindungen[q];
    const text = laufend.has(q)
      ? 'lädt …'
      : v.last_error
        ? 'fehlgeschlagen'
        : v.last_success_at
          ? vor(v.last_success_at)
          : 'noch nicht geladen';
    box.append(el('a', { href: '#verbindungen', className: v.last_error && !laufend.has(q) ? 'warnung' : '' }, `${QUELLEN[q]}: ${text}`));
  }
}

async function abgleichen(quellen) {
  for (const q of quellen) {
    // Laeuft schon (z. B. vom Zeitplaner), nicht noch einmal anstellen.
    if (laufend.has(q)) continue;
    await tue($('#btn-abgleich'), async () => {
      $('#meldung').hidden = true;
      const r = (await invoke('sync_run', { source: q })).sync;
      const teile = [];
      if (r.new) teile.push(r.new === 1 ? 'eine neue Einheit' : `${zahl(r.new)} neue Einheiten`);
      if (r.changed) teile.push(`${zahl(r.changed)} geändert`);
      if (r.missing) teile.push(`${r.missing} in der Quelle gelöscht`);
      if (r.failed.length) teile.push(`${r.failed.length} nicht geladen, wird erneut versucht`);
      melde(`${QUELLEN[q]}: ${teile.join(', ') || 'Alles ist auf dem neuesten Stand'}.`, r.failed.length > 0);
    });
  }
  await ladeStand();
}

// --- Uebersicht ------------------------------------------------------------

// Feste Reihenfolge und Farbe je Sportart, damit sich beim Wechsel der Daten
// nichts umfaerbt. Alles Weitere ist "Andere".
const SPORT = [
  ['running', 'Laufen'],
  ['cycling', 'Rad'],
  ['rowing', 'Rudern'],
  ['strength', 'Kraft'],
  ['yoga', 'Yoga'],
  ['sup', 'SUP'],
  ['other', 'Andere'],
];
const farbgruppe = (sport) => (SPORT.some(([s]) => s === sport) ? sport : 'other');

async function ladeUebersicht() {
  const heute = new Date();
  const [wochen, ziele, letzte, profil, plaene, termine] = await Promise.all([
    invoke('weeks_overview', { weeks: 16 }),
    invoke('goals_list'),
    invoke('activities_list', { filter: { limit: 1 } }).then((r) => r.items),
    invoke('profile_get'),
    invoke('plan_list'),
    invoke('calendar_range', { from: tagText(heute), to: tagText(plusTage(heute, 14)) }),
  ]);
  zeigeSchritte(ziele, plaene, letzte.length > 0);
  zeigeCountdown(ziele);
  zeigeDieseWoche(wochen[wochen.length - 1], profil);
  zeigeWochen(wochen);
  zeigeNaechste(termine.planned.filter((p) => p.status === 'planned'), plaene);
  // Die Seite steht, die Rechnungen kommen nach.
  const [a, stand] = await Promise.all([letzte.length ? invoke('activity_detail', { id: letzte[0].id }) : null, letzte.length ? invoke('analysis_overview') : null]);
  $('#letzte').replaceChildren();
  $('#uebersicht-raster').hidden = !a && !ziele.length && !plaene.length;
  $('#uebersicht-raster').classList.toggle('schmal', !a);
  $('#wochen').hidden = !a;
  await ladeTagesform($('#tagesform'));
  $('#letzte-analyse').hidden = !a;
  $('#stand-heute').hidden = !stand;
  if (!a) return;
  $('#letzte').append(kopfbild(a, a.id, [
    el('p', { className: 'art' }, sportzeichen(a.sport_type), `Letzte Einheit: ${a.art}`),
    el('h2', { className: 'titel' }, el('a', { href: '#aktivitaet/' + a.id }, hatName(a) ? a.name : a.art)),
    el('p', { className: 'wann' }, datumLang(a.start_time)), messwerte(hauptwerte(a).slice(0, 4))]));
  const b = a.bewertung;
  const teile = [punkte('Das war gut', b.gut.slice(0, 2), 'gut'), punkte('Das geht besser', b.besser.slice(0, 2), 'besser')].filter(Boolean);
  if (!teile.length && b.hinweise.length) teile.push(punkte('Zur Einordnung', b.hinweise.slice(0, 2), 'einordnung'));
  $('#letzte-analyse').className = 'karte analyse';
  $('#letzte-analyse').replaceChildren(el('h2', {}, 'So war deine letzte Einheit'), ...(teile.length ? teile : [el('p', { className: 'hinweis' }, 'Für eine Bewertung fehlen noch ähnliche Einheiten oder ein Ziel.')]),
    a.zielzeile ? el('p', { className: 'zielbezug' }, 'Darauf trainierst du hin: ' + ohneVorspann(a.zielzeile)) : '', el('p', {}, el('a', { href: '#aktivitaet/' + a.id }, 'Ganze Auswertung ansehen')));
  const wichtig = [...stand.aussagen].sort((x, y) => ({ achtung: 0, gut: 1, neutral: 2 })[x.ton] - { achtung: 0, gut: 1, neutral: 2 }[y.ton]).slice(0, 3);
  $('#stand-heute').replaceChildren(el('h2', {}, 'Dein Stand heute'), ...wichtig.map(aussageKarte), el('p', {}, el('a', { href: '#analyse' }, 'Zur Analyse')));
}

function zeigeNaechste(liste, plaene) {
  $('#naechste').replaceChildren(el('h2', {}, 'Als Nächstes geplant'), liste.length
    ? el('ul', { className: 'termine' }, ...liste.slice(0, 4).map((p) => el('li', {}, sportzeichen(p.sport), el('span', {}, el('b', {}, p.titel),
      el('small', {}, [new Date(p.datum + 'T00:00').toLocaleDateString('de-DE', { weekday: 'long', day: 'numeric', month: 'long' }), p.dauer_s ? dauer(p.dauer_s) : ''].filter(Boolean).join(', '))))))
    : el('p', { className: 'hinweis' }, plaene.length ? 'In den nächsten zwei Wochen steht nichts im Kalender.' : 'Noch kein Plan. Mit einem Trainingsplan stehen hier deine nächsten Einheiten.'),
  el('p', {}, liste.length || plaene.length ? el('a', { href: '#kalender' }, 'Zum Kalender') : el('a', { href: '#plan' }, 'Trainingsplan erstellen')));
}

/// Der Weg vom ersten Start bis zum Plan. Nur der naechste Schritt hat einen
/// Knopf. Garmin oder Concept2 genuegt, nicht jeder hat beides.
function zeigeSchritte(ziele, plaene, hatDaten) {
  const schritte = [
    [hatDaten || Object.keys(QUELLEN).some((q) => verbindungen[q]?.connected), '#verbindungen', 'Garmin oder Concept2 verbinden', 'Sportpult holt dann deine Trainings der letzten Jahre.'],
    [ziele.some((z) => z.status === 'active'), '#ziele', 'Ziel eintragen', 'Zum Beispiel ein Lauf mit Termin oder einfach „kräftiger werden“. Dazu, wie viel Zeit du hast.'],
    [plaene.length > 0, '#plan', 'Trainingsplan erstellen', 'Er richtet sich nach deinem Ziel, deiner Zeit und deinem bisherigen Training.'],
  ];
  const box = $('#start-schritte');
  box.hidden = schritte.every(([fertig]) => fertig);
  // Wer schon Trainings hat, sieht zuerst die letzte Einheit.
  $(hatDaten ? '#uebersicht-raster' : '#letzte').before(box);
  const dran = schritte.findIndex(([fertig]) => !fertig);
  box.replaceChildren(
    el('h2', {}, hatDaten ? 'Noch zu tun' : 'Willkommen bei Sportpult'),
    ...(hatDaten ? [] : [el('p', {}, 'Sportpult sammelt deine Trainings, erklärt dir, was gut lief und was besser geht, und hilft dir mit einem Trainingsplan. In drei Schritten geht es los.')]),
    el('ol', { className: 'schritte' }, ...schritte.map(([fertig, ziel, name, text], i) => el('li', { className: fertig ? 'fertig' : i === dran ? 'dran' : '' },
      el('div', {}, el('b', {}, name), fertig ? el('span', { className: 'erledigt' }, symbol('haken'), 'Erledigt') : el('small', {}, text)),
      fertig ? null : el('a', { href: ziel, className: i === dran ? 'knopf' : '', 'aria-label': `${name}: los geht’s` }, i === dran ? 'Los geht’s' : 'Öffnen')))),
    ...(laufend.size ? [el('p', { className: 'hinweis' }, 'Deine Trainings werden gerade geladen. Beim ersten Mal dauert das einige Minuten.')] : []),
  );
}

/// Leere Seite: wofuer sie da ist und was als Naechstes zu tun ist.
function nochNichts(wofuer) {
  const verbunden = Object.keys(QUELLEN).some((q) => verbindungen[q]?.connected);
  return el('div', { className: 'karte leerseite' }, el('p', {}, wofuer),
    el('p', {}, laufend.size ? 'Deine Trainings werden gerade geladen. Beim ersten Mal dauert das einige Minuten.' : verbunden ? 'Bisher ist noch keine Einheit geladen. Klicke im Menü auf „Neue Daten holen“.' : 'Dafür braucht Sportpult zuerst deine Trainings.'),
    laufend.size || verbunden ? null : el('a', { className: 'knopf', href: '#verbindungen' }, 'Garmin oder Concept2 verbinden'));
}

const ohneVorspann = (zielzeile) => zielzeile.replace(/^Deine Ziele: /, '');

function zeigeCountdown(ziele) {
  const box = $('#countdown');
  box.textContent = '';
  const heute = new Date().setHours(0, 0, 0, 0);
  const nachDatum = [...ziele].sort((a, b) => (a.target_date || '').localeCompare(b.target_date || ''));
  for (const z of nachDatum) {
    if (z.status !== 'active' || !z.target_date) continue;
    const tage = Math.round((new Date(z.target_date + 'T00:00') - heute) / 864e5);
    if (tage < 0) continue;
    const wert = tage >= 21 ? [Math.floor(tage / 7), 'Wochen'] : [tage, tage === 1 ? 'Tag' : 'Tage'];
    box.append(el('strong', {}, wert.join(' ')), el('p', { className: 'hinweis' }, `${z.title}, ${datum(z.target_date + 'T00:00')}`));
  }
  if (!box.children.length) box.append(el('p', { className: 'hinweis' }, 'Kein Ziel mit Datum. ', el('a', { href: '#ziele' }, 'Ziel eintragen')));
}

function zeigeDieseWoche(woche, profil) {
  const { stunden_von: von, stunden_bis: bis } = profil;
  const h = (n) => zahl(n, n % 1 ? 1 : 0);
  const ziel = von && bis && von !== bis ? `${h(von)} bis ${h(bis)}` : von || bis ? h(von || bis) : '';
  $('#diese-woche').replaceChildren(
    el('strong', {}, woche?.dauer_s ? dauer(woche.dauer_s) : '0 h'),
    ...(ziel ? [el('p', { className: 'hinweis' }, `Ziel ${ziel} h`)] : []),
  );
}

function zeigeWochen(wochen) {
  const box = $('#wochen');
  if (wochen.every((w) => w.dauer_s === 0)) {
    box.replaceChildren(el('h2', {}, 'Trainingszeit pro Woche'), el('p', { className: 'hinweis' }, 'In den letzten 16 Wochen ist nichts aufgezeichnet.'));
    return;
  }
  const gruppen = wochen.map((w) => {
    const g = {};
    for (const u of Object.values(w.je_sportart)) g[farbgruppe(u.sport)] = (g[farbgruppe(u.sport)] || 0) + u.dauer_s / 3600;
    return g;
  });
  const benutzt = SPORT.filter(([s]) => gruppen.some((g) => g[s]));
  box.replaceChildren(figur('Trainingszeit pro Woche', '', balkendiagramm({
    titel: 'Trainingszeit pro Woche', beschriftung: (i) => ((wochen.length - 1 - i) % 2 === 0 ? tagKurz(wochen[i].montag) : ''), lang: (i) => wochenText(wochen[i]),
    werte: gruppen, reihen: benutzt, text: stunden, hoehe: 220,
  }), { legende: benutzt, tabelle: [['Woche ab', ...benutzt.map(([, n]) => n), 'Gesamt'],
    () => wochen.map((w, i) => [datum(w.montag + 'T00:00'), ...benutzt.map(([s]) => (gruppen[i][s] ? dauer(gruppen[i][s] * 3600) : '–')), dauer(w.dauer_s)]).reverse()] }));
}

function wochenText(w) {
  const zeilen = [`Woche ab ${datum(w.montag + 'T00:00')}: ${dauer(w.dauer_s)}`];
  for (const [name, u] of Object.entries(w.je_sportart)) {
    zeilen.push([`${name} ${u.anzahl}×`, dauer(u.dauer_s), km(u.distanz_m), u.hoehenmeter >= 1 ? zahl(u.hoehenmeter) + ' m bergauf' : ''].filter(Boolean).join(', '));
  }
  return zeilen;
}

/// `x`: Ort im Ziel in Pixeln, sonst die Mitte.
function zeigeTooltip(ziel, zeilen, x) {
  const t = $('#tooltip');
  t.textContent = '';
  zeilen.forEach((z, i) => t.append(el(i ? 'p' : 'strong', {}, z)));
  t.hidden = false;
  const r = ziel.getBoundingClientRect();
  t.style.left = Math.max(8, Math.min(r.left + (x ?? r.width / 2) - t.offsetWidth / 2, innerWidth - t.offsetWidth - 8)) + 'px';
  t.style.top = Math.max(8, r.top - t.offsetHeight + 12) + 'px';
}

function versteckeTooltip() {
  $('#tooltip').hidden = true;
}

// --- Aktivitaeten ----------------------------------------------------------

function werte(a) {
  return [
    dauer(a.duration_s),
    km(a.distance_m),
    a.elevation_gain_m >= 1 ? zahl(a.elevation_gain_m) + ' m bergauf' : '',
    a.avg_heart_rate ? 'Puls ' + a.avg_heart_rate : '',
    a.calories_kcal ? zahl(a.calories_kcal) + ' kcal' : '',
  ].filter(Boolean);
}

/// Spalten der Liste, je Sportart andere Werte: [Zahl, Beschriftung]
function spalten(a) {
  const m = a.distance_m, t = a.duration_s;
  const strecke = m ? [zahl(m / 1000, m < 100000 ? 1 : 0), 'km'] : null;
  const hm = a.elevation_gain_m >= 1 ? [zahl(a.elevation_gain_m), 'm bergauf'] : null;
  const je = {
    running: [strecke, m ? [uhrzeit(t / (m / 1000)), 'pro km'] : null, hm],
    cycling: [strecke, m ? [zahl((m / t) * 3.6, 1), 'km/h'] : null, hm],
    rowing: [strecke, m ? [uhrzeit((t / m) * 500), 'pro 500 m'] : null, a.stroke_rate ? [zahl(a.stroke_rate), 'Schläge/min'] : null],
    strength: [a.exercises ? [a.exercises, 'Übungen'] : null, a.sets ? [a.sets, 'Sätze'] : null, a.volume_kg ? [zahl(a.volume_kg), 'kg bewegt'] : null],
    walking: [strecke, null, hm],
    hiking: [strecke, null, hm],
  }[a.sport_type] || [strecke, null, null];
  return [[t < 3600 ? `${Math.round(t / 60)}` : dauer(t).replace(' h', ''), t < 3600 ? 'Minuten' : 'Stunden'], ...je,
    a.avg_heart_rate ? [zahl(a.avg_heart_rate), 'Puls'] : null, a.calories_kcal ? [zahl(a.calories_kcal), 'kcal'] : null];
}

function aktivitaetZeile(a) {
  const name = hatName(a);
  return el('a', { className: 'aktivitaet', href: '#aktivitaet/' + a.id },
    sportzeichen(a.sport_type),
    el('span', { className: 'wer' }, el('strong', {}, name ? a.name : a.sport_name, a.wettkampf ? symbol('flagge', 'rennen') : null, a.wettkampf ? el('span', { className: 'nur-vorlesen' }, ' (Wettkampf)') : null),
      el('small', {}, (name ? a.sport_name + ', ' : '') + new Date(a.start_time).toLocaleString('de-DE', { weekday: 'short', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }))),
    ...spalten(a).map((w) => el('span', { className: 'wert' }, ...(w ? [el('b', {}, String(w[0])), el('small', {}, ' ' + w[1])] : []))));
}

function punkte(titel, liste, klasse) {
  if (!liste?.length) return null;
  return el('div', { className: klasse }, el('h3', {}, titel),
    el('ul', {}, ...liste.map((p) => el('li', {}, typeof p === 'string' ? p : p.text,
      p.label && p.bezug !== 'allgemein' ? el('small', {}, ' ' + p.label) : null))));
}

const SEITE = 50;
let geladen = 0;

/// Paare, bei denen die App nicht sicher ist, ob es dieselbe Einheit ist.
async function ladeDoppelte() {
  const paare = await invoke('reviews_list');
  const box = $('#doppelt');
  box.textContent = '';
  box.hidden = !paare.length;
  if (!paare.length) return;
  box.append(el('h2', {}, 'Vielleicht doppelt'),
    el('p', { className: 'hinweis' }, 'Diese Einheiten sehen gleich aus, haben aber eine andere Uhrzeit. Bis du entscheidest, zählen beide.'));
  const zeile = (a) => el('li', {}, `${QUELLEN[a.source] ?? a.source}: ${a.sport_name}, ${datumLang(a.start_time)}, ${werte(a).join(', ')}`);
  for (const p of paare) {
    const antwort = (text, klasse, action, meldung) => {
      const b = el('button', { className: klasse }, text);
      b.onclick = () => tue(b, async () => {
        await invoke('review_resolve', { id: p.id, action });
        await ladeAktivitaeten(true);
        melde(meldung);
      });
      return b;
    };
    box.append(el('div', { className: 'vermerk' }, el('ul', {}, zeile(p.bleibt), zeile(p.geht)),
      el('div', { className: 'zeile links' },
        antwort('Zusammenlegen', 'leise', 'merged', 'Zusammengelegt. Die Einheit zählt jetzt einmal.'),
        antwort('Sind zwei Einheiten', 'text', 'ignored', 'Beide Einheiten bleiben.'))));
  }
}

function filterWerte() {
  const zeit = $('#f-zeit').value;
  const eigen = zeit === 'eigen';
  for (const e of document.querySelectorAll('.f-eigen')) e.hidden = !eigen;
  return {
    text: $('#f-text').value, sport: $('#filter-sport').value || null,
    von: eigen ? $('#f-von').value || null : zeit ? tagText(plusTage(new Date(), -Number(zeit))) : null, bis: eigen ? $('#f-bis').value || null : null,
    min_km: zahlAus('#f-km'), wettkampf: $('#f-rennen').checked, sortierung: $('#f-sort').value,
  };
}

let suchlauf = 0;
async function ladeAktivitaeten(neu) {
  const lauf = ++suchlauf;
  const liste = $('#akt-liste');
  const f = filterWerte();
  if (neu) await ladeDoppelte();
  const r = await invoke('activities_list', { filter: { ...f, limit: SEITE, offset: neu ? 0 : geladen } });
  // Inzwischen wurde weitergetippt.
  if (lauf !== suchlauf) return;
  if (neu) { liste.replaceChildren(); geladen = 0; }
  geladen += r.items.length;
  $('#akt-summe').textContent = r.total ? [`${zahl(r.total)} ${r.total === 1 ? 'Einheit' : 'Einheiten'}`, dauer(r.duration_s), r.distance_m ? km(r.distance_m) : '', r.elevation_gain_m >= 1 ? `${zahl(r.elevation_gain_m)} Höhenmeter` : ''].filter(Boolean).join(', ') : '';
  const nachDatum = f.sortierung === 'datum';
  let block = liste.lastElementChild;
  for (const a of r.items) {
    const j = nachDatum ? new Date(a.start_time).toLocaleDateString('de-DE', { month: 'long', year: 'numeric' }) : 'alle';
    if (block?.dataset.block !== j) {
      if (nachDatum) liste.append(el('h2', { className: 'jahr' }, j));
      block = el('ul', { className: 'karte aktliste' });
      block.dataset.block = j;
      liste.append(block);
    }
    const zeile = el('li', {}, aktivitaetZeile(a));
    if (!nachDatum) zeile.querySelector('small').textContent += ` ${new Date(a.start_time).getFullYear()}`;
    if (a.missing) zeile.append(geloescht(a, zeile));
    block.append(zeile);
  }
  const gefiltert = Object.values(f).some((v) => v && v !== 'datum');
  $('#filter').hidden = !geladen && !gefiltert;
  if (!geladen) liste.append(gefiltert ? el('p', { className: 'karte' }, 'Dazu passt keine Aktivität. Ändere die Suche oder setze die Filter zurück.') : nochNichts('Hier findest du später alle deine Einheiten.'));
  $('#btn-mehr').hidden = geladen >= r.total;
}

function geloescht(a, karte) {
  const knopf = el('button', { className: 'leise' }, 'Auch hier entfernen');
  let sicher = false;
  knopf.onclick = () => {
    if (!sicher) {
      sicher = true;
      knopf.textContent = 'Endgültig entfernen, mit Originaldatei';
      return;
    }
    tue(knopf, async () => {
      await invoke('activity_remove', { id: a.id });
      karte.remove();
      geladen -= 1;
      melde('Aktivität entfernt.');
    });
  };
  return el('div', { className: 'vermerk' }, el('p', {}, 'In der Quelle gibt es diese Aktivität nicht mehr. Hier ist sie weiter gesichert und zählt mit.'), knopf);
}

// --- Bestleistungen --------------------------------------------------------

function pbWert(p) {
  // Das Ergometer misst Zehntelsekunden, sie zaehlen dort fuer die Bestzeit.
  if (p.einheit === 's' && p.gruppe === 'Ergometer') return `${Math.floor(p.wert / 60)}:${zahl(p.wert % 60, 1).padStart(4, '0')}`;
  if (p.einheit === 's') return uhrzeit(p.wert);
  if (p.einheit === 'hm') return zahl(p.wert) + ' m';
  if (p.einheit === 'kg') return zahl(p.wert, p.wert % 1 ? 1 : 0) + ' kg';
  return p.gruppe === 'Ergometer' ? zahl(p.wert) + ' m' : zahl(p.wert / 1000, 1) + ' km';
}

const PB_SPORT = [[/ergometer|ruder/i, 'rowing'], [/lauf|trail/i, 'running'], [/rad|gravel|mountain/i, 'cycling'], [/kraft|wiederhol/i, 'strength'], [/yoga/i, 'yoga'], [/sup|paddl/i, 'sup']];
const pbSport = (gruppe) => PB_SPORT.find(([r]) => r.test(gruppe))?.[1] || 'other';

/// "vor 3 Monaten", "vor 8 Jahren"
function alter(iso) {
  const tage = (Date.now() - new Date(iso)) / 864e5;
  if (tage < 1.5) return tage < 0.5 ? 'heute' : 'gestern';
  if (tage < 60) return `vor ${Math.round(tage)} Tagen`;
  if (tage < 730) return `vor ${Math.round(tage / 30.4)} Monaten`;
  return `vor ${Math.floor(tage / 365.25)} Jahren`;
}

async function ladeBestleistungen() {
  const liste = await invoke('records_list');
  const box = $('#pb');
  box.textContent = '';
  $('#pb-hinweis').hidden = !liste.length;
  if (!liste.length) {
    box.append(nochNichts('Hier stehen deine schnellsten Zeiten, längsten Strecken und schwersten Gewichte.'));
    return;
  }
  const wert = (p, w) => (w
    ? [el('a', { href: '#aktivitaet/' + w.activity_id }, pbWert({ ...p, ...w })), w.zusatz ? el('small', {}, w.zusatz) : '', el('small', {}, `${datum(w.start_time)}, ${alter(w.start_time)}`)]
    : [el('span', { className: 'leer' }, '–'), el('small', {}, 'nichts in dieser Zeit')]);
  const raster = el('div', { className: 'raster breit-2' });
  for (const gruppe of new Set(liste.map((p) => p.gruppe))) {
    const s = pbSport(gruppe);
    raster.append(el('section', { className: `karte pb-karte r-${s}`, 'aria-label': gruppe }, el('h2', {}, sportzeichen(s), gruppe),
      el('table', { className: 'pb' }, el('thead', {}, el('tr', {}, el('th', { scope: 'col' }, el('span', { className: 'nur-vorlesen' }, 'Bestleistung')), el('th', { scope: 'col' }, 'Letzte 12 Monate'), el('th', { scope: 'col' }, 'Alle Zeiten'))),
        el('tbody', {}, ...liste.filter((p) => p.gruppe === gruppe).map((p) => {
          const gleich = p.jahr && p.jahr.wert === p.wert;
          return el('tr', {}, el('th', { scope: 'row' }, p.name), el('td', { className: 'jetzt' }, ...wert(p, p.jahr)),
            gleich ? el('td', {}, el('span', { className: 'schild' }, symbol('bestleistungen'), 'Dein Rekord')) : el('td', {}, ...wert(p, p)));
        }))), s === 'strength' ? begriffe(['maximalkraft']) : ''));
  }
  box.append(raster, el('p', { className: 'hinweis' }, 'Berechnet aus allen geladenen Aktivitäten. Offizielle Wettkampfzeiten kannst du auf der Seite einer Aktivität eintragen, sie zählen dann hier.'));
}

// --- Trainingsplan ---------------------------------------------------------

let plaene = [];
let planErstelltSeit = null;
const HERKUNFT = { claude: 'von der KI', eingefuegt: 'eingefügt', bearbeitet: 'von dir bearbeitet' };

async function ladePlan(waehle) {
  const [liste, ziele, profil] = await Promise.all([invoke('plan_list'), invoke('goals_list'), invoke('profile_get')]);
  plaene = liste;
  const da = plaene.length > 0;
  $('#plan-anpassen').hidden = !da;
  $('#plan-karte').hidden = !da;
  // Mit Plan steht der Plan oben, ohne die Schritte.
  $('#plan-neu').before(...(da ? [$('#plan-karte')] : []));
  $('#plan-erstellen-h').textContent = da ? 'Plan anpassen oder neu erstellen' : 'So bekommst du deinen Trainingsplan';
  const key = verbindungen.claude?.connected;
  $('#btn-plan-claude').hidden = !key;
  $('#btn-plan-kopieren').hidden = !!key;
  $('#plan-einfuegen').hidden = !!key;
  $('#plan-weg').textContent = key
    ? 'Die KI schreibt den Plan direkt hierher.'
    : 'Sportpult hat den Auftrag aus deinen Angaben schon fertig geschrieben. Du fügst ihn in claude.ai nur ein (Strg + V) und schickst ihn ab. Der Umweg ist nötig, weil Sportpult ohne API-Key nicht selbst auf die KI zugreifen darf. Mit einem Key unter „Verbindungen“ entfällt er.';
  zeigeGrundlage(ziele.filter((z) => z.status === 'active'), profil);
  if (!da) return;
  const wahl = $('#plan-fassung');
  wahl.textContent = '';
  plaene.forEach((p, i) => wahl.append(el('option', { value: p.id }, `${datum(p.created_at)}, ${HERKUNFT[p.origin]}${i ? '' : ' (aktuell)'}`)));
  if (typeof waehle === 'number') wahl.value = waehle;
  zeigeFassung();
}

const stundenText = (p) => (p.stunden_von || p.stunden_bis ? `${[p.stunden_von, p.stunden_bis].filter(Boolean).map((h) => zahl(h, h % 1 ? 1 : 0)).join(' bis ')} Stunden pro Woche` : '');
let auftragKopiert = false;
let hatZiel = false;

/// Schritt 1: was schon da ist und der direkte Weg zu dem, was fehlt.
function zeigeGrundlage(ziele, p) {
  const zeile = (name, wert, fehlt) => el('li', { className: wert ? 'da' : fehlt ? 'fehlt' : '' }, wert || fehlt ? symbol(wert ? 'haken' : 'achtung') : el('span', { className: 'symbol' }),
    el('span', {}, el('b', {}, name + ': '), wert || fehlt || 'keine Angabe'));
  const zeit = [stundenText(p), p.einheiten ? `${p.einheiten} Einheiten` : ''].filter(Boolean).join(', ');
  $('#plan-grundlage').replaceChildren(
    el('ul', { className: 'grundlage' },
      zeile(ziele.length > 1 ? 'Deine Ziele' : 'Dein Ziel', ziele.map((z) => z.title + (z.target_date ? ` am ${datum(z.target_date)}` : '')).join(', '), 'fehlt noch. Ohne Ziel kann kein Plan entstehen.'),
      zeile('Deine Zeit', zeit, 'fehlt noch. Damit passt der Plan in deine Woche.'),
      zeile('Deine Ausrüstung', p.ausruestung),
      zeile('Einschränkungen', p.einschraenkungen),
      zeile('Weitere Wünsche', p.sonstiges),
      zeile('Dein Training', 'die letzten acht Wochen aus deinen Aktivitäten')),
    el('a', { href: '#ziele', className: ziele.length ? '' : 'knopf' }, ziele.length ? 'Angaben ändern' : 'Jetzt Ziel eintragen'));
  hatZiel = ziele.length > 0;
  $('#btn-plan-kopieren').disabled = $('#btn-plan-claude').disabled = !hatZiel;
  zeigePlanSchritt();
}

/// Hebt nur den Schritt hervor, der als Naechstes dran ist.
function zeigePlanSchritt() {
  const dran = !hatZiel ? 'plan-schritt-ziel' : auftragKopiert ? 'plan-einfuegen' : 'plan-schritt-auftrag';
  for (const li of document.querySelectorAll('.planschritte > li')) {
    li.classList.toggle('dran', li.id === dran);
    if (li.id === dran) li.setAttribute('aria-current', 'step');
    else li.removeAttribute('aria-current');
  }
  $('#plan-antwortfeld').hidden = !auftragKopiert;
  $('#plan-warten').hidden = auftragKopiert;
}

/// Der Teil fuer den Kalender ist fuer Menschen doppelt und wird ausgeblendet.
const ohneKalender = (text) => text.split(/^\W*KALENDER\W*$/m)[0].trimEnd();

/// Zeigt die gaengigen Zeichen aus KI-Antworten (#, -, **) als Gliederung.
function planBausteine(text) {
  const fett = (zeile) => zeile.split(/\*\*(.+?)\*\*/).map((t, i) => (i % 2 ? el('b', {}, t) : t));
  const out = [];
  let liste = null;
  for (const roh of text.split('\n')) {
    const zeile = roh.trim();
    const punkt = zeile.match(/^[-*•]\s+(.*)/);
    if (punkt) {
      if (!liste) out.push((liste = el('ul', {})));
      liste.append(el('li', {}, ...fett(punkt[1])));
      continue;
    }
    liste = null;
    const titel = zeile.match(/^#{1,6}\s+(.*)/);
    if (titel) out.push(el('h3', {}, titel[1].replaceAll('**', '')));
    else if (zeile && !/^[-*_]{3,}$/.test(zeile)) out.push(el('p', {}, ...fett(zeile)));
  }
  return out;
}

const planMeldung = (r) => (r.calendar ? `Plan gespeichert. ${r.calendar} ${r.calendar === 1 ? 'Einheit steht' : 'Einheiten stehen'} jetzt im Kalender.` : 'Plan gespeichert.');

const gewaehlt = () => plaene.find((p) => p.id === Number($('#plan-fassung').value));

function zeigeFassung() {
  const p = gewaehlt();
  const aktuell = p === plaene[0];
  $('#plan-titel').textContent = aktuell ? 'Dein aktueller Plan' : 'Frühere Fassung';
  $('#plan-grund').textContent = `${datum(p.created_at)}, ${HERKUNFT[p.origin]}` + (p.feedback ? `. Deine Rückmeldung: ${p.feedback}` : '');
  $('#plan-text').replaceChildren(...planBausteine(ohneKalender(p.content)));
  $('#plan-text').hidden = false;
  $('#plan-edit').hidden = true;
  $('#btn-plan-datei').hidden = !aktuell;
  $('#btn-plan-bearbeiten').textContent = aktuell ? 'Bearbeiten' : 'Bearbeiten und übernehmen';
}

function rueckmeldung() {
  const text = plaene.length ? $('#plan-feedback').value.trim() : '';
  const woche = document.querySelector('[name=gilt]:checked').value;
  if (woche && !text) throw 'Bitte angeben, was in der Woche anders ist.';
  return { feedback: text || null, week: woche || null };
}

function feedbackLeeren() {
  $('#plan-feedback').value = '';
  document.querySelector('[name=gilt][value=""]').checked = true;
  zeigeVorlagen();
}

function zeigeVorlagen() {
  const woche = document.querySelector('[name=gilt]:checked').value;
  $('#woche-vorlagen').hidden = !woche;
  $('#plan-feedback-label').textContent = woche ? 'Was ist in der Woche anders?' : 'Was soll sich ändern?';
}

function zeigePlanLaeuft() {
  const p = $('#plan-laeuft');
  p.hidden = !planErstelltSeit;
  if (!planErstelltSeit) return;
  p.textContent = `Die KI schreibt seit ${uhrzeit((Date.now() - planErstelltSeit) / 1000)} min. Das dauert meist einige Minuten, du kannst solange weiterarbeiten.`;
  setTimeout(zeigePlanLaeuft, 1000);
}

function verdrahtePlan() {
  $('#plan-fassung').onchange = zeigeFassung;
  for (const r of document.querySelectorAll('[name=gilt]')) r.onchange = zeigeVorlagen;
  for (const b of document.querySelectorAll('#woche-vorlagen button')) {
    b.onclick = () => {
      const f = $('#plan-feedback');
      f.value = f.value.trim() ? `${f.value.trim()} ${b.textContent}.` : b.textContent + '.';
      f.focus();
    };
  }
  $('#btn-plan-claude').onclick = (ev) => tue(ev.currentTarget, async () => {
    const r = rueckmeldung();
    planErstelltSeit = Date.now();
    zeigePlanLaeuft();
    try {
      const neu = await invoke('plan_generate', r);
      feedbackLeeren();
      await ladePlan(neu.id);
      melde(planMeldung(neu));
    } finally {
      planErstelltSeit = null;
    }
  });
  $('#btn-plan-kopieren').onclick = (ev) => tue(ev.currentTarget, async () => {
    await navigator.clipboard.writeText(await invoke('plan_prompt', rueckmeldung()));
    auftragKopiert = true;
    zeigePlanSchritt();
    $('#plan-kopiert').hidden = false;
    $('#plan-kopiert').replaceChildren(symbol('haken'), 'Kopiert. Füge den Auftrag jetzt in claude.ai ein und schick ihn ab. Danach geht es hier mit dem nächsten Schritt weiter.');
    await invoke('open_link', { ziel: 'claude' });
  });
  $('#btn-plan-schon').onclick = () => {
    auftragKopiert = true;
    zeigePlanSchritt();
    $('#plan-antwort').focus();
  };
  $('#btn-plan-uebernehmen').onclick = (ev) => tue(ev.currentTarget, async () => {
    const neu = await invoke('plan_save', { content: $('#plan-antwort').value, origin: 'eingefuegt', ...rueckmeldung() });
    $('#plan-antwort').value = '';
    $('#plan-kopiert').hidden = true;
    auftragKopiert = false;
    feedbackLeeren();
    await ladePlan(neu.id);
    window.scrollTo(0, 0);
    melde(planMeldung(neu));
  });
  $('#btn-plan-eigen').onclick = (ev) => tue(ev.currentTarget, async () => {
    const neu = await invoke('plan_save', { content: $('#plan-eigen-text').value, origin: 'eingefuegt', feedback: null, week: null });
    $('#plan-eigen-text').value = '';
    $('#plan-eigener').open = false;
    await ladePlan(neu.id);
    window.scrollTo(0, 0);
    melde(neu.calendar ? planMeldung(neu) : 'Plan gespeichert. Für den Kalender hat Sportpult darin keine künftigen Tage mit Sportart gefunden.');
  });
  $('#btn-plan-bearbeiten').onclick = () => {
    $('#plan-edit-text').value = gewaehlt().content;
    $('#plan-text').hidden = true;
    $('#plan-edit').hidden = false;
    $('#plan-edit-text').focus();
  };
  $('#btn-edit-abbrechen').onclick = zeigeFassung;
  $('#btn-edit-speichern').onclick = (ev) => tue(ev.currentTarget, async () => {
    await ladePlan((await invoke('plan_save', { content: $('#plan-edit-text').value, origin: 'bearbeitet' })).id);
    melde('Änderungen als neue Fassung gespeichert.');
  });
  $('#btn-plan-text').onclick = (ev) => tue(ev.currentTarget, async () => {
    await navigator.clipboard.writeText(gewaehlt().content);
    melde('Plan kopiert.');
  });
  $('#btn-plan-datei').onclick = (ev) => tue(ev.currentTarget, async () => melde('Gespeichert unter ' + (await invoke('plan_export'))));
}

// --- Ziele und Profil ------------------------------------------------------

const SPORTNAME = { ...Object.fromEntries(SPORT), swimming: 'Schwimmen', walking: 'Gehen', hiking: 'Wandern' };

async function ladeZiele() {
  const ziele = await invoke('goals_list');
  const box = $('#ziel-liste');
  box.textContent = '';
  for (const z of ziele) {
    const aktiv = z.status === 'active';
    const teile = [
      z.sport_type ? SPORTNAME[z.sport_type] : '',
      z.target_date ? datum(z.target_date + 'T00:00') : 'dauerhaft',
      z.config?.distance_m ? zahl(z.config.distance_m / 1000, z.config.distance_m % 1000 ? 3 : 0) + ' km' : '',
      z.target_time_s ? 'Zielzeit ' + uhrzeit(z.target_time_s) : '',
      z.status === 'reached' ? 'erreicht' : aktiv ? '' : 'beendet',
    ].filter(Boolean);
    const knopf = (text, status) => {
      const b = el('button', { className: 'leise', 'aria-label': `${text}: ${z.title}` }, text);
      b.onclick = () => tue(b, async () => { await invoke('goal_set_status', { id: z.id, status }); await ladeZiele(); });
      return b;
    };
    const strecke = el('div', {});
    box.append(el('div', { className: `ziel ${aktiv ? '' : 'ruht'}` },
      el('div', { className: 'zeile' }, el('div', {}, el('h3', {}, z.title), el('p', { className: 'hinweis' }, teile.join(', '))),
        el('div', { className: 'zeile links' }, ...(aktiv ? [knopf('Erreicht', 'reached'), knopf('Beenden', 'abandoned')] : [knopf('Wieder aufnehmen', 'active')]))),
      strecke));
    if (z.target_date) tue(null, () => zeigeStrecke(z, strecke));
  }
  if (!ziele.length) {
    box.append(el('p', {}, 'Noch kein Ziel. Trag zum Beispiel einen Lauf mit Termin und ein dauerhaftes Kraftziel ein.'));
    $('#ziel-neu').open = true;
  }
}

/// Wettkampfstrecke eines Ziels: Hoehenprofil und Renneinteilung.
async function zeigeStrecke(z, box) {
  const s = await invoke('goal_route', { goalId: z.id });
  const waehlen = el('button', { className: s ? 'text' : 'leise' }, s ? 'Andere Datei wählen' : 'Wettkampfstrecke hinzufügen (GPX)');
  waehlen.onclick = () => tue(waehlen, async () => {
    if (!(await invoke('goal_route_choose', { goalId: z.id }))) return;
    await zeigeStrecke(z, box);
    melde('Strecke gespeichert.');
  });
  if (!s) return box.replaceChildren(waehlen, el('p', { className: 'hinweis' }, 'Viele Veranstalter bieten die Strecke als GPX-Datei an. Sportpult zeigt dir damit das Höhenprofil, teilt das Rennen ein und nimmt die Steigungen in deinen Trainingsplan auf.'));
  const weg = el('button', { className: 'text' }, 'Strecke entfernen');
  weg.onclick = () => tue(weg, async () => { await invoke('goal_route_remove', { goalId: z.id }); await zeigeStrecke(z, box); });
  const p = s.punkte, e = s.einteilung;
  const profil = p.some((x) => x[1] != null) ? figur('Höhenprofil', `${zahl(s.distanz_m / 1000, 1)} km, ${zahl(s.auf_m)} Meter bergauf und ${zahl(s.ab_m)} Meter bergab`, liniendiagramm({
    titel: 'Höhenprofil', x: p.map((x) => x[0]), hoehe: 170, flaeche: true, xText: (i) => `km ${zahl(p[i][0] / 1000, 1)}`, xStriche: striche(0, s.distanz_m / 1000, 8).map((k) => [k * 1000, `${zahl(k, k % 1 ? 1 : 0)} km`]),
    reihen: [{ name: 'Höhe', farbe: 'hoehe', y: p.map((x) => x[1]) }], y: { text: (w) => zahl(w) + ' m' } }), { stufe: 'h4' }) : null;
  const plan = e?.length ? el('details', { open: true }, el('summary', {}, el('h4', {}, 'Renneinteilung')),
    el('p', { className: 'hinweis' }, `${s.aus_prognose ? 'Ohne Zielzeit gerechnet mit deiner Prognose' : 'Für deine Zielzeit'} von ${uhrzeit(s.zielzeit_s)}: überall gleich anstrengend, bergauf also langsamer und bergab schneller.`),
    el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Renneinteilung' }, tabelleAus(['Abschnitt', 'Bergauf', 'Bergab', 'Tempo /km', 'Zeit am Ende'],
      e.map((x) => [`km ${zahl(x.von_m / 1000, x.von_m % 1000 ? 1 : 0)} bis ${zahl(x.bis_m / 1000, x.bis_m % 1000 ? 1 : 0)}`, `${zahl(x.auf_m)} m`, `${zahl(x.ab_m)} m`, uhrzeit(x.s_km), uhrzeit(x.durchgang_s)]))), begriffe(['ebenes_tempo'])) : null;
  const karte = streckenbild(p.map((x) => ({ lat: x[2], lon: x[3] })), 240, 'Verlauf der Wettkampfstrecke');
  box.replaceChildren(...[
    s.abweichung != null ? el('p', { className: 'vermerk' }, `Die Datei ist ${zahl(Math.abs(s.abweichung))} % ${s.abweichung > 0 ? 'länger' : 'kürzer'} als die Strecke deines Ziels. Prüfe, ob es die richtige ist.`) : null,
    el('div', { className: 'raster breit-2' }, ...[karte?.bild, profil].filter(Boolean)), plan, el('div', { className: 'zeile links' }, waehlen, weg)].filter(Boolean));
}

const zahlAus = (id) => ($(id).value === '' ? null : Number($(id).value));

function verdrahteZiele() {
  const form = $('#ziel-form');
  const art = () => form.querySelector('[name=ziel-art]:checked').value;
  const anzeigen = () => {
    form.classList.toggle('dauerhaft', art() === 'direction');
    $('#ziel-datum').required = art() === 'event';
  };
  form.addEventListener('change', anzeigen);
  anzeigen();
  form.onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const termin = art() === 'event';
      const strecke = zahlAus('#ziel-km');
      const zeit = $('#ziel-zeit').value.trim().split(':').map(Number);
      await invoke('goal_save', {
        goal: {
          id: null,
          kind: art(),
          title: $('#ziel-titel').value,
          sport_type: $('#ziel-sport').value || null,
          target_date: termin ? $('#ziel-datum').value : null,
          target_time_s: termin && zeit.length > 1 ? zeit[0] * 3600 + zeit[1] * 60 + (zeit[2] || 0) : null,
          distance_m: termin && strecke ? strecke * 1000 : null,
          budget: null,
        },
      });
      form.reset();
      anzeigen();
      $('#ziel-neu').open = false;
      await ladeZiele();
      melde('Ziel gespeichert. Es steht jetzt auch beim Trainingsplan.');
      await zeigeWeiter();
    });
  };
  $('#profil-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      await invoke('profile_save', {
        profile: {
          stunden_von: zahlAus('#p-von'),
          stunden_bis: zahlAus('#p-bis'),
          einheiten: zahlAus('#p-einheiten'),
          hfmax: zahlAus('#p-hfmax'),
          einschraenkungen: $('#p-einschraenkungen').value,
          ausruestung: $('#p-ausruestung').value,
          sonstiges: $('#p-sonstiges').value,
        },
      });
      melde('Profil gespeichert. Deine Angaben stehen jetzt auch beim Trainingsplan.');
      await zeigeWeiter();
    });
  };
}

async function zeigeWeiter() {
  const [ziele, p] = await Promise.all([invoke('goals_list'), invoke('profile_get')]);
  const ziel = ziele.some((z) => z.status === 'active');
  $('#weiter-text').textContent = !ziel ? 'Trag zuerst oben ein Ziel ein.'
    : stundenText(p) || p.einheiten ? 'Alles Nötige ist da. Auf der nächsten Seite entsteht daraus dein Plan.'
      : 'Dein Ziel ist da. Mit den Stunden pro Woche passt der Plan besser in deinen Alltag.';
}

async function ladeProfil() {
  const p = await invoke('profile_get');
  $('#p-von').value = p.stunden_von ?? '';
  $('#p-bis').value = p.stunden_bis ?? '';
  $('#p-einheiten').value = p.einheiten ?? '';
  $('#p-hfmax').value = p.hfmax ?? '';
  $('#p-einschraenkungen').value = p.einschraenkungen;
  $('#p-ausruestung').value = p.ausruestung;
  $('#p-sonstiges').value = p.sonstiges;
}

// --- Verbindungen und Sicherung --------------------------------------------

async function ladeVerbindungen() {
  await ladeStand();
  for (const [q, v] of Object.entries(verbindungen)) {
    const karte = $('#v-' + q);
    if (!karte) continue;
    const stand = karte.querySelector('.stand');
    stand.textContent = '';
    stand.append(el('span', { className: v.connected ? 'ok' : 'aus' }, v.connected ? 'Verbunden' : 'Nicht verbunden'));
    if (q !== 'claude' && v.activities) stand.append(`, ${zahl(v.activities)} Aktivitäten`);
    if (laufend.has(q)) stand.append(', lädt gerade. Beim ersten Mal kann das einige Minuten dauern.');
    else if (q !== 'claude' && v.last_success_at) stand.append(`, zuletzt geladen ${vor(v.last_success_at)}`);
    if (v.last_error && !laufend.has(q)) stand.append(el('p', { className: 'warnung' }, 'Der letzte Versuch hat nicht geklappt. ' + verstaendlich(v.last_error)));
    const eingabe = karte.querySelector('.eingabe');
    if (eingabe) eingabe.hidden = v.connected;
    karte.querySelector('[data-trennen]').hidden = !v.connected;
  }
  $('[data-verbinden=garmin]').textContent = verbindungen.garmin.connected ? 'Neu anmelden' : 'Mit Garmin verbinden';
  $('[data-verbinden=garmin]').classList.toggle('leise', verbindungen.garmin.connected);
  await ladeOriginale();
  const letzte = await invoke('backup_last');
  $('#sicherung-stand').textContent = letzte ? `Letzte Sicherung ${vor(letzte)}` : 'Noch keine Sicherung gespeichert';
}

async function ladeOriginale() {
  const o = await invoke('originals_status');
  const box = $('#originale');
  box.textContent = '';
  if (!o.total) return;
  const fertig = o.done >= o.total;
  const text = fertig
    ? `Alle Originaldateien sind auf diesem PC gesichert: ${zahl(o.files)} Dateien, ${groesse(o.bytes)}.`
    : `Originaldateien: ${zahl(o.done)} von ${zahl(o.total)} gesichert, ${groesse(o.bytes)}. ` +
      (o.running ? 'Der Rest lädt im Hintergrund, neueste zuerst. Das dauert beim ersten Mal eine Weile.' : 'Der Rest lädt beim nächsten Holen der Daten oder beim nächsten Start weiter, spätestens in einer Stunde.');
  box.append(el('progress', { max: o.total, value: o.done, 'aria-label': 'Gesicherte Originaldateien' }), el('p', { className: 'hinweis' }, text));
  if (o.refused) box.append(el('p', { className: 'hinweis' }, `${zahl(o.refused)} ${o.refused === 1 ? 'Datei hat' : 'Dateien hat'} Garmin bisher nicht herausgegeben. Sportpult versucht es am nächsten Tag wieder.`));
  if (o.error && !o.running && !fertig) box.append(el('p', { className: 'vermerk' }, `Das Laden der Originaldateien wurde unterbrochen: ${o.error}.`));
}

function verdrahteVerbindungen() {
  $('[data-verbinden=garmin]').onclick = (ev) => tue(ev.currentTarget, () => invoke('garmin_connect'));
  for (const b of document.querySelectorAll('[data-trennen]')) {
    b.onclick = () => tue(b, async () => {
      await invoke('disconnect', { source: b.dataset.trennen });
      await ladeVerbindungen();
      melde('Verbindung getrennt. Geladene Daten bleiben erhalten.');
    });
  }
  for (const b of document.querySelectorAll('[data-link]')) b.onclick = () => tue(b, () => invoke('open_link', { ziel: b.dataset.link }));
  $('#v-concept2').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      await invoke('concept2_connect', { token: $('#c2-token').value });
      $('#c2-token').value = '';
      await ladeVerbindungen();
      melde('Concept2 ist verbunden. Die Einheiten werden geladen.');
      abgleichen(['concept2']);
    });
  };
  $('#v-claude').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const value = $('#claude-key').value.trim();
      if (!value) throw 'Bitte den API-Key einfügen.';
      await invoke('secret_set', { key: 'anthropic_api_key', value });
      $('#claude-key').value = '';
      await ladeVerbindungen();
      melde('API-Key gespeichert.');
    });
  };
  $('#btn-ordner').onclick = (ev) => tue(ev.currentTarget, () => invoke('open_data_folder'));
  $('#btn-sicherung').onclick = (ev) => tue(ev.currentTarget, async () => {
    const r = await invoke('backup_create');
    if (!r) return;
    await ladeVerbindungen();
    melde(`Sicherung gespeichert: ${r.path} (${groesse(r.bytes)})`);
  });
  $('#btn-zurueckspielen').onclick = (ev) => tue(ev.currentTarget, async () => {
    const r = await invoke('backup_choose');
    if (!r) return;
    const inhalt = `Die Sicherung enthält ${zahl(r.activities)} Aktivitäten, ${zahl(r.goals)} Ziele und ${zahl(r.plans)} Planfassungen${r.newest ? `, zuletzt vom ${datum(r.newest)}` : ''}. Sie ersetzt alles, was jetzt in Sportpult steht. Vorher legt Sportpult eine Kopie des jetzigen Stands im Datenordner ab. Garmin und Concept2 bleiben verbunden.`;
    if (!(await frage('Sicherung einspielen?', inhalt, 'Einspielen und neu starten'))) return;
    await invoke('backup_restore');
  });
}

/// Rueckfrage vor einem Schritt, der sich nicht zuruecknehmen laesst.
function frage(titel, text, ja) {
  $('#frage-titel').textContent = titel;
  $('#frage-text').textContent = text;
  $('#frage-ja').textContent = ja;
  const d = $('#frage');
  return new Promise((ok) => {
    let antwort = false;
    $('#frage-ja').onclick = () => { antwort = true; d.close(); };
    d.addEventListener('close', () => ok(antwort), { once: true });
    d.showModal();
  });
}

/// Version unten im Menue. Ein Klick sucht nach Updates, wenn sie eingerichtet sind.
async function verdrahteVersion() {
  const i = await invoke('app_info');
  const k = $('#btn-version');
  k.textContent = `Version ${i.version}`;
  k.title = i.updates ? 'Nach Updates suchen' : 'Zu Version und Updates';
  k.setAttribute('aria-label', `Version ${i.version}, ${k.title.toLowerCase()}`);
  $('#update-stand').textContent = `Du nutzt Version ${i.version}.`;
  $('#update-hinweis').textContent = i.updates ? 'Sportpult sucht nur nach Updates, wenn du es sagst. Deine Daten bleiben beim Update erhalten.' : 'Updates per Klick sind noch nicht eingerichtet. Bis dahin installierst du eine neue Version einfach über die alte. Deine Daten bleiben dabei erhalten.';
  $('#btn-update').textContent = 'Nach Updates suchen';
  $('#btn-update').hidden = !i.updates;
  const suchen = (ev) => tue(ev.currentTarget, async () => {
    if (!i.updates) return (location.hash = '#verbindungen');
    const u = await invoke('update_check');
    if (!u) return melde('Sportpult ist aktuell.');
    if (!(await frage(`Version ${u.version} ist da`, 'Sportpult lädt das Update, installiert es und startet neu. Deine Daten bleiben erhalten.', 'Jetzt aktualisieren'))) return;
    melde('Das Update wird geladen. Sportpult startet danach von selbst neu.');
    await invoke('update_install');
  });
  k.onclick = suchen;
  $('#btn-update').onclick = suchen;
}

// --- Start -----------------------------------------------------------------

/// Ansicht nach einem Abgleich auffrischen, ohne Eingaben zu verwerfen.
async function auffrischen() {
  await ladeStand();
  const name = aktuelleAnsicht();
  if (['uebersicht', 'aktivitaeten', 'bestleistungen', 'verbindungen', 'analyse', 'gesundheit', 'kalender'].includes(name)) await ansichten[name]();
}

window.addEventListener('DOMContentLoaded', async () => {
  verdrahteTeilen();
  verdrahtePlan();
  verdrahteZiele();
  verdrahteVerbindungen();
  $('#btn-abgleich').onclick = () => abgleichen(Object.keys(QUELLEN).filter((q) => verbindungen[q].connected));
  let tippen;
  const suche = () => tue(null, () => ladeAktivitaeten(true));
  $('#f-text').oninput = () => { clearTimeout(tippen); tippen = setTimeout(suche, 250); };
  $('#filter').onchange = (ev) => ev.target.id !== 'f-text' && suche();
  $('#filter').onsubmit = (ev) => { ev.preventDefault(); suche(); };
  $('#filter').onreset = () => setTimeout(suche);
  $('#btn-mehr').onclick = (ev) => tue(ev.currentTarget, () => ladeAktivitaeten(false));
  window.addEventListener('scroll', () => { if (aktuelleAnsicht() === 'aktivitaeten') rollorte.aktivitaeten = scrollY; }, { passive: true });
  for (const a of document.querySelectorAll('[data-symbol]')) a.prepend(symbol(a.dataset.symbol));
  for (const b of document.querySelectorAll('[data-schliessen]')) b.onclick = () => b.closest('dialog').close();
  verdrahteKalender();
  tue(null, verdrahteVersion);
  const designKnopf = () => {
    $('#btn-design').textContent = istHell() ? 'Dunkles Design' : 'Helles Design';
    document.querySelector(`[name=design][value=${istHell() ? 'hell' : 'dunkel'}]`).checked = true;
  };
  for (const r of document.querySelectorAll('[name=design]')) r.onchange = () => { setzeDesign(r.value === 'hell'); designKnopf(); };
  $('#meldung-zu').onclick = () => ($('#meldung').hidden = true);
  designKnopf();
  $('#btn-design').onclick = () => {
    setzeDesign(!istHell());
    designKnopf();
  };
  window.addEventListener('hashchange', zeigeAnsicht);

  const { listen } = window.__TAURI__.event;
  await listen('sync-progress', ({ payload }) => {
    if (payload.phase === 'start') laufend.add(payload.source);
    if (payload.phase === 'done') laufend.delete(payload.source);
    // Ein neuer Versuch laeuft oder hat geklappt: der alte Fehler gilt nicht mehr.
    if (payload.phase !== 'merge' && !payload.error && abgleichFehler) {
      if ($('#meldung-text').textContent === verstaendlich(abgleichFehler)) $('#meldung').hidden = true;
      if (payload.phase === 'done') abgleichFehler = '';
    }
    if (payload.error) abgleichFehler = payload.error;
    if (payload.phase === 'done') tue(null, auffrischen);
    else tue(null, ladeStand);
  });
  await listen('zusammengefuehrt', () => tue(null, auffrischen));
  await listen('garmin-connected', ({ payload }) => {
    if (!payload.ok) return melde('Garmin wurde nicht verbunden. ' + verstaendlich(payload.error), true);
    melde('Garmin ist verbunden. Die letzten 10 Jahre werden geladen.');
    return abgleichen(['garmin']);
  });
  await listen('gesundheit', ({ payload }) => {
    // Waehrend des Ladens nur den Stand zeigen, sonst springt die Seite.
    if (aktuelleAnsicht() === 'gesundheit' && (payload.phase === 'fertig' || !$('#gesundheit-inhalt').children.length)) tue(null, ladeGesundheit);
    if (aktuelleAnsicht() === 'uebersicht' && payload.phase === 'fertig') tue(null, () => ladeTagesform($('#tagesform')));
  });
  $('#gesundheit-im-plan').onchange = (ev) => tue(ev.target, async () => {
    await invoke('health_plan_set', { on: ev.target.checked });
    melde(ev.target.checked ? 'Der nächste Auftrag enthält deine Mittelwerte.' : 'Der Auftrag enthält keine Gesundheitswerte.');
  });
  await listen('originale', () => {
    if (aktuelleAnsicht() === 'verbindungen') tue(null, ladeOriginale);
  });

  await tue(null, ladeStand);
  await zeigeAnsicht();
  await tue(null, () => invoke('scheduler_start'));
});
