// Seite einer einzelnen Aktivitaet.

const tempoKm = (s) => `${uhrzeit(s)} /km`;
const kmh = (m, s) => zahl((m / s) * 3.6, 1) + ' km/h';
const hatName = (a) => a.name && a.name.toLowerCase() !== (a.sport_name || a.art).toLowerCase();

/// Tempo in der Einheit der Sportart, `v` in m/s.
const TEMPO = {
  running: { name: 'Tempo', text: (s) => uhrzeit(s), lang: tempoKm, aus: (v) => (v > 0.8 ? 1000 / v : null), umgekehrt: true, striche: zeitstriche },
  rowing: { name: 'Tempo pro 500 m', text: (s) => uhrzeit(s), lang: (s) => `${uhrzeit(s)} /500 m`, aus: (v) => (v > 1 ? 500 / v : null), umgekehrt: true, striche: zeitstriche },
  cycling: { name: 'Geschwindigkeit', text: (v) => zahl(v), lang: (v) => zahl(v, 1) + ' km/h', aus: (v) => v * 3.6 },
};
TEMPO.walking = TEMPO.hiking = TEMPO.running;
TEMPO.sup = TEMPO.cycling;

function hauptwerte(a) {
  const e = a.erg || {}, t = a.zeit_s, m = a.distanz_m;
  const hm = a.hoehenmeter >= 1 ? [zahl(a.hoehenmeter), 'Höhenmeter'] : null;
  const strecke = m ? [zahl(m / 1000, m < 100000 ? 2 : 1), 'Kilometer'] : null;
  const zeit = [t < 3600 ? uhrzeit(t) : uhrzeit(t), t < 3600 ? 'Minuten' : 'Stunden'];
  const je = {
    running: [strecke, zeit, m ? [uhrzeit(t / (m / 1000)), 'pro km'] : null, hm],
    cycling: [strecke, zeit, m ? [zahl((m / t) * 3.6, 1), 'km/h'] : null, hm],
    rowing: [strecke, zeit, e.split_s || m ? [uhrzeit(e.split_s || (t / m) * 500), 'pro 500 m'] : null, e.schlagzahl ? [zahl(e.schlagzahl), 'Schläge/min'] : null, e.watt ? [zahl(e.watt), 'Watt'] : null],
    strength: [zeit, ...(a.uebungen.length ? [[a.uebungen.length, a.uebungen.length === 1 ? 'Übung' : 'Übungen'], [a.uebungen.reduce((s, u) => s + u.saetze.length, 0), 'Sätze']] : []),
      ((v) => (v ? [zahl(v), 'kg bewegt'] : null))(a.uebungen.reduce((s, u) => s + u.volumen_kg, 0))],
  };
  return [...(je[a.sport_type] || [strecke, zeit, hm]), a.puls ? [zahl(a.puls), 'Puls im Schnitt'] : null, a.kcal ? [zahl(a.kcal), 'kcal'] : null].filter(Boolean);
}

const messwerte = (liste) => el('dl', { className: 'messwerte' }, ...liste.map(([w, e]) => el('div', {}, el('dt', {}, e), el('dd', {}, String(w)))));

function kopfbild(a, id, inhalt, klasse = '') {
  return el('header', { className: `kopfbild ${klasse}`.trim() }, landschaft(a.sport_type, id, a.verlauf?.map((p) => p.hoehe)), el('div', { className: 'kopftext' }, ...inhalt));
}

