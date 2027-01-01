// Uebersicht: was heute dran ist, was als Naechstes kommt, wo du stehst.

async function ladeUebersicht() {
  const jetzt = new Date(), heute = tagText(jetzt), montag = montagVon(jetzt);
  const [ziele, letzte, profil, plan, termine] = await Promise.all([
    invoke('goals_list'), invoke('activities_list', { filter: { limit: 1 } }).then((r) => r.items), invoke('profile_get'), invoke('plan_state'),
    invoke('calendar_range', { from: tagText(montag), to: tagText(plusTage(jetzt, 28)) }),
  ]);
  planStand = { ...plan, ziele: aktiveZiele(ziele), profil };
  const hatPlan = !!plan.plan, geplant = termine.planned.filter((p) => p.status !== 'skipped');
  zeigeSchritte(ziele, hatPlan, letzte.length > 0);
  zeigeOffenenSchritt();
  zeigeCountdown(ziele);
  const abschnitt = laufenderAbschnitt(plan.abschnitte);
  if (abschnitt?.bis >= heute) $('#countdown').append(el('p', {}, abschnitt.von > heute ? 'Als Nächstes: ' : 'Jetzt: ', el('b', {}, abschnitt.name)));
  zeigeDieseWoche(termine, geplant, profil, tagText(plusTage(montag, 6)));
  const offen = geplant.filter((p) => p.status === 'planned');
  // Bei freier Wahl gibt es kein "heute dran", sondern was diese Woche noch offen ist.
  if (profil.freie_tage) zeigeHeute([], offen, termine, hatPlan, true);
  else zeigeHeute(geplant.filter((p) => p.datum === heute), offen.filter((p) => p.datum > heute), termine, hatPlan, false);
  $('#uebersicht-raster').hidden = !letzte.length && !ziele.length && !hatPlan && !ohneUhrAktiv();
  // Die Seite steht, die Rechnungen kommen nach.
  const [a, stand] = await Promise.all([letzte.length ? invoke('activity_detail', { id: letzte[0].id }) : null, letzte.length ? invoke('analysis_overview') : null]);
  zeigeTendenz(stand);
  await ladeTagesform($('#tagesform'));
  await zeigeNachfragen($('#nachfragen'));
  await zeigeSicherungFehlt($('#sicherung-fehlt'));
  await zeigeSchwachFrage($('#schwach-frage'));
  await zeigeWochenUebung($('#wochen-uebung'));
  zeigeLetzte(a);
  tue(null, () => zeigeWetterHeute($('#wetter-heute'), offen));
  const achtung = stand?.aussagen.filter((x) => x.ton === 'achtung') || [];
  $('#achtung').hidden = !achtung.length;
  $('#achtung').replaceChildren(klappKopf('Darauf solltest du achten', achtung.map((x) => x.thema).join(', ')), ...achtung.map(aussageKarte));
}

function zeigeOffenenSchritt() {
  const box = $('#offener-schritt'), o = offenerSchritt();
  box.hidden = !o || merker.lesen('schritt-ausgeblendet') === o.kennung;
  if (box.hidden) return;
  const weg = el('button', { type: 'button', className: 'leise' }, 'Ausblenden');
  weg.onclick = () => {
    merker.merken('schritt-ausgeblendet', o.kennung);
    box.hidden = true;
    melde('Ausgeblendet. Unter „Plan“ findest du den Schritt weiterhin.');
  };
  box.replaceChildren(el('p', {}, symbol('neutral'), el('span', {}, el('b', {}, o.text), ` ${o.tun}`)),
    el('div', { className: 'zeile links' }, el('a', { href: '#plan', className: 'knopf' }, o.knopf), weg));
}

