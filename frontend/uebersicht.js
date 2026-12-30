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
  zeigeDieseWoche(termine, geplant, profil, tagText(plusTage(montag, 6)));
  zeigeHeute(geplant.filter((p) => p.datum === heute), geplant.filter((p) => p.datum > heute && p.status === 'planned'), termine, hatPlan);
  $('#uebersicht-raster').hidden = !letzte.length && !ziele.length && !hatPlan;
  // Die Seite steht, die Rechnungen kommen nach.
  const [a, stand] = await Promise.all([letzte.length ? invoke('activity_detail', { id: letzte[0].id }) : null, letzte.length ? invoke('analysis_overview') : null]);
  zeigeTendenz(stand);
  await ladeTagesform($('#tagesform'));
  zeigeLetzte(a);
  const achtung = stand?.aussagen.filter((x) => x.ton === 'achtung') || [];
  $('#achtung').replaceChildren(...(achtung.length ? [el('h2', { className: 'jahr' }, 'Darauf solltest du achten'), el('div', { className: 'raster aussagen' }, ...achtung.map(aussageKarte))] : []));
}

function zeigeOffenenSchritt() {
  const box = $('#offener-schritt'), o = offenerSchritt();
  box.hidden = !o;
  if (o) box.replaceChildren(el('p', {}, symbol('neutral'), o[0]), el('a', { href: '#plan', className: 'knopf' }, o[1]));
}

function zeigeHeute(heute, kommend, termine, hatPlan) {
  const box = $('#heute');
  const ist = (x) => termine.done.find((d) => d.id === x.activity_id);
  const oeffnen = (x) => zeigeEinheit(x, ist(x));
  const titel = el('h2', {}, `Heute, ${tagLang(tagText(new Date()))}`);
  if (heute.length) {
    box.replaceChildren(titel, ...heute.map((x) => {
      const e = x.einheit || {}, fertig = x.status === 'done';
      const auf = el('button', { type: 'button', className: fertig ? 'leise' : '', 'aria-label': `${x.titel} ansehen` }, fertig ? 'Plan und Ergebnis ansehen' : 'So läuft die Einheit ab');
      auf.onclick = () => oeffnen(x);
      return el('div', { className: 'heute-einheit' }, el('div', { className: 'kopf' }, sportzeichen(x.sport), el('div', {}, el('h3', {}, x.titel), el('p', { className: 'hinweis' }, umfang(x), umfang(x) && e.intensitaet ? ' · ' : '', stufe(e.intensitaet)))),
        fertig ? el('p', { className: 'bestaetigt' }, symbol('haken'), 'Geschafft', ist(x) && ist(x).datum !== x.datum ? ` am ${tagName(ist(x).datum)}` : '') : null, e.zweck ? el('p', {}, e.zweck) : null, e.aufbau?.length ? aufbauBild(e.aufbau) : null, auf);
    }));
  } else {
    const n = kommend[0];
    box.replaceChildren(titel, el('p', {}, !hatPlan && !n ? 'Für heute ist nichts geplant. Mit einem Plan steht hier jeden Tag, was dran ist.' : n ? 'Heute ist kein Training geplant. Erhol dich gut.' : 'Heute steht nichts im Kalender.'),
      ...(hatPlan || n ? [] : [el('a', { href: '#plan' }, 'Plan erstellen')]));
  }
  const naechste = kommend.slice(0, 5);
  $('#naechste').hidden = !naechste.length && !hatPlan;
  $('#naechste').replaceChildren(el('h2', {}, 'Als Nächstes'), naechste.length ? el('ul', { className: 'termine knoepfe' }, ...naechste.map((x) => {
    const b = el('button', { type: 'button' }, sportzeichen(x.sport), el('span', { className: 'tag' }, el('b', {}, wannKurz(x.datum)), el('small', {}, tagMonat(alsTag(x.datum)))),
      el('span', {}, el('b', {}, x.titel), el('small', {}, x.einheit?.zweck || SPORTNAME[x.sport] || 'Andere')), el('span', { className: 'menge' }, umfang(x), stufe(x.einheit?.intensitaet)));
    b.onclick = () => oeffnen(x);
    return el('li', {}, b);
  })) : el('p', { className: 'hinweis' }, 'In den nächsten vier Wochen steht nichts im Kalender.'), el('p', {}, el('a', { href: '#plan' }, 'Ganzen Plan ansehen')));
}

