// Sportpult Oberflaeche: ohne Build-Schritt. Ruft die Tauri-Commands auf und
// zeigt die Antworten. Texte aus Daten gehen immer ueber textContent.

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const $ = (sel) => document.querySelector(sel);

function el(tag, props = {}, ...kinder) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k in e) e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...kinder.filter((k) => k != null && k !== ''));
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

// --- Meldungen -------------------------------------------------------------

let meldungTimer;
function melde(text, fehler = false) {
  const m = $('#meldung');
  m.textContent = text;
  m.classList.toggle('fehler', fehler);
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
    melde(String(e), true);
    return undefined;
  } finally {
    if (knopf) knopf.disabled = false;
  }
}

// --- Navigation ------------------------------------------------------------

const ansichten = {
  uebersicht: ladeUebersicht,
  aktivitaeten: () => ladeAktivitaeten(true),
  bestleistungen: ladeBestleistungen,
  teilen: ladeTeilen,
  plan: ladePlan,
  ziele: () => Promise.all([ladeZiele(), ladeProfil()]),
  verbindungen: ladeVerbindungen,
};

function aktuelleAnsicht() {
  const n = location.hash.slice(1);
  return n in ansichten ? n : 'uebersicht';
}

function zeigeAnsicht() {
  const name = aktuelleAnsicht();
  for (const s of document.querySelectorAll('main > section')) s.hidden = s.id !== name;
  for (const a of document.querySelectorAll('.leiste a')) {
    if (a.hash === '#' + name) a.setAttribute('aria-current', 'page');
    else a.removeAttribute('aria-current');
  }
  $('#meldung').hidden = true;
  window.scrollTo(0, 0);
  return tue(null, ansichten[name]);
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
      const teile = [`${r.new} neu`, `${r.changed} geändert`];
      if (r.missing) teile.push(`${r.missing} in der Quelle gelöscht`);
      if (r.failed.length) teile.push(`${r.failed.length} nicht geladen, wird erneut versucht`);
      melde(`${QUELLEN[q]} abgeglichen: ${teile.join(', ')}.`, r.failed.length > 0);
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
  const [wochen, ziele, letzte, profil, plaene] = await Promise.all([
    invoke('weeks_overview', { weeks: 12 }),
    invoke('goals_list'),
    invoke('activities_list', { limit: 1 }),
    invoke('profile_get'),
    invoke('plan_list'),
  ]);
  zeigeSchritte(ziele, profil, plaene);
  zeigeCountdown(ziele);
  zeigeDieseWoche(wochen[wochen.length - 1], profil);
  zeigeWochen(wochen);
  const box = $('#letzte');
  box.textContent = '';
  if (letzte.length) box.append(...einheitGross(letzte[0]), analyse(letzte[0]));
  else box.append(el('p', { className: 'hinweis' }, 'Noch keine Aktivitäten geladen.'));
}

function zeigeSchritte(ziele, profil, plaene) {
  const schritte = [
    [verbindungen.garmin?.connected, '#verbindungen', 'Garmin verbinden'],
    [verbindungen.concept2?.connected, '#verbindungen', 'Concept2 Logbook verbinden'],
    [ziele.some((z) => z.status === 'active'), '#ziele', 'Ziele eintragen'],
    [profil.einheiten || profil.stunden_von || profil.stunden_bis, '#ziele', 'Zeit, Einschränkungen und Ausrüstung angeben'],
    [plaene.length > 0, '#plan', 'Trainingsplan erstellen'],
  ];
  const box = $('#start-schritte');
  box.hidden = schritte.every(([fertig]) => fertig);
  box.textContent = '';
  box.append(
    el('h2', {}, 'So legst du los'),
    el('ol', { className: 'schritte' }, ...schritte.map(([fertig, ziel, text]) =>
      el('li', { className: fertig ? 'fertig' : '' }, fertig ? `${text}: erledigt` : el('a', { href: ziel }, text)))),
  );
}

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
    el('strong', {}, zahl((woche?.dauer_s || 0) / 3600, 1) + ' h'),
    ...(ziel ? [el('p', { className: 'hinweis' }, `Ziel ${ziel} h`)] : []),
  );
}

