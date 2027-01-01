// Diagramme als SVG. Jedes zeichnet sich in der wirklichen Breite, damit die
// Schrift beim Vergroessern lesbar bleibt. Bedienung mit Maus oder Pfeiltasten,
// dieselben Zahlen stehen auf Wunsch in einer Tabelle.

/// Zeichnet neu, sobald sich die Breite aendert.
function breitbild(malen) {
  const box = el('div', { className: 'bild' });
  let zuletzt = 0;
  new ResizeObserver(([e]) => {
    const b = Math.floor(e.contentRect.width);
    if (b < 40 || b === zuletzt) return;
    zuletzt = b;
    box.replaceChildren(malen(b));
  }).observe(box);
  return box;
}

/// Rahmen mit Titel, Legende und "Als Tabelle". `tabelle`: [Kopf, Zeilen]
function figur(titel, satz, inhalt, { tabelle, legende, begriff: b, stufe = 'h2' } = {}) {
  const kopf = el('div', { className: 'zeile' }, el(stufe, {}, titel));
  const f = el('section', { className: 'figur', 'aria-label': titel }, kopf);
  if (satz) f.append(el('p', { className: 'hinweis' }, satz));
  if (legende?.length > 1) f.append(el('ul', { className: 'legende' }, ...legende.map(([k, n]) => el('li', {}, el('i', { className: 'b-' + k }), n))));
  f.append(inhalt);
  if (tabelle) {
    const [th, zeilen] = tabelle;
    const box = el('div', { className: 'rollen', hidden: true, tabIndex: 0, role: 'group', 'aria-label': titel + ' als Tabelle' });
    const knopf = el('button', { type: 'button', className: 'text', 'aria-expanded': 'false' }, 'Als Tabelle');
    knopf.onclick = () => {
      if (!box.children.length) box.append(tabelleAus(th, zeilen()));
      box.hidden = !box.hidden;
      knopf.setAttribute('aria-expanded', String(!box.hidden));
      knopf.textContent = box.hidden ? 'Als Tabelle' : 'Tabelle ausblenden';
    };
    kopf.append(knopf);
    f.append(box);
  }
  if (b) f.append(begriffe(b));
  return f;
}

function tabelleAus(kopf, zeilen) {
  return el('table', {}, el('thead', {}, el('tr', {}, ...kopf.map((k) => el('th', { scope: 'col' }, k)))),
    el('tbody', {}, ...zeilen.map((z) => el('tr', {}, ...z.map((w, i) => el(i ? 'td' : 'th', i ? {} : { scope: 'row' }, w))))));
}

/// Runde Teilstriche zwischen min und max.
function striche(min, max, anzahl, stufen = [1, 2, 2.5, 5, 10]) {
  const roh = (max - min) / anzahl || 1;
  const zehn = 10 ** Math.floor(Math.log10(roh));
  const s = stufen.map((x) => x * zehn).find((x) => x >= roh) || 10 * zehn;
  const out = [];
  for (let v = Math.ceil(min / s - 1e-9) * s; v <= max + s * 1e-6; v += s) out.push(Math.abs(v) < s * 1e-6 ? 0 : v);
  return out;
}
/// Achse fuer Gewichte: mindestens vier Kilo oder ein Fuenftel des Werts.
const kiloAchse = { text: (w) => zahl(w, w % 1 ? 1 : 0) + ' kg', lang: (w) => zahl(w, 1) + ' kg', spanne: (max) => Math.max(4, max * 0.2) };
const zeitstriche = (min, max, anzahl) => {
  const s = [1, 2, 5, 10, 15, 20, 30, 60, 120, 300, 600, 900, 1800, 3600].find((x) => x >= (max - min) / anzahl) || 7200;
  const out = [];
  for (let v = Math.ceil(min / s) * s; v <= max; v += s) out.push(v);
  return out;
};