function zeigeHeute(heute, kommend, termine, hatPlan, frei) {
  const sonntag = tagText(plusTage(montagVon(new Date()), 6));
  const box = $('#heute');
  const ist = (x) => termine.done.find((d) => d.id === x.activity_id);
  const oeffnen = (x) => zeigeEinheit(x, ist(x));
  const titel = el('h2', {}, `Heute, ${tagLang(tagText(new Date()))}`);
  if (heute.length) {
    box.replaceChildren(titel, ...heute.map((x) => {
      const e = x.einheit || {}, fertig = x.status === 'done';
      const auf = el('button', { type: 'button', className: fertig ? 'leise' : '', 'aria-label': `${x.titel} ansehen` }, fertig ? 'Plan und Ergebnis ansehen' : 'So läuft die Einheit ab');
      auf.onclick = () => oeffnen(x);
      const haken = !fertig && ohneUhrAktiv() ? el('button', { type: 'button', 'aria-label': `${x.titel} ist erledigt` }, 'Erledigt') : null;
      if (haken) { haken.onclick = () => hakeAb(x); auf.className = 'leise'; }
      return el('div', { className: 'heute-einheit' }, el('div', { className: 'kopf' }, sportzeichen(x.sport), el('div', {}, el('h3', {}, x.titel), el('p', { className: 'hinweis' }, umfang(x), umfang(x) && e.intensitaet ? ' · ' : '', stufe(e.intensitaet)))),
        fertig ? el('p', { className: 'bestaetigt' }, symbol('haken'), 'Geschafft', ist(x) && ist(x).datum !== x.datum ? ` am ${tagName(ist(x).datum)}` : '') : null, x.kurz || e.zweck ? el('p', {}, x.kurz || e.zweck) : null, e.aufbau?.length ? aufbauBild(e.aufbau) : null, el('div', { className: 'zeile links' }, haken, auf));
    }));
  } else {
    const n = kommend[0];
    box.replaceChildren(titel, el('p', {}, !hatPlan && !n ? 'Für heute ist nichts geplant. Mit einem Plan steht hier jeden Tag, was dran ist.' : frei && n ? (n.datum <= sonntag ? 'Such dir eine Einheit aus dieser Woche aus, oder mach, worauf du Lust hast. Beides zählt.' : 'Diese Woche ist alles geschafft. Erhol dich gut.') : n ? 'Heute ist kein Training geplant. Erhol dich gut.' : 'Heute steht nichts im Kalender.'),
      ...(hatPlan || n ? [] : [el('a', { href: '#plan' }, 'Plan erstellen')]));
  }
  // Mit Uhr kommt das Training von selbst, ohne sie traegt man es hier ein.
  box.append(el('p', { className: 'eintragen-zeile zeile links' }, jetztKnopf(heute.length || !$('#offener-schritt').hidden || !$('#start-schritte').hidden ? 'leise' : ''), ohneUhrAktiv() ? eintragenKnopf('leise') : null));
  const naechste = kommend.slice(0, frei ? Math.max(3, Math.min(5, kommend.filter((x) => x.datum <= sonntag).length)) : 3);
  $('#naechste').hidden = !naechste.length && !hatPlan;
  const zeile = (x) => {
    const b = el('button', { type: 'button' }, sportzeichen(x.sport), el('span', { className: 'tag' }, el('b', {}, frei ? (x.datum <= sonntag ? 'Diese Woche' : 'Später') : wannKurz(x.datum)), frei ? null : el('small', {}, tagMonat(alsTag(x.datum)))),
      el('span', {}, el('b', {}, x.titel), el('small', {}, x.kurz || x.einheit?.zweck || SPORTNAME[x.sport] || 'Andere')), el('span', { className: 'menge' }, umfang(x), stufe(x.einheit?.intensitaet)));
    b.onclick = () => oeffnen(x);
    return el('li', {}, b);
  };
  $('#naechste-liste').replaceChildren(naechste.length ? el('ul', { className: 'termine knoepfe' }, ...naechste.map(zeile)) : el('p', { className: 'hinweis' }, 'In den nächsten vier Wochen steht nichts im Kalender.'),
    el('p', {}, el('a', { href: '#plan' }, 'Zu meinem Plan')));
}

const wannKurz = (k) => (k === tagText(plusTage(new Date(), 1)) ? 'Morgen' : tagName(k));

