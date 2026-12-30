// Teilbare Bilder: zeichnet Aktivitaet, Woche, Monat oder Jahr auf ein Canvas.
// Hochgeladen wird nichts, das Bild wird nur gespeichert oder kopiert.
// Hilfsfunktionen ($, el, zahl, tue ...) stehen in app.js.

const FORMATE = {
  beitrag: { h: 1350, oben: 84, unten: 76 },
  // Oben und unten liegt in Storys die Bedienung der App ueber dem Bild.
  story: { h: 1920, oben: 260, unten: 320 },
};
const BREITE = 1080;
const RAND = 84;
const INNEN = BREITE - 2 * RAND;
const MONATE = ['Januar', 'Februar', 'März', 'April', 'Mai', 'Juni', 'Juli', 'August', 'September', 'Oktober', 'November', 'Dezember'];

// Was aufs Bild kommt. false: erst nach dem Anhaken, weil es Gesundheitsdaten sind.
const TEILE = [
  ['strecke', 'Strecke', true],
  ['zeit', 'Zeit', true],
  ['tempo', 'Tempo', true],
  ['hoehe', 'Höhenmeter', true],
  ['anzahl', 'Einheiten', true],
  ['puls', 'Puls', false],
  ['kcal', 'Kalorien', false],
  ['datum', 'Datum', true],
  ['pb', 'Bestleistung', true],
  ['diagramm', 'Diagramm', true],
  ['sportarten', 'Sportarten', true],
  ['marke', 'Schriftzug Sportpult', true],
];

const teilen = { inhalt: 'aktivitaet', akt: null, zurueck: 0, foto: null, daten: null, lauf: 0 };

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

