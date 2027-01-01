// Zeichnungen der Uebungen: eine Figur von der Seite aus Winkeln. So stimmen
// die Laengen immer, und jede Haltung ist eine Zeile in daten/uebungen.json.
// 0 zeigt nach unten, 90 nach vorn (rechts), 180 nach oben, -90 nach hinten.
// r: Hüfte zum Nacken, k: Nacken zum Kopf, a: Arm, b: Bein mit Fuß, h: Höhe über dem Boden.

const GLIED = { rumpf: 30, kopf: 10, oberarm: 15, unterarm: 15, oberschenkel: 23, unterschenkel: 22, fuss: 8 };
const schritt = ([x, y], winkel, l) => { const w = (winkel * Math.PI) / 180; return [x + Math.sin(w) * l, y + Math.cos(w) * l]; };

function gelenke(p) {
  const huefte = [0, 0], nacken = schritt(huefte, p.r, GLIED.rumpf), kopf = schritt(nacken, p.k ?? p.r, GLIED.kopf);
  const arm = ([o, u]) => { const e = schritt(nacken, o, GLIED.oberarm); return [nacken, e, schritt(e, u, GLIED.unterarm)]; };
  const bein = ([o, u, f]) => { const k = schritt(huefte, o, GLIED.oberschenkel), s = schritt(k, u, GLIED.unterschenkel); return [huefte, k, s, schritt(s, f, GLIED.fuss)]; };
  const g = { huefte, nacken, kopf, arme: [arm(p.a)], beine: [bein(p.b)] };
  if (p.a2) g.arme.push(arm(p.a2));
  if (p.b2) g.beine.push(bein(p.b2));
  return g;
}

/// Alle Punkte verschieben, damit die Figur auf dem Boden (y = 0) steht. Mit
/// `griff` bleibt stattdessen die Hand auf dieser Höhe, etwa an der Stange.
function aufstellen(p, griff) {
  const g = gelenke(p), alle = [g.huefte, g.nacken, ...g.arme.flat(), ...g.beine.flat()];
  const tief = Math.max(...alle.map(([, y]) => y), g.kopf[1] + 3), dy = griff == null ? -tief - (p.h || 0) : griff - g.arme[0][2][1];
  const v = ([x, y]) => [x, y + dy];
  return { huefte: v(g.huefte), nacken: v(g.nacken), kopf: v(g.kopf), arme: g.arme.map((l) => l.map(v)), beine: g.beine.map((l) => l.map(v)) };
}

function geraete(dazu, g, fest) {
  const t = [], hand = g.arme[0][2], rund = ([x, y], r, k) => t.push(svg('circle', { cx: x, cy: y, r, class: k }));
  const kasten = (x, y, b, h) => t.push(svg('rect', { x, y, width: b, height: h, rx: 1.5, class: 'ding' }));
  const liege = (x, y, b) => { kasten(x, y, b, 5); for (const f of [x + 4, x + b - 7]) kasten(f, y + 5, 3, -y - 5); };
  const strich = (x1, y1, x2, y2) => t.push(svg('line', { x1, y1, x2, y2, class: 'seil' }));
  for (const d of dazu) {
    if (d.startsWith('hantel-')) { const o = { nacken: [g.nacken[0] - 3, g.nacken[1]], hand, huefte: [g.huefte[0] + 2, g.huefte[1] - 6] }[d.slice(7)]; rund(o, 9, 'scheibe'); rund(o, 1.8, 'achse'); }
    if (d === 'gewicht-hand') for (const a of g.arme) rund([a[2][0], a[2][1] + 3], 4.5, 'scheibe');
    if (d === 'gewicht-hand1') rund([hand[0], hand[1] + 3], 4.5, 'scheibe');
    if (d === 'rolle') rund([hand[0], -5], 5, 'scheibe');
    if (d === 'stange') { strich(hand[0] - 14, hand[1] - 1, hand[0] + 14, hand[1] - 1); }
    if (d === 'holm') { strich(hand[0] - 12, hand[1] + 1, hand[0] + 12, hand[1] + 1); strich(hand[0] - 9, hand[1] + 1, hand[0] - 9, 0); strich(hand[0] + 9, hand[1] + 1, hand[0] + 9, 0); }
    if (d === 'seil-hoch') strich(hand[0], hand[1], fest.seil, fest.oben);
    if (d === 'wand-ruecken') t.push(svg('line', { x1: fest.wand, y1: -92, x2: fest.wand, y2: 0, class: 'ding-linie' }));
    if (d === 'bank-hinten') { const f = g.beine[1][2]; kasten(f[0] - 18, f[1] + 3, 22, -f[1] - 3); }
    if (d === 'bank-fuss') { const f = g.beine[0][2]; kasten(f[0] - 6, f[1] + 2.5, 24, -f[1] - 2.5); }
    if (d === 'stufe') kasten(g.beine[0][3][0] - 3, -14, 20, 14);
    if (d === 'bank-schulter') kasten(g.nacken[0] - 16, -21, 18, 21);
    if (d === 'bank-liegen') liege(g.nacken[0] - 12, g.huefte[1] + 4.5, 46);
    if (d === 'bank-knie') { const k = g.beine[1][1]; liege(k[0] - 20, k[1] + 3, 66); }
    if (d === 'hocker') kasten(g.huefte[0] - 9, g.huefte[1] + 4, 18, -g.huefte[1] - 4);
  }
  return t;
}