async function ladeAktivitaet(id) {
  const box = $('#akt-seite');
  if (box.dataset.id !== String(id)) box.replaceChildren(el('p', { className: 'hinweis' }, 'Wird geladen …'));
  const [a, nachfragen] = await Promise.all([invoke('activity_detail', { id }), nachfrageKarte(id)]);
  if (aktuelleAnsicht() !== 'aktivitaet' || parameter() !== id) return;
  box.dataset.id = id;
  if (!a) return box.replaceChildren(el('h1', {}, 'Nicht gefunden'), el('p', {}, 'Diese Aktivität gibt es nicht mehr. ', el('a', { href: '#aktivitaeten' }, 'Zur Liste')));
  const titel = hatName(a) ? a.name : a.art;
  document.title = titel + ' – Sportpult';
  const teilKnopf = el('button', { className: 'leise' }, 'Bild teilen');
  teilKnopf.onclick = () => tue(teilKnopf, async () => teileAktivitaet((await invoke('activities_list', { filter: { id, limit: 1 } })).items[0]));
  const selbst = a.quelle === 'manual';
  const quellen = (a.quellen || a.quelle).split(',').map((q) => ({ garmin: 'Garmin', concept2: 'Concept2', strava: 'Strava' })[q] || q);

  const links = [], rechts = [];
  links.push(nachfragen, ...verlaeufe(a), abschnitteTabelle(a), rennvergleich(a), ergStuecke(a), kraftUebungen(a), aehnlicheEinheiten(a));
  rechts.push(bewertungKarte(a), tippKarte(a.tipps), eigenKarte(a), zonenKarte(a), bestKarte(a), weitereWerte(a));
  box.replaceChildren(
    el('p', { className: 'zurueck' }, el('a', { href: '#aktivitaeten' }, 'Alle Aktivitäten')),
    kopfbild(a, a.id, [
      el('p', { className: 'art' }, sportzeichen(a.sport_type), a.art, a.eigen.wettkampf ? el('span', { className: 'schild' }, symbol('flagge'), 'Wettkampf') : null),
      el('h1', { tabIndex: -1 }, titel),
      el('p', { className: 'wann' }, `${wannText(a)}, ${selbst ? 'selbst eingetragen' : `aufgezeichnet mit ${quellen.join(' und ')}`}`),
      a.eigen.wettkampf && a.eigen.offiziell_s ? el('p', { className: 'wann' }, `Offiziell: ${[a.eigen.offiziell_m ? km(a.eigen.offiziell_m) : '', uhrzeit(a.eigen.offiziell_s)].filter(Boolean).join(' in ')}`) : null,
      messwerte(hauptwerte(a))].filter(Boolean)),
    el('div', { className: 'zeile links knopfreihe' }, ...eigeneKnoepfe(a), teilKnopf, quellen.includes('Garmin') && verbindungen.garmin?.connected ? neuLadenKnopf(a) : null),
    el('div', { className: 'zweispaltig' }, el('div', {}, ...links.filter(Boolean)), el('div', {}, ...rechts.filter(Boolean))),
  );
}

/// Fuer Korrekturen in Garmin, die sofort da sein sollen.
function neuLadenKnopf(a) {
  return planKnopf('Neu von Garmin laden', async () => {
    const anders = await invoke('activity_reload', { id: a.id });
    await ladeAktivitaet(a.id);
    melde(anders ? 'Übernommen, was in Garmin geändert wurde.' : 'In Garmin steht dasselbe wie hier.');
  }, 'leise');
}

/// Zuerst das Gewicht: mehr Gewicht mit weniger Saetzen ist kein Rueckschritt.
function satzVergleich(u) {
  const l = u.letztes, saetze = u.saetze.filter((s) => !s.fraglich), hoch = (s) => Math.max(0, ...s.map((x) => x.kg || 0));
  const neu = hoch(saetze), alt = hoch(l.saetze), d = u.volumen_kg - l.volumen_kg;
  // Ohne die Antwort zu einem fraglichen Satz waere der Vergleich schief.
  if (!neu || !alt || saetze.length < u.saetze.length) return '';
  const zahlen = saetze.length !== l.saetze.length ? `bei ${saetze.length} statt ${l.saetze.length} ${l.saetze.length === 1 ? 'Satz' : 'Sätzen'}` : '';
  const bewegt = Math.abs(d) < 1 ? 'genauso viel bewegt' : `${zahl(Math.abs(d))} kg ${d > 0 ? 'mehr' : 'weniger'} bewegt`;
  if (neu > alt) return ` Diesmal mit mehr Gewicht: bis ${kg(neu)} statt ${kg(alt)} kg.${d < -1 && zahlen ? ` Insgesamt ${bewegt}, ${zahlen}.` : ''}`;
  return ` Diesmal ${bewegt}${zahlen ? `, ${zahlen}` : ''}${neu < alt ? `, mit höchstens ${kg(neu)} statt ${kg(alt)} kg` : ''}.`;
}