/// Bild und Kurzfazit in einer Karte, alles Weitere auf der Aktivitaetsseite.
function zeigeLetzte(a) {
  $('#letzte').replaceChildren();
  if (!a) return;
  const b = a.bewertung;
  const fazit = [[b.gut[0], 'haken', 'ok', 'Gut: '], [b.besser[0], 'hoch', 'warnung', 'Das geht besser: ']].filter(([p]) => p);
  if (!fazit.length && b.hinweise[0]) fazit.push([b.hinweise[0], 'neutral', '', '']);
  $('#letzte').append(el('article', { className: 'letztekarte' }, kopfbild(a, a.id, [
    el('p', { className: 'art' }, sportzeichen(a.sport_type), `Letzte Einheit: ${a.art}`),
    el('h2', { className: 'titel' }, el('a', { href: '#aktivitaet/' + a.id }, hatName(a) ? a.name : a.art)),
    el('p', { className: 'wann' }, wannText(a)), messwerte(hauptwerte(a).slice(0, 4))]),
  el('div', { className: 'fazit' }, ...(fazit.length ? fazit.map(([p, zeichen, klasse, wort]) => el('p', {}, symbol(zeichen, klasse), el('span', {}, el('b', {}, wort), typeof p === 'string' ? p : p.text)))
    : [el('p', { className: 'hinweis' }, 'Für eine Bewertung fehlen noch ähnliche Einheiten oder ein Ziel.')]), el('p', {}, el('a', { href: '#aktivitaet/' + a.id }, 'Ganze Auswertung ansehen')))));
}

// --- Tendenz der Leistung: gerechnet wird in der Analyse, hier nur gezeigt ------

const RICHTUNG = { steigt: ['hoch', 'ok', 'steigt'], sinkt: ['runter', 'warnung', 'lässt etwas nach'], stabil: ['gleich', '', 'ist stabil'], gemischt: ['gleich', '', 'je nach Übung verschieden'] };

/// Kleine Kurve ohne Achsen: ein Punkt je Training, zwei Linien fuer die
/// verglichenen Zeitraeume. Die Zahlen stehen daneben als Text.
function minikurve(punkte, v, farbe, umgekehrt) {
  if (punkte.length < 2) return null;
  const grenze = tagText(plusTage(new Date(), -42));
  const x = punkte.map(([d]) => +alsTag(d)), y = punkte.map(([, w]) => w), H = 56;
  const [min, max] = [Math.min(...y), Math.max(...y)];
  const bild = breitbild((B) => {
    const px = (t) => 5 + ((t - x[0]) / (x.at(-1) - x[0] || 1)) * (B - 10);
    const py = (w) => { const t = (w - min) / (max - min || 1); return 6 + (H - 12) * (umgekehrt ? t : 1 - t); };
    const s = svg('svg', { width: B, height: H, class: 'diagramm' }, ...punkte.map(([, w], i) => svg('circle', { cx: px(x[i]), cy: py(w), r: 2.5, class: 'f-other' })));
    const g = Math.max(x[0], Math.min(x.at(-1), +alsTag(grenze)));
    if (v) for (const [w, a, b] of [[v.alt, x[0], g], [v.neu, g, x.at(-1)]]) s.append(svg('line', { x1: px(a), x2: px(b), y1: py(w), y2: py(w), class: `linie s-${farbe}` }));
    return s;
  });
  bild.setAttribute('aria-hidden', 'true');
  return bild;
}

function zeigeTendenz(stand) {
  $('#tendenz').hidden = !stand;
  if (!stand) return;
  const ab = tagText(plusTage(new Date(), -126));
  const teil = (name, t, satz, bild, fehlt) => el('section', { className: 'tendenz', 'aria-label': name }, el('div', {},
    el('h3', { className: 'richtung' }, t ? symbol(RICHTUNG[t][0], RICHTUNG[t][1]) : null, t ? `${name} ${RICHTUNG[t][2]}` : `${name}: noch keine Aussage`), el('p', { className: 'hinweis' }, t ? satz : fehlt)), t ? bild : null);
  const a = stand.ausdauer, v = a?.vergleich;
  // Die Uebung, an der man die Aussage am besten sieht.
  const seite = stand.kraft.tendenz === 'sinkt' ? -1 : 1;
  const u = stand.kraft.uebungen.filter((x) => x.neu != null).sort((x, y) => seite * (y.veraenderung - x.veraenderung))[0];
  // Ohne Uhr fehlen dafuer die Messwerte, die leere Karte hilft dann niemandem.
  if (ohneUhrAktiv() && !v?.tendenz && !stand.kraft.tendenz) return ($('#tendenz').hidden = true);
  const wort = [v?.tendenz && `Ausdauer ${RICHTUNG[v.tendenz][2]}`, stand.kraft.tendenz && `Kraft ${RICHTUNG[stand.kraft.tendenz][2]}`].filter(Boolean).join(', ');
  $('#tendenz-kurz').textContent = wort || 'noch keine Aussage';
  const text = (thema) => stand.aussagen.find((x) => x.thema === thema)?.text;
  $('#tendenz-inhalt').replaceChildren(
    teil('Ausdauer', v?.tendenz, v && `${tempoKm(v.neu)} bei gleichem Puls, davor ${tempoKm(v.alt)}`, minikurve(a?.punkte || [], v, 'running', true), text('Ausdauer') || 'Dafür braucht Sportpult ruhige Läufe mit Puls.'),
    teil('Kraft', stand.kraft.tendenz, u && `${u.name}: geschätzt ${zahl(u.neu)} kg, davor ${zahl(u.alt)} kg`, minikurve((u?.reihe || []).filter((x) => x.datum > ab).map((x) => [x.datum, x.kraft_kg]), u, 'strength'), text('Kraft') || 'Dafür braucht Sportpult Krafttraining mit Übungen und Gewichten.'),
    el('p', { className: 'hinweis' }, 'Verglichen sind die letzten sechs Wochen mit den drei Monaten davor. ', el('a', { href: '#analyse' }, 'Mehr in der Analyse')));
}