function zeigeWochen(wochen) {
  const box = $('#wochen');
  box.textContent = '';
  if (wochen.every((w) => w.dauer_s === 0)) {
    box.append(el('p', { className: 'hinweis' }, 'In den letzten 12 Wochen ist nichts aufgezeichnet.'));
    return;
  }
  const gruppen = wochen.map((w) => {
    const g = {};
    for (const u of Object.values(w.je_sportart)) g[farbgruppe(u.sport)] = (g[farbgruppe(u.sport)] || 0) + u.dauer_s / 3600;
    return g;
  });
  const benutzt = SPORT.filter(([s]) => gruppen.some((g) => g[s]));

  const B = 880, H = 190, balken = 32, links = 34, unten = 24, oben = 18;
  const max = Math.max(...wochen.map((w) => w.dauer_s / 3600));
  const schritt = [0.5, 1, 2, 5, 10, 20].find((s) => max / s <= 5) || 50;
  const decke = Math.ceil(max / schritt) * schritt;
  const y = (h) => oben + (H - oben - unten) * (1 - h / decke);
  const breite = (B - links) / wochen.length;
  const bild = svg('svg', { viewBox: `0 0 ${B} ${H}`, role: 'img', 'aria-label': 'Trainingsstunden der letzten 12 Wochen je Sportart' });
  for (let h = 0; h <= decke + 1e-9; h += schritt) {
    bild.append(
      svg('line', { x1: links, x2: B, y1: y(h), y2: y(h), class: h ? 'gitter' : 'achse' }),
      svg('text', { x: links - 8, y: y(h) + 4, 'text-anchor': 'end' }, h === 0 ? '0' : `${zahl(h, h % 1 ? 1 : 0)} h`),
    );
  }
  wochen.forEach((w, i) => {
    const x = links + i * breite + (breite - balken) / 2;
    let summe = 0;
    const teile = SPORT.filter(([s]) => gruppen[i][s]);
    teile.forEach(([s], n) => {
      const von = y(summe);
      summe += gruppen[i][s];
      const oberste = n === teile.length - 1;
      const hoehe = Math.max(von - y(summe) - (oberste ? 0 : 2), 1);
      const top = von - hoehe;
      const r = oberste ? Math.min(4, hoehe) : 0;
      bild.append(svg('path', {
        class: 'f-' + s,
        d: `M${x},${von}V${top + r}Q${x},${top} ${x + r},${top}H${x + balken - r}Q${x + balken},${top} ${x + balken},${top + r}V${von}Z`,
      }));
    });
    if (i % 2 === 1) bild.append(svg('text', { x: x + balken / 2, y: H - 6, 'text-anchor': 'middle' }, w.montag.slice(8) + '.' + w.montag.slice(5, 7) + '.'));
    if (i === wochen.length - 1 && summe) bild.append(svg('text', { x: x + balken / 2, y: y(summe) - 6, 'text-anchor': 'middle', class: 'wert' }, zahl(summe, 1) + ' h'));
    const feld = svg('rect', { x: links + i * breite, y: 0, width: breite, height: H - unten, class: 'treffer', tabindex: 0, 'aria-label': wochenText(w).join(', ') });
    const zeigen = () => zeigeTooltip(feld, wochenText(w));
    feld.addEventListener('pointerenter', zeigen);
    feld.addEventListener('focus', zeigen);
    feld.addEventListener('pointerleave', versteckeTooltip);
    feld.addEventListener('blur', versteckeTooltip);
    bild.append(feld);
  });
  const legende = el('ul', { className: 'legende' }, ...benutzt.map(([s, n]) => el('li', {}, el('i', { className: 'b-' + s }), n)));

  const kopf = ['Woche ab', ...benutzt.map(([, n]) => n), 'Gesamt'];
  const tabelle = el('table', {}, el('thead', {}, el('tr', {}, ...kopf.map((k) => el('th', {}, k)))),
    el('tbody', {}, ...wochen.map((w, i) => el('tr', {}, el('td', {}, datum(w.montag + 'T00:00')),
      ...benutzt.map(([s]) => el('td', {}, gruppen[i][s] ? dauer(gruppen[i][s] * 3600) : '–')), el('td', {}, dauer(w.dauer_s)))).reverse()));
  const tabBox = el('div', { className: 'rollen' }, tabelle);
  const alsTabelle = $('#btn-wochen-tabelle').getAttribute('aria-expanded') === 'true';
  tabBox.hidden = !alsTabelle;
  box.append(legende, bild, tabBox);
}