/// Zeitraum `zurueck` Schritte vor dem laufenden, mit den Balken des Diagramms.
function zeitraum(art, zurueck, heute) {
  const j = heute.getFullYear();
  const m = heute.getMonth();
  let von, bis, titel, neben, balken;
  if (art === 'woche') {
    von = plusTage(heute, -((heute.getDay() + 6) % 7) - 7 * zurueck);
    bis = plusTage(von, 6);
    titel = `Woche ${kalenderwoche(von)}`;
    neben = `${von.getMonth() === bis.getMonth() ? von.getDate() + '.' : tagMonat(von)} bis ${tagMonat(bis)} ${bis.getFullYear()}`;
    balken = ['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So'];
  } else if (art === 'monat') {
    von = new Date(j, m - zurueck, 1);
    bis = new Date(j, m - zurueck + 1, 0);
    titel = `${MONATE[von.getMonth()]} ${von.getFullYear()}`;
    balken = Array.from({ length: bis.getDate() }, (_, i) => (i % 7 ? '' : `${i + 1}.`));
  } else {
    von = new Date(j - zurueck, 0, 1);
    bis = new Date(j - zurueck, 11, 31);
    titel = String(von.getFullYear());
    balken = MONATE.map((n) => n[0]);
  }
  if (!neben) neben = zurueck ? '' : `Stand ${tagMonat(heute)}`;
  const platz = (datum) => {
    const [, mo, ta] = datum.split('-').map(Number);
    if (art === 'jahr') return mo - 1;
    if (art === 'monat') return ta - 1;
    return Math.round((new Date(datum + 'T00:00') - von) / 864e5);
  };
  return { von: tagText(von), bis: tagText(bis), titel, neben, balken, platz };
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

async function datenAktivitaet(a) {
  const [reihe, pbs] = await Promise.all([invoke('share_activity', { id: a.id }), invoke('records_list')]);
  const zeit = reihe.length ? reihe[reihe.length - 1].dauer_s : a.duration_s;
  const mitStrecke = a.distance_m > 0;
  return {
    titel: a.name || a.sport_name,
    art: a.sport_name,
    farbe: farbgruppe(a.sport_type),
    neben: new Date(a.start_time).toLocaleDateString('de-DE', { day: 'numeric', month: 'long', year: 'numeric' }),
    datei: `${a.sport_name}-${tagText(new Date(a.start_time))}`,
    werte: {
      strecke: mitStrecke ? kmWert(a.distance_m) : null,
      zeit: zeit > 0 ? zeitWert(zeit) : null,
      tempo: tempoWert(a.sport_type, a.distance_m, zeit),
      hoehe: a.elevation_gain_m >= 1 ? [zahl(a.elevation_gain_m), 'Höhenmeter'] : null,
      puls: a.avg_heart_rate ? [String(a.avg_heart_rate), 'Puls'] : null,
      kcal: a.calories_kcal ? [zahl(a.calories_kcal), 'kcal'] : null,
    },
    pb: pbs.filter((p) => p.activity_id === a.id).slice(0, 2).map((p) => `${p.name}: ${pbWert(p)}`),
    reihe: reihe.length >= 3 ? reihe.map((r) => (mitStrecke ? r.distanz_m : r.dauer_s)) : null,
    reiheText: `${mitStrecke ? 'Strecke' : 'Dauer'} der letzten ${reihe.length} Einheiten`,
  };
}

async function datenZeitraum(art) {
  const z = zeitraum(art, teilen.zurueck, new Date());
  const tage = await invoke('share_period', { from: z.von, to: z.bis });
  const summe = (liste, feld) => liste.reduce((s, t) => s + t[feld], 0);
  const stapel = z.balken.map(() => ({}));
  for (const t of tage) {
    const b = stapel[z.platz(t.datum)];
    const g = farbgruppe(t.sport);
    b[g] = (b[g] || 0) + t.dauer_s;
  }
  const strecke = summe(tage, 'distanz_m');
  const hoehe = summe(tage, 'hoehenmeter');
  const kcal = summe(tage, 'kcal');
  const anzahl = summe(tage, 'anzahl');
  return {
    leer: !anzahl,
    titel: z.titel,
    neben: z.neben,
    datei: z.titel.replaceAll(' ', '-') + (art === 'woche' ? '-' + z.von.slice(0, 4) : ''),
    werte: {
      zeit: zeitWert(summe(tage, 'dauer_s')),
      anzahl: [zahl(anzahl), anzahl === 1 ? 'Einheit' : 'Einheiten'],
      strecke: strecke ? kmWert(strecke) : null,
      hoehe: hoehe >= 1 ? [zahl(hoehe), 'Höhenmeter'] : null,
      kcal: kcal ? [zahl(kcal), 'kcal'] : null,
    },
    stapel,
    balken: z.balken,
    sportarten: SPORT.map(([s, name]) => {
      const t = tage.filter((x) => farbgruppe(x.sport) === s);
      return { s, name, anzahl: summe(t, 'anzahl'), dauer: summe(t, 'dauer_s'), strecke: summe(t, 'distanz_m') };
    }).filter((x) => x.anzahl).sort((a, b) => b.dauer - a.dauer),
  };
}

// --- Zeichnen --------------------------------------------------------------

const cssFarbe = (name) => getComputedStyle(document.documentElement).getPropertyValue('--' + name).trim();
const schrift = (px, fett) => `${fett ? 650 : 400} ${px}px "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif`;

/// Bricht auf hoechstens `max` Zeilen um, der Rest wird mit … gekuerzt.
function umbruch(c, text, breite, max) {
  const zeilen = [];
  let rest = text.trim().split(/\s+/);
  while (rest.length && zeilen.length < max) {
    let n = 1;
    while (n < rest.length && c.measureText(rest.slice(0, n + 1).join(' ')).width <= breite) n++;
    let zeile = rest.slice(0, n).join(' ');
    rest = rest.slice(n);
    const letzte = zeilen.length === max - 1 && rest.length > 0;
    if (letzte || c.measureText(zeile).width > breite) {
      if (letzte) zeile += ' ' + rest.join(' ');
      while (zeile && c.measureText(zeile + '…').width > breite) zeile = zeile.slice(0, -1);
      zeile = zeile.trimEnd() + '…';
    }
    zeilen.push(zeile);
  }
  return zeilen;
}

function zeichne(canvas, d, an, format, foto) {
  const f = FORMATE[format];
  canvas.width = BREITE;
  canvas.height = f.h;
  const c = canvas.getContext('2d');
  const farbe = Object.fromEntries(['seite', 'tinte', 'leise', 'linie', 'akzent', ...SPORT.map(([s]) => s)].map((n) => [n, cssFarbe(n)]));
  const nebenfarbe = foto ? '#e4e4e4' : farbe.leise;
  const text = (t, x, y, px, { fett = false, fuell = farbe.tinte, rechts = false } = {}) => {
    c.font = schrift(px, fett);
    c.fillStyle = fuell;
    c.textAlign = rechts ? 'right' : 'left';
    c.fillText(t, x, y);
    return c.measureText(t).width;
  };
  const kasten = (x, y, b, h, r, fuell) => {
    c.fillStyle = fuell;
    c.beginPath();
    c.roundRect(x, y, b, h, r);
    c.fill();
  };

  c.fillStyle = farbe.seite;
  c.fillRect(0, 0, BREITE, f.h);
  if (foto) {
    const s = Math.max(BREITE / foto.width, f.h / foto.height);
    c.drawImage(foto, (BREITE - foto.width * s) / 2, (f.h - foto.height * s) / 2, foto.width * s, foto.height * s);
  }

  const fuss = an.has('marke') ? 60 : 0;
  const luecke = 34;
  const verfuegbar = f.h - f.oben - f.unten - fuss;
  const belegt = () => bloecke.reduce((s, b) => s + b.h, 0) + luecke * Math.max(bloecke.length - 1, 0);

  // Jeder Block kennt seine Hoehe; ein Block mit `waechst` nimmt den Rest.
  const bloecke = [];
  const block = (h, malen, extra = {}) => bloecke.push({ h, malen, ...extra });

  const kopf = [d.art, an.has('datum') ? d.neben : ''];
  if (kopf[0] || kopf[1]) {
    block(66, (y) => {
      let x = RAND;
      if (kopf[0]) {
        kasten(x, y + 4, 36, 36, 8, farbe[d.farbe]);
        text(kopf[0], x + 54, y + 36, 38);
        x = BREITE - RAND;
      }
      if (kopf[1]) text(kopf[1], x, y + 36, 38, { fuell: nebenfarbe, rechts: !!kopf[0] });
    });
  }
  // Heisst die Einheit nur wie ihre Sportart, steht das schon in der Kopfzeile.
  const titel = d.titel === d.art ? '' : d.titel;
  if (titel) {
    c.font = schrift(76, true);
    const zeilen = umbruch(c, titel, INNEN, 2);
    block(zeilen.length * 88 + 20, (y) => zeilen.forEach((z, i) => text(z, RAND, y + 72 + i * 88, 76, { fett: true })));
  }

  const werte = Object.entries(d.werte).filter(([k, w]) => w && an.has(k)).map(([, w]) => w);
  const [haupt, ...weitere] = werte;
  if (haupt) {
    let px = foto ? 220 : d.stapel && format === 'beitrag' ? 200 : 270;
    c.font = schrift(64, true);
    const einheitB = c.measureText(haupt[1]).width + 24;
    c.font = schrift(px, true);
    px = Math.min(px, (px * (INNEN - einheitB)) / c.measureText(haupt[0]).width);
    block(px * 1.02, (y) => {
      const b = text(haupt[0], RAND - px * 0.03, y + px * 0.84, px, { fett: true, fuell: farbe.akzent });
      text(haupt[1], RAND + b + 24, y + px * 0.84, 64, { fett: true, fuell: farbe.akzent });
    });
  }
  if (weitere.length) {
    const spalten = weitere.length === 4 ? 2 : Math.min(weitere.length, 3);
    const breite = INNEN / spalten;
    block(Math.ceil(weitere.length / spalten) * 150 + 16, (y) => weitere.forEach(([wert, einheit], i) => {
      const x = RAND + (i % spalten) * breite;
      const yy = y + Math.floor(i / spalten) * 150;
      text(wert, x, yy + 76, 80, { fett: true });
      text(einheit, x, yy + 122, 36, { fuell: nebenfarbe });
    }));
  }
  if (d.pb?.length && an.has('pb')) {
    c.font = schrift(40, true);
    const zeilen = d.pb.map((p) => umbruch(c, 'Bestleistung ' + p, INNEN - 56, 1)[0]);
    block(zeilen.length * 84 + 8, (y) => zeilen.forEach((z, i) => {
      c.font = schrift(40, true);
      kasten(RAND, y + i * 84, c.measureText(z).width + 56, 70, 12, farbe.akzent);
      text(z, RAND + 28, y + i * 84 + 49, 40, { fett: true, fuell: farbe.seite });
    }));
  }
  // Auf einem Foto bleibt die Mitte frei, deshalb nur Zahlen.
  if (!foto && an.has('diagramm') && d.reihe) {
    block(250, (y, h) => {
      text(d.reiheText, RAND, y + 34, 34, { fuell: farbe.leise });
      const max = Math.max(...d.reihe) || 1;
      const schritt = (INNEN + 16) / d.reihe.length;
      const platz = h - 64;
      d.reihe.forEach((w, i) => {
        const bh = Math.max((platz * w) / max, 6);
        kasten(RAND + i * schritt, y + h - bh, schritt - 16, bh, [8, 8, 0, 0], i === d.reihe.length - 1 ? farbe.akzent : '#505050');
      });
    }, { waechst: true });
  }
  if (!foto && an.has('diagramm') && d.stapel) {
    block(190, (y, h) => {
      const summen = d.stapel.map((b) => Object.values(b).reduce((s, x) => s + x, 0));
      const max = Math.max(...summen) || 1;
      const abstand = d.stapel.length > 12 ? 8 : 20;
      const schritt = (INNEN + abstand) / d.stapel.length;
      const platz = h - 52;
      kasten(RAND, y + platz + 2, INNEN, 2, 0, farbe.linie);
      d.stapel.forEach((b, i) => {
        const x = RAND + i * schritt;
        const breite = schritt - abstand;
        c.save();
        c.beginPath();
        const ganz = (platz * summen[i]) / max;
        c.roundRect(x, y + platz - ganz, breite, ganz, [Math.min(8, breite / 3), Math.min(8, breite / 3), 0, 0]);
        c.clip();
        let unten = y + platz;
        for (const [s] of SPORT) {
          if (!b[s]) continue;
          const bh = (platz * b[s]) / max;
          c.fillStyle = farbe[s];
          c.fillRect(x, unten - bh, breite, Math.max(bh - (unten - bh > y + platz - ganz + 1 ? 3 : 0), 1));
          unten -= bh;
        }
        c.restore();
        c.font = schrift(32);
        c.fillStyle = farbe.leise;
        c.textAlign = 'center';
        c.fillText(d.balken[i], x + breite / 2, y + h - 6);
      });
    }, { waechst: true });
  }
  if (!foto && an.has('sportarten') && d.sportarten?.length) {
    // So viele Zeilen, wie noch Platz haben, mindestens zwei.
    const max = Math.max(2, Math.floor((verfuegbar - belegt() - luecke - 4) / 62));
    const liste = d.sportarten.length > max ? d.sportarten.slice(0, max - 1) : d.sportarten;
    const rest = d.sportarten.slice(liste.length);
    if (rest.length) {
      const s = (feld) => rest.reduce((n, r) => n + r[feld], 0);
      liste.push({ s: null, name: `${rest.length} weitere`, anzahl: s('anzahl'), dauer: s('dauer'), strecke: s('strecke') });
    }
    block(liste.length * 62 + 4, (y) => liste.forEach((r, i) => {
      const yy = y + i * 62 + 40;
      if (r.s) kasten(RAND, yy - 29, 32, 32, 7, farbe[r.s]);
      text(r.name, RAND + 50, yy, 38);
      text(`${zahl(r.anzahl)}×`, RAND + 400, yy, 38, { fuell: farbe.leise, rechts: true });
      text(zeitText(r.dauer), RAND + 660, yy, 38, { rechts: true });
      if (r.strecke) text(kmWert(r.strecke).join(' '), RAND + INNEN, yy, 38, { rechts: true });
    }));
  }

  // Reicht der Platz nicht, wird etwas verkleinert; bevor es zu klein wird,
  // entfaellt das Diagramm.
  const wachsend = bloecke.findIndex((b) => b.waechst);
  if (wachsend >= 0 && verfuegbar / belegt() < 0.85) bloecke.splice(wachsend, 1);
  const massstab = Math.min(1, verfuegbar / belegt());
  const frei = Math.max(verfuegbar - belegt(), 0);
  const waechst = bloecke.some((b) => b.waechst);
  let y = f.oben + (foto ? frei : waechst ? 0 : frei / 2);
  if (foto) {
    const start = Math.max(y - 260, 0);
    const v = c.createLinearGradient(0, start, 0, f.h);
    v.addColorStop(0, 'rgba(0,0,0,0)');
    v.addColorStop(Math.min(240 / (f.h - start), 0.5), 'rgba(0,0,0,0.55)');
    v.addColorStop(1, 'rgba(0,0,0,0.8)');
    c.fillStyle = v;
    c.fillRect(0, start, BREITE, f.h - start);
  }
  c.save();
  c.translate(RAND * (1 - massstab), y * (1 - massstab));
  c.scale(massstab, massstab);
  for (const b of bloecke) {
    const h = b.h + (b.waechst ? frei : 0);
    b.malen(y, h);
    y += h + luecke;
  }
  c.restore();
  if (fuss) text('Sportpult', RAND, f.h - f.unten, 34, { fett: true, fuell: nebenfarbe });
}

const zeitText = (s) => {
  const [w, e] = zeitWert(s);
  return `${w} ${e === 'Minuten' ? 'min' : 'h'}`;
};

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
  const liste = await invoke('activities_list', { limit: 100 });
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
  await ladeBild();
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
    $('#t-zeitraum').textContent = d.titel + (teilen.inhalt === 'woche' ? `, ${d.neben}` : '');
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
    ...d.werte, datum: d.neben, pb: d.pb?.length, marke: true,
    diagramm: !teilen.foto && (d.reihe || d.stapel), sportarten: !teilen.foto && d.sportarten,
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
