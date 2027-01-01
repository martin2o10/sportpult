// "Wo du heute stehst": ein Bild vom Weg zum Ziel, darunter Tage und Entwicklungen.

const WOCHENTAG = ['So', 'Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa'];
const tagWort = (iso) => new Date(iso + 'T00:00').toLocaleDateString('de-DE', { weekday: 'long', day: 'numeric', month: 'long' });
const mal = (n, eins, viele) => `${n} ${n === 1 ? eins : viele}`;
/// "4:08 h", unter einer Stunde "52:10 min"; Zahl und Einheit bleiben zusammen.
const kurzzeit = (s) => (s >= 3600 ? dauer(s) : uhrzeit(s) + ' min').replace(' ', '\u00a0');
const fest = (s) => dauer(s).replace(' ', '\u00a0');

function standBild(d) {
  const da = [], fehlt = [];
  for (const t of [ausdauerTeil(d.ausdauer), mischungTeil(d.verteilung), kraftTeil(d.kraft)]) if (t && !(t.uhr && ohneUhrAktiv())) (t.fehlt ? fehlt : da).push(t.knoten);
  const bild = el('section', { className: 'standbild bewegt', 'aria-label': 'Wo du heute stehst' },
    wegBild(d), el('div', { className: 'stand-jetzt' }, tageTeil(d.tage), belastungTeil(d.belastung)),
    da.length ? el('div', { className: 'stand-form' }, ...da, ...fehlt)
      : fehlt.length ? el('div', { className: 'stand-fehlt' }, el('h3', {}, 'Das kommt dazu, sobald genug Daten da sind'), el('div', { className: 'luecken' }, ...fehlt)) : null);
  // Danach neu zeichnen ohne Bewegung, etwa wenn das Fenster groesser wird.
  setTimeout(() => bild.classList.remove('bewegt'), 3000);
  return bild;
}

