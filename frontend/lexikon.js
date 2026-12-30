// Fachbegriffe einfach erklaert. Inhalte und Quellen: docs/sportwissen.md.

const BEGRIFFE = {
  drag: ['Drag-Faktor', 'Der Drag-Faktor sagt, wie stark die Luft das Schwungrad zwischen zwei Schlägen bremst. Das Ergometer misst ihn bei jeder Einheit neu.',
    'Er fühlt sich an wie ein schweres oder leichtes Boot. Ein hoher Wert macht das Training nicht automatisch besser, er ermüdet nur die Muskeln schneller. Einen besten Wert gibt es nicht. Nimm am Anfang Hebelstufe 3 bis 5 und bleib dabei, dann sind deine Einheiten vergleichbar.',
    'So liest du ihn ab: Am Monitor „Weitere Optionen“ und dann „Drag-Faktor anzeigen“ wählen und ein paar Schläge rudern.', 'Concept2'],
  damper: ['Hebel am Schwungrad (Damper)', 'Der Hebel an der Seite des Schwungrads regelt von 1 bis 10, wie viel Luft hineinströmt.',
    'Er ist keine Stufe für die Anstrengung. Wie hart du ruderst, bestimmst du mit deinen Beinen. Staub im Gerät ändert den Widerstand bei gleicher Hebelstellung, deshalb ist der Drag-Faktor der genauere Wert.', null, 'Concept2'],
  schlagzahl: ['Schlagzahl', 'So viele Ruderschläge machst du pro Minute.',
    'Concept2 schlägt Einsteigern je nach Einheit 20 bis 28 Schläge vor. Mehr Schläge machen dich nur schneller, wenn jeder Schlag gleich kräftig bleibt.', null, 'Concept2'],
  zug: ['Zug', 'Der Zug ist der Teil des Ruderschlags, in dem du Kraft aufbringst.',
    'Die Reihenfolge ist: zuerst die Beine strecken, dann den Oberkörper leicht zurücklehnen, zuletzt die Arme zum Bauch ziehen.', null, 'British Rowing'],
  freilauf: ['Zurückrollen (Freilauf)', 'Nach dem Zug rollst du ohne Kraft wieder nach vorn.',
    'Die Reihenfolge ist umgekehrt: Arme strecken, Oberkörper nach vorn, dann die Knie beugen. Nimm dir dafür etwa doppelt so viel Zeit wie für den Zug. Hier erholst du dich.', null, 'British Rowing'],
  tempo500: ['Tempo pro 500 Meter', 'Beim Rudern wird das Tempo als Zeit für 500 Meter angegeben.',
    '2:30 heißt: 500 Meter dauern zweieinhalb Minuten. Eine kleinere Zahl ist schneller. Die Wattzahl beschreibt dasselbe: 2:00 pro 500 Meter sind rund 203 Watt.', null, 'Concept2'],
  watt: ['Watt', 'Watt sagt, wie viel Leistung du gerade aufbringst.', 'Beim Ergometer gehört zu jedem Tempo eine feste Wattzahl. Etwas mehr Tempo kostet viel mehr Watt, weil der Widerstand mit dem Tempo stark steigt.', null, 'Concept2'],
  pulszonen: ['Pulszonen', 'Die Zonen teilen deinen Puls in fünf Bereiche von sehr locker bis sehr hart.',
    'Bezug ist deine maximale Herzfrequenz: sehr locker bis 72 %, locker 72 bis 82 %, zügig 82 bis 87 %, hart 87 bis 92 %, sehr hart darüber. Es gibt verschiedene Einteilungen, Sportpult nutzt die des norwegischen Olympiazentrums.',
    'Der Puls am Handgelenk ist bei schnellen Wechseln ungenau, ein Brustgurt misst besser.', 'Olympiatoppen'],
  locker: ['Lockeres Training', 'Locker heißt: Du kannst dich dabei in ganzen Sätzen unterhalten.',
    'In Sportpult zählen die beiden unteren Pulszonen als locker. Bei Ausdauersportlern sind meist 70 bis 90 % der Ausdauerzeit locker. Das macht dich ausdauernder und lässt Kraft für die wenigen harten Einheiten.', null, 'Stöggl und Sperlich 2015'],
  hfmax: ['Maximale Herzfrequenz', 'Der höchste Puls, den dein Herz bei voller Anstrengung erreicht.',
    'Sie ist bei jedem Menschen anders und sagt nichts über deine Form. Faustformeln nach dem Alter passen im Einzelfall oft nicht. Sportpult nimmt den zweithöchsten gemessenen Wert der letzten zwei Jahre. Kennst du deinen Wert, trag ihn unter „Mein Plan“, „Ziel und Rahmen“ ein.', null, null],
  tempo_bei_puls: ['Tempo bei gleichem Puls', 'Sportpult rechnet aus, wie schnell du bei einem festen, lockeren Puls läufst.',
    'Wirst du bei gleichem Puls schneller, ist deine Ausdauer besser geworden. Hitze, Müdigkeit oder ein weicher Boden machen dich vorübergehend langsamer. Deshalb zählt der mittlere Wert mehrerer ruhiger Läufe.', null, 'Rechnung von Sportpult'],
  ebenes_tempo: ['Tempo auf der Ebene', 'Bergauf kostet jeder Meter mehr Energie. Sportpult rechnet dein Tempo so um, als wäre die Strecke flach.',
    'So kannst du einen Lauf am Berg mit einem flachen vergleichen. Bergab gilt es umgekehrt, die Ersparnis ist aber begrenzt. Schwieriger Untergrund ist nicht eingerechnet.', null, 'Minetti 2002'],
  drift: ['Puls steigt bei gleichem Tempo', 'Bei langen Einheiten schlägt das Herz mit der Zeit schneller, auch wenn du nicht schneller läufst.',
    'Der Wert vergleicht, wie weit du je Herzschlag in der ersten und in der zweiten Hälfte gekommen bist. Wärme, wenig Trinken oder ein zu schneller Start verstärken ihn.', null, 'Rechnung von Sportpult'],
  maximalkraft: ['Geschätzte Maximalkraft', 'Das Gewicht, das du vermutlich genau einmal schaffen würdest.',
    'Sportpult schätzt es aus deinem Satz, zum Beispiel aus 8 Wiederholungen mit 50 kg. So lassen sich Sätze mit verschiedenem Gewicht vergleichen. Du musst es nicht ausprobieren. Ab elf Wiederholungen ist die Schätzung zu ungenau und wird weggelassen.', null, 'LeSuer 1997'],
  belastung: ['Belastung', 'Die Belastung verbindet, wie lange und wie hart du trainiert hast.',
    'Jede Minute zählt so viele Punkte wie ihre Pulszone: eine sehr lockere Minute einen Punkt, eine sehr harte fünf. Ohne Puls zählt deine Angabe zur Anstrengung, sonst nur die Dauer.',
    'Der Wert hilft beim Vergleich mit deinen eigenen Wochen. Er sagt keine Verletzung voraus.', 'Edwards 1993'],
  prognose: ['Prognose', 'Aus deiner besten Laufzeit der letzten 16 Wochen rechnet Sportpult hoch, was auf einer anderen Strecke möglich wäre.',
    'Für einen Marathon ist diese Rechnung bei Freizeitläufern oft zu schnell, im Mittel um etwa zehn Minuten. Sportpult zeigt deshalb eine Spanne. Lange Läufe, Verpflegung und Wetter entscheiden mit.', null, 'Riegel, Vickers 2016'],
  anstrengung: ['Anstrengung von 1 bis 10', 'Deine eigene Einschätzung direkt nach der Einheit: 1 ist kaum spürbar, 5 ist anstrengend, 10 ist alles, was ging.',
    'Dein Gefühl ist ein gutes Maß, auch wenn einmal kein Puls aufgezeichnet wurde. Trag es am besten etwa eine halbe Stunde nach dem Training ein.', null, 'Foster 2017'],
};