function wochenText(w) {
  const zeilen = [`Woche ab ${datum(w.montag + 'T00:00')}: ${dauer(w.dauer_s)}`];
  for (const [name, u] of Object.entries(w.je_sportart)) {
    zeilen.push([`${name} ${u.anzahl}×`, dauer(u.dauer_s), km(u.distanz_m), u.hoehenmeter >= 1 ? zahl(u.hoehenmeter) + ' Hm' : ''].filter(Boolean).join(', '));
  }
  return zeilen;
}

function zeigeTooltip(ziel, zeilen) {
  const t = $('#tooltip');
  t.textContent = '';
  zeilen.forEach((z, i) => t.append(el(i ? 'p' : 'strong', {}, z)));
  t.hidden = false;
  const r = ziel.getBoundingClientRect();
  t.style.left = Math.max(8, Math.min(r.left + r.width / 2 - t.offsetWidth / 2, innerWidth - t.offsetWidth - 8)) + 'px';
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
    a.elevation_gain_m >= 1 ? zahl(a.elevation_gain_m) + ' Hm' : '',
    a.avg_heart_rate ? 'Puls ' + a.avg_heart_rate : '',
    a.calories_kcal ? zahl(a.calories_kcal) + ' kcal' : '',
  ].filter(Boolean);
}

/// Grosse Darstellung fuer die Startseite, hoechstens vier Messwerte.
function einheitGross(a) {
  const min = Math.round(a.duration_s / 60);
  const messwerte = [
    a.distance_m ? [km(a.distance_m).replace(' km', ''), 'km'] : null,
    min < 60 ? [String(min), 'Minuten'] : [dauer(a.duration_s).replace(' h', ''), 'Stunden'],
    a.elevation_gain_m >= 1 ? [zahl(a.elevation_gain_m), 'Höhenmeter'] : null,
    a.avg_heart_rate ? [String(a.avg_heart_rate), 'Puls'] : null,
    a.calories_kcal ? [zahl(a.calories_kcal), 'kcal'] : null,
  ].filter(Boolean).slice(0, 4);
  const eigenerName = a.name && a.name !== a.sport_name;
  return [
    el('p', { className: 'titel' }, eigenerName ? a.name : a.sport_name),
    el('p', { className: 'hinweis art' }, el('i', { className: 'b-' + farbgruppe(a.sport_type) }), (eigenerName ? a.sport_name + ', ' : '') + datumLang(a.start_time)),
    el('dl', { className: 'messwerte' }, ...messwerte.map(([wert, einheit]) => el('div', {}, el('dt', {}, einheit), el('dd', {}, wert)))),
  ];
}

function einheitKopf(a) {
  return el('div', { className: 'einheit' },
    el('i', { className: 'punkt b-' + farbgruppe(a.sport_type) }),
    el('div', {},
      el('strong', {}, a.name && a.name !== a.sport_name ? `${a.sport_name}: ${a.name}` : a.sport_name),
      el('p', { className: 'hinweis' }, datumLang(a.start_time))),
    el('p', { className: 'werte' }, ...werte(a).map((w) => el('span', {}, w))));
}

function punkte(titel, liste, klasse) {
  if (!liste?.length) return null;
  return el('div', { className: klasse }, el('h3', {}, titel),
    el('ul', {}, ...liste.map((p) => el('li', {}, typeof p === 'string' ? p : p.text,
      p.label && p.bezug !== 'allgemein' ? el('small', {}, ' ' + p.label) : null))));
}