const wannKurz = (k) => (k === tagText(plusTage(new Date(), 1)) ? 'Morgen' : tagName(k));

function zeigeLetzte(a) {
  $('#letzte').replaceChildren();
  $('#letzte-analyse').hidden = !a;
  if (!a) return;
  $('#letzte').append(kopfbild(a, a.id, [
    el('p', { className: 'art' }, sportzeichen(a.sport_type), `Letzte Einheit: ${a.art}`),
    el('h2', { className: 'titel' }, el('a', { href: '#aktivitaet/' + a.id }, hatName(a) ? a.name : a.art)),
    el('p', { className: 'wann' }, datumLang(a.start_time)), messwerte(hauptwerte(a).slice(0, 4))]));
  const b = a.bewertung;
  const teile = [punkte('Das war gut', b.gut.slice(0, 2), 'gut'), punkte('Das geht besser', b.besser.slice(0, 2), 'besser')].filter(Boolean);
  if (!teile.length && b.hinweise.length) teile.push(punkte('Zur Einordnung', b.hinweise.slice(0, 2), 'einordnung'));
  $('#letzte-analyse').replaceChildren(el('h2', {}, 'So war deine letzte Einheit'), ...(teile.length ? [el('div', { className: 'nebeneinander' }, ...teile)] : [el('p', { className: 'hinweis' }, 'Für eine Bewertung fehlen noch ähnliche Einheiten oder ein Ziel.')]),
    a.zielzeile ? el('p', { className: 'zielbezug' }, 'Darauf trainierst du hin: ' + ohneVorspann(a.zielzeile)) : '', el('p', {}, el('a', { href: '#aktivitaet/' + a.id }, 'Ganze Auswertung ansehen')));
}

// --- Tendenz der Leistung: gerechnet wird in der Analyse, hier nur gezeigt ------

const RICHTUNG = { steigt: ['hoch', 'ok', 'steigt'], sinkt: ['runter', 'warnung', 'lässt etwas nach'], stabil: ['gleich', '', 'ist stabil'], gemischt: ['gleich', '', 'entwickelt sich je nach Übung verschieden'] };

