// Bereich "Gesundheit": Tagesform, Schlaf und alle Vitalwerte aus Garmin.
// Was Garmin nicht liefert, erscheint nicht.

const FORMSTUFEN = { hart: ['hoch', 'Bereit für hartes Training'], locker: ['neutral', 'Lieber locker'], pause: ['achtung', 'Zeit für Erholung'] };
const PHASEN = [['tief', 'Tiefschlaf'], ['leicht', 'Leichter Schlaf'], ['rem', 'REM-Schlaf'], ['wach', 'Wach']];
const eins = (v) => zahl(v, 1), rund = (v) => zahl(v);
const uhrMinute = (m) => { const t = ((Math.round(m) % 1440) + 1440) % 1440; return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`; };
const stundenMin = (h) => `${Math.floor(Math.round(h * 60) / 60)}:${String(Math.round(h * 60) % 60).padStart(2, '0')} h`;

/// Gruppen und Werte der Verlaeufe: [Schluessel, Name, Einheit, Text, Farbe]
const VITALWERTE = [
  ['Herz', [['ruhepuls', 'Ruhepuls', 'Schläge/min', rund, 'puls'], ['hrv', 'Herzratenvariabilität', 'ms', rund, 'last'], ['blutdruck_oben', 'Blutdruck, oberer Wert', 'mmHg', rund, 'puls'], ['blutdruck_unten', 'Blutdruck, unterer Wert', 'mmHg', rund, 'puls']]],
  ['Schlaf', [['schlaf_h', 'Schlafdauer', '', stundenMin, 'hoehe'], ['schlafwert', 'Schlafwert von Garmin', 'von 100', rund, 'hoehe'], ['nickerchen_h', 'Nickerchen', '', stundenMin, 'hoehe']]],
  ['Stress und Energie', [['stress', 'Stress', 'von 100', rund, 'watt'], ['akku_hoch', 'Body Battery, Höchstwert', 'von 100', rund, 'takt'], ['bereitschaft', 'Trainingsbereitschaft von Garmin', 'von 100', rund, 'takt']]],
  ['Körper', [['gewicht_kg', 'Gewicht', 'kg', eins, 'takt'], ['fett_prozent', 'Körperfett', '%', eins, 'watt'], ['muskeln_kg', 'Muskelmasse', 'kg', eins, 'puls'], ['wasser_prozent', 'Körperwasser', '%', eins, 'takt'], ['knochen_kg', 'Knochenmasse', 'kg', eins, 'last'], ['bauchfett', 'Bauchfett-Stufe', '', eins, 'watt'], ['bmi', 'Body-Mass-Index', '', eins, 'last'], ['stoffwechselalter', 'Stoffwechselalter', 'Jahre', rund, 'last']]],
  ['Ausdauer', [['vo2max', 'VO2max Laufen', 'ml/kg/min', eins, 'takt'], ['vo2max_rad', 'VO2max Radfahren', 'ml/kg/min', eins, 'takt'], ['ausdauerwert', 'Ausdauerwert von Garmin', '', rund, 'last'], ['bergwert', 'Bergwert von Garmin', '', rund, 'hoehe'], ['fitnessalter', 'Fitnessalter', 'Jahre', eins, 'last']]],
  ['Bewegung', [['schritte', 'Schritte am Tag', '', rund, 'watt'], ['intensiv_min', 'Intensive Minuten am Tag', 'min', rund, 'puls'], ['etagen', 'Etagen am Tag', '', rund, 'hoehe'], ['kcal_aktiv', 'Kalorien durch Bewegung', 'kcal', rund, 'watt']]],
  ['Atmung und Sauerstoff', [['atmung_schlaf', 'Atemzüge im Schlaf', 'pro min', eins, 'takt'], ['atmung', 'Atemzüge am Tag', 'pro min', eins, 'takt'], ['spo2_schlaf', 'Sauerstoffsättigung im Schlaf', '%', rund, 'puls'], ['spo2', 'Sauerstoffsättigung am Tag', '%', rund, 'puls']]],
];
/// Der Fehler in Worten, dazu die technische Angabe zum Nachfragen.
function abrufFehler(fehler) {
  const satz = verstaendlich(fehler).replace(/\.?$/, '.');
  const genau = String(fehler).match(/(\/[\w/-]+) -> HTTP \d{3}/)?.[0];
  return `Ein Teil lässt sich gerade nicht laden. ${satz} Sportpult versucht es spätestens in einer Stunde von selbst wieder.${genau && !satz.includes(genau) ? ` Technische Angabe: ${genau}` : ''}`;
}

const VITAL_BEGRIFF = { ruhepuls: 'ruhepuls', hrv: 'hrv', stress: 'stress', akku_hoch: 'body_battery', bereitschaft: 'bereitschaft', vo2max: 'vo2max', vo2max_rad: 'vo2max', spo2_schlaf: 'spo2', fett_prozent: 'koerperwaage', schlafwert: 'schlafphasen' };

let vitalTage = 90;

/// Der Sonnenstand zeigt die Tagesform: Je hoeher die Sonne, desto erholter.
function sonnenstand(t) {
  const B = 340, H = 190, boden = 150;
  const w = Math.PI * (1 - (t.zahl / 100) * 0.5);
  const [x, y] = [B / 2 + 40 + Math.cos(w) * 170, boden + 14 - Math.sin(w) * 132];
  const id = 'himmel-' + Math.random().toString(36).slice(2);
  const bild = svg('svg', { viewBox: `0 0 ${B} ${H}`, class: 'sonnenstand', role: 'img', 'aria-label': `Tagesform ${t.zahl} von 100, dargestellt als Sonne über Bergen` });
  const lauf = svg('linearGradient', { id, x1: 0, y1: 0, x2: 0, y2: 1 });
  for (const [o, c] of [[0, 'oben'], [0.6, 'mitte'], [1, 'unten']]) lauf.append(svg('stop', { offset: o, class: 'himmel-' + c }));
  const bogen = `M${B / 2 + 40 - 170},${boden + 14}A170,132 0 0 1 ${B / 2 + 40},${boden + 14 - 132}`;
  bild.append(svg('defs', {}, lauf), svg('rect', { width: B, height: H, fill: `url(#${id})` }), svg('path', { d: bogen, class: 'sonnenbahn' }),
    svg('circle', { cx: x, cy: y, r: 27, class: 'sonnenschein' }), svg('circle', { cx: x, cy: y, r: 17, class: 'sonnenscheibe' }),
    svg('path', { d: `M0,${boden - 8}L34,${boden - 30}L62,${boden - 12}L104,${boden - 44}L138,${boden - 16}L176,${boden - 36}L214,${boden - 8}L262,${boden - 50}L300,${boden - 20}L340,${boden - 34}V${H}H0Z`, class: 'berg-fern' }),
    svg('path', { d: `M0,${boden + 16}L52,${boden - 4}L98,${boden + 14}L156,${boden - 10}L212,${boden + 16}L276,${boden - 2}L340,${boden + 18}V${H}H0Z`, class: 'berg-nah' }));
  return bild;
}