function bewertungKarte(a) {
  const b = a.bewertung;
  const teile = [punkte('Das war gut', b.gut, 'gut'), punkte('Das geht besser', b.besser, 'besser'), punkte('Zur Einordnung', b.hinweise, 'einordnung')].filter(Boolean);
  const z = a.zielzeile ? el('div', { className: 'zielbezug' }, el('h3', {}, symbol('ziele'), 'Darauf trainierst du hin'), el('p', {}, ohneVorspann(a.zielzeile))) : null;
  return el('div', { className: 'karte analyse' }, el('h2', {}, 'Auswertung'),
    ...(teile.length ? teile : [el('p', { className: 'hinweis' }, 'Zu dieser Einheit gibt es nichts Besonderes zu sagen. Mehr dazu, sobald es ähnliche Einheiten aus den letzten zwölf Wochen oder ein passendes Ziel gibt.')]), z);
}

function tippKarte(tipps) {
  if (!tipps?.length) return null;
  return el('div', { className: 'karte tipps' }, el('h2', {}, 'Tipps für dich'),
    ...tipps.map((t) => el('div', {}, el('h3', {}, t.titel), el('p', {}, t.text), begriffe(t.begriffe))));
}

function verlaeufe(a) {
  const v = a.verlauf || [];
  if (v.length < 10) {
    if (a.hat_datei || a.quelle !== 'garmin' || ['strength', 'yoga'].includes(a.sport_type)) return [];
    return [el('p', { className: 'karte hinweis' }, 'Strecke und Verläufe erscheinen, sobald Sportpult die Originaldatei dieser Einheit aus Garmin geladen hat. Den Stand siehst du unter ', el('a', { href: '#verbindungen' }, 'Einstellungen'), '.')];
  }
  const t = TEMPO[a.sport_type];
  // Ueber der Strecke, wenn es eine gibt, sonst ueber der Zeit.
  const mitStrecke = v.at(-1).m > 200 && v.every((p) => p.m != null);
  const x = v.map((p) => (mitStrecke ? p.m : p.t));
  const xText = (i) => (mitStrecke ? `${zahl(v[i].m / 1000, 1)} km nach ${uhrzeit(v[i].t)}` : uhrzeit(v[i].t));
  const xStriche = mitStrecke
    ? striche(0, x.at(-1) / 1000, 8).map((k) => [k * 1000, `${zahl(k, k % 1 ? 1 : 0)} km`])
    : zeitstriche(0, x.at(-1), 8).map((s) => [s, `${zahl(s / 60)} min`]);
  const faden = new Set();
  const gemeinsam = { x, xText, xStriche, faden };
  const out = [];
  const karte = streckenbild(v);
  if (karte) {
    faden.add(Object.assign(karte.zeige, { titel: 'Strecke' }));
    out.push(el('div', { className: 'karte' }, figur('Strecke', 'Gezeichnet aus deinen Aufzeichnungen, ohne Kartendienst. Der Kreis ist der Start, das Quadrat das Ziel.', karte.bild)));
  }
  const reihe = (feld) => v.map((p) => p[feld] ?? null);
  const genug = (y) => y.filter((w) => w != null).length > v.length * 0.5;
  const bilder = [];
  const dazu = (titel, y, farbe, form, mehr = {}) => {
    if (!genug(y)) return;
    const summe = y.filter((w) => w != null);
    if (Math.max(...summe) === Math.min(...summe)) return;
    bilder.push(figur(titel, '', liniendiagramm({ ...gemeinsam, titel, reihen: [{ name: titel, farbe, y }], y: form, ...mehr }), {
      stufe: 'h3',
      tabelle: [[mitStrecke ? 'Nach' : 'Zeit', titel], () => x.map((_, i) => i).filter((i) => i % Math.ceil(x.length / 25) === 0 && y[i] != null).map((i) => [xText(i), (form.lang || form.text)(y[i])])],
    }));
  };
  if (t) {
    let y = reihe('tempo').map((w) => (w == null ? null : t.aus(w)));
    if (t.umgekehrt) {
      // Gehpausen wuerden die Skala sprengen.
      const s = y.filter((w) => w != null).sort((p, q) => p - q);
      const deckel = s[Math.floor(s.length * 0.5)] * 1.9;
      y = y.map((w) => (w != null && w > deckel ? null : w));
    }
    dazu(t.name, y, farbgruppe(a.sport_type), t);
  }
  dazu('Puls', reihe('puls'), 'puls', { text: (w) => zahl(w), lang: (w) => `Puls ${zahl(w)}` });
  if (!['rowing', 'strength', 'yoga'].includes(a.sport_type)) {
    dazu('Höhe', reihe('hoehe'), 'hoehe', { text: (w) => zahl(w) + ' m' }, { flaeche: true });
  }
  if (a.sport_type === 'rowing') dazu('Schlagzahl', reihe('takt'), 'takt', { text: (w) => zahl(w), lang: (w) => `${zahl(w)} Schläge pro Minute` });
  dazu('Leistung', reihe('watt'), 'watt', { text: (w) => zahl(w) + ' W' });
  if (bilder.length) {
    out.push(el('div', { className: 'karte' }, el('h2', {}, 'Verläufe'), el('p', { className: 'hinweis' }, 'Fahr mit der Maus darüber oder nimm die Pfeiltasten, um einzelne Werte zu lesen.'), ...bilder,
      a.sport_type === 'rowing' ? begriffe(['tempo500', 'schlagzahl', 'watt']) : null));
  }
  return out;
}