/// Die Huegel sind die Belastung der letzten 16 Wochen, der gestrichelte Weg fuehrt zum Ziel.
function wegBild({ belastung, ziel }) {
  const w = belastung.bloecke, z = ziel?.ziel, p = ziel?.prognose;
  const kopf = el('div', { className: 'weg-text' });
  const bild = breitbild((B) => {
    const hoch = B < 620 ? 84 : 118, H = Math.max(B < 620 ? 300 : 340, kopf.offsetHeight + hoch + 78), boden = H - 46, heute = B * (z ? Math.max(0.3, Math.min(0.5, 16 / (16 + z.wochen))) : 0.94), ende = B - Math.max(54, B * 0.07);
    const max = Math.max(...w.map((x) => x.punkte), 1);
    const px = (i) => (heute * (i + 0.5)) / w.length, py = (v) => boden - 5 - (v / max) * hoch;
    const orte = w.map((x, i) => [px(i), py(x.punkte)]);
    const alle = [[0, orte[0][1]], ...orte, [heute, orte.at(-1)[1]]];
    let d = `M0,${alle[0][1].toFixed(1)}`;
    for (let i = 1; i < alle.length; i++) {
      const [a, b] = [alle[i - 1], alle[i]], m = (a[0] + b[0]) / 2;
      d += `C${m.toFixed(1)},${a[1].toFixed(1)} ${m.toFixed(1)},${b[1].toFixed(1)} ${b[0].toFixed(1)},${b[1].toFixed(1)}`;
    }
    const hy = alle.at(-1)[1], g = svg('svg', { width: B, height: H, class: 'diagramm weg-bild' });
    const farbe = (id, art, teile, mehr) => svg(art, { id, ...mehr }, ...teile.map(([o, k]) => svg('stop', { offset: o, class: k })));
    g.append(svg('defs', {}, farbe('w-himmel', 'linearGradient', [[0, 'h-oben'], [1, 'h-tief']], { x1: 0, y1: 0, x2: 0, y2: 1 }),
      farbe('w-schein', 'radialGradient', [[0, 'h-glut'], [0.35, 'h-rot'], [1, 'h-aus']]), farbe('w-berg', 'linearGradient', [[0, 'h-berg'], [1, 'h-fuss']], { x1: 0, y1: 0, x2: 0, y2: 1 })),
    svg('rect', { width: B, height: H, fill: 'url(#w-himmel)' }));
    if (z) {
      const r = Math.min(B * 0.42, 430);
      g.append(svg('ellipse', { cx: ende, cy: boden - 60, rx: r, ry: r * 0.62, fill: 'url(#w-schein)', class: 'schein' }), svg('circle', { cx: ende, cy: boden - hoch * 0.8 - 8, r: 40, class: 'w-sonne' }));
    }
    g.append(svg('rect', { y: boden, width: B, height: H - boden, class: 'w-boden' }));
    g.append(svg('g', { class: 'w-gegangen' }, svg('path', { d: `${d}V${boden}H0Z`, fill: 'url(#w-berg)' }), svg('path', { d, class: 'w-pfad' })));
    if (z) {
      const m = (heute + ende) / 2, oben = boden - hoch * 0.8, fuss = Math.min(230, (ende - heute) * 0.6);
      g.append(svg('path', { d: `M${ende - fuss},${boden + 1}C${ende - fuss * 0.5},${boden} ${ende - fuss * 0.25},${oben} ${ende},${oben}S${B - 10},${oben + 30} ${B},${oben + 44}V${boden + 1}Z`, class: 'w-boden' }));
      g.append(svg('path', { d: `M${heute},${hy}C${m},${hy} ${m},${oben} ${ende},${oben}`, class: 'w-offen' }),
        svg('path', { d: `M${ende},${oben}v-46m0 1c9-5 17 5 28 0v16c-11 5-19-5-28 0`, class: 'w-flagge' }));
    }
    g.append(svg('circle', { cx: heute, cy: hy, r: 13, class: 'w-hof' }), svg('circle', { cx: heute, cy: hy, r: 6.5, class: 'w-ich' }));
    // Beschriftung unter dem Horizont
    let frei = 0;
    const text = (x, t, k = '', anker = 'middle') => g.append(svg('text', { x, y: H - 17, 'text-anchor': anker, class: k }, t));
    w.forEach((x, i) => { const m = x.bis.slice(5, 7); if (i && w[i - 1].bis.slice(5, 7) !== m && px(i) > frei && px(i) < heute - 58) { text(px(i), monatKurz(x.bis.slice(0, 7))); frei = px(i) + 44; } });
    text(heute, 'Heute', 'stark', z ? 'middle' : 'end');
    if (z) {
      const [a, b] = [Date.now(), +new Date(z.datum)], tag = new Date();
      frei = heute + 62;
      for (let n = 1; n < 40; n++) {
        const m = new Date(tag.getFullYear(), tag.getMonth() + n, 1), x = heute + ((m - a) / (b - a)) * (ende - heute);
        if (x > ende - 74) break;
        if (x > frei) { text(x, MONATE[m.getMonth()].slice(0, 3)); frei = x + 58; }
      }
      text(B - 14, datum(z.datum), 'stark', 'end');
    }
    const lot = svg('line', { y1: 0, y2: boden, class: 'w-lot', visibility: 'hidden' });
    g.append(lot);
    ablesen(g, 'Belastung der letzten 16 Wochen', orte.map((o) => o[0]), (i) => [`${datum(w[i].von)} bis ${datum(w[i].bis)}`, w[i].punkte ? `${dauer(w[i].stunden * 3600)} Training` : 'Kein Training', ...(w[i].punkte ? [`${zahl(w[i].punkte)} Punkte Belastung`] : [])],
      (i) => { lot.setAttribute('visibility', 'visible'); lot.setAttribute('x1', orte[i][0]); lot.setAttribute('x2', orte[i][0]); lot.setAttribute('y1', orte[i][1]); }, () => lot.setAttribute('visibility', 'hidden'));
    return g;
  });
  kopf.append(...(z ? zielText(z, p) : [el('h2', {}, 'Deine letzten 16 Wochen'), el('p', {}, 'Trag unter „Ich“ ein Ziel mit Termin ein, dann zeigt Sportpult hier deinen Weg dorthin.')]).filter(Boolean));
  return el('div', { className: 'weg-teil' }, bild, kopf);
}

function zielText(z, p) {
  const form = p && (p.realistisch_s ? `${kurzzeit(p.realistisch_s[0])} bis ${kurzzeit(p.realistisch_s[1])}` : uhrzeit(p.rechnerisch_s));
  return [
    el('h2', {}, z.tage <= 0 ? 'Heute ist dein Ziel dran' : z.tage < 14 ? `Noch ${mal(z.tage, 'Tag', 'Tage')} bis zu deinem Ziel` : `Noch ${z.wochen} Wochen bis zu deinem Ziel`),
    el('p', {}, z.titel.trim().replace(/\.+$/, '')),
    p ? el('p', {}, 'Deine Form heute: ', el('strong', {}, form), z.zielzeit_s ? `, dein Ziel: ${kurzzeit(z.zielzeit_s)}` : '', `. Grundlage: ${p.basis_name} in ${uhrzeit(p.basis_s)} vom ${datum(p.basis_start)}. `, begriff('prognose', 'Was heißt das?'))
      : z.distanz_m ? el('p', {}, 'Für eine Prognose fehlt ein Lauf über mindestens 5 km aus den letzten 16 Wochen. ', begriff('prognose', 'Was heißt das?')) : null,
  ];
}

