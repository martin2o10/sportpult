// Teilbare Bilder: zeichnet Aktivitaet, Woche, Monat oder Jahr auf ein Canvas.
// Hochgeladen wird nichts, das Bild wird nur gespeichert oder kopiert.
// Die Motive stehen in szenen.js, Hilfsfunktionen ($, el, zahl, tue ...) in app.js.

const FORMATE = { beitrag: 1350, story: 1920 };
const BREITE = 1080;
const MONATE = ['Januar', 'Februar', 'März', 'April', 'Mai', 'Juni', 'Juli', 'August', 'September', 'Oktober', 'November', 'Dezember'];

// Was aufs Bild kommt. false: erst nach dem Anhaken.
const TEILE = [
  ['strecke', 'Strecke', true],
  ['zeit', 'Zeit', true],
  ['tempo', 'Tempo', true],
  ['hoehe', 'Höhenmeter', true],
  ['takt', 'Schlagfrequenz', true],
  ['woche', 'Mal in der Woche', true],
  ['monat', 'Mal im Monat', true],
  ['uebungen', 'Übungen', true],
  ['gewicht', 'Gewicht', false],
  ['anzahl', 'Einheiten', true],
  ['puls', 'Puls', false],
  ['kcal', 'Kalorien', false],
  ['sportarten', 'Sportarten', true],
  ['pb', 'Bestleistung', true],
  ['datum', 'Datum', true],
  ['marke', 'Logo', true],
];
const MOTIV = { running: 'berge', cycling: 'rad', rowing: 'boot', strength: 'kraft', yoga: 'yoga', sup: 'sup', other: 'berge' };

const teilen = { inhalt: 'aktivitaet', akt: null, zurueck: 0, foto: null, daten: null, lauf: 0, logo: null };

// --- Zeitraeume ------------------------------------------------------------

const tagText = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const plusTage = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
const tagMonat = (d) => `${d.getDate()}. ${MONATE[d.getMonth()]}`;

/// Kalenderwoche nach ISO 8601: massgeblich ist der Donnerstag.
function kalenderwoche(montag) {
  const donnerstag = plusTage(montag, 3);
  const erster = new Date(donnerstag.getFullYear(), 0, 1);
  return 1 + Math.floor(Math.round((donnerstag - erster) / 864e5) / 7);
}

/// Zeitraum `zurueck` Schritte vor dem laufenden, mit der Zahl seiner Tage.
function zeitraum(art, zurueck, heute) {
  const j = heute.getFullYear();
  const m = heute.getMonth();
  let von, bis, titel, neben;
  if (art === 'woche') {
    von = plusTage(heute, -((heute.getDay() + 6) % 7) - 7 * zurueck);
    bis = plusTage(von, 6);
    titel = `Woche ${kalenderwoche(von)}`;
    neben = `${von.getMonth() === bis.getMonth() ? von.getDate() + '.' : tagMonat(von)} bis ${tagMonat(bis)} ${bis.getFullYear()}`;
  } else if (art === 'monat') {
    von = new Date(j, m - zurueck, 1);
    bis = new Date(j, m - zurueck + 1, 0);
    titel = `${MONATE[von.getMonth()]} ${von.getFullYear()}`;
  } else {
    von = new Date(j - zurueck, 0, 1);
    bis = new Date(j - zurueck, 11, 31);
    titel = String(von.getFullYear());
  }
  if (!neben) neben = zurueck ? '' : `Stand ${tagMonat(heute)}`;
  const platz = (datum) => Math.round((new Date(datum + 'T00:00') - von) / 864e5);
  return { von: tagText(von), bis: tagText(bis), titel, neben, tage: Math.round((bis - von) / 864e5) + 1, platz };
}

// --- Inhalte ---------------------------------------------------------------

/// Stunden und Minuten; ab 100 Stunden nur noch Stunden.
function zeitWert(s) {
  const min = Math.round(s / 60);
  if (min < 60) return [String(min), 'Minuten'];
  if (min >= 6000) return [zahl(min / 60), 'Stunden'];
  return [`${Math.floor(min / 60)}:${String(min % 60).padStart(2, '0')}`, 'Stunden'];
}
const kmWert = (m) => [zahl(m / 1000, m < 100000 ? 1 : 0), 'km'];

