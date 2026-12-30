// Gezeichnete Motive der teilbaren Bilder: Himmel, Berge, Wasser, Figuren und
// die Schrift darueber. Welche Werte darauf stehen, entscheidet teilen.js.
// Alles sind Pfade auf dem Canvas, es werden keine Bilddateien geladen.

const RAND = 84;
const ZEILE = 58;

const schrift = (px, fett) => `${fett ? 650 : 400} ${px}px "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif`;

const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const mischen = (a, b, t) => {
  const [x, y] = [hex(a), hex(b)];
  return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, '0')).join('');
};
const durchsichtig = (h, a) => `rgba(${hex(h)},${a})`;

/// Zufall mit festem Start: dieselbe Einheit ergibt immer dasselbe Bild.
function zufall(start) {
  let s = (start * 2654435761) >>> 0 || 1;
  return () => {
    s = (s ^ (s << 13)) >>> 0;
    s ^= s >>> 17;
    s = (s ^ (s << 5)) >>> 0;
    return s / 4294967296;
  };
}
/// Glattes Rauschen von 0 bis 1 entlang einer Linie.
function rauschen(start) {
  const r = zufall(start);
  const v = Array.from({ length: 256 }, r);
  return (x) => {
    const i = Math.floor(x);
    const f = x - i;
    const u = f * f * (3 - 2 * f);
    return v[i & 255] * (1 - u) + v[(i + 1) & 255] * u;
  };
}
/// Schroffer Berggrat.
function grat(start, f) {
  const [n, m, k] = [0, 7, 13].map((d) => rauschen(start + d));
  return (x) => 0.68 * (1 - Math.abs(2 * n(x * f) - 1)) + 0.2 * (1 - Math.abs(2 * m(x * f * 2.7) - 1)) + 0.09 * k(x * f * 8) + 0.03 * k(x * f * 21);
}
/// Sanfte Huegel.
function huegel(start, f) {
  const n = rauschen(start);
  return (x) => n(x * f);
}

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