function analyse(a) {
  const b = a.basis?.bewertung;
  const box = el('div', { className: 'analyse' });
  if (b) {
    const teile = [punkte('Das war gut', b.gut, 'gut'), punkte('Das geht besser', b.besser, 'besser'), punkte('Zur Einordnung', b.hinweise, '')].filter(Boolean);
    box.append(...(teile.length ? teile : [el('p', { className: 'hinweis' }, 'Für eine Bewertung fehlen noch Vergleichsdaten oder ein Ziel.')]));
  }
  const knopf = el('button', { className: 'text' }, b ? 'Neu bewerten' : 'Einheit bewerten');
  knopf.onclick = () => tue(knopf, async () => {
    await invoke('analysis_regenerate', { activityId: a.id });
    const [neu] = await invoke('activities_list', { limit: 1, id: a.id });
    if (neu) box.replaceWith(analyse(neu));
  });
  const bild = el('button', { className: 'text' }, 'Bild teilen');
  bild.onclick = () => teileAktivitaet(a);
  box.append(el('div', { className: 'zeile links' }, knopf, bild));
  return box;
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

async function ladeAktivitaeten(neu) {
  const liste = $('#akt-liste');
  if (neu) geladen = 0;
  if (neu) await ladeDoppelte();
  const rows = await invoke('activities_list', { limit: SEITE, offset: geladen, sport: $('#filter-sport').value || null });
  if (neu) liste.textContent = '';
  geladen += rows.length;
  let jahr = liste.lastElementChild?.dataset.jahr;
  for (const a of rows) {
    const j = String(new Date(a.start_time).getFullYear());
    if (j !== jahr) liste.append(el('h2', { className: 'jahr' }, j));
    jahr = j;
    const d = el('details', { className: 'karte aktivitaet' }, el('summary', {}, einheitKopf(a)));
    d.dataset.jahr = j;
    if (a.missing) d.append(geloescht(a, d));
    d.addEventListener('toggle', () => d.append(analyse(a)), { once: true });
    liste.append(d);
  }
  if (!geladen) liste.append(el('p', { className: 'hinweis' }, 'Keine Aktivitäten vorhanden.'));
  $('#btn-mehr').hidden = rows.length < SEITE;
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
  if (p.einheit === 'hm') return zahl(p.wert) + ' Hm';
  if (p.einheit === 'kg') return zahl(p.wert, p.wert % 1 ? 1 : 0) + ' kg';
  return p.gruppe === 'Ergometer' ? zahl(p.wert) + ' m' : zahl(p.wert / 1000, 1) + ' km';
}

async function ladeBestleistungen() {
  const liste = await invoke('records_list');
  const box = $('#pb');
  box.textContent = '';
  if (!liste.length) {
    box.append(el('p', { className: 'karte' }, 'Noch keine Bestleistungen. Sie erscheinen, sobald passende Aktivitäten geladen sind.'));
    return;
  }
  for (const gruppe of new Set(liste.map((p) => p.gruppe))) {
    box.append(el('div', { className: 'karte' }, el('h2', {}, gruppe),
      el('dl', { className: 'pb' }, ...liste.filter((p) => p.gruppe === gruppe).map((p) =>
        el('div', {}, el('dt', {}, p.name), el('dd', {}, pbWert(p)),
          el('dd', { className: 'hinweis' }, datum(p.start_time), p.zusatz ? el('br') : null, p.zusatz))))));
  }
}

// --- Trainingsplan ---------------------------------------------------------

let plaene = [];
let planErstelltSeit = null;
const HERKUNFT = { claude: 'von Claude', eingefuegt: 'eingefügt', bearbeitet: 'von dir bearbeitet' };

async function ladePlan(waehle) {
  plaene = await invoke('plan_list');
  const da = plaene.length > 0;
  $('#plan-anpassen').hidden = !da;
  $('#plan-karte').hidden = !da;
  $('#plan-erstellen-h').textContent = da ? 'Neue Fassung erstellen' : 'Plan erstellen';
  const key = verbindungen.claude?.connected;
  $('#btn-plan-claude').hidden = !key;
  $('#btn-plan-kopieren').classList.toggle('leise', !!key);
  $('#plan-weg').textContent = (key
    ? 'Claude schreibt den Plan direkt hier. '
    : 'Kopiere den Auftrag, füge ihn in claude.ai ein und hol die Antwort hierher zurück. ')
    + 'Dabei gehen deine Ziele, dein Profil und die letzten 8 Trainingswochen an Claude.';
  if (!da) return;
  const wahl = $('#plan-fassung');
  wahl.textContent = '';
  plaene.forEach((p, i) => wahl.append(el('option', { value: p.id }, `${datum(p.created_at)}, ${HERKUNFT[p.origin]}${i ? '' : ' (aktuell)'}`)));
  if (typeof waehle === 'number') wahl.value = waehle;
  zeigeFassung();
}

const gewaehlt = () => plaene.find((p) => p.id === Number($('#plan-fassung').value));

function zeigeFassung() {
  const p = gewaehlt();
  const aktuell = p === plaene[0];
  $('#plan-titel').textContent = aktuell ? 'Dein aktueller Plan' : 'Frühere Fassung';
  $('#plan-grund').textContent = `${datum(p.created_at)}, ${HERKUNFT[p.origin]}` + (p.feedback ? `. Deine Rückmeldung: ${p.feedback}` : '');
  $('#plan-text').textContent = p.content;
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
  p.textContent = `Claude schreibt seit ${uhrzeit((Date.now() - planErstelltSeit) / 1000)} min. Das dauert meist einige Minuten, du kannst solange weiterarbeiten.`;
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
      const id = await invoke('plan_generate', r);
      feedbackLeeren();
      await ladePlan(id);
      melde('Dein neuer Plan ist fertig.');
    } finally {
      planErstelltSeit = null;
    }
  });
  $('#btn-plan-kopieren').onclick = (ev) => tue(ev.currentTarget, async () => {
    await navigator.clipboard.writeText(await invoke('plan_prompt', rueckmeldung()));
    $('#plan-einfuegen').open = true;
    melde('Auftrag kopiert. Jetzt in claude.ai einfügen.');
  });
  $('#btn-plan-uebernehmen').onclick = (ev) => tue(ev.currentTarget, async () => {
    const id = await invoke('plan_save', { content: $('#plan-antwort').value, origin: 'eingefuegt', ...rueckmeldung() });
    $('#plan-antwort').value = '';
    $('#plan-einfuegen').open = false;
    feedbackLeeren();
    await ladePlan(id);
    melde('Plan gespeichert.');
  });
  $('#btn-plan-bearbeiten').onclick = () => {
    $('#plan-edit-text').value = gewaehlt().content;
    $('#plan-text').hidden = true;
    $('#plan-edit').hidden = false;
    $('#plan-edit-text').focus();
  };
  $('#btn-edit-abbrechen').onclick = zeigeFassung;
  $('#btn-edit-speichern').onclick = (ev) => tue(ev.currentTarget, async () => {
    await ladePlan(await invoke('plan_save', { content: $('#plan-edit-text').value, origin: 'bearbeitet' }));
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
  const ul = $('#ziel-liste');
  ul.textContent = '';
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
      const b = el('button', { className: 'leise' }, text);
      b.onclick = () => tue(b, async () => { await invoke('goal_set_status', { id: z.id, status }); await ladeZiele(); });
      return b;
    };
    ul.append(el('li', { className: aktiv ? '' : 'ruht' },
      el('div', {}, el('strong', {}, z.title), el('p', { className: 'hinweis' }, teile.join(', '))),
      el('div', { className: 'zeile links' }, ...(aktiv ? [knopf('Erreicht', 'reached'), knopf('Beenden', 'abandoned')] : [knopf('Wieder aufnehmen', 'active')]))));
  }
  if (!ziele.length) {
    ul.append(el('li', {}, 'Noch kein Ziel. Trag zum Beispiel einen Lauf mit Termin und ein dauerhaftes Kraftziel ein.'));
    $('#ziel-neu').open = true;
  }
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
      melde('Ziel gespeichert.');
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
          einschraenkungen: $('#p-einschraenkungen').value,
          ausruestung: $('#p-ausruestung').value,
          sonstiges: $('#p-sonstiges').value,
        },
      });
      melde('Profil gespeichert.');
    });
  };
}

