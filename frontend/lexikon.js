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
    'Ist Garmin verbunden, gelten die Zonen, die dort eingestellt sind, von Zone 1 bis Zone 5. Ohne Garmin oder mit eigener Angabe zur maximalen Herzfrequenz teilt Sportpult selbst ein: sehr locker bis 72 %, locker bis 82 %, zügig bis 87 %, hart bis 92 %, sehr hart darüber.',
    'Der Puls am Handgelenk ist bei schnellen Wechseln ungenau, ein Brustgurt misst besser.', 'Olympiatoppen'],
  locker: ['Lockeres Training', 'Locker heißt: Du kannst dich dabei in ganzen Sätzen unterhalten.',
    'In Sportpult zählt alles unter 82 % deiner maximalen Herzfrequenz als locker, egal wie deine Zonen eingestellt sind. Bei Ausdauersportlern sind meist 70 bis 90 % der Ausdauerzeit locker. Das macht dich ausdauernder und lässt Kraft für die wenigen harten Einheiten.', null, 'Stöggl und Sperlich 2015'],
  hfmax: ['Maximale Herzfrequenz', 'Der höchste Puls, den dein Herz bei voller Anstrengung erreicht.',
    'Sie ist bei jedem Menschen anders und sagt nichts über deine Form. Faustformeln nach dem Alter passen im Einzelfall oft nicht. Sportpult nimmt den Wert aus Garmin, sonst den dritthöchsten gemessenen aus dem letzten Jahr, damit einzelne Messfehler nicht zählen. Kennst du deinen Wert besser, trag ihn unter „Ich“, „Ziel und Zeit“ ein.', null, null],
  tempo_bei_puls: ['Tempo bei gleichem Puls', 'Sportpult rechnet aus, wie schnell du bei einem festen, lockeren Puls läufst.',
    'Wirst du bei gleichem Puls schneller, ist deine Ausdauer besser geworden. Hitze, Müdigkeit oder ein weicher Boden machen dich vorübergehend langsamer. Deshalb zählt der mittlere Wert mehrerer ruhiger Läufe.', null, 'Rechnung von Sportpult'],
  ebenes_tempo: ['Tempo auf der Ebene', 'Bergauf kostet jeder Meter mehr Energie. Sportpult rechnet dein Tempo so um, als wäre die Strecke flach.',
    'So kannst du einen Lauf am Berg mit einem flachen vergleichen. Bergab gilt es umgekehrt, die Ersparnis ist aber begrenzt. Schwieriger Untergrund ist nicht eingerechnet.', null, 'Minetti 2002'],
  drift: ['Puls steigt bei gleichem Tempo', 'Bei langen Einheiten schlägt das Herz mit der Zeit schneller, auch wenn du nicht schneller läufst.',
    'Der Wert vergleicht, wie weit du je Herzschlag in der ersten und in der zweiten Hälfte gekommen bist. Wärme, wenig Trinken oder ein zu schneller Start verstärken ihn.', null, 'Rechnung von Sportpult'],
  maximalkraft: ['Geschätzte Maximalkraft', 'Das Gewicht, das du vermutlich genau einmal schaffen würdest.',
    'Sportpult schätzt es aus deinem Satz, zum Beispiel aus 8 Wiederholungen mit 50 kg. So lassen sich Sätze mit verschiedenem Gewicht vergleichen. Du musst es nicht ausprobieren. Ab elf Wiederholungen wird die Schätzung ungenau. Solche Sätze zählen nur bei Übungen, die du meistens mit so vielen Wiederholungen machst, und höchstens bis 20.', null, 'LeSuer 1997'],
  belastung: ['Belastung', 'Die Belastung verbindet, wie lange und wie hart du trainiert hast.',
    'Harte Minuten zählen viel mehr als lockere, und je länger eine Einheit dauert, desto weniger kommt pro Minute dazu. Wie hart eine Minute war, misst Sportpult daran, wo dein Puls zwischen Ruhepuls und maximaler Herzfrequenz liegt. Ohne Puls zählt deine Angabe zur Anstrengung, sonst nur die Dauer. Beim Krafttraining steigt der Puls wenig, auch wenn es hart ist. Dort zählt immer deine Angabe, und wenn sie fehlt, dein üblicher Wert.',
    'Der Wert hilft beim Vergleich mit deinen eigenen Wochen. Er sagt keine Verletzung voraus.', 'Rechnung von Sportpult'],
  prognose: ['Prognose', 'Aus deiner besten Laufzeit der letzten 16 Wochen rechnet Sportpult hoch, was auf einer anderen Strecke möglich wäre.',
    'Für einen Marathon ist diese Rechnung bei Freizeitläufern oft zu schnell, im Mittel um etwa zehn Minuten. Sportpult zeigt deshalb eine Spanne. Lange Läufe, Verpflegung und Wetter entscheiden mit.', null, 'Riegel, Vickers 2016'],
  anstrengung: ['Anstrengung von 1 bis 10', 'Deine eigene Einschätzung direkt nach der Einheit: 1 ist kaum spürbar, 5 ist anstrengend, 10 ist alles, was ging.',
    'Dein Gefühl ist ein gutes Maß, auch wenn einmal kein Puls aufgezeichnet wurde. Trag es am besten etwa eine halbe Stunde nach dem Training ein.', null, 'Foster 2017'],
  tagesform: ['Tagesform', 'Eine Zahl von 0 bis 100 dafür, wie erholt du heute wirkst.',
    'Sie vergleicht die letzte Nacht mit deinen eigenen letzten 60 Tagen. Es zählen Herzratenvariabilität (35 %), Schlaf (25 %), Ruhepuls (20 %) und das Training der letzten drei Tage (20 %). Fehlt ein Teil, zählen die anderen mehr. Eine ganz normale Nacht ergibt etwa 75.',
    'Ab 70 passt hartes Training, von 45 bis 69 lieber locker, darunter Erholung. Die Gewichte und Grenzen hat Sportpult selbst festgelegt. Es ist kein medizinischer Wert.', 'Rechnung von Sportpult nach Buchheit 2014 und Watson 2015'],
  trainingszustand: ['Trainingszustand', 'Ein Wort dafür, wohin sich dein Training in den letzten Wochen entwickelt.',
    'Sportpult sieht sich drei Dinge an: wie viel du trainierst, ob du besser wirst und wie gut du dich erholst. „Ermüdet“ steht dort nur, wenn mindestens zwei Zeichen zusammenkommen, zum Beispiel ein höherer Ruhepuls und wenig Schlaf. Jede Sportart wird nur mit dir selbst verglichen. Beim Radfahren gibt es ohne Wattmesser keine Aussage zur Leistung.',
    'Die Tagesform sagt dir, was heute passt, der Trainingszustand beschreibt die letzten Wochen. Die Regeln hat Sportpult selbst festgelegt. Es ist kein medizinischer Wert.', 'Rechnung von Sportpult, angelehnt an Nuuttila 2022 und Saw 2016'],
  hrv: ['Herzratenvariabilität (HRV)', 'Dein Herz schlägt nicht ganz gleichmäßig. Die Herzratenvariabilität misst, wie stark die Abstände zwischen den Schlägen schwanken.',
    'Sie ist bei jedem Menschen anders, vergleiche sie deshalb nur mit dir selbst. Ein Wert unter deinem Normalbereich kann auf Müdigkeit, Stress oder einen Infekt hindeuten. Von Tag zu Tag schwankt sie um 10 bis 20 %, darum ist der Schnitt mehrerer Nächte aussagekräftiger.', null, 'Buchheit 2014'],
  ruhepuls: ['Ruhepuls', 'So oft schlägt dein Herz pro Minute, wenn du ganz ruhig bist.',
    'Ausdauertraining senkt ihn oft über Monate. Liegt er ein paar Tage höher als sonst, kann das an viel Training, wenig Schlaf, Hitze, Alkohol oder einem Infekt liegen.', null, 'Buchheit 2014'],
  schlafphasen: ['Schlafphasen', 'Nachts wechselst du mehrmals zwischen leichtem Schlaf, Tiefschlaf und REM-Schlaf, in dem du viel träumst.',
    'Die Uhr schätzt die Phasen aus Puls und Bewegung. Einzelne Nächte können deutlich danebenliegen. Wichtiger ist, dass du genug schläfst: Für Erwachsene werden mindestens sieben Stunden empfohlen.', null, 'Watson 2015'],
  body_battery: ['Body Battery', 'Garmins eigener Wert von 0 bis 100 für deine Energie im Tagesverlauf.',
    'Schlaf und Ruhe laden ihn auf, Bewegung und Stress leeren ihn. Garmin legt nicht offen, wie er genau berechnet wird. Die Tagesform von Sportpult ist etwas anderes und zeigt dir ihre Bestandteile.', null, 'Garmin'],
  stress: ['Stress', 'Garmin schätzt deinen körperlichen Stress aus den Abständen zwischen den Herzschlägen, von 0 bis 100.',
    'Der Wert unterscheidet nicht zwischen gutem und schlechtem Stress. Auch Kaffee, Hitze oder eine Erkältung lassen ihn steigen.', null, 'Garmin'],
  bereitschaft: ['Trainingsbereitschaft', 'Garmins eigene Einschätzung von 0 bis 100, wie gut du heute trainieren kannst.', 'Nur manche Uhren liefern sie. Sie steht hier zum Vergleich neben der Tagesform.', null, 'Garmin'],
  vo2max: ['VO2max', 'So viel Sauerstoff kann dein Körper bei voller Anstrengung höchstens aufnehmen, in Milliliter pro Kilogramm Körpergewicht und Minute.',
    'Ein höherer Wert steht für mehr Ausdauer. Die Uhr schätzt ihn aus Puls und Tempo. Genau messen lässt er sich nur im Labor.', null, 'Garmin'],
  spo2: ['Sauerstoffsättigung', 'Der Anteil des roten Blutfarbstoffs, der gerade Sauerstoff trägt.', 'Am Handgelenk ist die Messung ungenau, vor allem bei Bewegung oder kalter Haut. Sie ist nicht für medizinische Zwecke gedacht.', null, 'Garmin'],
  koerperwaage: ['Körperwerte der Waage', 'Die Waage schickt einen schwachen Strom durch den Körper und schätzt daraus Fett, Wasser und Muskeln.',
    'Einzelne Werte schwanken stark, zum Beispiel nach dem Trinken oder dem Training. Miss immer zur gleichen Tageszeit und achte auf die Entwicklung über Wochen.', null, 'Garmin'],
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
  ['Puls und Belastung', ['hfmax', 'pulszonen', 'locker', 'belastung', 'anstrengung', 'trainingszustand']],
  ['Kraft', ['maximalkraft']],
  ['Gesundheit', ['tagesform', 'hrv', 'ruhepuls', 'schlafphasen', 'body_battery', 'stress', 'bereitschaft', 'vo2max', 'spo2', 'koerperwaage']],
];

function ladeLexikon() {
  const box = $('#lexikon-liste');
  if (box.children.length) return;
  for (const [gruppe, keys] of LEXIKON_GRUPPEN) {
    box.append(el('h2', { className: 'jahr' }, gruppe),
      el('div', { className: 'raster breit-3' }, ...keys.map((k) => el('div', { className: 'karte' }, ...begriffText(BEGRIFFE[k], 'h3')))));
  }
}