function tempoWert(sport, m, s) {
  if (!m || !s) return null;
  if (sport === 'running' || sport === 'walking' || sport === 'hiking') return [uhrzeit(s / (m / 1000)), 'min/km'];
  if (sport === 'rowing') return [uhrzeit(s / (m / 500)), 'min/500 m'];
  if (sport === 'cycling') return [zahl((m / s) * 3.6, 1), 'km/h'];
  return null;
}

// Bei mehreren Saetzen klingt die Einzahl falsch: "Klimmzüge 4 × 8".
const MEHRZAHL = { Klimmzug: 'Klimmzüge', Liegestütz: 'Liegestütze', Kniebeuge: 'Kniebeugen', Frontkniebeuge: 'Frontkniebeugen', Ausfallschritt: 'Ausfallschritte', Bizepscurl: 'Bizepscurls' };

/// "8" oder "6–10".
function spanne(werte, stellen = 0) {
  const [von, bis] = [Math.min(...werte), Math.max(...werte)].map((w) => zahl(w, w % 1 ? stellen : 0));
  return von === bis ? von : `${von}–${bis}`;
}

/// Saetze je Uebung in der Reihenfolge des Trainings. Saetze, die Garmin keiner
/// Uebung zuordnen konnte, stehen zusammen am Ende.
function uebungsliste(saetze, mitGewicht, bestwerte = []) {
  const je = new Map();
  for (const s of saetze) je.set(s.uebung, [...(je.get(s.uebung) || []), s]);
  const unbekannt = je.get(null);
  je.delete(null);
  const anzahl = (n) => `${n} ${n === 1 ? 'Satz' : 'Sätze'}`;
  const liste = [...je].map(([name, s]) => {
    const wdh = s.map((x) => x.wdh).filter((w) => w > 0);
    const kg = s.map((x) => x.kg).filter((g) => g > 0);
    // Fehlt die Zahl nur bei einem Teil der Saetze, waere "4 × 8" falsch.
    let menge = wdh.length === s.length ? `${s.length} × ${spanne(wdh)}` : anzahl(s.length);
    if (mitGewicht && kg.length) menge += ` · ${spanne(kg, 1)} kg`;
    return [name.replace(/^[^ ]+/, (w) => MEHRZAHL[w] || w), menge, bestwerte.includes(name.toLowerCase())];
  });
  if (unbekannt) liste.push([liste.length ? 'Weitere Übungen' : 'Übungen', anzahl(unbekannt.length), false]);
  return liste;
}

/// `werte` in der Reihenfolge auf dem Bild, der erste angehakte steht gross.
async function datenAktivitaet(a) {
  const [mehr, pbs] = await Promise.all([invoke('share_activity', { id: a.id }), invoke('records_list')]);
  const zeit = mehr?.dauer_s || a.duration_s;
  const gruppe = farbgruppe(a.sport_type);
  const tag = new Date(a.start_time);
  const hoehe = ['running', 'cycling', 'other'].includes(gruppe) && a.elevation_gain_m >= 1;
  const yoga = gruppe === 'yoga' && mehr;
  return {
    titel: a.name || a.sport_name,
    fuss: `${a.name && a.name !== a.sport_name ? a.sport_name.replace(/ \(.*\)/, '') + ', ' : ''}${tagMonat(tag)} ${tag.getFullYear()}`,
    datei: `${a.sport_name}-${tagText(tag)}`,
    szene: MOTIV[gruppe],
    figur: gruppe === 'running',
    start: 3 + (a.id % 6),
    werte: {
      strecke: a.distance_m > 0 && !yoga ? kmWert(a.distance_m) : null,
      zeit: !(zeit > 0) ? null : yoga ? [zahl(zeit / 60), Math.round(zeit / 60) === 1 ? 'Minute' : 'Minuten'] : zeitWert(zeit),
      tempo: tempoWert(a.sport_type, a.distance_m, zeit),
      hoehe: hoehe ? [zahl(a.elevation_gain_m), 'Höhenmeter'] : null,
      takt: gruppe === 'rowing' && mehr?.schlagfrequenz ? [zahl(mehr.schlagfrequenz), 'Schläge/min'] : null,
      woche: yoga ? [zahl(mehr.in_woche), 'Mal in der Woche'] : null,
      monat: yoga ? [zahl(mehr.in_monat), `Mal im ${MONATE[tag.getMonth()]}`] : null,
      puls: a.avg_heart_rate ? [String(a.avg_heart_rate), 'Puls'] : null,
      kcal: a.calories_kcal ? [zahl(a.calories_kcal), 'kcal'] : null,
    },
    saetze: gruppe === 'strength' && mehr?.saetze.length ? mehr.saetze : null,
    pb: pbs.filter((p) => p.activity_id === a.id),
  };
}