/// Ablesen mit Maus, Beruehrung oder Pfeiltasten: ein Tabstopp je Diagramm.
/// `xs`: Orte in Pixeln, `lies(i)`: Zeilen fuer den Hinweis, `zeige(i)` markiert.
function ablesen(bild, titel, xs, lies, zeige, ende) {
  let i = xs.length - 1;
  const waehle = (n, mitHinweis = true) => {
    i = Math.max(0, Math.min(xs.length - 1, n));
    bild.setAttribute('aria-valuenow', i + 1);
    bild.setAttribute('aria-valuetext', lies(i).join(', '));
    if (!mitHinweis) return;
    zeige(i);
    zeigeTooltip(bild, lies(i), xs[i]);
  };
  const weg = () => { ende?.(); versteckeTooltip(); };
  for (const [k, v] of Object.entries({ tabindex: 0, role: 'slider', 'aria-label': titel + ', mit den Pfeiltasten ablesen', 'aria-valuemin': 1, 'aria-valuemax': xs.length })) bild.setAttribute(k, v);
  waehle(i, false);
  bild.addEventListener('pointermove', (ev) => {
    const x = ev.clientX - bild.getBoundingClientRect().left;
    let n = 0;
    for (let k = 1; k < xs.length; k++) if (Math.abs(xs[k] - x) < Math.abs(xs[n] - x)) n = k;
    waehle(n);
  });
  bild.addEventListener('pointerleave', weg);
  bild.addEventListener('focus', () => bild.matches(':focus-visible') && waehle(i));
  bild.addEventListener('blur', weg);
  bild.addEventListener('keydown', (ev) => {
    const gross = Math.max(1, Math.round(xs.length / 20));
    const n = { ArrowRight: i + 1, ArrowUp: i + 1, ArrowLeft: i - 1, ArrowDown: i - 1, PageUp: i + gross, PageDown: i - gross, Home: 0, End: xs.length - 1 }[ev.key];
    if (ev.key === 'Escape') weg();
    if (n === undefined) return;
    ev.preventDefault();
    waehle(n);
  });
}