/// Kurzfassung fuer Uebersicht und Analyse, ganz fuer die eigene Seite.
function tagesformKarte(t, ganz) {
  const [zeichen, wort] = FORMSTUFEN[t.stufe];
  const kopf = el('div', { className: 'tagesform-kopf' }, sonnenstand(t),
    el('div', {}, el('h2', {}, 'Deine Tagesform'), el('p', { className: 'tagesform-zahl' }, el('strong', {}, String(t.zahl)), ' von 100'),
      el('p', { className: `tagesform-stufe ${t.stufe}` }, symbol(zeichen), wort), el('p', {}, t.satz),
      ganz ? '' : el('p', {}, el('a', { href: '#gesundheit' }, 'Woraus sich das ergibt'))));
  if (!ganz) return kopf;
  return el('div', {}, kopf, el('h3', {}, 'Daraus setzt sie sich zusammen'),
    el('dl', { className: 'zeilenbalken formteile' }, ...t.teile.map((x) => el('div', {}, el('dt', {}, x.name, el('small', {}, `zählt ${zahl(x.anteil)} %`)),
      el('dd', {}, el('span', { className: 'spur' }, el('i', { className: 'b-last', style: `width:${x.punkte}%` })), el('b', {}, zahl(x.punkte)), el('span', { className: 'formwert' }, `${x.wert}, ${x.vergleich}`))))),
    el('p', { className: 'hinweis' }, 'Die Tagesform ist eine eigene Einschätzung von Sportpult aus der letzten Nacht und deinem Training, kein medizinischer Wert. Sagt dein Gefühl etwas anderes, geh nach deinem Gefühl.'), begriffe(['tagesform', 'hrv', 'ruhepuls']));
}