const zeitText = (s) => {
  const [w, e] = zeitWert(s);
  return `${w} ${e === 'Minuten' ? 'min' : 'h'}`;
};

async function datenZeitraum(art) {
  const z = zeitraum(art, teilen.zurueck, new Date());
  const tage = await invoke('share_period', { from: z.von, to: z.bis });
  const summe = (liste, feld) => liste.reduce((s, t) => s + t[feld], 0);
  const strecke = summe(tage, 'distanz_m');
  const hoehe = summe(tage, 'hoehenmeter');
  const kcal = summe(tage, 'kcal');
  const anzahl = summe(tage, 'anzahl');
  const von = new Date(z.von + 'T00:00');
  const bild = {};
  if (art === 'jahr') {
    // Je Monat 16 Stuetzpunkte fuer den Hoehenzug.
    bild.monate = MONATE.map(() => Array(16).fill(0));
    for (const t of tage) {
      const [, mo, ta] = t.datum.split('-').map(Number);
      bild.monate[mo - 1][Math.floor((ta - 1) / 2)] += t.dauer_s;
    }
  } else {
    bild.tage = Array(z.tage).fill(0);
    for (const t of tage) bild.tage[z.platz(t.datum)] += t.dauer_s;
    bild.erster = (von.getDay() + 6) % 7;
  }
  return {
    leer: !summe(tage, 'dauer_s'),
    zeitraum: z.neben ? `${z.titel}, ${z.neben}` : z.titel,
    titel: { woche: 'Meine Woche', monat: `Mein ${MONATE[von.getMonth()]}`, jahr: `Mein Jahr ${von.getFullYear()}` }[art],
    fuss: { woche: `${z.titel}, ${z.neben}`, monat: z.titel, jahr: z.neben || 'Ein Höhenzug je Monat' }[art],
    datei: z.titel.replaceAll(' ', '-') + (art === 'woche' ? '-' + z.von.slice(0, 4) : ''),
    szene: art,
    start: 3,
    ...bild,
    werte: {
      zeit: zeitWert(summe(tage, 'dauer_s')),
      anzahl: [zahl(anzahl), anzahl === 1 ? 'Einheit' : 'Einheiten'],
      strecke: strecke ? kmWert(strecke) : null,
      hoehe: hoehe >= 1 ? [zahl(hoehe), 'Höhenmeter'] : null,
      kcal: kcal ? [zahl(kcal), 'kcal'] : null,
    },
    sport: SPORT.map(([s, name]) => ({ s, name, dauer_s: summe(tage.filter((x) => farbgruppe(x.sport) === s), 'dauer_s') }))
      .filter((x) => x.dauer_s)
      .sort((a, b) => (a.s === 'other') - (b.s === 'other') || b.dauer_s - a.dauer_s),
  };
}

// --- Zeichnen --------------------------------------------------------------

const cssFarbe = (name) => getComputedStyle(document.documentElement).getPropertyValue('--' + name).trim();