function abschnitteTabelle(a) {
  const s = a.abschnitte;
  if (!s || s.length < 2) return null;
  const lauf = a.sport_type === 'running';
  const mitEbene = lauf && s.some((x) => x.ebene_s_km && Math.abs(x.ebene_s_km - x.zeit_s / ((x.bis_m - x.von_m) / 1000)) > 3);
  const mitHoehe = s.some((x) => x.auf_m >= 3 || x.ab_m >= 3), mitPuls = s.some((x) => x.puls);
  const tempo = (x) => (x.zeit_s / (x.bis_m - x.von_m)) * 1000;
  const rad = ['cycling', 'sup'].includes(a.sport_type);
  const volle = s.filter((x) => x.bis_m - x.von_m > (s[0].bis_m - s[0].von_m) * 0.9);
  const schnell = Math.min(...volle.map(tempo)), langsam = Math.max(...volle.map(tempo));
  const kopf = ['Bis', rad ? 'km/h' : 'Tempo /km', el('span', { className: 'nur-vorlesen' }, 'Vergleich als Balken'), mitEbene ? 'Auf der Ebene' : null, mitPuls ? 'Puls' : null, mitHoehe ? 'Bergauf' : null, mitHoehe ? 'Bergab' : null].filter((k) => k !== null);
  const zeilen = s.map((x) => {
    const t = tempo(x);
    const breite = Math.max(6, Math.min(100, 100 - ((t - schnell) / (langsam - schnell || 1)) * 70));
    return [`${zahl(x.bis_m / 1000, x.bis_m % 1000 > 20 && x.bis_m % 1000 < 980 ? 2 : 0)} km`, rad ? zahl(3600 / t, 1) : uhrzeit(t),
      el('span', { className: 'spur', 'aria-hidden': 'true' }, el('i', { className: 'b-' + farbgruppe(a.sport_type), style: `width:${breite.toFixed(0)}%` })),
      mitEbene ? (x.ebene_s_km ? uhrzeit(x.ebene_s_km) : '–') : null, mitPuls ? (x.puls ? zahl(x.puls) : '–') : null,
      mitHoehe ? `${zahl(x.auf_m)} m` : null, mitHoehe ? `${zahl(x.ab_m)} m` : null].filter((k) => k !== null);
  });
  return el('div', { className: 'karte' }, el('h2', {}, 'Zwischenzeiten'), el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Zwischenzeiten' }, tabelleAus(kopf, zeilen)), mitEbene ? begriffe(['ebenes_tempo']) : null);
}

function rennvergleich(a) {
  if (!a.rennen?.length) return null;
  let plan = 0, ist = 0;
  const zeilen = a.rennen.map((r) => {
    plan += r.plan_s; ist += r.ist_s;
    const d = ist - plan;
    return [`${zahl(r.bis_m / 1000, r.bis_m % 1000 ? 1 : 0)} km`, uhrzeit(r.plan_s), uhrzeit(r.ist_s), uhrzeit(ist), Math.abs(d) < 1 ? 'im Plan' : `${uhrzeit(Math.abs(d))} ${d > 0 ? 'langsamer' : 'schneller'}`];
  });
  return el('div', { className: 'karte' }, el('h2', {}, 'Rennen: Plan und Wirklichkeit'), el('p', { className: 'hinweis' }, 'Geplant ist deine Zielzeit, verteilt nach den Steigungen der Strecke.'),
    el('div', { className: 'rollen' }, tabelleAus(['Bis', 'Geplant', 'Gelaufen', 'Zeit bis hier', 'Stand'], zeilen)));
}

function ergStuecke(a) {
  const e = a.erg_stuecke;
  if (!e?.stuecke?.length || e.stuecke.length < 2) return null;
  const pause = e.stuecke.some((s) => s.pause_s);
  return el('div', { className: 'karte' }, el('h2', {}, e.intervalle ? 'Intervalle' : 'Teilstücke'), el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Teilstücke' }, tabelleAus(
    ['', 'Strecke', 'Zeit', 'Tempo /500 m', 'Schläge/min', 'Puls', ...(pause ? ['Pause'] : [])],
    e.stuecke.map((s, i) => [String(i + 1), zahl(s.distanz_m) + ' m', uhrzeit(s.zeit_s), uhrzeit(s.split_s), s.schlagzahl ? zahl(s.schlagzahl) : '–', s.puls ? zahl(s.puls) : '–', ...(pause ? [s.pause_s ? uhrzeit(s.pause_s) : '–'] : [])]))), begriffe(['tempo500', 'schlagzahl']));
}