/// Jeder Tag ein Platz: Balken fuer Training, offener Kreis fuer einen Tag ohne.
function tageTeil(tage) {
  const ruhe = tage.filter((t) => !t.einheiten.length).length, max = Math.max(...tage.map((t) => t.einheiten.reduce((s, e) => s + e.dauer_s, 0)), 1);
  const liste = el('ol', { className: 'tage' }, ...tage.map((t, i) => {
    const summe = t.einheiten.reduce((s, e) => s + e.dauer_s, 0), dat = new Date(t.datum + 'T00:00');
    const zeilen = [tagWort(t.datum), ...(summe ? t.einheiten.map((e) => `${SPORTNAME[e.sport] || 'Andere'} ${dauer(e.dauer_s)}`) : ['Kein Training'])];
    const li = el('li', { className: i === tage.length - 1 ? 'tag-heute' : '', tabIndex: 0, 'aria-label': zeilen.join(', '), style: `--i:${i}` },
      el('span', { className: 'saeule' }, ...(summe ? t.einheiten.map((e) => el('i', { className: 'b-' + farbgruppe(e.sport), style: `height:${Math.max(6, (e.dauer_s / max) * 100)}%` })) : [el('i', { className: 'frei' })])),
      el('span', { className: 'tagname' }, i === tage.length - 1 ? 'Heute' : WOCHENTAG[dat.getDay()]));
    li.onpointerenter = li.onfocus = () => zeigeTooltip(li, zeilen);
    li.onpointerleave = li.onblur = versteckeTooltip;
    return li;
  }));
  const arten = SPORT.filter(([s]) => tage.some((t) => t.einheiten.some((e) => farbgruppe(e.sport) === s)));
  return el('div', {}, el('h3', {}, 'Deine letzten 14 Tage'),
    el('p', { className: ruhe < 2 ? 'mahnung' : '' }, ruhe === 0 ? 'Kein Tag ohne Training. Plane bald einen freien Tag ein.' : ruhe === 1 ? 'Nur ein Tag ohne Training. Plane bald einen weiteren freien Tag ein.' : ruhe === 14 ? 'In dieser Zeit ist kein Training aufgezeichnet.' : `${mal(14 - ruhe, 'Tag', 'Tage')} mit Training, ${ruhe} ohne.`),
    liste, arten.length ? el('ul', { className: 'legende' }, ...arten.map(([k, n]) => el('li', {}, el('i', { className: 'b-' + k }), n))) : null);
}

/// Waage: Diese sieben Tage gegen den Schnitt der vier Wochen davor.
function belastungTeil(b) {
  const v = b.verhaeltnis;
  if (v == null) return el('div', {}, el('h3', {}, 'Belastung'), el('p', {}, 'Für einen Vergleich fehlen noch Einheiten aus mindestens drei der letzten fünf Wochen.'), begriffe(['belastung']));
  const urteil = v > 1.3 ? 'Deutlich mehr als sonst' : v > 1.1 ? 'Etwas mehr als sonst' : v < 0.7 ? 'Deutlich weniger als sonst' : v < 0.9 ? 'Etwas weniger als sonst' : 'Etwa so viel wie sonst';
  const rat = v > 1.3 ? 'Achte jetzt besonders auf Schlaf und lockere Tage.' : v < 0.7 ? 'Als Erholungswoche ist das gut. Steig danach wieder in Stufen ein.' : '';
  const ort = Math.max(3, Math.min(97, (v / 2) * 100));
  return el('div', {}, el('h3', {}, 'Belastung der letzten sieben Tage'), el('p', { className: `urteil ${v > 1.3 ? 'mahnung' : ''}` }, v > 1.3 ? symbol('achtung') : null, urteil),
    el('div', { className: 'waage', role: 'img', 'aria-label': `${urteil}: ${zahl(v * 100)} Prozent der üblichen Belastung` }, el('i', { className: 'ueblich' }), el('b', { style: `left:${ort}%` })),
    el('div', { className: 'waage-text', 'aria-hidden': 'true' }, el('span', {}, 'weniger'), el('span', {}, 'wie sonst'), el('span', {}, 'mehr')),
    el('p', {}, `Du hast ${fest(b.stunden_sieben * 3600)} trainiert, in den vier Wochen davor im Schnitt ${fest(b.stunden_schnitt * 3600)} pro Woche. Verglichen werden Dauer und Anstrengung zusammen. ${rat}`), begriffe(['belastung']));
}