function zeichne(canvas, d, an, format, foto) {
  const palette = {
    oben: cssFarbe('himmel-oben'), mitte: cssFarbe('himmel-mitte'), unten: cssFarbe('himmel-unten'), sonne: cssFarbe('sonne'),
    nah: cssFarbe('seite'), akzent: cssFarbe('akzent'), tinte: cssFarbe('tinte'),
  };
  // Ab 10 Stunden gerundet, sonst passen kaum drei Sportarten in die Zeile.
  const mitText = (r, farbe) => ({ ...r, text: r.dauer_s < 36000 ? zeitText(r.dauer_s) : `${zahl(r.dauer_s / 3600)} h`, farbe: cssFarbe(farbe) });
  const liste = d.saetze && an.has('uebungen');
  const pb = an.has('pb') && d.pb ? d.pb : [];
  // Kraft-Bestwerte stehen direkt an der Uebung, wenn die Liste zu sehen ist.
  const inListe = (p) => liste && p.einheit === 'kg';
  zeichneBild(canvas, BREITE, FORMATE[format], palette, {
    ...d,
    foto,
    logo: an.has('marke') ? teilen.logo : null,
    fuss: an.has('datum') ? d.fuss : '',
    werte: Object.entries(d.werte).filter(([k, w]) => w && an.has(k)).map(([, w]) => w),
    uebungen: liste ? uebungsliste(d.saetze, an.has('gewicht'), pb.filter(inListe).map((p) => p.name.toLowerCase())) : [],
    // Ein Kraft-Bestwert ist ein Gewicht und richtet sich nach diesem Haken.
    pb: pb.filter((p) => !inListe(p)).slice(0, 2).map((p) => (p.einheit === 'kg' && !an.has('gewicht') ? p.name : `${p.name}: ${pbWert(p)}`)),
    sport: an.has('sportarten') && d.sport ? d.sport.map((r) => mitText(r, r.s)) : null,
    restSport: (rest) => mitText({ name: 'Weitere', dauer_s: rest.reduce((s, r) => s + r.dauer_s, 0) }, 'other'),
  });
}

// --- Ansicht ---------------------------------------------------------------

function teileAn() {
  let gemerkt = {};
  try {
    gemerkt = JSON.parse(localStorage.getItem('teilen')) || {};
  } catch { /* Unlesbares verwerfen, es gelten die Vorgaben. */ }
  return new Map(TEILE.map(([k, , vorgabe]) => [k, gemerkt[k] ?? vorgabe]));
}

/// Von einer Aktivitaet aus: Ansicht mit dieser Einheit oeffnen.
function teileAktivitaet(a) {
  teilen.akt = a;
  teilen.inhalt = 'aktivitaet';
  location.hash = '#teilen';
}

async function ladeTeilen() {
  const wahl = $('#t-akt');
  const liste = (await invoke('activities_list', { filter: { limit: 100 } })).items;
  // Die gewaehlte Einheit kann aelter sein als die Liste.
  const gewaehlte = teilen.akt && (liste.find((a) => a.id === teilen.akt.id) || teilen.akt);
  if (gewaehlte && !liste.includes(gewaehlte)) liste.push(gewaehlte);
  teilen.akt = gewaehlte || liste[0] || null;
  wahl.replaceChildren(...liste.map((a) => el('option', { value: a.id },
    `${datum(a.start_time)}, ${a.name && a.name !== a.sport_name ? `${a.sport_name}: ${a.name}` : a.sport_name}`)));
  if (teilen.akt) wahl.value = teilen.akt.id;
  wahl.onchange = () => {
    teilen.akt = liste.find((a) => a.id === Number(wahl.value));
    tue(null, ladeBild);
  };
  document.querySelector(`[name=t-inhalt][value=${teilen.inhalt}]`).checked = true;
  $('.teilen').hidden = !liste.length;
  $('#t-nichts').hidden = !!liste.length;
  $('#t-nichts').replaceChildren(...(liste.length ? [] : [nochNichts('Aus jeder Einheit und jeder Woche macht Sportpult hier ein Bild für Instagram oder Strava.')]));
  if (liste.length) await ladeBild();
}

/// Laedt die Zahlen zur Auswahl und zeichnet neu.
async function ladeBild() {
  const lauf = ++teilen.lauf;
  const akt = teilen.inhalt === 'aktivitaet';
  $('#t-akt-zeile').hidden = !akt;
  $('#t-zeit-zeile').hidden = akt;
  $('#t-spaeter').disabled = teilen.zurueck === 0;
  const d = !akt ? await datenZeitraum(teilen.inhalt) : teilen.akt ? await datenAktivitaet(teilen.akt) : null;
  // Inzwischen wurde etwas anderes gewaehlt.
  if (lauf !== teilen.lauf) return;
  teilen.daten = d;
  if (d) {
    $('#t-zeitraum').textContent = d.zeitraum || '';
    $('#t-titel').value = d.titel;
  }
  zeigeBild();
}