/// Werkzeug zum Malen; alle Motive teilen sich diese Formen.
function pinsel(c, W, H, p) {
  const verlauf = (y0, y1, ...stufen) => {
    const v = c.createLinearGradient(0, y0, 0, y1);
    for (const [o, f] of stufen) v.addColorStop(o, f);
    return v;
  };
  // Farbe nach Entfernung: 0 hinten im Licht, 1 vorn im Dunkeln.
  const ferne = (t) => {
    const s = Math.min(1, t * 1.12 + 0.12);
    return s < 0.55 ? mischen(p.unten, p.mitte, s / 0.55) : mischen(p.mitte, p.nah, (s - 0.55) / 0.45);
  };
  const kasten = (x, y, b, h, r, fuell) => {
    c.fillStyle = fuell;
    c.beginPath();
    c.roundRect(x, y, b, h, r);
    c.fill();
  };
  const kreis = (x, y, r, fuell) => {
    c.fillStyle = fuell;
    c.beginPath();
    c.arc(x, y, r, 0, 7);
    c.fill();
  };
  const schein = (x, y, innen, aussen, staerke) => {
    const v = c.createRadialGradient(x, y, innen, x, y, aussen);
    v.addColorStop(0, durchsichtig(p.sonne, staerke));
    v.addColorStop(1, durchsichtig(p.sonne, 0));
    kreis(x, y, aussen, v);
  };
  const sonne = (x, y, r) => {
    schein(x, y, r * 0.6, r * 3.4, 0.5);
    kreis(x, y, r, p.sonne);
  };
  const flaeche = (hoehe, fuell = p.nah) => {
    c.beginPath();
    c.moveTo(0, H);
    for (let x = 0; x <= W; x += 3) c.lineTo(x, hoehe(x));
    c.lineTo(W, H);
    c.fillStyle = fuell;
    c.fill();
  };
  const kette = (t, y, amp, start, f, form = grat) => {
    const n = form(start, f / W);
    const hoehe = (x) => y - amp * n(x + 500);
    const oben = y - amp;
    flaeche(hoehe, verlauf(oben, oben + (H - oben) * 0.55, [0, ferne(t)], [1, mischen(ferne(t), p.unten, 0.22 * (1 - t))]));
    return hoehe;
  };
  const tanne = (x, y, h, fuell = p.nah) => {
    const ast = (i) => [h * 0.07 * i, y - h + h * 0.18 * i];
    c.fillStyle = fuell;
    c.beginPath();
    c.moveTo(x, y - h);
    for (let i = 1; i <= 5; i++) {
      const [b, yy] = ast(i);
      c.lineTo(x + b, yy);
      c.lineTo(x + b * 0.55, yy - h * 0.015);
    }
    c.lineTo(x + h * 0.03, y + 6);
    c.lineTo(x - h * 0.03, y + 6);
    for (let i = 5; i; i--) {
      const [b, yy] = ast(i);
      c.lineTo(x - b * 0.55, yy - h * 0.015);
      c.lineTo(x - b, yy);
    }
    c.fill();
  };
  const wald = (hoehe, start, n, h, t) => {
    const z = zufall(start);
    for (let i = 0; i < n; i++) {
      const x = z() * W;
      tanne(x, hoehe(x) + 8, h * (0.6 + 0.7 * z()), ferne(t));
    }
  };
  const wasser = (y) => {
    c.fillStyle = verlauf(y, H, [0, mischen(p.unten, p.mitte, 0.25)], [0.35, mischen(p.mitte, p.oben, 0.3)], [1, p.nah]);
    c.fillRect(0, y, W, H - y);
  };
  // Spiegelung der Sonne; endet bei `bis`, damit sie keine Schrift kreuzt.
  const glanz = (x, y, r, bis) => {
    const z = zufall(5);
    for (let i = 0; i < 15; i++) {
      const yy = y + 14 + i * i * 2.1 + i * 9;
      const b = r * (1.5 - 0.07 * i) * (0.6 + 0.6 * z());
      const versatz = (z() - 0.5) * 40;
      if (yy < bis) kasten(x - b + versatz, yy, 2 * b, 5 + i * 0.5, 5, durchsichtig(p.sonne, 0.75 - 0.045 * i));
    }
  };
  const strich = (breite, ...punkte) => {
    c.lineWidth = breite;
    c.beginPath();
    punkte.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
    c.stroke();
  };
  const vieleck = (punkte, fuell) => {
    c.fillStyle = fuell;
    c.beginPath();
    punkte.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
    c.fill();
  };
  /// Schattenriss: Nullpunkt an den Fuessen, eine Person ist rund 100 hoch.
  const figur = (x, y, s, malen, drehung = 0) => {
    c.save();
    c.translate(x, y);
    c.rotate(drehung);
    c.scale(s, s);
    c.strokeStyle = c.fillStyle = p.nah;
    malen();
    c.restore();
  };
  const kopf = (x, y, r = 8) => kreis(x, y, r, p.nah);
  return { verlauf, ferne, kasten, kreis, schein, sonne, flaeche, kette, tanne, wald, wasser, glanz, strich, vieleck, figur, kopf };
}