const kg = (n) => zahl(n, n % 1 ? 1 : 0);

function kraftUebungen(a) {
  if (!a.uebungen.length) return null;
  const satz = (s) => [s.wdh ? `${s.wdh} ×` : '', s.kg ? `${kg(s.kg)} kg` : s.wdh ? 'ohne Gewicht' : s.dauer_s ? uhrzeit(s.dauer_s) : ''].filter(Boolean).join(' ');
  return el('div', { className: 'karte' }, el('h2', {}, 'Übungen'), ...a.uebungen.map((u) => {
    const l = u.letztes;
    const teile = [];
    if (l) {
      teile.push(el('p', {}, 'Beim letzten Mal ', el('a', { href: '#aktivitaet/' + l.id }, datum(l.start)), `: ${l.saetze.map(satz).filter(Boolean).join(', ')}.`,
        satzVergleich(u)));
    }
    const tr = u.trend || [];
    const bild = tr.length >= 3 ? figur(`${u.name}: geschätzte Maximalkraft`, '', liniendiagramm({
      titel: `Geschätzte Maximalkraft ${u.name}`, x: tr.map((t) => +new Date(t.start)), hoehe: 120, xText: (i) => datum(tr[i].start), reihen: [{ name: 'Maximalkraft', farbe: 'strength', y: tr.map((t) => t.kraft_kg), punkte: true }],
      y: kiloAchse, zusatz: (i) => [`aus ${tr[i].wdh} × ${kg(tr[i].kg)} kg`], xStriche: [[+new Date(tr[0].start), datum(tr[0].start)], [+new Date(tr.at(-1).start), datum(tr.at(-1).start)]],
    }), { stufe: 'h4', begriff: ['maximalkraft'] }) : null;
    return el('div', { className: 'uebung' }, el('div', { className: 'zeile' }, el('h3', {}, u.name || 'Ohne Namen'), u.kraft_kg ? el('p', { className: 'hinweis' }, `geschätzte Maximalkraft ${u.grob ? 'ungefähr ' : ''}${zahl(u.kraft_kg, 1)} kg`) : null),
      el('ol', { className: 'saetze' }, ...u.saetze.map((s) => el('li', {}, (satz(s) || 'Satz') + (s.fraglich ? ' (zählt nicht)' : '')))), ...teile, bild);
  }));
}

