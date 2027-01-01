// Bereich "Analyse": wo steht das Training heute, wie hat es sich entwickelt.

const TON = { gut: ['hoch', 'Gut'], achtung: ['achtung', 'Achtung'], neutral: ['neutral', 'Hinweis'] };

const monatKurz = (k) => MONATE[Number(k.slice(5)) - 1].slice(0, 3);
const monatLang = (k) => `${MONATE[Number(k.slice(5)) - 1]} ${k.slice(0, 4)}`;

function aussageKarte(a) {
  const [zeichen, wort] = TON[a.ton];
  return el('div', { className: `aussage ${a.ton}` }, el('h3', {}, symbol(zeichen), a.thema, el('span', { className: 'nur-vorlesen' }, ` (${wort})`)), el('p', {}, a.text), begriffe(a.begriffe));
}

let analyseWahl = { mass: 'stunden', zeit: 'monate', uebung: null };

async function ladeAnalyse() {
  const [d, wochen] = await Promise.all([invoke('analysis_overview'), invoke('weeks_overview', { weeks: 16 })]);
  if (aktuelleAnsicht() !== 'analyse') return;
  const box = $('#analyse-inhalt');
  await ladeTagesform($('#analyse-tagesform'));
  if (!d.entwicklung.jahre.length) return box.replaceChildren(nochNichts('Hier siehst du, wie sich Ausdauer, Kraft und Belastung entwickeln.'));
  box.replaceChildren(
    standBild(d),
    el('div', { className: 'raster breit-2' }, ...[zielBild(d.ziel), belastungBild(d.belastung), ausdauerBild(d.ausdauer), verteilungBild(d.verteilung), kraftBild(d.kraft), gruppenBild(d.kraft)].filter(Boolean).map((f) => el('div', { className: 'karte' }, f))),
    el('div', { className: 'karte', id: 'wochen' }), el('div', { className: 'karte', id: 'entwicklung' }));
  zeigeWochen(wochen);
  entwicklungBild(d.entwicklung);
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

function zielBild(z) {
  if (!z?.verlauf || z.verlauf.length < 2) return null;
  const v = z.verlauf;
  return figur(`Weg zum Ziel: ${z.ziel.titel}`, `Was deine Läufe für ${zahl(z.ziel.distanz_m / 1000, z.ziel.distanz_m % 1000 ? 1 : 0)} km erwarten lassen, jeweils aus den 16 Wochen davor. Weiter oben ist schneller.`,
    liniendiagramm({ titel: 'Prognose', x: v.map((p) => +new Date(p.datum)), xText: (i) => datum(v[i].datum), xStriche: v.map((p, i) => [+new Date(p.datum), i && v[i - 1].datum.slice(0, 7) === p.datum.slice(0, 7) ? '' : monatKurz(p.datum.slice(0, 7))]),
      reihen: [{ name: 'Prognose', farbe: 'running', y: v.map((p) => p.zeit_s), punkte: true }], y: { text: uhrzeit, striche: zeitstriche, umgekehrt: true }, ziel: z.ziel.zielzeit_s ? [z.ziel.zielzeit_s, `Ziel ${uhrzeit(z.ziel.zielzeit_s)}`] : null, hoehe: 230 }),
    { tabelle: [['Datum', 'Prognose'], () => v.map((p) => [datum(p.datum), uhrzeit(p.zeit_s)]).reverse()], begriff: ['prognose'] });
}

function belastungBild(b) {
  const w = b.wochen;
  if (w.every((x) => !x.punkte)) return null;
  return figur('Belastung pro Woche', `In den letzten sieben Tagen ${zahl(b.sieben_tage)} Punkte, im Schnitt der vier Wochen davor ${zahl(b.schnitt_vier_wochen)}.${b.geschaetzt_anteil > 0.3 ? ' Ein größerer Teil ist geschätzt, weil der Puls oder deine Angabe zur Anstrengung fehlt.' : ''}`,
    balkendiagramm({ titel: 'Belastung pro Woche', beschriftung: (i) => (i % 3 === 0 || i === w.length - 1 ? tagKurz(w[i].montag) : ''), lang: (i) => [`Woche ab ${datum(w[i].montag)}`, `${zahl(w[i].punkte)} Punkte`, dauer(w[i].stunden * 3600)],
      werte: w.map((x) => ({ last: x.punkte })), reihen: [['last', 'Belastung']], text: (v) => zahl(v), hoehe: 230 }),
    { tabelle: [['Woche ab', 'Punkte', 'Zeit'], () => w.map((x) => [datum(x.montag), zahl(x.punkte), dauer(x.stunden * 3600)]).reverse()], begriff: ['belastung'] });
}

const tagKurz = (d) => `${d.slice(8, 10)}.${d.slice(5, 7)}.`;

function ausdauerBild(a) {
  const m = a?.monate;
  if (!m || m.length < 2) return null;
  // Echte Zeitachse, damit Monate ohne Laeufe als Luecke zu sehen sind.
  const x = m.map((p) => Number(p.monat.slice(0, 4)) * 12 + Number(p.monat.slice(5)));
  const nr = (n) => `${Math.floor((n - 1) / 12)}-${String(((n - 1) % 12) + 1).padStart(2, '0')}`;
  const weite = x.at(-1) - x[0], schritt = weite > 18 ? 6 : weite > 8 ? 3 : 1;
  const xStriche = [];
  for (let n = x[0]; n <= x.at(-1); n += schritt) xStriche.push([n, `${monatKurz(nr(n))} ${nr(n).slice(2, 4)}`]);
  return figur(`Lauftempo bei Puls ${zahl(a.puls)}`, 'Mittlerer Wert deiner ruhigen Läufe je Monat, auf ebene Strecke umgerechnet. Weiter oben ist schneller, also ausdauernder.',
    liniendiagramm({ titel: `Tempo bei Puls ${zahl(a.puls)}`, x, xText: (i) => monatLang(m[i].monat), xStriche, reihen: [{ name: 'Tempo', farbe: 'running', y: m.map((p) => p.s_km), punkte: true }],
      y: { text: uhrzeit, lang: tempoKm, striche: zeitstriche, umgekehrt: true }, zusatz: (i) => [`${m[i].laeufe} Läufe`], hoehe: 230 }),
    { tabelle: [['Monat', 'Tempo', 'Läufe'], () => m.map((p) => [monatLang(p.monat), tempoKm(p.s_km), String(p.laeufe)]).reverse()], begriff: ['tempo_bei_puls', 'ebenes_tempo'] });
}

function verteilungBild(v) {
  if (!v.sport.length) return null;
  const teile = [];
  if (v.zonen) {
    const summe = v.zonen.reduce((a, b) => a + b, 0);
    teile.push(el('h3', {}, 'Laufen, Rad und Rudern nach Puls'), zeilenbalken(v.zonen.map((w, i) => ({ name: v.namen[i], wert: w, farbe: 'zone' + (i + 1), text: `${zahl((w / summe) * 100)} %, ${dauer(w)}` })).reverse()));
  }
  teile.push(el('h3', {}, 'Nach Sportart'), zeilenbalken([...v.sport].sort((a, b) => b.stunden - a.stunden).map((s) => ({ name: SPORTNAME[s.sport] || 'Andere', unter: `${s.anzahl} ${s.anzahl === 1 ? 'Einheit' : 'Einheiten'}`, wert: s.stunden, farbe: farbgruppe(s.sport), text: dauer(s.stunden * 3600) }))));
  return figur('Verteilung der letzten vier Wochen', '', el('div', {}, ...teile), { begriff: v.zonen ? ['pulszonen', 'locker'] : null });
}

function kraftBild(k) {
  const mit = k.uebungen.filter((u) => u.reihe.length >= 3);
  if (!mit.length) return null;
  const platz = el('div', {});
  const wahl = el('select', { id: 'kraft-wahl' }, ...mit.map((u) => el('option', { value: u.name }, u.name)));
  wahl.value = mit.some((u) => u.name === analyseWahl.uebung) ? analyseWahl.uebung : mit[0].name;
  const male = () => {
    analyseWahl.uebung = wahl.value;
    const u = mit.find((x) => x.name === wahl.value), r = u.reihe, x = r.map((p) => +new Date(p.datum));
    platz.replaceChildren(liniendiagramm({ titel: `Geschätzte Maximalkraft ${u.name}`, x, xText: (i) => datum(r[i].datum), xStriche: r.map((p) => [+new Date(p.datum), tagKurz(p.datum)]),
      reihen: [{ name: 'Maximalkraft', farbe: 'strength', y: r.map((p) => p.kraft_kg), punkte: true }], y: kiloAchse, zusatz: (i) => [`aus ${r[i].wdh} × ${kg(r[i].kg)} kg`], hoehe: 200 }),
    el('p', {}, `Am ${datum(r.at(-1).datum)} zählte dein bester Satz: ${r.at(-1).wdh} ${r.at(-1).wdh === 1 ? 'Wiederholung' : 'Wiederholungen'} mit ${kg(r.at(-1).kg)} kg. ${r.some((p) => p.wdh > 10) ? 'Bei mehr als zehn Wiederholungen ist die Schätzung nur grob. Ob du stärker wirst, zeigt sie trotzdem.' : 'Sätze mit mehr als zehn Wiederholungen zählen hier nicht, weil die Schätzung dann ungenau wird.'}`),
    el('p', { className: 'hinweis' }, u.veraenderung == null ? 'Für einen Vergleich fehlen noch Trainingstage.' : `Letzte sechs Wochen gegen die drei Monate davor: ${Math.abs(u.veraenderung) < 0.005 ? 'gleich' : `${u.veraenderung > 0 ? '+' : '−'}${zahl(Math.abs(u.veraenderung) * 100, 1)} %`}.`));
  };
  wahl.onchange = male;
  male();
  return figur('Kraftentwicklung', 'Geschätzte Maximalkraft je Trainingstag in den letzten zwölf Monaten.', el('div', {}, el('div', { className: 'zeile links' }, el('label', { htmlFor: 'kraft-wahl' }, 'Übung'), wahl), platz),
    { tabelle: [['Übung', 'Zuletzt', 'Maximalkraft', 'Tage'], () => mit.map((u) => [u.name, datum(u.zuletzt), zahl(u.reihe.at(-1).kraft_kg, 1) + ' kg', String(u.anzahl)])], begriff: ['maximalkraft'] });
}

function gruppenBild(k) {
  if (!k.gruppen.length) return null;
  return figur('Sätze je Muskelgruppe', 'Durchschnitt pro Woche in den letzten vier Wochen.', zeilenbalken(k.gruppen.map((g) => ({ name: g.gruppe, wert: g.saetze_pro_woche, farbe: 'strength', text: zahl(g.saetze_pro_woche, g.saetze_pro_woche % 1 ? 1 : 0) }))));
}

function entwicklungBild(e) {
  const w = analyseWahl;
  const reihe = e[w.zeit];
  const masse = { stunden: ['Trainingszeit', stunden], km: ['Kilometer', (v) => `${zahl(v)} km`], hoehenmeter: ['Höhenmeter', (v) => `${zahl(v)} m`], anzahl: ['Einheiten', (v) => zahl(v)] };
  const [name, text] = masse[w.mass];
  const werte = reihe.map((r) => {
    const g = {};
    for (const [s, x] of Object.entries(r.sport || {})) g[farbgruppe(s)] = (g[farbgruppe(s)] || 0) + x[w.mass];
    return g;
  });
  const benutzt = SPORT.filter(([s]) => werte.some((g) => g[s] > 0));
  const lang = (i) => (w.zeit === 'jahre' ? reihe[i].zeit : monatLang(reihe[i].zeit));
  const gesamt = (g) => Object.values(g).reduce((a, b) => a + b, 0);
  const gruppe = (titel, feld, wahl) => el('fieldset', { className: 'wahl' }, el('legend', { className: 'nur-vorlesen' }, titel), ...wahl.map(([v, n]) => {
    const r = el('input', { type: 'radio', name: 'ent-' + feld, value: v, checked: w[feld] === v });
    r.onchange = () => { w[feld] = v; entwicklungBild(e); document.querySelector(`[name=ent-${feld}]:checked`).focus(); };
    return el('label', {}, r, ' ' + n);
  }));
  $('#entwicklung').replaceChildren(figur('Deine Entwicklung', e.satz || '', el('div', {},
    el('div', { className: 'zeile links' }, gruppe('Zeitraum', 'zeit', [['monate', 'Letzte 24 Monate'], ['jahre', 'Alle Jahre']]), gruppe('Wert', 'mass', Object.entries(masse).map(([k, [n]]) => [k, n]))),
    benutzt.length ? balkendiagramm({ titel: `${name} je ${w.zeit === 'jahre' ? 'Jahr' : 'Monat'}`, beschriftung: (i) => (w.zeit === 'jahre' ? reihe[i].zeit : i % 3 === 0 ? `${monatKurz(reihe[i].zeit)} ${reihe[i].zeit.slice(2, 4)}` : ''),
      lang: (i) => [`${lang(i)}: ${text(gesamt(werte[i]))}`, ...benutzt.filter(([s]) => werte[i][s] > 0).map(([s, n]) => `${n} ${text(werte[i][s])}`)], werte, reihen: benutzt, text, hoehe: 260 }) : el('p', { className: 'hinweis' }, 'Dazu gibt es keine Werte.')),
  { legende: benutzt, tabelle: [[w.zeit === 'jahre' ? 'Jahr' : 'Monat', ...benutzt.map(([, n]) => n), 'Gesamt'], () => reihe.map((_, i) => [lang(i), ...benutzt.map(([s]) => (werte[i][s] ? text(werte[i][s]) : '–')), text(gesamt(werte[i]))]).reverse()] }));
}
