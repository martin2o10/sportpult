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
  if (status === 401 || status === 403) return quelle[1] === 'concept2' ? 'Concept2 hat den Token nicht angenommen. Kopiere ihn noch einmal vollständig aus dem Logbook oder erzeuge dort einen neuen.' : `${name} hat den Zugang abgelehnt. Melde dich unter „Ich“, „Einstellungen“ neu an.`;
  if (status === 429) return `${name} lässt gerade keine weiteren Abfragen zu. Versuche es in einer Stunde noch einmal.`;
  if (status >= 500) return `Bei ${name} gibt es gerade eine Störung. Versuche es später noch einmal.`;
  return `${name}: ${quelle[2]}`;
}

let meldungTimer;
/// Eigener Rueckweg der letzten Meldung, sonst gilt "undo".
let meldungZurueck = null;
/// `zurueck`: die Aenderung laesst sich mit einem Klick zuruecknehmen, true fuer
/// "undo" oder eine eigene Funktion.
function melde(text, fehler = false, zurueck = false) {
  const m = $('#meldung'), dialog = document.querySelector('dialog[open]');
  // Hinter einem offenen Dialog waere die Meldung nicht zu sehen.
  if (dialog && m.parentElement !== dialog) dialog.prepend(m);
  $('#meldung-zurueck').hidden = !zurueck;
  meldungZurueck = typeof zurueck === 'function' ? zurueck : null;
  m.setAttribute('role', fehler ? 'alert' : 'status');
  m.classList.toggle('fehler', fehler);
  $('#meldung-text').textContent = text;
  m.hidden = false;
  clearTimeout(meldungTimer);
  if (!fehler) meldungTimer = setTimeout(() => (m.hidden = true), zurueck ? 15000 : 6000);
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

// --- Aufklappen -------------------------------------------------------------

/// Titel eines Bereichs, daneben zugeklappt das Wichtigste in Kurzform.
const klappKopf = (titel, kurz) => el('summary', {}, el('h2', {}, titel), kurz ? el('span', { className: 'kurztext' }, kurz) : null);

/// Merkt sich je Bereich, ob er offen ist. Nur was der Nutzer selbst klappt,
/// zaehlt, nicht was die App zum Anspringen oeffnet.
function verdrahteKlapp() {
  for (const d of document.querySelectorAll('[data-klapp]')) {
    const merk = merker.lesen('klapp-' + d.id);
    if (merk) d.open = merk === 'auf';
    d.addEventListener('click', (ev) => {
      if (ev.target.closest('summary')?.parentElement === d) setTimeout(() => merker.merken('klapp-' + d.id, d.open ? 'auf' : 'zu'));
    });
  }
}

// --- Navigation ------------------------------------------------------------

const ansichten = {
  uebersicht: ladeUebersicht,
  aktivitaet: () => ladeAktivitaet(parameter()),
  analyse: ladeAnalyse,
  gesundheit: ladeGesundheit,
  lexikon: ladeLexikon,
  uebungen: ladeUebungen,
  schwachstellen: ladeSchwachstellen,
  aktivitaeten: () => ladeAktivitaeten(true),
  bestleistungen: ladeBestleistungen,
  rueckblick: ladeRueckblick,
  teilen: ladeTeilen,
  plan: ladePlan,
  kalender: ladeKalender,
  ziele: ladeZielUndRahmen,
  verbindungen: ladeVerbindungen,
};

function aktuelleAnsicht() {
  const n = location.hash.slice(1).split('/')[0];
  return n in ansichten ? n : 'uebersicht';
}

/// Zahl hinter dem Schraegstrich, z. B. 12 in #aktivitaet/12.
const parameter = () => Number(location.hash.split('/')[1]) || 0;

/// Die vier Bereiche im Menue und ihre Seiten. Die erste oeffnet der Menuepunkt.
/// `uhr`: Seite braucht Messwerte und fehlt beim Training ohne Uhr.
const BEREICHE = [
  { seiten: [['uebersicht', 'Heute']] },
  { seiten: [['plan', 'Mein Plan'], ['kalender', 'Kalender']] },
  { seiten: [['aktivitaeten', 'Alle Trainings'], ['analyse', 'Analyse'], ['bestleistungen', 'Bestleistungen'], ['rueckblick', 'Jahresrückblick'], ['uebungen', 'Übungen'], ['teilen', 'Bilder teilen']] },
  { seiten: [['ziele', 'Ziel und Zeit'], ['schwachstellen', 'Schwachstellen'], ['gesundheit', 'Gesundheit', 'uhr'], ['lexikon', 'Begriffe'], ['verbindungen', 'Einstellungen']] },
];
const bereichVon = (name) => BEREICHE.find((b) => b.seiten.some(([s]) => s === name)) || BEREICHE[0];

/// Seiten, in denen beim Training ohne Uhr noch nichts steht.
const leereSeiten = new Set();

/// Reiter oben auf der Seite, `name` ist die offene Seite.
function zeigeReiter(name) {
  const { seiten } = bereichVon(name), box = $('#reiter');
  box.hidden = seiten.length < 2;
  box.replaceChildren(...seiten.filter(([s]) => !leereSeiten.has(s)).map(([s, text, uhr]) => {
    const a = el('a', { href: '#' + s, className: uhr ? 'mit-uhr' : '' }, text);
    if (s === name) a.setAttribute('aria-current', 'page');
    return a;
  }));
}

let vorigeAnsicht = null;
const rollorte = {};

async function zeigeAnsicht() {
  const name = aktuelleAnsicht();
  const erste = vorigeAnsicht === null;
  // Zurueck aus einer Aktivitaet: Liste an derselben Stelle, ohne neu zu laden.
  const zurueck = name === 'aktivitaeten' && vorigeAnsicht === 'aktivitaet' && $('#akt-liste').children.length > 0;
  if (vorigeAnsicht === 'ziele' && name !== 'ziele') await tue(null, verlasseZiele);
  vorigeAnsicht = name;
  for (const s of document.querySelectorAll('main > section')) s.hidden = s.id !== name;
  const seite = name === 'aktivitaet' ? 'aktivitaeten' : name;
  const menue = bereichVon(seite).seiten[0][0];
  zeigeReiter(seite);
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
  // Eine Seite darf selbst ein Feld anspringen.
  if (!erste && aktuelleAnsicht() === name && !$('#' + name).contains(document.activeElement)) {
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
  await ladeOhneUhr();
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

// --- Sportarten ------------------------------------------------------------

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
const SPORTNAME = { ...Object.fromEntries(SPORT), swimming: 'Schwimmen', walking: 'Gehen', hiking: 'Wandern' };
const farbgruppe = (sport) => (SPORT.some(([s]) => s === sport) ? sport : 'other');

/// Leere Seite: wofuer sie da ist und was als Naechstes zu tun ist.
function nochNichts(wofuer) {
  const verbunden = istVerbunden();
  if (ohneUhrAktiv()) return el('div', { className: 'karte leerseite' }, el('p', {}, wofuer), el('p', {}, 'Trag nach dem Training ein, was du gemacht hast. Sportart, Tag und Dauer genügen.'), eintragenKnopf(''));
  return el('div', { className: 'karte leerseite' }, el('p', {}, wofuer),
    el('p', {}, laufend.size ? 'Deine Trainings werden gerade geladen. Beim ersten Mal dauert das einige Minuten.' : verbunden ? 'Bisher ist noch keine Einheit geladen. Klicke im Menü auf „Neue Daten holen“.' : 'Dafür braucht Sportpult zuerst deine Trainings.'),
    laufend.size || verbunden ? null : el('a', { className: 'knopf', href: '#verbindungen' }, 'Garmin oder Concept2 verbinden'));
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
      el('small', {}, (name ? a.sport_name + ', ' : '') + wannText(a, true))),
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
    el('p', { className: 'hinweis' }, 'Das könnte jeweils dieselbe Einheit sein. Bis du entscheidest, zählen beide.'));
  const zeile = (a) => el('li', {}, `${a.source === 'manual' ? 'Selbst eingetragen' : QUELLEN[a.source] ?? a.source}: ${a.sport_name}, ${wannText(a)}, ${werte(a).join(', ')}`);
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

// --- Verbindungen und Sicherung --------------------------------------------

async function ladeVerbindungen() {
  await ladeStand();
  tue(null, ladeHinweise);
  tue(null, ladeWetterKarte);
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
    const inhalt = `Die Sicherung enthält ${zahl(r.activities)} Aktivitäten, ${zahl(r.goals)} Ziele und ${zahl(r.plans)} Planfassungen${r.newest ? `, zuletzt vom ${datum(r.newest)}` : ''}. Sie ersetzt alles, was jetzt ${nutzer.users.length > 1 ? `bei ${aktiverNutzer().name}` : 'in Sportpult'} steht. Vorher legt Sportpult eine Kopie des jetzigen Stands im Datenordner ab. Garmin und Concept2 bleiben verbunden.`;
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
  if (['uebersicht', 'aktivitaeten', 'bestleistungen', 'verbindungen', 'analyse', 'kalender', 'gesundheit'].includes(name)) await ansichten[name]();
  // Beim Plan nur der Kalender, damit eine eingefuegte Antwort stehen bleibt.
  if (name === 'plan') await ladePlanWochen();
}

window.addEventListener('DOMContentLoaded', async () => {
  if ((await tue(null, ladeBenutzer)) === false) return;
  verdrahteBenutzer();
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
  verdrahteEintragen();
  verdrahteMitreden();
  verdrahteUebungen();
  verdrahteJetzt();
  verdrahteSchwachstellen();
  verdrahteBlaetter();
  verdrahteKlapp();
  tue(null, verdrahteVersion);
  const designKnopf = () => {
    document.querySelector(`[name=design][value=${istHell() ? 'hell' : 'dunkel'}]`).checked = true;
  };
  for (const r of document.querySelectorAll('[name=design]')) r.onchange = () => { setzeDesign(r.value === 'hell'); designKnopf(); };
  $('#meldung-zu').onclick = () => ($('#meldung').hidden = true);
  designKnopf();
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