function aehnlicheEinheiten(a) {
  const e = a.aehnliche?.einheiten;
  if (!e?.length) return null;
  const strecke = a.aehnliche.art === 'strecke';
  const tempo = (m, s) => (!m ? '–' : a.sport_type === 'cycling' || a.sport_type === 'sup' ? kmh(m, s) : a.sport_type === 'rowing' ? `${uhrzeit((s / m) * 500)} /500 m` : tempoKm(s / (m / 1000)));
  const zeile = (z, diese) => [diese ? el('strong', {}, 'Diese Einheit') : el('a', { href: '#aktivitaet/' + z.id }, datum(z.start_time)), z.distanz_m ? zahl(z.distanz_m / 1000, 1) + ' km' : '–', uhrzeit(z.zeit_s), tempo(z.distanz_m, z.zeit_s), z.puls ? zahl(z.puls) : '–', z.hoehenmeter ? zahl(z.hoehenmeter) + ' m' : '–'];
  return el('div', { className: 'karte' }, el('h2', {}, strecke ? 'Dieselbe Strecke' : 'Ähnliche Einheiten'),
    el('p', { className: 'hinweis' }, strecke ? 'Diese Runde hast du schon öfter gemacht.' : 'Ähnliche Länge und Art aus den zwölf Wochen davor.'),
    el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Vergleich' }, tabelleAus(['Datum', 'Strecke', 'Zeit', 'Tempo', 'Puls', 'Bergauf'], [zeile(a, true), ...e.map((z) => zeile(z))])));
}

function zonenKarte(a) {
  if (!a.zonen) return null;
  const { sekunden: s, hfmax, namen, ab } = a.zonen;
  const summe = s.reduce((x, y) => x + y, 0);
  if (summe < 60) return null;
  const von = (i) => Math.round(ab[i]), bis = (i) => von(i + 1) - 1;
  const herkunft = { eigen: `Bezug ist eine maximale Herzfrequenz von ${zahl(hfmax.wert)} (deine Angabe).`, garmin: 'Die Grenzen sind deine Pulszonen aus Garmin.',
    geschaetzt: `Bezug ist eine maximale Herzfrequenz von ${zahl(hfmax.wert)} (aus deinen Aufzeichnungen geschätzt).` }[hfmax.herkunft];
  return el('div', { className: 'karte' }, el('h2', {}, 'Pulszonen'), zeilenbalken(s.map((w, i) => ({
    name: namen[i], unter: i === 0 ? `bis ${bis(0)}` : i === 4 ? `ab ${von(4)}` : `${von(i)} bis ${bis(i)}`,
    wert: w, farbe: 'zone' + (i + 1), text: `${zahl((w / summe) * 100)} %, ${dauer(w)}` })).reverse()),
  el('p', { className: 'hinweis' }, herkunft), begriffe(['pulszonen', 'hfmax']));
}

function bestKarte(a) {
  if (!a.bestzeiten?.length) return null;
  return el('div', { className: 'karte' }, el('h2', {}, 'Schnellste Abschnitte'), el('dl', { className: 'paare' }, ...a.bestzeiten.map((b) => el('div', {}, el('dt', {}, b.name), el('dd', {}, `${uhrzeit(b.zeit_s)}`, el('small', {}, tempoKm(b.zeit_s / (b.distanz_m / 1000))))))));
}

function weitereWerte(a) {
  const k = a.kennwerte || {}, e = a.erg || {};
  const w = [
    a.gesamt_s - a.zeit_s > 30 ? ['Mit Pausen', uhrzeit(a.gesamt_s)] : null, a.puls_max ? ['Höchster Puls', zahl(a.puls_max)] : null,
    k.ebene_s_km && a.hoehenmeter > 20 ? ['Tempo auf der Ebene', tempoKm(k.ebene_s_km)] : null,
    k.drift_pct != null && a.sport_type === 'running' && a.zeit_s >= 2400 ? ['Weg je Herzschlag, zweite Hälfte', k.drift_pct >= 0.5 ? `${zahl(k.drift_pct, 1)} % kürzer` : k.drift_pct <= -0.5 ? `${zahl(-k.drift_pct, 1)} % länger` : 'gleich'] : null,
    e.drag ? ['Drag-Faktor', zahl(e.drag)] : null, e.zuege ? ['Ruderschläge', zahl(e.zuege)] : null,
    e.zuege && a.distanz_m ? ['Weg je Schlag', zahl(a.distanz_m / e.zuege, 1) + ' m'] : null, a.trainingseffekt ? ['Trainingseffekt laut Garmin (0 bis 5)', zahl(a.trainingseffekt, 1)] : null,
  ].filter(Boolean);
  if (!w.length) return null;
  return el('div', { className: 'karte' }, el('h2', {}, 'Weitere Werte'), el('dl', { className: 'paare' }, ...w.map(([n, v]) => el('div', {}, el('dt', {}, n), el('dd', {}, v)))),
    begriffe([k.drift_pct != null && a.sport_type === 'running' ? 'drift' : '', e.drag ? 'drag' : ''].filter(Boolean)));
}

const GEFUEHL = ['Schlecht', 'Eher schlecht', 'Mittel', 'Gut', 'Sehr gut'];

function eigenKarte(a) {
  const o = a.eigen;
  const f = el('form', { className: 'karte eigen' });
  const zeitfeld = (s) => (s ? uhrzeit(s) : '');
  const radios = GEFUEHL.map((n, i) => el('label', {}, el('input', { type: 'radio', name: 'gefuehl', value: i + 1, checked: o.gefuehl === i + 1 }), ' ' + n));
  const rpe = el('select', { id: 'e-rpe' }, el('option', { value: '' }, 'Keine Angabe'), ...Array.from({ length: 10 }, (_, i) => el('option', { value: i + 1 }, `${i + 1}${{ 1: ' (kaum)', 5: ' (anstrengend)', 10: ' (alles gegeben)' }[i + 1] || ''}`)));
  rpe.value = o.anstrengung ?? '';
  const notiz = el('textarea', { id: 'e-notiz', rows: 3, maxLength: 2000, value: o.notiz || '', placeholder: 'Zum Beispiel: Wetter, Beschwerden, was dir aufgefallen ist' });
  const rennen = el('input', { type: 'checkbox', checked: o.wettkampf });
  const strecke = el('input', { id: 'e-km', type: 'number', step: '0.0001', min: 0, value: o.offiziell_m ? o.offiziell_m / 1000 : '' });
  const zeit = el('input', { id: 'e-zeit', value: zeitfeld(o.offiziell_s), placeholder: 'h:mm:ss', pattern: '\\d{1,2}:\\d{2}(:\\d{2})?' });
  const ziel = el('select', { id: 'e-ziel' }, el('option', { value: '' }, 'Keins'));
  invoke('goals_list').then((zs) => {
    ziel.append(...zs.filter((z) => z.target_date || z.id === o.goal_id).map((z) => el('option', { value: z.id }, z.title)));
    ziel.value = o.goal_id ?? '';
  });
  const offiziell = el('div', { className: 'formular', hidden: !o.wettkampf },
    el('p', { className: 'hinweis breit' }, 'Die offiziellen Werte zählen für deine Bestleistungen, auch wenn die Uhr etwas anderes gemessen hat.'),
    el('label', { htmlFor: 'e-km' }, 'Strecke in km'), strecke, el('label', { htmlFor: 'e-zeit' }, 'Offizielle Zeit'), zeit, el('label', { htmlFor: 'e-ziel' }, 'Gehört zum Ziel'), ziel);
  rennen.onchange = () => (offiziell.hidden = !rennen.checked);
  // Wer selbst eintraegt, hat schon gesagt, wie es war: eine Frage genuegt.
  const wieWar = a.quelle === 'manual' || o.empfinden ? el('fieldset', { className: 'wahl' }, el('legend', {}, 'Wie war es?'), ...empfindenWahl('e-empfinden', o.empfinden)) : null;
  f.append(el('h2', {}, 'Deine Angaben'), ...[wieWar, ...(a.quelle === 'manual' ? [] : [
    el('fieldset', { className: 'wahl' }, el('legend', {}, 'Wie hast du dich gefühlt?'), ...radios),
    el('label', { htmlFor: 'e-rpe' }, 'Wie anstrengend war es?'), rpe, begriffe(['anstrengung'])])].filter(Boolean),
    el('label', { htmlFor: 'e-notiz' }, 'Notiz'), notiz);
  if (['running', 'cycling', 'rowing', 'sup', 'swimming', 'hiking'].includes(a.sport_type) || o.wettkampf) f.append(el('label', { className: 'haken-zeile' }, rennen, ' Das war ein Wettkampf'), offiziell);
  f.append(el('button', { type: 'submit' }, 'Angaben speichern'), el('p', { className: 'hinweis' }, 'Deine Angaben fließen ein, wenn du deinen Plan das nächste Mal erstellst oder anpasst.'));
  f.onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const an = rennen.checked;
      await invoke('activity_own_save', { id: a.id, own: {
        gefuehl: Number(f.querySelector('[name=gefuehl]:checked')?.value) || null, anstrengung: Number(rpe.value) || null,
        empfinden: f.querySelector('[name=e-empfinden]:checked')?.value || o.empfinden || null, notiz: notiz.value.trim() || null, wettkampf: an,
        offiziell_m: an && strecke.value ? Number(strecke.value) * 1000 : null, offiziell_s: an ? sekundenAus(zeit.value) : null, goal_id: an ? Number(ziel.value) || null : null } });
      await ladeAktivitaet(a.id);
      melde('Angaben gespeichert.');
    });
  };
  return f;
}

/// "3:59:00" oder "45:30" in Sekunden, sonst null.
function sekundenAus(text) {
  const t = text.trim().split(':').map(Number);
  if (t.length < 2 || t.some(Number.isNaN)) return null;
  return t.length === 3 ? t[0] * 3600 + t[1] * 60 + t[2] : t[0] * 60 + t[1];
}