function zeigeTendenz(stand) {
  const box = $('#tendenz');
  box.hidden = !stand;
  if (!stand) return;
  const grenze = tagText(plusTage(new Date(), -42)), ab = tagText(plusTage(new Date(), -126));
  const teil = (name, tendenz, satz, bild, fehlt) => el('section', { 'aria-label': name }, el('h3', { className: 'richtung' }, tendenz ? symbol(RICHTUNG[tendenz][0], RICHTUNG[tendenz][1]) : null, tendenz ? `${name} ${RICHTUNG[tendenz][2]}` : `${name}: noch keine Aussage`),
    el('p', { className: 'hinweis' }, tendenz ? satz : fehlt), bild);
  /// Punkte je Training, dazu die zwei verglichenen Zeitraeume als Stufen.
  const kurve = (titel, tage, werte, v, farbe, y) => liniendiagramm({ titel, hoehe: 130, x: tage.map((d) => +alsTag(d)), xText: (i) => datum(tage[i]), xStriche: tage.map((d, i) => [+alsTag(d), i && tage[i - 1].slice(0, 7) === d.slice(0, 7) ? '' : monatKurz(d.slice(0, 7))]).filter(([, t]) => t),
    reihen: [{ name: 'Training', farbe: 'other', y: werte, punkte: true, ohneLinie: true }, ...(v ? [['Davor', v.alt, (d) => d <= grenze], ['Letzte sechs Wochen', v.neu, (d) => d > grenze]].map(([name, w, drin]) => ({ name, farbe, y: tage.map((d) => (drin(d) ? w : null)) })) : [])], y });
  const a = stand.ausdauer, p = a?.punkte || [], v = a?.vergleich;
    // Die Uebung, an der man die Aussage am besten sieht.
  const seite = stand.kraft.tendenz === 'sinkt' ? -1 : 1;
  const u = stand.kraft.uebungen.filter((x) => x.neu != null).sort((x, y) => seite * (y.veraenderung - x.veraenderung))[0] || stand.kraft.uebungen[0], r = u?.reihe.filter((x) => x.datum > ab) || [];
  const text = (thema) => stand.aussagen.find((x) => x.thema === thema)?.text;
  box.replaceChildren(el('h2', {}, 'Deine Leistung zurzeit'),
    teil('Ausdauer', v?.tendenz, v && `Bei gleichem Puls läufst du jetzt ${tempoKm(v.neu)}, in den drei Monaten davor ${tempoKm(v.alt)}. Weiter oben ist schneller.`,
      p.length > 1 ? kurve('Lauftempo bei gleichem Puls', p.map((x) => x[0]), p.map((x) => x[1]), v, 'running', { text: uhrzeit, lang: tempoKm, striche: zeitstriche, umgekehrt: true }) : null, text('Ausdauer') || 'Dafür braucht Sportpult ruhige Läufe mit Puls.'),
    teil('Kraft', stand.kraft.tendenz, u?.neu != null && `${u.name}: geschätzte Maximalkraft jetzt ${zahl(u.neu)} kg, in den drei Monaten davor ${zahl(u.alt)} kg.`,
      r.length > 1 ? kurve(`Maximalkraft ${u.name}`, r.map((x) => x.datum), r.map((x) => x.kraft_kg), u.neu != null ? u : null, 'strength', { text: (w) => `${zahl(w)} kg`, lang: (w) => `${zahl(w, 1)} kg` }) : null, text('Kraft') || 'Dafür braucht Sportpult Krafttraining mit Übungen und Gewichten.'),
    el('p', {}, el('a', { href: '#analyse' }, 'Mehr in der Analyse')));
}

/// Der Weg vom ersten Start bis zum Plan. Nur der naechste Schritt hat einen
/// Knopf. Garmin oder Concept2 genuegt, nicht jeder hat beides.
function zeigeSchritte(ziele, hatPlan, hatDaten) {
  const schritte = [
    [hatDaten || Object.keys(QUELLEN).some((q) => verbindungen[q]?.connected), '#verbindungen', 'Garmin oder Concept2 verbinden', 'Sportpult holt dann deine Trainings der letzten Jahre.'],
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
      fertig ? null : el('a', { href: ziel, className: i === dran ? 'knopf' : '', 'aria-label': `${name}: los geht’s` }, i === dran ? 'Los geht’s' : 'Öffnen')))),
    ...(laufend.size ? [el('p', { className: 'hinweis' }, 'Deine Trainings werden gerade geladen. Beim ersten Mal dauert das einige Minuten.')] : []),
  );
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
  $('#diese-woche').replaceChildren(
    el('strong', {}, p.length ? `${fertig} von ${p.length}` : ist ? dauer(ist) : '0 h'),
    el('p', { className: 'hinweis' }, p.length ? `Einheiten geschafft, ${ist ? dauer(ist) : '0 h'}${soll ? ` von ${dauer(soll)}` : ''} trainiert` : stundenText(profil) ? `trainiert, dein Rahmen: ${stundenText(profil)}` : 'trainiert'),
    p.length ? el('progress', { max: p.length, value: fertig, 'aria-label': 'Geschaffte Einheiten diese Woche' }) : '');
}