/// Der Weg vom ersten Start bis zum Plan. Nur der naechste Schritt hat einen
/// Knopf. Garmin oder Concept2 genuegt, nicht jeder hat beides.
function zeigeSchritte(ziele, hatPlan, hatDaten) {
  const schritte = [
    ohneUhrAktiv() ? [true, '', 'Training ohne Uhr', ''] : [hatDaten || istVerbunden(), '#verbindungen', 'Garmin oder Concept2 verbinden', 'Sportpult holt dann deine Trainings der letzten Jahre.'],
    [ziele.some((z) => z.status === 'active'), '#ziele', 'Ziel eintragen', 'Zum Beispiel ein Lauf mit Termin oder einfach „kräftiger werden“. Dazu, wie viel Zeit du hast.'],
    [hatPlan, '#plan', 'Trainingsplan erstellen', 'Er richtet sich nach deinem Ziel, deiner Zeit und deinem bisherigen Training.'],
  ];
  const box = $('#start-schritte');
  box.hidden = schritte.every(([fertig]) => fertig);
  // Wer schon Trainings hat, sieht zuerst den heutigen Tag.
  $(hatDaten ? '#letzte' : '#uebersicht-raster').before(box);
  const dran = schritte.findIndex(([fertig]) => !fertig);
  box.replaceChildren(
    el('h2', {}, hatDaten ? 'Noch zu tun' : 'Willkommen bei Sportpult'),
    ...(hatDaten ? [] : [el('p', {}, 'Sportpult sammelt deine Trainings, erklärt dir, was gut lief und was besser geht, und hilft dir mit einem Trainingsplan. In drei Schritten geht es los.')]),
    el('ol', { className: 'schritte' }, ...schritte.map(([fertig, ziel, name, text], i) => el('li', { className: fertig ? 'fertig' : i === dran ? 'dran' : '' },
      el('div', {}, el('b', {}, name), fertig ? el('span', { className: 'erledigt' }, symbol('haken'), 'Erledigt') : el('small', {}, text)),
      fertig ? null : el('div', { className: 'zeile links' }, i === 0 ? ohneUhrKnopf() : null, el('a', { href: ziel, className: i === dran ? 'knopf' : '', 'aria-label': `${name}: los geht’s` }, i === dran ? 'Los geht’s' : 'Öffnen'))))),
    ...(laufend.size ? [el('p', { className: 'hinweis' }, 'Deine Trainings werden gerade geladen. Beim ersten Mal dauert das einige Minuten.')] : []),
  );
}

function ohneUhrKnopf() {
  const b = el('button', { type: 'button', className: 'leise' }, 'Ich trainiere ohne Uhr');
  b.onclick = () => tue(b, async () => {
    await setzeOhneUhr(true);
    await ladeUebersicht();
    melde('Alles klar, du trägst deine Trainings selbst ein. Ändern kannst du das unter „Ich“, „Einstellungen“.');
  });
  return b;
}

const ohneVorspann = (zielzeile) => zielzeile.replace(/^Deine Ziele: /, '');