/// Linie(n) ueber einer gemeinsamen x-Achse.
/// reihen: [{name, farbe, y: [Zahl|null], punkte?}], y: {text, striche?, umgekehrt?, null?},
/// y.spanne: so viel zeigt die Achse mindestens, damit kleine Schwankungen nicht wie ein Absturz aussehen.
/// x: [Zahl], xText(i), xStriche: [[x, Text]], ziel?: [Wert, Text], flaeche?, faden?: Set
function liniendiagramm({ titel, x, xText, xStriche, reihen, y, hoehe = 170, flaeche, ziel, faden, zusatz }) {
  return breitbild((B) => {
    const alle = reihen.flatMap((r) => r.y).filter((v) => v != null);
    if (ziel) alle.push(ziel[0]);
    let [min, max] = [Math.min(...alle), Math.max(...alle)];
    const luft = (max - min || Math.abs(max) * 0.1 || 1) * 0.08;
    min = y.null ? 0 : min - luft;
    max += luft;
    const unterNull = alle.some((v) => v < 0), weite = (b) => {
      const mitte = (min + max) / 2;
      [min, max] = [mitte - b / 2, mitte + b / 2];
      if (min < 0 && !unterNull) [min, max] = [0, b];
    };
    if (y.spanne && max - min < y.spanne(max)) weite(y.spanne(max));
    const teile = () => (y.striche || striche)(min, max, hoehe < 130 ? 3 : 4);
    let s = teile();
    // Gerundet stuende sonst mehrmals dieselbe Zahl an der Achse.
    for (let n = 0; n < 12 && new Set(s.map(y.text)).size < s.length; n++) { weite((max - min) * 1.5); s = teile(); }
    const L = 14 + Math.max(...s.map((v) => y.text(v).length)) * 7.2, R = 14, O = 12, U = xStriche ? 26 : 8;
    const [x0, x1] = [x[0], x.at(-1)];
    const px = (v) => L + ((v - x0) / (x1 - x0 || 1)) * (B - L - R);
    const py = (v) => { const t = (v - min) / (max - min); return O + (hoehe - O - U) * (y.umgekehrt ? t : 1 - t); };
    const bild = svg('svg', { width: B, height: hoehe, class: 'diagramm' });
    for (const v of s) {
      bild.append(svg('line', { x1: L, x2: B - R, y1: py(v), y2: py(v), class: 'gitter' }), svg('text', { x: L - 8, y: py(v) + 4, 'text-anchor': 'end' }, y.text(v)));
    }
    let frei = -1e9;
    for (const [v, t] of xStriche || []) {
      const b = t.length * 7.2;
      const m = Math.max(L + b / 2 - 8, Math.min(B - b / 2, px(v)));
      if (m - b / 2 < frei + 10) continue;
      frei = m + b / 2;
      bild.append(svg('text', { x: m, y: hoehe - 7, 'text-anchor': 'middle' }, t));
    }
    if (ziel) {
      bild.append(svg('line', { x1: L, x2: B - R, y1: py(ziel[0]), y2: py(ziel[0]), class: 'ziellinie' }),
        svg('text', { x: L + 4, y: py(ziel[0]) - 6, class: 'wert' }, ziel[1]));
    }
    for (const r of reihen) {
      let d = '', offen = false;
      const stuecke = [];
      r.y.forEach((v, i) => {
        if (v == null) { offen = false; return; }
        d += `${offen ? 'L' : 'M'}${px(x[i]).toFixed(1)},${py(v).toFixed(1)}`;
        if (!offen) stuecke.push([]);
        stuecke.at(-1).push(i);
        offen = true;
      });
      if (flaeche) {
        const unten = hoehe - U;
        for (const st of stuecke) {
          bild.append(svg('path', { class: `flaeche f-${r.farbe}`, d: `M${px(x[st[0]])},${unten}` + st.map((i) => `L${px(x[i]).toFixed(1)},${py(r.y[i]).toFixed(1)}`).join('') + `L${px(x[st.at(-1)])},${unten}Z` }));
        }
      }
      bild.append(svg('path', { class: `linie s-${r.farbe}`, d }));
      if (r.punkte) r.y.forEach((v, i) => v != null && bild.append(svg('circle', { cx: px(x[i]), cy: py(v), r: 4, class: `marke-punkt f-${r.farbe}` })));
    }
    const lot = svg('line', { y1: O, y2: hoehe - U, class: 'lot', visibility: 'hidden' });
    const kreise = reihen.map((r) => svg('circle', { r: 5, class: `marke-punkt f-${r.farbe}`, visibility: 'hidden' }));
    bild.append(lot, ...kreise);
    const markiere = (i) => {
      const an = i != null;
      lot.setAttribute('visibility', an ? 'visible' : 'hidden');
      if (an) { lot.setAttribute('x1', px(x[i])); lot.setAttribute('x2', px(x[i])); }
      kreise.forEach((k, n) => {
        const v = an ? reihen[n].y[i] : null;
        k.setAttribute('visibility', v == null ? 'hidden' : 'visible');
        if (v != null) { k.setAttribute('cx', px(x[i])); k.setAttribute('cy', py(v)); }
      });
    };
    if (faden) {
      // Nach dem Neuzeichnen ersetzt das neue Bild das alte im gemeinsamen Faden.
      for (const f of faden) if (f.titel === titel) faden.delete(f);
      faden.add(Object.assign(markiere, { titel }));
    }
    const alleMarkieren = (i) => (faden ? faden.forEach((f) => f(i)) : markiere(i));
    ablesen(bild, titel, x.map(px),
      (i) => [xText(i), ...reihen.filter((r) => r.y[i] != null).map((r) => (reihen.length > 1 ? r.name + ': ' : '') + (y.lang || y.text)(r.y[i])), ...(zusatz?.(i) || [])],
      alleMarkieren, () => alleMarkieren(null));
    return bild;
  });
}