const platzreihe = (text, da, soll) => el('div', { className: 'plaetze' }, el('span', {}, text), el('span', { className: 'punkte', role: 'img', 'aria-label': `${Math.min(da, soll)} von ${soll}` }, ...Array.from({ length: soll }, (_, i) => el('i', { className: i < da ? 'voll' : '' }))), el('b', {}, `${Math.min(da, soll)} von ${soll}`));
const luecke = (titel, satz, begriff, ...reihen) => ({ fehlt: true, knoten: el('div', { className: 'luecke' }, el('h4', {}, titel), el('p', { className: 'urteil' }, 'Noch zu wenig Daten'), el('p', {}, satz), el('div', {}, ...reihen), begriffe(begriff)) });

/// Ausdauer und Mischung brauchen Puls: ohne Uhr entfallen sie, statt zu fehlen.
const nurMitUhr = (l) => ({ ...l, uhr: true });

function ausdauerTeil(a) {
  if (!a) return nurMitUhr(luecke('Ausdauer', 'Dafür fehlt deine maximale Herzfrequenz. Trag sie unter „Ich“, „Ziel und Zeit“ ein, verbinde Garmin, oder warte, bis zehn Einheiten mit Puls da sind.', ['hfmax']));
  if (!a.vergleich) return nurMitUhr(luecke('Ausdauer', 'Ob du bei gleichem Puls schneller wirst. Gezählt werden ruhige Läufe mit Puls.', ['tempo_bei_puls'], platzreihe('Letzte sechs Wochen', a.laeufe_neu, 4), platzreihe('Drei Monate davor', a.laeufe_alt, 4)));
  const { tendenz, neu, alt } = a.vergleich, x = a.punkte.map((p) => +new Date(p[0]));
  const s = Math.abs(Math.round(alt - neu));
  const bild = breitbild((B) => {
    const H = 170, y = a.punkte.map((p) => p[1]), [min, max] = [Math.min(...y) - 5, Math.max(...y) + 5], t0 = Date.now() - 126 * 864e5, wende = Date.now() - 42 * 864e5;
    const px = (t) => 8 + ((t - t0) / (126 * 864e5)) * (B - 16), py = (v) => 24 + ((v - min) / (max - min)) * (H - 56);
    const g = svg('svg', { width: B, height: H, class: 'diagramm' });
    a.punkte.forEach((p, i) => g.append(svg('circle', { cx: px(x[i]), cy: py(p[1]), r: 4, class: x[i] < wende ? 'lauf alt' : 'lauf' })));
    for (const [v, von, bis, k] of [[alt, t0, wende - 3e8, 'alt'], [neu, wende + 3e8, Date.now(), '']]) {
      g.append(svg('line', { x1: px(von), x2: px(bis), y1: py(v), y2: py(v), class: 'mittel ' + k }));
    }
    g.append(svg('text', { x: 8, y: H - 6 }, `Davor ${uhrzeit(alt)}`), svg('text', { x: B - 8, y: H - 6, 'text-anchor': 'end' }, `Letzte sechs Wochen ${uhrzeit(neu)}`));
    const ring = svg('circle', { r: 7, class: 'ring', visibility: 'hidden' });
    g.append(ring);
    ablesen(g, 'Ruhige Läufe', x.map(px), (i) => [datum(a.punkte[i][0]), `${uhrzeit(a.punkte[i][1])} pro km bei Puls ${a.puls}`], (i) => { ring.setAttribute('visibility', 'visible'); ring.setAttribute('cx', px(x[i])); ring.setAttribute('cy', py(a.punkte[i][1])); }, () => ring.setAttribute('visibility', 'hidden'));
    return g;
  });
  return { knoten: el('div', {}, el('h3', {}, 'Ausdauer'), el('p', { className: 'urteil' }, tendenz === 'steigt' ? `${s} Sekunden schneller pro km` : tendenz === 'sinkt' ? `${s} Sekunden langsamer pro km` : tendenz === 'unklar' ? 'Noch keine klare Richtung' : 'Stabil'),
    el('p', {}, `Bei Puls ${a.puls} auf ebener Strecke, verglichen mit den drei Monaten davor. Jeder Punkt ist ein ruhiger Lauf, weiter oben ist schneller.${tendenz === 'sinkt' ? ' Langsamer kann an Wärme, Gelände, Müdigkeit oder weniger Training liegen.' : tendenz === 'unklar' ? ' Deine Läufe schwanken zurzeit stärker als der Unterschied.' : ''}`), bild, begriffe(['tempo_bei_puls'])) };
}