// Je Motiv eine Funktion. `hor` ist der Horizont, `bis` die Oberkante der
// Schrift am unteren Rand, `z` der Pinsel, `d` die Daten des Bildes.
const SZENEN = {
  berge({ W, hor, z, d, s }) {
    z.sonne(W * 0.72, hor - 190, 88);
    z.kette(0.08, hor + 40, 300, s + 1, 3.1);
    z.kette(0.3, hor + 120, 270, s + 2, 2.6);
    z.wald(z.kette(0.47, hor + 230, 190, s + 5, 2.2), s, 46, 58, 0.58);
    const vorn = (x) => hor + 330 - 150 * Math.exp(-(((x - W * 0.3) / (W * 0.33)) ** 2)) - 10 * Math.sin(x / 70);
    z.flaeche(vorn);
    for (const [x, h] of [[0.62, 150], [0.69, 205], [0.76, 165], [0.84, 250], [0.92, 190], [0.99, 270], [0.02, 190]]) z.tanne(W * x, vorn(W * x) + 34, h);
    if (!d.figur) return;
    z.figur(W * 0.31, vorn(W * 0.31) + 4, 1.75, () => {
      z.kopf(11, -92);
      z.strich(15, [6, -74], [0, -48]);
      z.strich(8, [0, -46], [17, -34], [12, -12], [20, -10]);
      z.strich(8, [-1, -46], [-8, -24], [-27, -20], [-30, -13]);
      z.strich(6, [6, -75], [-9, -64], [-15, -50]);
      z.strich(6, [7, -75], [17, -60], [29, -67]);
    });
  },

  rad({ c, W, hor, z, s }) {
    z.sonne(W * 0.3, hor - 150, 96);
    z.kette(0.15, hor + 20, 170, s + 1, 2.4);
    z.kette(0.34, hor + 110, 170, s + 2, 2, huegel);
    z.wald(z.kette(0.55, hor + 200, 170, s + 4, 1.7, huegel), s, 14, 60, 0.62);
    const vorn = (x) => hor + 300 - 170 * (Math.max(x, 0) / W) ** 1.5 + 14 * Math.sin(x / 160);
    z.flaeche(vorn);
    for (const [x, h] of [[60, 150], [125, 110], [W - 60, 170]]) z.tanne(x, vorn(x) + 10, h);
    const x = W * 0.55;
    z.figur(x, vorn(x) - 1, 1.9, () => {
      c.lineWidth = 4;
      for (const r of [-34, 34]) {
        c.beginPath();
        c.arc(r, -24, 23, 0, 7);
        c.stroke();
      }
      z.strich(4, [-34, -24], [-14, -56], [22, -56], [-4, -24], [-34, -24]);
      z.strich(4, [-4, -24], [-15, -62]);
      z.strich(4, [34, -24], [21, -66], [31, -68]);
      z.strich(6, [-22, -64], [-8, -64]);
      z.kopf(23, -106);
      z.strich(14, [-10, -72], [12, -92]);
      z.strich(6, [13, -92], [17, -74], [30, -70]);
      z.strich(8, [-11, -70], [8, -52], [-2, -26], [5, -24]);
    }, Math.atan((vorn(x + 40) - vorn(x - 40)) / 80));
  },

  see({ c, W, hor, z, s, p, bis }, breite) {
    z.sonne(W * 0.5, hor - 70, 120);
    z.kette(0.22, hor + 30, 190, s + 1, 2.6);
    z.wald(z.kette(0.5, hor + 20, 95, s + 3, 3), s, 40, 34, 0.55);
    z.wasser(hor);
    z.glanz(W * 0.5, hor, 130, bis);
    const y = hor + 190;
    c.fillStyle = durchsichtig(p.nah, 0.35);
    c.beginPath();
    c.ellipse(W * 0.5, y + 26, breite, 16, 0, 0, 7);
    c.fill();
    return y;
  },

  boot(a) {
    const { c, W, z } = a;
    z.figur(W * 0.5, SZENEN.see(a, 400), 2, () => {
      c.beginPath();
      c.moveTo(-205, -8);
      c.quadraticCurveTo(0, 10, 205, -8);
      c.quadraticCurveTo(0, 26, -205, -8);
      c.fill();
      z.kopf(-22, -70, 9);
      z.strich(16, [-21, -53], [-8, -14]);
      z.strich(7, [-19, -52], [8, -36], [26, -32]);
      z.strich(9, [-6, -10], [20, -26], [42, -4]);
      z.strich(4, [22, -34], [46, -14], [100, 12]);
      z.strich(9, [88, 7], [106, 14]);
    });
  },

  sup(a) {
    const { c, W, z } = a;
    z.figur(W * 0.5, SZENEN.see(a, 190), 2.1, () => {
      c.beginPath();
      c.ellipse(0, 6, 88, 6, 0, 0, 7);
      c.fill();
      z.kopf(3, -103, 9);
      z.strich(16, [1, -83], [-2, -54]);
      z.strich(9, [-3, -50], [-9, -26], [-10, 2]);
      z.strich(9, [0, -50], [10, -26], [9, 2]);
      z.strich(6, [3, -85], [22, -76], [32, -86]);
      z.strich(6, [2, -84], [14, -64], [37, -52]);
      z.strich(4, [31, -90], [48, 16]);
    });
  },

  /// Der Boden liegt so hoch, dass die Uebungen darunter Platz haben; die
  /// Hantel fuellt, was bis zu den Zahlen frei bleibt.
  kraft({ c, W, H, z, s, p, boden, zahlenBis }) {
    const k = Math.min(1, (boden - zahlenBis - 30) / 356);
    const mitte = boden - 178 * k;
    z.sonne(W / 2, Math.max(boden - 260 * k, zahlenBis + 20 + 250 * k), 250 * k);
    z.kette(0.3, boden - 60 * k, 210 * k, s + 1, 2.6);
    c.fillStyle = p.nah;
    c.fillRect(0, boden, W, H - boden);
    c.fillStyle = durchsichtig(p.unten, 0.35);
    c.fillRect(0, boden, W, 3);
    const stange = 480 + 60 * k;
    z.kasten(W / 2 - stange, mitte - 9 * k, 2 * stange, 18 * k, 9 * k, p.nah);
    for (const seite of [1, -1]) {
      const scheibe = (a, b, h, r, fuell = p.nah) => z.kasten(W / 2 + k * (seite > 0 ? a : -a - b), mitte - (k * h) / 2, k * b, k * h, k * r, fuell);
      scheibe(262, 18, 60, 6);
      scheibe(284, 52, 356, 16);
      scheibe(342, 46, 356, 16);
      scheibe(394, 34, 250, 12);
      scheibe(434, 22, 60, 6);
      for (const [a, h] of [[290, 320], [348, 320], [399, 216]]) scheibe(a, 5, h, 3, durchsichtig(p.unten, 0.35));
    }
  },

  yoga({ c, W, H, hor, z, s, p, bis }) {
    z.sonne(W * 0.5, hor - 20, 235);
    z.kette(0.2, hor + 40, 110, s + 1, 2, huegel);
    z.wasser(hor + 20);
    z.glanz(W * 0.5, hor + 20, 200, bis);
    const y = hor + 230;
    c.fillStyle = p.nah;
    c.beginPath();
    c.moveTo(0, y + 70);
    c.quadraticCurveTo(W * 0.5, y - 60, W, y + 70);
    c.lineTo(W, H);
    c.lineTo(0, H);
    c.fill();
    z.figur(W * 0.5, y + 4, 3.2, () => {
      z.kopf(0, -88, 10);
      z.strich(5, [0, -80], [0, -70]);
      for (const m of [1, -1]) {
        z.strich(20, [-5 * m, -60], [-4 * m, -26]);
        z.strich(7, [-12 * m, -64], [-26 * m, -40], [-40 * m, -16]);
        z.strich(13, [-8 * m, -14], [-42 * m, -9], [10 * m, -4]);
      }
    });
  },

  /// Sieben Berge, je hoeher, desto laenger das Training an dem Tag.
  woche({ c, W, hor, z, d, s, p, story }) {
    const B = W / 7;
    const max = Math.max(...d.tage);
    const frei = d.tage.slice(1, 6);
    z.sonne((W * (frei.indexOf(Math.min(...frei)) + 1.5)) / 7, hor - 200, 80);
    z.kette(0.14, hor + 60, 220, s + 1, 2.8);
    z.kette(0.3, hor + 150, 170, s + 2, 2.4);
    const basis = hor + 262;
    const n = rauschen(s);
    const hell = mischen(p.unten, p.mitte, 0.35);
    const dunkel = mischen(p.mitte, p.nah, 0.62);
    d.tage.map((t, i) => [t / max, i]).filter(([t]) => t).sort((a, b) => b[0] - a[0]).forEach(([t, i]) => {
      const h = 110 + (story ? 440 : 350) * t;
      const b = B * (0.75 + 0.55 * t);
      const k = B * (i + 0.5) + (n(i * 3.3) - 0.5) * 24;
      const links = [], rechts = [], kante = [];
      for (let j = 0; j <= 14; j++) {
        const f = j / 14;
        const y = basis - h * (1 - f);
        const innen = j && j < 14;
        const w = innen ? (n(i * 20 + j * 1.7) - 0.5) * 60 * f : 0;
        links.push([k - b * f + w, y]);
        rechts.push([k + b * f + w, y]);
        kante.unshift([k + (innen ? (n(i * 31 + j * 1.3) - 0.5) * j * 12 : 0) - j * 2, y]);
      }
      z.vieleck([...links, ...kante], z.verlauf(basis - h, basis, [0, mischen(dunkel, p.nah, 0.1)], [1, mischen(dunkel, p.nah, 0.75)]));
      z.vieleck([...rechts, ...kante], z.verlauf(basis - h, basis, [0, hell], [1, mischen(hell, p.nah, 0.8)]));
      const sh = h * 0.2;
      const r = b * 0.235;
      z.vieleck([[0, 0], [0.98, 1], [0.55, 0.72], [0.2, 1.12], [-0.25, 0.75], [-0.6, 1.05], [-0.98, 1]].map(([x, y]) => [k + r * x, basis - h + sh * y]), p.sonne);
    });
    const vorn = (x) => basis - 14 - 16 * n(x / 170);
    z.flaeche(vorn);
    const r = zufall(s);
    for (let i = 0; i < 34; i++) {
      const x = r() * W;
      z.tanne(x, vorn(x) + 8, 30 + r() * 50);
    }
    c.font = schrift(34, true);
    c.textAlign = 'center';
    d.tage.forEach((t, i) => {
      c.fillStyle = t ? p.tinte : durchsichtig(p.tinte, 0.45);
      c.fillText(['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So'][i], B * (i + 0.5), basis + 70);
    });
  },

  /// Nachthimmel als Kalender: ein Mond je Trainingstag, der groesste in Gold.
  monat({ W, H, hor, z, d, s, p, story }) {
    const breit = 130;
    const hoch = story ? 112 : 90;
    const max = Math.max(...d.tage);
    const r = zufall(s);
    for (let i = 0; i < 90; i++) {
      const fuell = durchsichtig(p.tinte, 0.1 + 0.3 * r());
      z.kreis(r() * W, r() * hor, 1 + 1.6 * r(), fuell);
    }
    d.tage.forEach((t, i) => {
      const k = i + d.erster;
      const x = W / 2 + ((k % 7) - 3) * breit;
      const y = (story ? 800 : 590) + Math.floor(k / 7) * hoch;
      if (!t) return z.kreis(x, y, 5, durchsichtig(p.tinte, 0.35));
      const g = 15 + 27 * Math.sqrt(t / max);
      z.schein(x, y, g * 0.7, g * 2, 0.45);
      z.kreis(x, y, g, t === max ? p.akzent : p.sonne);
    });
    const y = H - (story ? 500 : 230);
    z.kette(0.45, y + 20, 150, s + 1, 2.8);
    z.wald(z.kette(0.7, y + 80, 110, s + 2, 2.3), s, 40, 50, 0.75);
    z.flaeche((x) => y + 20 - 24 * Math.sin(x / 300));
  },

  /// Zwoelf Hoehenzuege, Januar hinten, Dezember vorn.
  jahr({ c, W, H, hor, z, d, s, p, story }) {
    z.sonne(W * 0.7, hor - (story ? 185 : 150), 100);
    const oben = hor - (story ? 110 : 100);
    const schritt = (H - oben - (story ? 490 : 220)) / 12;
    const amp = story ? 230 : 185;
    const max = Math.max(...d.monate.flat());
    d.monate.forEach((m, i) => {
      const y = oben + i * schritt + 60;
      const n = rauschen(s + i);
      const hoehe = (x) => {
        const f = (x / W) * (m.length - 1);
        const j = Math.floor(f);
        const u = f - j;
        const w = u * u * (3 - 2 * u);
        return y - (amp * (m[j] * (1 - w) + (m[j + 1] || 0) * w)) / max - 10 * n(x / 40) - 5 * n(x / 13 + 9);
      };
      const t = (i + 1) / 12;
      const f = t < 0.5 ? mischen(p.unten, p.mitte, t * 1.8) : mischen(p.mitte, p.nah, (t - 0.5) * 2);
      z.flaeche(hoehe, z.verlauf(y - 190, y + 120, [0, f], [1, mischen(f, p.nah, 0.35)]));
      c.strokeStyle = durchsichtig(p.sonne, 0.28);
      const linie = [];
      for (let x = 0; x <= W; x += 3) linie.push([x, hoehe(x)]);
      z.strich(2, ...linie);
    });
  },
};