/// Ein Bild mit beiden Haltungen nebeneinander.
function uebungsBild(u) {
  const { start, ende, dazu } = u.bild;
  const vorn = aufstellen(start), griff = dazu.some((d) => d === 'stange' || d === 'holm') ? vorn.arme[0][2][1] : null;
  const stellungen = [['So fängst du an', vorn], ['So endest du', aufstellen(ende, griff)]];
  const alle = (g) => [g.huefte, g.nacken, g.kopf, ...g.arme.flat(), ...g.beine.flat()];
  // Beide Bilder im selben Maßstab, nie kleiner als nötig.
  const hoch = Math.max(72, ...stellungen.flatMap(([, g]) => alle(g).map(([, y]) => -y))) + 14, breit = Math.max(hoch, 118);
  const bilder = stellungen.map(([text, g]) => {
    // Was fest im Raum haengt, bleibt in beiden Bildern am selben Ort zum Fuß.
    const fest = { wand: g.nacken[0] - 5, oben: -hoch + 2, seil: g.beine[0][2][0] + vorn.arme[0][2][0] - vorn.beine[0][2][0] + (dazu.includes('hocker') ? 0 : 6) };
    const xs = alle(g).map(([x]) => x), mitte = (Math.min(...xs) + Math.max(...xs)) / 2;
    const linie = (l, k) => svg('polyline', { points: l.map((q) => q.map((n) => n.toFixed(1)).join(',')).join(' '), class: k });
    const s = svg('svg', { viewBox: `${mitte - breit / 2} ${-hoch} ${breit} ${hoch + 6}`, class: 'figur-bild', role: 'img', 'aria-label': `${u.name}: ${text}` },
      svg('line', { x1: mitte - breit / 2 + 4, x2: mitte + breit / 2 - 4, y1: 2.5, y2: 2.5, class: 'boden' }),
      g.beine[1] ? linie(g.beine[1], 'glied hinten') : '', g.arme[1] ? linie(g.arme[1], 'glied arm hinten') : '',
      ...geraete(dazu.filter((d) => /bank|stufe|wand|hocker|seil|holm|stange/.test(d)), g, fest),
      linie([g.huefte, g.nacken], 'glied rumpf'), linie(g.beine[0], 'glied'), svg('circle', { cx: g.kopf[0], cy: g.kopf[1], r: 6, class: 'kopf-rund' }),
      ...geraete(dazu.filter((d) => !/bank|stufe|wand|hocker|seil|holm|stange/.test(d)), g, fest), linie(g.arme[0], 'glied arm'));
    return el('figure', {}, s, el('figcaption', {}, text));
  });
  return el('div', { className: 'uebungsbild' }, ...bilder);
}