function zeigeBild() {
  const d = teilen.daten;
  const leer = !d || d.leer;
  $('#t-leer').hidden = !leer;
  $('#t-bild').hidden = leer;
  $('#t-optionen').hidden = leer;
  $('#btn-t-speichern').disabled = leer;
  $('#btn-t-kopieren').disabled = leer;
  if (leer) return;
  const an = teileAn();
  const da = {
    ...d.werte, uebungen: d.saetze, gewicht: d.saetze?.some((s) => s.kg > 0) || d.pb?.some((p) => p.einheit === 'kg'),
    sportarten: d.sport, pb: d.pb?.length, datum: true, marke: true,
  };
  $('#t-teile').replaceChildren(...TEILE.filter(([k]) => da[k]).map(([k, name]) => {
    const haken = el('input', { type: 'checkbox', id: 't-teil-' + k, checked: an.get(k) });
    haken.onchange = () => {
      localStorage.setItem('teilen', JSON.stringify({ ...Object.fromEntries(teileAn()), [k]: haken.checked }));
      male();
    };
    return el('label', {}, haken, ' ' + name);
  }));
  $('#btn-t-foto-weg').hidden = !teilen.foto;
  male();
}

function male() {
  const an = new Set([...teileAn()].filter(([, ja]) => ja).map(([k]) => k));
  const format = document.querySelector('[name=t-format]:checked').value;
  zeichne($('#t-bild'), { ...teilen.daten, titel: $('#t-titel').value.trim() }, an, format, teilen.foto);
}

function verdrahteTeilen() {
  const logo = new Image();
  logo.onload = () => {
    teilen.logo = logo;
    if (teilen.daten && !teilen.daten.leer) male();
  };
  logo.src = 'logo.svg';
  for (const r of document.querySelectorAll('[name=t-inhalt]')) {
    r.onchange = () => {
      teilen.inhalt = r.value;
      teilen.zurueck = 0;
      tue(null, ladeBild);
    };
  }
  for (const r of document.querySelectorAll('[name=t-format]')) r.onchange = male;
  const schritt = (n) => () => {
    teilen.zurueck = Math.max(0, teilen.zurueck + n);
    tue(null, ladeBild);
  };
  $('#t-frueher').onclick = schritt(1);
  $('#t-spaeter').onclick = schritt(-1);
  $('#t-titel').oninput = male;
  $('#btn-t-foto').onclick = () => $('#t-foto').click();
  $('#t-foto').onchange = (ev) => {
    const [datei] = ev.target.files;
    ev.target.value = '';
    if (!datei) return;
    tue($('#btn-t-foto'), async () => {
      try {
        teilen.foto = await createImageBitmap(datei);
      } catch {
        throw 'Dieses Foto lässt sich nicht öffnen. JPG und PNG gehen, HEIC vom iPhone meist nicht.';
      }
      zeigeBild();
    });
  };
  $('#btn-t-foto-weg').onclick = () => {
    teilen.foto = null;
    zeigeBild();
  };
  $('#btn-t-speichern').onclick = (ev) => tue(ev.currentTarget, async () => {
    const format = document.querySelector('[name=t-format]:checked').value;
    const name = `Sportpult-${teilen.daten.datei}-${format}.png`.replace(/[^\p{L}\p{N}.-]+/gu, '-');
    const pfad = await invoke('image_save', { name, pngBase64: $('#t-bild').toDataURL('image/png').split(',')[1] });
    if (pfad) melde('Bild gespeichert: ' + pfad);
  });
  $('#btn-t-kopieren').onclick = (ev) => tue(ev.currentTarget, async () => {
    const png = new Promise((ok, fehler) => $('#t-bild').toBlob((b) => (b ? ok(b) : fehler('Das Bild ließ sich nicht erzeugen.')), 'image/png'));
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': png })]);
    melde('Bild kopiert.');
  });
}