async function ladeProfil() {
  const p = await invoke('profile_get');
  $('#p-von').value = p.stunden_von ?? '';
  $('#p-bis').value = p.stunden_bis ?? '';
  $('#p-einheiten').value = p.einheiten ?? '';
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
    if (v.last_error && !laufend.has(q)) stand.append(el('p', { className: 'warnung' }, 'Letzter Versuch fehlgeschlagen: ' + v.last_error));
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

async function ladeOriginale(fehler) {
  const o = await invoke('originals_status');
  const box = $('#originale');
  box.textContent = '';
  if (!o.total) return;
  const text = o.done >= o.total
    ? `Alle Originaldateien sind auf diesem PC gesichert: ${zahl(o.files)} Dateien, ${groesse(o.bytes)}.`
    : `Originaldateien: ${zahl(o.done)} von ${zahl(o.total)} gesichert, ${groesse(o.bytes)}. ` +
      (o.running ? 'Läuft im Hintergrund weiter.' : 'Geht beim nächsten Abgleich oder Start weiter.');
  box.append(el('progress', { max: o.total, value: o.done, 'aria-label': 'Gesicherte Originaldateien' }), el('p', { className: 'hinweis' }, text));
  if (fehler) box.append(el('p', { className: 'warnung' }, 'Unterbrochen: ' + fehler));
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
}

// --- Start -----------------------------------------------------------------

/// Ansicht nach einem Abgleich auffrischen, ohne Eingaben zu verwerfen.
async function auffrischen() {
  await ladeStand();
  const name = aktuelleAnsicht();
  if (['uebersicht', 'aktivitaeten', 'bestleistungen', 'verbindungen'].includes(name)) await ansichten[name]();
}

window.addEventListener('DOMContentLoaded', async () => {
  verdrahteTeilen();
  verdrahtePlan();
  verdrahteZiele();
  verdrahteVerbindungen();
  $('#btn-abgleich').onclick = () => abgleichen(Object.keys(QUELLEN).filter((q) => verbindungen[q].connected));
  $('#filter-sport').onchange = () => tue(null, () => ladeAktivitaeten(true));
  $('#btn-mehr').onclick = (ev) => tue(ev.currentTarget, () => ladeAktivitaeten(false));
  $('#btn-wochen-tabelle').onclick = (ev) => {
    const an = ev.currentTarget.getAttribute('aria-expanded') !== 'true';
    ev.currentTarget.setAttribute('aria-expanded', an);
    ev.currentTarget.textContent = an ? 'Tabelle ausblenden' : 'Als Tabelle';
    const t = $('#wochen .rollen');
    if (t) t.hidden = !an;
  };
  const designKnopf = () => ($('#btn-design').textContent = istHell() ? 'Dunkles Design' : 'Helles Design');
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
      if ($('#meldung').textContent === abgleichFehler) $('#meldung').hidden = true;
      if (payload.phase === 'done') abgleichFehler = '';
    }
    if (payload.error) abgleichFehler = payload.error;
    if (payload.phase === 'done') tue(null, auffrischen);
    else tue(null, ladeStand);
  });
  await listen('zusammengefuehrt', () => tue(null, auffrischen));
  await listen('garmin-connected', ({ payload }) => {
    if (!payload.ok) return melde('Garmin wurde nicht verbunden: ' + payload.error, true);
    melde('Garmin ist verbunden. Die letzten 10 Jahre werden geladen.');
    return abgleichen(['garmin']);
  });
  await listen('originale', ({ payload }) => {
    if (aktuelleAnsicht() === 'verbindungen') tue(null, () => ladeOriginale(payload.error));
  });

  await tue(null, ladeStand);
  await zeigeAnsicht();
  await tue(null, () => invoke('scheduler_start'));
});