function mischungTeil(v) {
  if (!v.ausdauer_s) return null;
  if (!v.zonen) return nurMitUhr(luecke('Locker und hart', 'Wie sich ruhiges und anstrengendes Training verteilen. Gezählt werden Laufen, Rad und Rudern mit Puls.', ['pulszonen'],
    el('div', { className: 'plaetze' }, el('span', {}, 'Letzte vier Wochen'), el('span', { className: 'fuell' }, el('i', { style: `width:${Math.min(100, (v.gemessen_s / v.noetig_s) * 100)}%` })), el('b', {}, `${dauer(v.gemessen_s)} von ${stunden(v.noetig_s / 3600)}`))));
  const l = Math.round(v.locker * 100);
  return { knoten: el('div', {}, el('h3', {}, 'Locker und hart'), el('p', { className: `urteil ${l < 70 ? 'mahnung' : ''}` }, l < 70 ? symbol('achtung') : null, l < 70 ? 'Zu selten locker' : l <= 90 ? 'Die Mischung stimmt' : 'Fast alles war locker'),
    el('p', {}, `${l} % deines Ausdauertrainings der letzten vier Wochen waren locker, üblich sind 70 bis 90 %.${l < 70 ? ' Bleib in den meisten Einheiten so ruhig, dass du dich unterhalten kannst.' : l > 90 ? ' Eine zügige Einheit pro Woche hat also Platz.' : ''}`),
    el('div', { className: 'mischung', role: 'img', 'aria-label': `${l} Prozent locker, ${100 - l} Prozent hart` }, el('i', { className: 'locker', style: `width:${l}%` }), el('i', { className: 'hart', style: `width:${100 - l}%` }), el('span', { className: 'spanne' })),
    el('div', { className: 'mischung-text' }, el('span', {}, `Locker ${l} %`), el('span', {}, `Hart ${100 - l} %`)), el('p', { className: 'spannentext' }, 'Die Klammer zeigt den üblichen Bereich.'), begriffe(['pulszonen', 'locker'])) };
}

function kraftTeil(k) {
  if (!k.mit_gewicht) return null;
  const alle = k.uebungen.filter((u) => u.veraenderung != null), mit = [...alle].sort((a, b) => Math.abs(b.veraenderung) - Math.abs(a.veraenderung)).slice(0, 5).sort((a, b) => b.veraenderung - a.veraenderung);
  if (!mit.length) return luecke('Kraft', 'Ob du stärker wirst. Gezählt werden Tage mit derselben Übung und Gewicht.', ['maximalkraft'], platzreihe('Letzte sechs Wochen', k.tage_neu, 2), platzreihe('Drei Monate davor', k.tage_alt, 2));
  const hoch = alle.filter((u) => u.veraenderung >= 0.025).length, tief = alle.filter((u) => u.veraenderung <= -0.05).length, max = Math.max(...mit.map((u) => Math.abs(u.veraenderung)), 0.05);
  return { knoten: el('div', {}, el('h3', {}, 'Kraft'), el('p', { className: 'urteil' }, hoch && tief ? `Stärker bei ${hoch}, schwächer bei ${mal(tief, 'Übung', 'Übungen')}` : hoch ? `Stärker bei ${mal(hoch, 'Übung', 'Übungen')}` : tief ? `Schwächer bei ${mal(tief, 'Übung', 'Übungen')}` : 'Stabil'),
    el('p', {}, `Geschätzte Maximalkraft der letzten sechs Wochen gegen die drei Monate davor.${alle.length > 5 ? ' Du siehst die fünf größten Veränderungen.' : ''}${tief ? ' Wenn ein Rückgang nicht geplant ist, steigere dort wieder langsam.' : ''}`),
    el('dl', { className: 'kraftweg' }, ...mit.map((u) => { const b = (Math.abs(u.veraenderung) / max) * 50; const p = Math.round(u.veraenderung * 100);
      return el('div', {}, el('dt', {}, u.name), el('dd', {}, el('span', {}, el('i', { style: `width:${b}%;left:${p < 0 ? 50 - b : 50}%` })), el('b', {}, p ? `${p > 0 ? '+' : '−'}${Math.abs(p)} %` : 'gleich'))); })), begriffe(['maximalkraft'])) };
}