async function ladeGesundheit() {
  const d = await invoke('health_overview', { days: vitalTage || null });
  if (aktuelleAnsicht() !== 'gesundheit') return;
  const da = Object.keys(d.letzte).length > 0;
  const box = $('#gesundheit-inhalt');
  zeigeAbruf(d.abruf, da);
  $('#gesundheit-plan').hidden = !da;
  $('#gesundheit-im-plan').checked = d.im_plan;
  if (!da) return box.replaceChildren();
  const karte = (...x) => el('div', { className: 'karte' }, ...x);
  box.replaceChildren(
    d.tagesform ? karte(tagesformKarte(d.tagesform, true)) : karte(el('h2', {}, 'Deine Tagesform'), el('p', {}, 'Für heute gibt es noch keine Tagesform. Dafür braucht Sportpult die Herzratenvariabilität oder den Ruhepuls der letzten Nacht und mindestens 14 Nächte zum Vergleich. Trag die Uhr nachts und gleiche sie morgens mit deinem Handy ab.')),
    ...(d.aussagen.length ? [el('h2', {}, 'Deine letzte Woche'), el('div', { className: 'raster aussagen' }, ...d.aussagen.map(aussageKarte))] : []),
    el('div', { className: 'raster breit-2' }, ...[formVerlauf(d), nachtBild(d), naechteBild(d), tagBild(d, 'akku', 'Body Battery von Garmin', 'takt', 'body_battery'), tagBild(d, 'stress', 'Stress über den Tag', 'watt', 'stress')].filter(Boolean).map((x) => karte(x))),
    el('div', { id: 'vitalwerte' }));
  zeigeVitalwerte(d);
}

function zeigeAbruf(a, da) {
  const box = $('#gesundheit-abruf');
  const offen = a.gesamt - a.geholt;
  box.hidden = a.verbunden && !a.fehler && da && offen < 30;
  if (!a.verbunden) return box.replaceChildren(el('p', {}, 'Verbinde zuerst Garmin unter ', el('a', { href: '#verbindungen' }, 'Einstellungen'), '. Dann holt Sportpult deine Gesundheitswerte.'));
  box.replaceChildren(el('h2', {}, a.laeuft ? 'Deine Werte werden geladen' : 'Noch nicht alles geladen'),
    el('progress', { max: a.gesamt, value: a.geholt, 'aria-label': 'Geladene Gesundheitswerte' }),
    el('p', { className: 'hinweis' }, 'Sportpult holt bis zu zehn Jahre, das Neueste zuerst und mit Pausen, um Garmin nicht zu überlasten. Das kann beim ersten Mal mehrere Stunden dauern. Du kannst die App dabei normal benutzen und jederzeit schließen, danach geht es weiter.'));
  if (a.fehler && !a.laeuft) box.append(el('p', { className: 'vermerk' }, abrufFehler(a.fehler)));
}