/// Zeichnet das ganze Bild. `d`: szene, start, foto, logo und die Inhalte
/// titel, werte [[Zahl, Einheit]] (die erste gross), uebungen [[Name, Text, Bestleistung?]],
/// pb [Text], sport [{name, text, dauer_s, farbe}], fuss.
function zeichneBild(canvas, W, H, p, d) {
  canvas.width = W;
  canvas.height = H;
  const c = canvas.getContext('2d');
  c.lineCap = c.lineJoin = 'round';
  const z = pinsel(c, W, H, p);
  const M = RAND;
  const innen = W - 2 * M;
  // In Storys liegt oben und unten die Bedienung der App ueber dem Bild.
  const story = H > 1500;
  const oben = story ? 290 : 110;
  const u = H - (story ? 330 : 56);
  const text = (t, x, y, px, { fett = false, fuell = p.tinte, rechts = false } = {}) => {
    c.font = schrift(px, fett);
    c.fillStyle = fuell;
    c.textAlign = rechts ? 'right' : 'left';
    c.fillText(t, x, y);
    return c.measureText(t).width;
  };
  const misst = (t, px, fett) => {
    c.font = schrift(px, fett);
    return c.measureText(t).width;
  };

  // Aufteilung zuerst, weil sich das Motiv danach richtet.
  const [haupt, ...werte] = d.werte;
  const zahlUnten = oben + 50 + (story ? 230 : 210) * 0.86;
  const werteY = zahlUnten + (story ? 120 : 112);
  const zahlenBis = werte.length ? werteY + 50 : zahlUnten + 20;
  // Bestleistungen nebeneinander, wenn sie passen, sonst uebereinander.
  const pb = [];
  for (const t of d.pb || []) {
    const [zeile] = (misst('', 36, true), umbruch(c, 'Bestleistung ' + t, innen - 52, 1));
    const b = misst(zeile, 36, true) + 52;
    const vor = pb.at(-1);
    const passt = vor && vor.x + vor.b + 16 + b <= W - M;
    pb.push({ zeile, b, x: passt ? vor.x + vor.b + 16 : M, reihe: vor ? vor.reihe + (passt ? 0 : 1) : 0 });
  }
  const pbReihen = pb.length ? pb.at(-1).reihe + 1 : 0;
  const bis = u - (d.fuss || d.logo ? 56 : 0) - (pbReihen ? pbReihen * 74 + 14 : 0) - (d.sport?.length ? 90 : 0);
  const hor = H * (story ? (d.sport ? 0.57 : 0.6) : d.sport ? 0.6 : 0.62);
  let zeilen = d.uebungen || [];
  const platz = Math.max(3, Math.floor((bis - 28 - (d.foto ? zahlenBis + 60 : story ? 1000 : 740)) / ZEILE));
  // Bestleistungen duerfen beim Kuerzen nicht verschwinden.
  if (zeilen.length > platz) zeilen = [...[...zeilen].sort((a, b) => !!b[2] - !!a[2]).slice(0, platz - 1), [`+ ${zeilen.length - platz + 1} weitere Übungen`, '']];
  const listeOben = bis - zeilen.length * ZEILE;

  if (d.foto) {
    const s = Math.max(W / d.foto.width, H / d.foto.height);
    c.drawImage(d.foto, (W - d.foto.width * s) / 2, (H - d.foto.height * s) / 2, d.foto.width * s, d.foto.height * s);
    const ab = Math.min(listeOben - 200, H * 0.7);
    c.fillStyle = z.verlauf(0, zahlenBis + 220, [0, durchsichtig(p.nah, 0.8)], [0.6, durchsichtig(p.nah, 0.55)], [1, durchsichtig(p.nah, 0)]);
    c.fillRect(0, 0, W, H);
    c.fillStyle = z.verlauf(ab, H, [0, durchsichtig(p.nah, 0)], [0.4, durchsichtig(p.nah, 0.6)], [1, durchsichtig(p.nah, 0.9)]);
    c.fillRect(0, ab, W, H - ab);
  } else {
    c.fillStyle = d.szene === 'monat'
      ? z.verlauf(0, H, [0, mischen(p.oben, p.nah, 0.45)], [0.5, p.oben], [0.78, p.mitte], [0.95, p.unten])
      : z.verlauf(0, hor + 80, [0, p.oben], [0.58, p.mitte], [1, p.unten]);
    c.fillRect(0, 0, W, H);
    const boden = zeilen.length ? Math.min(hor + 250, listeOben - 28) : Math.min(hor + 250, bis - 20);
    SZENEN[d.szene]({ c, W, H, hor, z, d, p, story, bis, boden, zahlenBis, s: d.start });
  }

  // Lange Ueberschriften stehen kleiner auf zwei Zeilen.
  if (d.titel) {
    if (misst(d.titel, 52, true) <= innen) text(d.titel, M, oben + 20, 52, { fett: true });
    else umbruch(c, d.titel, innen * (52 / 42), 2).forEach((t, i) => text(t, M, oben - 24 + i * 50, 42, { fett: true }));
  }
  if (haupt) {
    let px = story ? 230 : 210;
    const einheit = misst(haupt[1], px * 0.34, true) + 20;
    px = Math.min(px, (px * innen) / (misst(haupt[0], px, true) + einheit));
    const b = text(haupt[0], M - 8, zahlUnten, px, { fett: true });
    text(haupt[1], M + b + 12, zahlUnten, px * 0.34, { fett: true });
  }
  if (werte.length) {
    // Bis zu drei Werte in gleichen Spalten, mehr dicht nebeneinander.
    const breiten = werte.map(([w, e]) => Math.max(misst(w, 58, true), misst(e, 31)));
    const summe = breiten.reduce((a, b) => a + b, 0);
    const eng = werte.length > 3 || Math.max(...breiten) > innen / werte.length - 16;
    const k = eng ? Math.min(1, (innen - 30 * (werte.length - 1)) / summe) : 1;
    const luecke = (innen - summe * k) / Math.max(1, werte.length - 1);
    let x = M;
    werte.forEach(([w, e], i) => {
      text(w, x, werteY, 58 * k, { fett: true });
      text(e, x, werteY + 42, 31 * k, { fuell: durchsichtig(p.tinte, 0.85) });
      x += eng ? breiten[i] * k + luecke : innen / werte.length;
    });
  }

  zeilen.forEach(([name, menge, best], i) => {
    const y = listeOben + i * ZEILE + 40;
    if (i) {
      c.fillStyle = durchsichtig(p.tinte, 0.14);
      c.fillRect(M, listeOben + i * ZEILE - 1, innen, 2);
    }
    const b = menge ? text(menge, W - M, y, 38, { fett: true, rechts: true }) + 30 : 0;
    const marke = best ? misst('Bestleistung', 26, true) + 28 : 0;
    misst('', 38);
    const n = text(umbruch(c, name, innen - b - (marke && marke + 20), 1)[0], M, y, 38, { fuell: menge ? p.tinte : durchsichtig(p.tinte, 0.7) });
    if (best) {
      z.kasten(M + n + 20, y - 32, marke, 42, 21, p.akzent);
      text('Bestleistung', M + n + 34, y - 2, 26, { fett: true, fuell: p.nah });
    }
  });

  for (const { zeile, b, x, reihe } of pb) {
    const y = bis + (d.sport?.length ? 90 : 0) + 14 + reihe * 74;
    z.kasten(x, y, b, 62, 31, p.akzent);
    text(zeile, x + 26, y + 44, 36, { fett: true, fuell: p.nah });
  }

  if (d.sport?.length) {
    const zeichen = (r) => misst(r.name + ' ', 29, true) + misst(r.text, 29) + 28;
    // Was nicht in die Zeile passt, wird zusammengefasst.
    let liste = d.sport;
    for (let n = d.sport.length - 1; n && liste.reduce((a, r) => a + zeichen(r) + 24, -24) > innen; n--) {
      liste = [...d.sport.slice(0, n), d.restSport(d.sport.slice(n))];
    }
    const y = u - (story ? 132 : 126);
    const summe = liste.reduce((a, r) => a + r.dauer_s, 0);
    c.save();
    c.beginPath();
    c.roundRect(M, y, innen, 20, 10);
    c.clip();
    let x = M;
    for (const r of liste) {
      const b = ((innen + 6) * r.dauer_s) / summe;
      c.fillStyle = r.farbe;
      c.fillRect(x, y, Math.max(b - 6, 2), 20);
      x += b;
    }
    c.restore();
    const breiten = liste.map(zeichen);
    const luecke = Math.min(56, (innen - breiten.reduce((a, b) => a + b, 0)) / Math.max(1, liste.length - 1));
    x = M;
    liste.forEach((r, i) => {
      z.kreis(x + 9, y + 54, 9, r.farbe);
      const b = text(r.name + ' ', x + 28, y + 64, 29, { fett: true });
      text(r.text, x + 28 + b, y + 64, 29, { fuell: durchsichtig(p.tinte, 0.75) });
      x += breiten[i] + luecke;
    });
  }

  let rechts = 0;
  if (d.logo) {
    const h = 48;
    const b = (h * d.logo.width) / d.logo.height;
    // Schriftlinie des Logos und der Fusszeile auf gleicher Hoehe.
    c.drawImage(d.logo, W - M - b, u - h * 0.78, b, h);
    rechts = b + 30;
  }
  if (d.fuss) {
    const px = Math.max(28, Math.min(36, (36 * (innen - rechts)) / misst(d.fuss, 36, true)));
    misst('', px, true);
    text(umbruch(c, d.fuss, innen - rechts + 1, 1)[0], M, u, px, { fett: true, fuell: p.akzent });
  }
}