/// Gestapelte Balken. werte: [{sportart: Zahl}], reihen: [[key, Name]]
function balkendiagramm({ titel, beschriftung, lang, werte, reihen, text, hoehe = 200, hervor }) {
  return breitbild((B) => {
    const summen = werte.map((w) => reihen.reduce((s, [k]) => s + (w[k] || 0), 0));
    const max = Math.max(...summen, 1e-9);
    const s = striche(0, max, 4);
    const schritt = s[1] - s[0] || max;
    const decke = Math.max(s.at(-1), Math.ceil(max / schritt - 1e-9) * schritt);
    if (decke > s.at(-1)) s.push(decke);
    const L = 14 + Math.max(...s.map((v) => text(v).length)) * 7.2, O = 20, U = 26;
    // Rechts Platz lassen, damit der Wert mittig ueber dem letzten Balken steht.
    const R = Math.max(6, text(summen.at(-1)).length * 3.8 - (B - L) / werte.length / 2);
    const feld = (B - L - R) / werte.length;
    const b = Math.max(3, Math.min(34, feld * 0.68));
    const py = (v) => O + (hoehe - O - U) * (1 - v / decke);
    const bild = svg('svg', { width: B, height: hoehe, class: 'diagramm' });
    for (const v of s) bild.append(svg('line', { x1: L, x2: B - R, y1: py(v), y2: py(v), class: v ? 'gitter' : 'achse' }), svg('text', { x: L - 8, y: py(v) + 4, 'text-anchor': 'end' }, text(v)));
    let frei = -1e9;
    const gruppen = werte.map((w, i) => {
      const x = L + i * feld + (feld - b) / 2;
      const g = svg('g', { class: 'balken' });
      const teile = reihen.filter(([k]) => w[k] > 0);
      let summe = 0;
      teile.forEach(([k], n) => {
        const von = py(summe);
        summe += w[k];
        const letzter = n === teile.length - 1;
        const h = Math.max(von - py(summe) - (letzter ? 0 : 2), 1);
        const r = letzter ? Math.min(4, h, b / 2) : 0;
        const o = von - h;
        g.append(svg('path', { class: `f-${k}${hervor && !hervor(i) ? ' blass' : ''}`, d: `M${x},${von}V${o + r}Q${x},${o} ${x + r},${o}H${x + b - r}Q${x + b},${o} ${x + b},${o + r}V${von}Z` }));
      });
      const t = beschriftung(i);
      if (t) {
        const br = t.length * 7.2, m = Math.max(L + br / 2, Math.min(B - br / 2, x + b / 2));
        if (m - br / 2 > frei + 6) { frei = m + br / 2; bild.append(svg('text', { x: m, y: hoehe - 7, 'text-anchor': 'middle' }, t)); }
      }
      bild.append(g);
      return g;
    });
    const n = werte.length - 1;
    if (summen[n] > 0) bild.append(svg('text', { x: Math.min(L + n * feld + feld / 2, B - R - text(summen[n]).length * 3.6), y: py(summen[n]) - 6, 'text-anchor': 'middle', class: 'wert' }, text(summen[n])));
    const an = (i) => gruppen.forEach((g, k) => g.classList.toggle('an', k === i));
    ablesen(bild, titel, werte.map((_, i) => L + i * feld + feld / 2), lang, an, () => an(null));
    return bild;
  });
}

/// Ein waagerechter Balken je Zeile mit Beschriftung, z. B. Pulszonen.
function zeilenbalken(zeilen) {
  const max = Math.max(...zeilen.map((z) => z.wert), 1e-9);
  return el('dl', { className: 'zeilenbalken' }, ...zeilen.map((z) =>
    el('div', {}, el('dt', {}, z.name, z.unter ? el('small', {}, z.unter) : null),
      el('dd', {}, el('span', { className: 'spur' }, el('i', { className: 'b-' + z.farbe, style: `width:${((z.wert / max) * 100).toFixed(1)}%` })), el('b', {}, z.text)))));
}