function formVerlauf(d) {
  const v = d.tagesform_verlauf;
  if (v.length < 3) return null;
  const tag = new Map(v.map((t) => [t.datum, t]));
  const tage = Array.from({ length: 28 }, (_, i) => { const x = new Date(d.heute + 'T12:00'); x.setDate(x.getDate() - 27 + i); return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, '0')}-${String(x.getDate()).padStart(2, '0')}`; });
  return figur('Tagesform der letzten vier Wochen', 'Ab 70 passt hartes Training, unter 45 ist Erholung dran.',
    balkendiagramm({ titel: 'Tagesform', werte: tage.map((k) => ({ last: tag.get(k)?.zahl || 0 })), reihen: [['last', 'Tagesform']], text: rund, hoehe: 220, beschriftung: (i) => (i % 7 === 6 ? tagKurz(tage[i]) : ''),
      lang: (i) => (tag.has(tage[i]) ? [datum(tage[i]), `Tagesform ${tag.get(tage[i]).zahl}`, FORMSTUFEN[tag.get(tage[i]).stufe][1]] : [datum(tage[i]), 'keine Messung']) }),
    { tabelle: [['Tag', 'Tagesform', 'Einschätzung'], () => v.map((t) => [datum(t.datum), String(t.zahl), FORMSTUFEN[t.stufe][1]]).reverse()] });
}

/// Schlafphasen der letzten Nacht als Stufen, oben wach, unten Tiefschlaf.
function nachtBild(d) {
  const n = d.nacht, k = d.kurven.schlafphasen;
  if (!n) return null;
  const satz = [n.von != null && n.bis != null ? `Von ${uhrMinute(n.von)} bis ${uhrMinute(n.bis)} Uhr` : '', `${stundenMin(n.gesamt)} geschlafen`, n.wert ? `Schlafwert ${zahl(n.wert)} von 100` : ''].filter(Boolean).join(', ') + '.';
  const x = d.naechte.find((a) => a.datum === n.datum) || {};
  const teile = PHASEN.filter(([s]) => x[s] != null);
  const summe = teile.reduce((a, [s]) => a + x[s], 0);
  const inhalt = el('div', {});
  if (k?.datum === n.datum && n.bis != null) {
    // Garmin zaehlt 0 tief, 1 leicht, 2 REM, 3 wach.
    const namen = ['tief', 'leicht', 'rem', 'wach'];
    inhalt.append(breitbild((B) => {
      const H = 150, L = 58, h = 28, von = k.punkte[0][0], px = (m) => L + ((m - von) / (n.bis - von)) * (B - L - 6);
      const bild = svg('svg', { width: B, height: H, class: 'diagramm', role: 'img', 'aria-label': 'Schlafphasen der letzten Nacht im Verlauf, die Dauer je Phase steht darunter' });
      ['Wach', 'REM', 'Leicht', 'Tief'].forEach((t, z) => bild.append(svg('text', { x: 0, y: 6 + z * 31 + h / 2 + 4 }, t)));
      k.punkte.forEach(([m, p], i) => {
        const ende = k.punkte[i + 1]?.[0] ?? n.bis;
        if (p >= 0 && p <= 3 && ende > m) bild.append(svg('rect', { x: px(m), y: 6 + (3 - p) * 31, width: Math.max(1.5, px(ende) - px(m)), height: h, rx: 3, class: 'f-' + namen[p] }));
      });
      bild.append(svg('text', { x: L, y: H - 5 }, uhrMinute(von)), svg('text', { x: B - 6, y: H - 5, 'text-anchor': 'end' }, uhrMinute(n.bis)));
      return bild;
    }));
  }
  if (summe) inhalt.append(zeilenbalken(teile.map(([s, name]) => ({ name, wert: x[s], farbe: s, text: `${stundenMin(x[s])}, ${zahl((x[s] / summe) * 100)} %` }))));
  return figur(n.datum === d.heute ? 'Letzte Nacht' : `Nacht auf ${datum(n.datum)}`, satz, inhalt, { begriff: ['schlafphasen'] });
}

function naechteBild(d) {
  const w = d.naechte;
  if (w.filter((n) => n.gesamt).length < 2) return null;
  const benutzt = PHASEN.filter(([s]) => s !== 'wach' && w.some((n) => n[s]));
  if (!benutzt.length) return null;
  return figur('Schlaf der letzten 14 Nächte', 'Wachzeiten sind nicht mitgezählt. Empfohlen sind mindestens sieben Stunden.',
    balkendiagramm({ titel: 'Schlaf je Nacht', werte: w, reihen: benutzt, text: (v) => `${zahl(v, v % 1 ? 1 : 0)} h`, hoehe: 240, beschriftung: (i) => (i % 3 === 1 ? tagKurz(w[i].datum) : ''),
      lang: (i) => (w[i].gesamt ? [`${datum(w[i].datum)}: ${stundenMin(w[i].gesamt)}`, ...benutzt.filter(([s]) => w[i][s]).map(([s, n]) => `${n} ${stundenMin(w[i][s])}`)] : [datum(w[i].datum), 'keine Messung']) }),
    { legende: benutzt, tabelle: [['Nacht auf', 'Schlaf', ...PHASEN.map(([, n]) => n)], () => w.filter((n) => n.gesamt).map((n) => [datum(n.datum), stundenMin(n.gesamt), ...PHASEN.map(([s]) => (n[s] == null ? '–' : stundenMin(n[s])))]).reverse()] });
}

function tagBild(d, art, titel, farbe, begriffName) {
  const k = d.kurven[art];
  if (!k || k.punkte.length < 5) return null;
  const x = k.punkte.map((p) => p[0]);
  const st = [];
  for (let m = Math.ceil(x[0] / 240) * 240; m <= x.at(-1); m += 240) st.push([m, uhrMinute(m)]);
  // Luecken ohne Messung bleiben Luecken.
  const xs = [], ys = [];
  k.punkte.forEach(([m, v], i) => { if (i && m - x[i - 1] > 45) { xs.push(m - 1); ys.push(null); } xs.push(m); ys.push(v); });
  return figur(titel, k.datum === d.heute ? 'Heute, 0 bis 100.' : `Am ${datum(k.datum)}, 0 bis 100.`,
    liniendiagramm({ titel, x: xs, xText: (i) => `${uhrMinute(xs[i])} Uhr`, xStriche: st, reihen: [{ name: titel, farbe, y: ys }], y: { text: rund, null: true }, hoehe: 200, flaeche: true }),
    { tabelle: [['Uhrzeit', titel], () => k.punkte.filter((_, i) => i % 5 === 0).map(([m, v]) => [uhrMinute(m), zahl(v)])], begriff: [begriffName] });
}

function zeigeVitalwerte(d) {
  const wahl = el('fieldset', { className: 'wahl' }, el('legend', { className: 'nur-vorlesen' }, 'Zeitraum'), ...[[30, '30 Tage'], [90, '90 Tage'], [365, 'Ein Jahr'], [0, 'Alles']].map(([v, n]) => {
    const r = el('input', { type: 'radio', name: 'vital-zeit', value: v, checked: vitalTage === v });
    r.onchange = () => tue(null, async () => {
      vitalTage = v;
      zeigeVitalwerte(await invoke('health_overview', { days: v || null }));
      document.querySelector('[name=vital-zeit]:checked')?.focus();
    });
    return el('label', {}, r, ' ' + n);
  }));
  const wann = d.raster === 'monat' ? (k) => monatLang(k.slice(0, 7)) : d.raster === 'woche' ? (k) => `Woche ab ${datum(k)}` : datum;
  const bild = ([key, name, einheit, text, farbe]) => {
    const r = d.reihen[key];
    if (!d.letzte[key]) return null;
    const mit = (v) => (einheit ? `${text(v)} ${einheit}` : text(v));
    const l = d.letzte[key], n = d.normal[key];
    const satz = `Zuletzt ${mit(l.zahl)} am ${datum(l.datum)}.${n ? ` Dein Normalbereich: ${text(n[0])} bis ${text(n[1])}.` : ''}`;
    if (!r || r.length < 2) return el('div', { className: 'karte' }, figur(name, satz, el('p', { className: 'hinweis' }, 'In diesem Zeitraum gibt es zu wenige Messungen für einen Verlauf.'), { stufe: 'h4' }));
    const x = r.map((p) => +new Date(p[0]));
    const lang = d.raster === 'monat';
    return el('div', { className: 'karte' }, figur(name, satz,
      liniendiagramm({ titel: name, x, xText: (i) => wann(r[i][0]), xStriche: r.map((p, i) => [x[i], lang ? `${monatKurz(p[0].slice(0, 7))} ${p[0].slice(2, 4)}` : tagKurz(p[0])]), reihen: [{ name, farbe, y: r.map((p) => p[1]), punkte: r.length < 15 }], y: { text, lang: mit }, hoehe: 150 }),
      { stufe: 'h4', begriff: VITAL_BEGRIFF[key] ? [VITAL_BEGRIFF[key]] : null, tabelle: [[lang ? 'Monat' : d.raster === 'woche' ? 'Woche' : 'Tag', name], () => r.map((p) => [wann(p[0]), mit(p[1])]).reverse()] }));
  };
  $('#vitalwerte').replaceChildren(el('div', { className: 'zeile seitenkopf' }, el('h2', {}, 'Alle Werte im Verlauf'), wahl),
    ...(d.raster === 'tag' ? [] : [el('p', { className: 'hinweis' }, `Gezeigt ist der Mittelwert je ${d.raster === 'woche' ? 'Woche' : 'Monat'}.`)]),
    ...VITALWERTE.flatMap(([gruppe, werte]) => {
      const b = werte.map(bild).filter(Boolean);
      return b.length ? [el('h3', { className: 'vitalgruppe' }, gruppe), el('div', { className: `raster breit-${b.length === 2 ? 'paar' : 3}` }, ...b)] : [];
    }));
}

/// Fuellt den Platz auf der Uebersicht. Ohne Messung bleibt er weg.
async function ladeTagesform(box) {
  if (!box) return;
  const t = await invoke('health_today');
  box.hidden = !t;
  box.replaceChildren(...(t ? [tagesformKarte(t, false)] : []));
}