/// Knopf, der einen Begriff erklaert.
function begriff(key, text) {
  const b = BEGRIFFE[key];
  if (!b) return null;
  const k = el('button', { type: 'button', className: 'begriff', 'aria-haspopup': 'dialog' }, text || b[0]);
  k.onclick = () => {
    $('#begriff-inhalt').replaceChildren(...begriffText(b, 'h2'));
    $('#begriff').showModal();
  };
  return k;
}

function begriffe(keys) {
  const da = (keys || []).map((k) => begriff(k)).filter(Boolean);
  return da.length ? el('p', { className: 'begriffe' }, 'Was heißt das? ', ...da) : null;
}

const begriffText = ([titel, kurz, lang, tipp, quelle], stufe) => [
  el(stufe, stufe === 'h2' ? { id: 'begriff-titel' } : {}, titel), el('p', { className: 'kurz' }, kurz), el('p', {}, lang),
  ...(tipp ? [el('p', {}, tipp)] : []), ...(quelle ? [el('p', { className: 'hinweis' }, 'Quelle: ' + quelle)] : []),
];

const LEXIKON_GRUPPEN = [
  ['Rudern', ['drag', 'damper', 'schlagzahl', 'zug', 'freilauf', 'tempo500', 'watt']],
  ['Laufen', ['ebenes_tempo', 'tempo_bei_puls', 'drift', 'prognose']],
  ['Puls und Belastung', ['hfmax', 'pulszonen', 'locker', 'belastung', 'anstrengung']],
  ['Kraft', ['maximalkraft']],
];

function ladeLexikon() {
  const box = $('#lexikon-liste');
  if (box.children.length) return;
  for (const [gruppe, keys] of LEXIKON_GRUPPEN) {
    box.append(el('h2', { className: 'jahr' }, gruppe),
      el('div', { className: 'raster breit-3' }, ...keys.map((k) => el('div', { className: 'karte' }, ...begriffText(BEGRIFFE[k], 'h3')))));
  }
}