function zeigeCountdown(ziele) {
  const box = $('#countdown');
  box.textContent = '';
  const heute = new Date().setHours(0, 0, 0, 0);
  const nachDatum = [...ziele].sort((a, b) => (a.target_date || '').localeCompare(b.target_date || ''));
  for (const z of nachDatum) {
    if (z.status !== 'active' || !z.target_date) continue;
    const tage = Math.round((new Date(z.target_date + 'T00:00') - heute) / 864e5);
    if (tage < 0) continue;
    const wert = tage >= 21 ? [Math.floor(tage / 7), 'Wochen'] : [tage, tage === 1 ? 'Tag' : 'Tage'];
    box.append(el('strong', {}, wert.join(' ')), el('p', { className: 'hinweis' }, `${z.title}, ${datum(z.target_date + 'T00:00')}`));
  }
  if (!box.children.length) box.append(el('p', { className: 'hinweis' }, 'Kein Ziel mit Datum. ', el('a', { href: '#ziele' }, 'Ziel eintragen')));
}

function zeigeDieseWoche(termine, geplant, profil, sonntag) {
  const summe = (l, f) => l.reduce((s, x) => s + (x[f] || 0), 0);
  const p = geplant.filter((x) => x.datum <= sonntag), ist = summe(termine.done.filter((x) => x.datum <= sonntag), 'zeit_s');
  const soll = summe(p, 'dauer_s'), fertig = p.filter((x) => x.status === 'done').length;
  const woche = termine.done.filter((x) => x.datum <= sonntag).length, ziel = profil.einheiten;
  const box = $('#diese-woche'), offen = !!box.querySelector('details[open]');
  const da = termine.done.filter((x) => x.datum <= sonntag);
  // Ein Plan geht vor, ohne ihn zaehlen die Einheiten pro Woche aus dem Rahmen.
  if (p.length) box.replaceChildren(wochenKlappe(wochenziel(fertig, p.length, ist, soll), p, da, offen));
  else if (ziel) box.replaceChildren(wochenKlappe(wochenziel(woche, ziel, ist), p, da, offen));
  else box.replaceChildren(el('strong', {}, ist ? dauer(ist) : '0 h'),
    el('p', { className: 'hinweis' }, stundenText(profil) ? `trainiert, dein Rahmen: ${stundenText(profil)}` : 'trainiert'), wochenzielWahl(profil));
}

/// Der Stand der Woche als Kopf zum Anklicken, darunter was geschafft ist und
/// was noch kommt. Jede Zeile oeffnet die Einheit oder das Training.
function wochenKlappe(kopf, geplant, gemacht, offen) {
  const zeile = (sport, name, unten, fertig, oeffnen) => {
    const b = el('button', { type: 'button' }, fertig ? symbol('haken', 'ok') : sportzeichen(sport), el('span', {}, el('b', {}, name), el('small', {}, unten)));
    b.onclick = oeffnen;
    return el('li', {}, b);
  };
  const ist = (x) => gemacht.find((d) => d.id === x.activity_id), frei = planStand?.profil?.freie_tage;
  const plan = (x) => zeile(x.sport, x.titel, [x.status === 'done' ? tagName(ist(x)?.datum || x.datum) : frei ? 'an einem Tag deiner Wahl' : tagName(x.datum), umfang(x)].filter(Boolean).join(', '), x.status === 'done', () => zeigeEinheit(x, ist(x)));
  const extra = gemacht.filter((d) => !geplant.some((x) => x.activity_id === d.id));
  const teil = (titel, liste) => (liste.length ? [el('h3', {}, titel), el('ul', { className: 'termine knoepfe woche-liste' }, ...liste)] : []);
  return el('details', { open: offen, className: 'woche-klappe' }, el('summary', {}, ...kopf, el('span', { className: 'woche-mehr' }, 'Einheiten ansehen')),
    ...teil('Geschafft', geplant.filter((x) => x.status === 'done').map(plan)),
    ...teil(geplant.length ? 'Außerdem trainiert' : 'Geschafft', extra.map((d) => zeile(d.sport, d.name || SPORTNAME[d.sport] || 'Training', [tagName(d.datum), d.zeit_s ? dauer(d.zeit_s) : ''].filter(Boolean).join(', '), true, () => { location.hash = '#aktivitaet/' + d.id; }))),
    ...teil('Noch offen', geplant.filter((x) => x.status !== 'done').map(plan)),
    geplant.length || extra.length ? '' : el('p', { className: 'hinweis' }, 'Diese Woche gibt es noch kein Training.'));
}