/// Strecke als Umriss ohne Kartendienst. Liefert das Bild und `zeige(i)`.
function streckenbild(punkte, hoehe = 300, name = 'Verlauf der Strecke') {
  const da = punkte.map((p) => (p.lat != null && p.lon != null ? p : null));
  const orte = da.filter(Boolean);
  if (orte.length < 5) return null;
  const mitte = orte.reduce((s, p) => s + p.lat, 0) / orte.length;
  const f = Math.cos((mitte * Math.PI) / 180);
  const [xs, ys] = [orte.map((p) => p.lon * f), orte.map((p) => -p.lat)];
  const [ax, bx, ay, by] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  if (Math.max(bx - ax, by - ay) < 0.0008) return null;
  let punkt = null, ort = null;
  const bild = breitbild((B) => {
    const rand = 18;
    const m = Math.min((B - 2 * rand) / (bx - ax || 1e-9), (hoehe - 2 * rand) / (by - ay || 1e-9));
    ort = (p) => [(B - (bx - ax) * m) / 2 + (p.lon * f - ax) * m, (hoehe - (by - ay) * m) / 2 + (-p.lat - ay) * m];
    let d = '', offen = false;
    for (const p of da) {
      if (!p) continue;
      const [x, y] = ort(p);
      d += `${offen ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
      offen = true;
    }
    const [sx, sy] = ort(orte[0]), [zx, zy] = ort(orte.at(-1));
    punkt = svg('circle', { r: 7, class: 'ort', visibility: 'hidden' });
    // 1 km als Massstab
    const km1 = (1000 / 111320) * m;
    const lang = km1 < B * 0.4 ? 1 : 0.2;
    return svg('svg', { width: B, height: hoehe, class: 'diagramm', role: 'img', 'aria-label': name },
      svg('path', { d, class: 'weg-rand' }), svg('path', { d, class: 'weg' }),
      svg('rect', { x: zx - 5, y: zy - 5, width: 10, height: 10, class: 'ziel-ort' }), svg('circle', { cx: sx, cy: sy, r: 6, class: 'start-ort' }),
      svg('path', { d: `M12,${hoehe - 20}v6h${km1 * lang}v-6`, class: 'massstab' }), svg('text', { x: 18, y: hoehe - 22 }, lang === 1 ? '1 km' : '200 m'), punkt);
  });
  return { bild, zeige: (i) => {
    const p = i == null ? null : da[i];
    punkt?.setAttribute('visibility', p ? 'visible' : 'hidden');
    if (p) { const [x, y] = ort(p); punkt.setAttribute('cx', x); punkt.setAttribute('cy', y); }
  } };
}

/// Landschaft fuer den Kopf einer Seite. Der vorderste Huegel ist, wenn es
/// Hoehen gibt, das echte Profil der Einheit.
function landschaft(sport, id, hoehen) {
  const c = el('canvas', { className: 'landschaft', 'aria-hidden': 'true' });
  let zuletzt = '';
  new ResizeObserver(() => {
    const [B, H] = [c.clientWidth, c.clientHeight];
    if (!B || !H || zuletzt === B + 'x' + H) return;
    zuletzt = B + 'x' + H;
    const d = Math.min(2, devicePixelRatio || 1);
    c.width = B * d;
    c.height = H * d;
    maleKopf(c.getContext('2d'), B * d, H * d, d, sport, id, hoehen);
  }).observe(c);
  return c;
}

function maleKopf(ctx, W, H, d, sport, id, hoehen) {
  const p = { oben: cssFarbe('himmel-oben'), mitte: cssFarbe('himmel-mitte'), unten: cssFarbe('himmel-unten'), sonne: cssFarbe('sonne'), nah: cssFarbe('seite') };
  const z = pinsel(ctx, W, H, p);
  ctx.fillStyle = z.verlauf(0, H, [0, p.oben], [0.55, p.mitte], [1, mischen(p.mitte, p.unten, 0.75)]);
  ctx.fillRect(0, 0, W, H);
  const g = farbgruppe(sport), s = 3 + (id % 6);
  z.sonne(W * 0.8, H * 0.42, 26 * d);
  if (['rowing', 'sup'].includes(g)) {
    z.kette(0.2, H * 0.66, H * 0.26, s + 1, 3, huegel);
    ctx.fillStyle = z.verlauf(H * 0.62, H, [0, mischen(p.mitte, p.unten, 0.45)], [1, p.nah]);
    ctx.fillRect(0, H * 0.64, W, H);
    ctx.fillStyle = durchsichtig(p.sonne, 0.35);
    for (let i = 0; i < 7; i++) ctx.fillRect(W * 0.8 - (34 - i * 3) * d, H * (0.68 + i * 0.045), (68 - i * 6) * d, 2 * d);
  } else {
    const form = ['cycling', 'yoga'].includes(g) ? huegel : grat;
    z.kette(0.1, H * 0.8, H * 0.5, s + 1, 3, form);
    z.kette(0.4, H * 0.98, H * 0.46, s + 2, 2.4, form);
  }
  const h = (hoehen || []).filter((v) => v != null);
  if (h.length > 20 && Math.max(...h) - Math.min(...h) >= 15) {
    const [a, b] = [Math.min(...h), Math.max(...h)];
    z.flaeche((x) => H * 0.97 - ((h[Math.min(h.length - 1, Math.floor((x / W) * h.length))] - a) / (b - a)) * H * 0.3);
  } else if (!['rowing', 'sup'].includes(g)) z.kette(0.95, H * 1.02, H * 0.2, s + 4, 1.8, huegel);
  // Links dunkler, dort steht die Schrift.
  const v = ctx.createLinearGradient(0, 0, W, 0);
  v.addColorStop(0, durchsichtig(p.nah, 0.88));
  // Auf schmalen Fenstern reicht die Schrift ueber die ganze Breite.
  const schmal = W / d < 900;
  v.addColorStop(0.62, durchsichtig(p.nah, 0.7));
  v.addColorStop(1, durchsichtig(p.nah, schmal ? 0.7 : 0));
  ctx.fillStyle = v;
  ctx.fillRect(0, 0, W, H);
}
