// Kalender: Geplantes und Erledigtes nebeneinander, als Wochen des Plans oder
// als ganzer Monat. Ein Klick auf eine Einheit zeigt Aufbau, Plan und Ist.

let kalAnsicht = 'wochen';
/// Erster Tag des Monats bzw. Montag, null heisst heute.
let kalStart = null;
let kalLauf = 0;
const PLANBAR = [['running', 'Laufen'], ['cycling', 'Rad'], ['rowing', 'Rudern'], ['strength', 'Kraft'], ['yoga', 'Yoga'], ['sup', 'SUP'], ['swimming', 'Schwimmen'], ['hiking', 'Wandern'], ['walking', 'Gehen'], ['other', 'Andere']];
const TAGE = ['Montag', 'Dienstag', 'Mittwoch', 'Donnerstag', 'Freitag', 'Samstag', 'Sonntag'];
const montagVon = (d) => plusTage(d, -((d.getDay() + 6) % 7));
const alsTag = (k) => new Date(k + 'T00:00');
const tagName = (k) => TAGE[(alsTag(k).getDay() + 6) % 7];
const tagLang = (k) => `${tagName(k)}, ${tagMonat(alsTag(k))}`;
const STUFEN = { locker: 1, mittel: 2, hart: 3 };

/// Seite "Kalender": alle Wochen oder ein Monat.
async function ladeKalender() {
  const lauf = ++kalLauf;
  const heute = new Date();
  const monat = kalAnsicht === 'monat';
  const [plan, profil] = await Promise.all([invoke('plan_state'), invoke('profile_get')]);
  let von, anzahl, titel;
  if (monat) {
    const m = kalStart ? new Date(kalStart.getFullYear(), kalStart.getMonth(), 1) : new Date(heute.getFullYear(), heute.getMonth(), 1);
    von = montagVon(m);
    const letzter = new Date(m.getFullYear(), m.getMonth() + 1, 0);
    anzahl = Math.ceil((Math.round((letzter - von) / 864e5) + 1) / 7);
    titel = `${MONATE[m.getMonth()]} ${m.getFullYear()}`;
  } else {
    von = montagVon(kalStart || heute);
    // Alle genau geplanten Wochen auf einen Blick, mindestens vier.
    const ende = plan.letzter_tag ? Math.floor(Math.round((alsTag(plan.letzter_tag) - von) / 864e5) / 7) + 1 : 0;
    anzahl = Math.max(4, Math.min(6, ende));
    titel = `${tagMonat(von)} bis ${tagMonat(plusTage(von, anzahl * 7 - 1))}`;
  }
  const tabelle = await wochengitter(von, anzahl, titel, planInfo(plan, profil), monat ? (kalStart || heute).getMonth() : null);
  if (lauf !== kalLauf) return;
  $('#kal-titel').textContent = titel;
  for (const r of document.querySelectorAll('[name=kal-ansicht]')) r.checked = r.value === kalAnsicht;
  $('#kal-frueher').setAttribute('aria-label', monat ? 'Voriger Monat' : 'Frühere Wochen');
  $('#kal-spaeter').setAttribute('aria-label', monat ? 'Nächster Monat' : 'Spätere Wochen');
  $('#kal-gitter').replaceChildren(tabelle);
}

const planInfo = (stand, profil) => ({ wochen: stand.plan?.struktur?.wochen || [], phasen: stand.abschnitte, frei: profil.freie_tage });

/// Seite "Mein Plan": nur diese und naechste Woche.
async function ladePlanWochen() {
  $('#plan-frei').checked = planStand.profil.freie_tage;
  $('#plan-frei-hinweis').hidden = !planStand.profil.freie_tage;
  $('#plan-gitter').replaceChildren(await wochengitter(montagVon(new Date()), 2, 'Diese und nächste Woche', planInfo(planStand, planStand.profil), null));
}

async function wochengitter(von, anzahl, titel, info, monat) {
  const heute = new Date();
  const d = await invoke('calendar_range', { from: tagText(von), to: tagText(plusTage(von, anzahl * 7 - 1)) });
  return el('table', { className: 'kalender' }, el('caption', { className: 'nur-vorlesen' }, titel),
    el('thead', {}, el('tr', {}, ...TAGE.map((t) => el('th', { scope: 'col' }, t)))),
    ...Array.from({ length: anzahl }, (_, w) => wochenzeile(plusTage(von, w * 7), d, heute, monat, info)));
}

function wochenzeile(montag, d, heute, monat, plan) {
  const tage = Array.from({ length: 7 }, (_, t) => tagText(plusTage(montag, t)));
  const geplant = d.planned.filter((e) => tage.includes(e.datum) && e.status !== 'skipped');
  const fertig = d.done.filter((e) => tage.includes(e.datum));
  const info = plan.wochen.find((w) => w.montag === tage[0]);
  const phase = plan.phasen.find((p) => p.von <= tage[6] && p.bis >= tage[0]);
  const heuteText = tagText(heute);
  const kopf = el('tr', { className: 'wochenkopf' }, el('th', { colSpan: 7, scope: 'colgroup' }, el('div', { className: 'zeile' },
    el('span', {}, el('b', {}, tage.includes(heuteText) ? 'Diese Woche' : `Woche ab ${tagMonat(montag)}`), info?.motto ? `: ${info.motto}` : '', info?.leichter ? el('span', { className: 'schild ruhig' }, 'Leichtere Woche') : null),
    el('small', {}, wochenbilanz(geplant, fertig, phase, tage[0] <= heuteText)))));
  const istZu = (x) => d.done.find((y) => y.id === x.activity_id);
  const wahl = plan.frei ? geplant.filter((e) => e.status !== 'done') : [];
  const zellen = tage.map((k) => {
    const tag = alsTag(k), vorbei = k < heuteText;
    // Bei freier Wahl steht Erledigtes an seinem Tag und Offenes ueber der Woche.
    const p = plan.frei ? geplant.filter((e) => e.status === 'done' && (istZu(e)?.datum || e.datum) === k) : d.planned.filter((e) => e.datum === k);
    // Erledigtes steht beim geplanten Tag, Ungeplantes dort, wo es war.
    const e = fertig.filter((x) => x.datum === k && !x.geplant);
    const neu = el('button', { type: 'button', className: 'kal-neu', 'aria-label': vorbei ? `Aktivität am ${tagMonat(tag)} eintragen` : `Einheit am ${tagMonat(tag)} planen` }, '+');
    neu.onclick = () => (vorbei ? oeffneAktivitaet({ datum: k }) : oeffneEintrag({ datum: k }));
    const td = el('td', { className: [monat !== null && tag.getMonth() !== monat ? 'fremd' : '', k === heuteText ? 'heute' : ''].join(' ').trim() },
      el('div', { className: 'kal-tag' }, el('span', {}, k === heuteText ? 'Heute, ' : el('span', { className: 'wochentag' }, tagName(k) + ', '), tag.getDate() === 1 || (monat === null && tag.getDay() === 1) ? tagMonat(tag) : `${tag.getDate()}.`), neu),
      ...p.map((x) => einheitKarte(x, istZu(x), vorbei, plan.frei)), ...e.map((x) => erledigtLink(x, geplant.length > 0)));
    td.ondragover = (ev) => { if (gezogen) { ev.preventDefault(); td.classList.add('ziel'); } };
    td.ondragleave = () => td.classList.remove('ziel');
    td.ondrop = (ev) => { ev.preventDefault(); td.classList.remove('ziel'); if (gezogen && gezogen.datum !== k) tue(null, () => verschiebe(gezogen, k)); };
    return td;
  });
  const auswahl = wahl.length ? el('tr', { className: 'auswahl' }, el('td', { colSpan: 7 }, el('p', {}, tage[6] < heuteText ? 'Offen geblieben' : 'Noch offen, der Tag ist dir überlassen'), el('div', {}, ...wahl.map((x) => einheitKarte(x, null, tage[6] < heuteText, true))))) : null;
  return el('tbody', {}, kopf, auswahl, el('tr', {}, ...zellen));
}

function wochenbilanz(geplant, fertig, phase, begonnen) {
  const summe = (l, f) => l.reduce((s, x) => s + (x[f] || 0), 0);
  const teile = [phase?.name];
  const erledigt = geplant.filter((x) => x.status === 'done').length;
  if (geplant.length) teile.push(erledigt || begonnen ? `${erledigt} von ${geplant.length} erledigt` : geplant.length === 1 ? 'eine Einheit' : `${geplant.length} Einheiten`);
  const ist = summe(fertig, 'zeit_s'), soll = summe(geplant, 'dauer_s');
  if (ist && soll) teile.push(`${dauer(ist)} von ${dauer(soll)}`);
  else if (soll) teile.push(`${dauer(soll)} geplant`);
  else if (ist) teile.push(dauer(ist));
  return teile.filter(Boolean).join(' · ');
}

const umfang = (x) => [x.dauer_s ? dauer(x.dauer_s) : '', km(x.distanz_m)].filter(Boolean).join(', ');

/// Drei Balken plus Wort, damit die Farbe nicht allein steht.
function stufe(name) {
  if (!STUFEN[name]) return null;
  return el('span', { className: `stufe st-${name}` }, el('span', { className: 'balken', 'aria-hidden': 'true' }, el('i'), el('i'), el('i')), name);
}

function einheitKarte(x, ist, vorbei, frei) {
  const fertig = x.status === 'done', aus = x.status === 'skipped';
  const stand = fertig ? 'erledigt' : aus ? 'fällt aus' : vorbei ? (ohneUhrAktiv() ? 'noch nicht abgehakt' : 'nicht aufgezeichnet') : '';
  const b = el('button', { type: 'button', className: `einheit r-${farbgruppe(x.sport)}${fertig ? ' fertig' : ''}${aus ? ' aus' : ''}`, draggable: !fertig && !frei },
    el('span', { className: 'oben' }, sportzeichen(x.sport), fertig ? symbol('haken', 'ok') : null),
    el('b', {}, x.titel), x.kurz ? el('small', { className: 'dazu' }, x.kurz) : null, el('span', { className: 'nur-vorlesen' }, `, ${SPORTNAME[x.sport] || 'Andere'}, `),
    el('small', {}, ist ? umfang({ dauer_s: ist.zeit_s, distanz_m: ist.distanz_m }) : umfang(x)),
    fertig || aus ? null : stufe(x.einheit?.intensitaet),
    stand ? el('small', { className: 'stand' }, (fertig && x.ersatz && ist ? `erledigt mit ${ist.art}` : stand) + (fertig && ist && ist.datum !== x.datum && !frei ? ` am ${tagName(ist.datum)}` : '')) : x.plan_datum && !frei ? el('small', { className: 'stand' }, `verschoben von ${tagName(x.plan_datum)}`) : null);
  b.onclick = () => zeigeEinheit(x, ist);
  b.ondragstart = (ev) => { gezogen = x; ev.dataTransfer.effectAllowed = 'move'; ev.dataTransfer.setData('text/plain', x.titel); };
  b.ondragend = () => { gezogen = null; };
  return b;
}
let gezogen = null;

function erledigtLink(x, mitPlan) {
  return el('a', { className: `einheit ungeplant r-${farbgruppe(x.sport)}`, href: '#aktivitaet/' + x.id }, el('span', { className: 'oben' }, sportzeichen(x.sport), symbol('haken', 'ok')),
    el('b', {}, x.art), el('small', {}, umfang({ dauer_s: x.zeit_s, distanz_m: x.distanz_m })), mitPlan ? el('small', { className: 'stand' }, x.teil_von ? `gehört zu „${x.teil_von}“` : 'eigenes Training') : null);
}

/// Nach jeder Aenderung am Kalender die Seite auffrischen, auf der man ist.
async function kalenderNeu(text) {
  await ansichten[aktuelleAnsicht()]();
  if (text) melde(text);
}

async function verschiebe(x, auf) {
  await aendere(() => invoke('calendar_move', { id: x.id, to: auf }), `„${x.titel}“ steht jetzt ${planStand?.profil?.freie_tage ? `in der Woche ab ${tagMonat(montagVon(alsTag(auf)))}` : `am ${tagLang(auf)}`}.`);
}

// --- Eine Einheit im Einzelnen -----------------------------------------------

/// Belastung ueber die Zeit: Breite ist die Dauer, Hoehe die Intensitaet.
function aufbauBild(aufbau) {
  const teile = [];
  for (const a of aufbau) {
    if (!a.dauer_min) return null;
    for (let i = 0; i < (a.mal || 1); i++) {
      teile.push([a.dauer_min, STUFEN[a.intensitaet] || 1]);
      if (a.pause_min) teile.push([a.pause_min, 0]);
    }
  }
  // Gleichmaessig ruhig: ein Bild davon sagt nichts.
  if (new Set(teile.map(([, s]) => s)).size < 2) return null;
  return el('div', { className: 'aufbaubild', 'aria-hidden': 'true' }, ...teile.map(([m, s]) => {
    const i = el('i', { className: 's' + s });
    i.style.flexGrow = m;
    return i;
  }));
}

function aufbauListe(aufbau) {
  return el('ol', { className: 'aufbau' }, ...aufbau.map((a) => el('li', {},
    el('b', {}, a.teil), el('span', {}, [a.mal ? `${a.mal} mal ` : '', umfang({ dauer_s: a.dauer_min * 60, distanz_m: a.strecke_km * 1000 }), a.pause_min ? `, dazwischen ${dauer(a.pause_min * 60)} Pause` : ''].join('')), stufe(a.intensitaet),
    a.vorgabe ? el('p', {}, a.vorgabe) : null)));
}

function uebungsListe(uebungen) {
  const reserve = uebungen.some((u) => u.reserve != null);
  const mal = (u) => [u.saetze ? `${u.saetze} ×` : '', u.wiederholungen].filter(Boolean).join(' ') || '–';
  return el('div', {}, el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Übungen' }, tabelleAus(['Übung', 'Sätze × Wiederholungen', ...(reserve ? ['In Reserve'] : []), 'Pause'],
    uebungen.map((u) => [el('span', {}, el('b', {}, u.name), u.hinweis ? el('small', {}, u.hinweis) : null), mal(u), ...(reserve ? [u.reserve != null ? zahl(u.reserve, u.reserve % 1 ? 1 : 0) : '–'] : []), u.pause_s ? (u.pause_s < 90 ? `${zahl(u.pause_s)} s` : `${uhrzeit(u.pause_s)} min`) : '–']))),
  reserve ? el('p', { className: 'hinweis' }, '„In Reserve“ heißt: So viele Wiederholungen würdest du am Ende des Satzes noch schaffen. So findest du das passende Gewicht.') : null);
}

/// Wie nah das Training am Plan war. Bis 20 % Abweichung gilt als getroffen.
function abweichung(x, ist) {
  const [soll, hat] = x.dauer_s ? [x.dauer_s, ist.zeit_s] : [x.distanz_m, ist.distanz_m];
  if (!soll || !hat) return 'Erledigt.';
  const v = hat / soll;
  return v < 0.8 ? 'Kürzer als geplant.' : v > 1.2 ? 'Länger als geplant.' : 'Wie geplant erledigt.';
}

/// Kopf, Umfang, Grund und Aufbau: gleich im Kalender und im Vorschlag.
function einheitTeile(x, wann) {
  const e = x.einheit || {};
  const teile = [
    el('div', { className: 'kopf' }, sportzeichen(x.sport), el('div', {}, el('h2', { id: 'einheit-titel', tabIndex: -1 }, x.titel), el('p', { className: 'hinweis' }, [wann, SPORTNAME[x.sport] || 'Andere', e.zweck || (x.einheit ? '' : x.kurz)].filter(Boolean).join(' · ')))),
    el('dl', { className: 'messwerte klein' }, ...[['Dauer', x.dauer_s && dauer(x.dauer_s)], ['Strecke', km(x.distanz_m)], ['Intensität', e.intensitaet && stufe(e.intensitaet)]].filter(([, w]) => w).map(([n, w]) => el('div', {}, el('dt', {}, n), el('dd', {}, w)))),
  ];
  if (e.warum) teile.push(el('p', {}, el('b', {}, 'Warum diese Einheit? '), e.warum));
  if (e.aufbau?.length) teile.push(el('h3', {}, 'So läuft die Einheit ab'), aufbauBild(e.aufbau) || '', aufbauListe(e.aufbau));
  return teile;
}

async function zeigeEinheit(x, ist) {
  const e = x.einheit || {};
  const heute = tagText(new Date()), frei = (await invoke('profile_get')).freie_tage;
  const box = $('#einheit-inhalt'), dialog = $('#einheit-dialog');
  const zu = (fn) => (ev) => tue(ev?.currentTarget, async () => { await fn(); dialog.close(); });
  const knopf = (text, fn, klasse = 'leise') => { const b = el('button', { type: 'button', className: klasse }, text); b.onclick = fn; return b; };
  const teile = einheitTeile(x, frei && x.status !== 'done' ? `Woche ab ${tagMonat(montagVon(alsTag(x.datum)))}` : tagLang(x.datum));
  const hitze = wetterRat(x);
  if (hitze) teile.push(wetterZeile(hitze));
  if (x.status === 'planned') teile.push(await schwachHinweis(x) || '');
  // Kommendes laesst sich aendern, Erledigtes nur noch ansehen.
  if (x.status === 'planned' && x.sport === 'strength') teile.push(el('h3', {}, 'Übungen'), uebungsKarten(e.uebungen || [], { unit: x.id }));
  else if (e.uebungen?.length) teile.push(el('h3', {}, 'Übungen'), uebungsListe(e.uebungen));
  if (x.plan_titel) teile.push(el('p', { className: 'hinweis' }, `In deinem Plan heißt diese Einheit „${x.plan_titel}“.${e.uebungen?.length ? ' Die Übungen stammen aus der Beschreibung im Plantext.' : ' Welche Übungen dazugehören, ließ sich aus dem Plan nicht ablesen. Unter „Plan“, „Mehr zum Plan“ kann die KI sie ergänzen.'}`));
  else if (!x.einheit && !x.beschreibung) teile.push(el('p', { className: 'hinweis' }, 'Zu dieser Einheit ist kein Aufbau hinterlegt.'));
  const istBox = el('div', {});
  teile.push(istBox);

  if (x.status !== 'done') {
    const montag = montagVon(alsTag(x.datum));
    const datumFeld = el('input', { type: 'date', id: 'einheit-tag', value: x.datum });
    const tage = TAGE.map((name, i) => {
      const k = tagText(plusTage(montag, i));
      const b = knopf(name.slice(0, 2), zu(() => verschiebe(x, k)));
      b.setAttribute('aria-label', `Auf ${tagLang(k)} verschieben`);
      b.disabled = k === x.datum || k < heute;
      if (k === x.datum) b.setAttribute('aria-current', 'date');
      return b;
    });
    if (frei) teile.push(el('p', {}, knopf('In die nächste Woche verschieben', zu(() => verschiebe(x, tagText(plusTage(alsTag(x.datum), 7)))))));
    else teile.push(el('h3', {}, 'Auf einen anderen Tag verschieben'), el('div', { className: 'zeile links tagwahl' }, ...tage), el('div', { className: 'zeile links' }, el('label', { htmlFor: 'einheit-tag' }, 'Anderes Datum'), datumFeld,
      knopf('Verschieben', zu(async () => { if (!datumFeld.value) throw 'Bitte ein Datum wählen.'; await verschiebe(x, datumFeld.value); }))));
  }
  const aktionen = el('div', { className: 'zeile links aktionen' });
  const abhaken = x.status === 'planned' && (frei ? tagText(montagVon(alsTag(x.datum))) : x.datum) <= heute;
  if (abhaken) aktionen.append(knopf('Erledigt', () => { dialog.close(); hakeAb(frei ? { ...x, datum: heute } : x); }, ohneUhrAktiv() ? '' : 'leise'));
  if (x.status !== 'done') {
    const aus = x.status === 'skipped';
    aktionen.append(knopf(aus ? 'Findet doch statt' : 'Fällt aus', zu(() => aendere(() => invoke('calendar_skip', { id: x.id, skip: !aus }), aus ? 'Die Einheit steht wieder im Plan.' : 'Die Einheit fällt aus. Der übrige Plan bleibt, wie er ist.'))));
    aktionen.append(knopf('Bearbeiten', () => { dialog.close(); oeffneEintrag(x); }));
  }
  aktionen.append(knopf('Feedback dazu geben', () => { dialog.close(); feedbackZu(x); }));
  aktionen.append(knopf('Schließen', () => dialog.close(), abhaken && ohneUhrAktiv() ? 'leise' : ''));
  teile.push(aktionen);
  box.replaceChildren(...teile);
  oeffneEinheitDialog(async () => {
    const neu = (await invoke('calendar_range', { from: tagText(plusTage(alsTag(x.datum), -7)), to: tagText(plusTage(alsTag(x.datum), 7)) })).planned.find((p) => p.id === x.id);
    await (neu ? zeigeEinheit(neu) : dialog.close());
  });
  await tue(null, () => zeigeIst(x, ist, istBox, zu));
}

/// Plan und Ist nebeneinander, dazu die Wahl, welche Aktivitaet gemeint ist.
async function zeigeIst(x, ist, box, zu) {
  if (x.datum > tagText(new Date()) && !x.activity_id) return;
  const tag = alsTag(x.datum);
  const [a, um] = await Promise.all([x.activity_id ? invoke('activity_detail', { id: x.activity_id }) : null, invoke('calendar_range', { from: tagText(plusTage(tag, -6)), to: tagText(plusTage(tag, 6)) })]);
  ist ??= um.done.find((d) => d.id === x.activity_id);
  if (ist) {
    const zeilen = [['Dauer', x.dauer_s ? dauer(x.dauer_s) : '–', dauer(ist.zeit_s)]];
    if (x.distanz_m || ist.distanz_m) zeilen.push(['Strecke', km(x.distanz_m) || '–', km(ist.distanz_m) || '–']);
    if (ist.distanz_m && ist.sport === 'running') zeilen.push(['Tempo', '–', tempoKm(ist.zeit_s / (ist.distanz_m / 1000))]);
    if (a?.eigen.empfinden) zeilen.push(['Wie es war', '–', empfundenText(a.eigen.empfinden)]);
    if (ist.puls) zeilen.push(['Puls im Schnitt', '–', String(ist.puls)]);
    if (x.einheit?.uebungen.length && a?.uebungen) zeilen.push(['Übungen', String(x.einheit.uebungen.length), String(a.uebungen.length)], ['Sätze', String(x.einheit.uebungen.reduce((s, u) => s + (u.saetze || 0), 0) || '–'), String(a.uebungen.reduce((s, u) => s + u.saetze.length, 0))]);
    box.append(el('h3', {}, 'Geplant und gemacht'), el('p', {}, symbol('haken', 'ok'), ` ${x.ersatz ? `Du hast dafür ${ist.art} gemacht. Das zählt genauso.` : abweichung(x, ist)}`), tabelleAus(['', 'Plan', 'Gemacht'], zeilen), el('p', {}, el('a', { href: '#aktivitaet/' + x.activity_id }, 'Ganze Auswertung ansehen')));
    box.querySelector('a[href^="#aktivitaet"]').onclick = () => $('#einheit-dialog').close();
  }
  const moeglich = um.done.filter((d) => d.sport === x.sport || d.id === x.activity_id || +montagVon(alsTag(d.datum)) === +montagVon(tag));
  if (!moeglich.length) return;
  const wahl = el('select', { id: 'einheit-ist' }, el('option', { value: 'auto' }, 'Automatisch zuordnen'), ...moeglich.map((d) => el('option', { value: d.id }, `${tagLang(d.datum)}: ${d.art}, ${dauer(d.zeit_s)}`)), el('option', { value: 'keine' }, 'Keine davon'));
  wahl.value = x.zuordnung === 'fest' ? x.activity_id : x.zuordnung;
  wahl.onchange = zu(() => aendere(() => invoke('calendar_match', { id: x.id, activity: wahl.value }), 'Zuordnung gespeichert.'));
  box.append(el('div', { className: 'zeile links' }, el('label', { htmlFor: 'einheit-ist' }, 'Dazu gehört diese Aktivität'), wahl));
}

// --- Von Hand planen und bearbeiten --------------------------------------------

function oeffneEintrag(x) {
  const f = $('#kal-form');
  f.eintrag = x;
  $('#kal-dialog-titel').textContent = x.id ? 'Einheit bearbeiten' : 'Einheit planen';
  $('#k-datum').value = x.datum;
  $('#k-sport').value = PLANBAR.some(([s]) => s === x.sport) ? x.sport : 'running';
  $('#k-titel').value = x.titel || '';
  $('#k-minuten').value = x.dauer_s ? Math.round(x.dauer_s / 60) : '';
  $('#k-text').value = x.beschreibung || '';
  $('#k-loeschen').hidden = !x.id;
  $('#kal-dialog').showModal();
}

function verdrahteKalender() {
  $('#plan-frei').onchange = (ev) => tue(null, async () => {
    await invoke('profile_save', { profile: { ...(await invoke('profile_get')), freie_tage: ev.target.checked } });
    await ladePlan();
    melde(ev.target.checked ? 'Die Einheiten gelten jetzt für die ganze Woche. Den Tag suchst du dir aus.' : 'Die Einheiten stehen wieder an festen Tagen.');
  });
  $('#k-sport').append(...PLANBAR.map(([v, n]) => el('option', { value: v }, n)));
  const blaettern = (n) => () => {
    const ab = kalStart || new Date();
    kalStart = !n ? null : kalAnsicht === 'monat' ? new Date(ab.getFullYear(), ab.getMonth() + n, 1) : plusTage(montagVon(ab), n * 28);
    tue(null, ladeKalender);
  };
  $('#kal-frueher').onclick = blaettern(-1);
  $('#kal-spaeter').onclick = blaettern(1);
  $('#kal-heute').onclick = blaettern(0);
  for (const r of document.querySelectorAll('[name=kal-ansicht]')) r.onchange = () => { kalAnsicht = r.value; tue(null, ladeKalender); };
  $('#kal-planen').onclick = () => oeffneEintrag({ datum: tagText(new Date()) });
  $('#k-loeschen').onclick = (ev) => tue(ev.currentTarget, async () => {
    await aendere(() => invoke('calendar_delete', { id: $('#kal-form').eintrag.id }), 'Eintrag gelöscht.');
    $('#kal-dialog').close();
  });
  $('#kal-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const alt = $('#kal-form').eintrag;
      const min = $('#k-minuten').value ? Number($('#k-minuten').value) : null, sport = $('#k-sport').value;
      // Der Aufbau passt nur, solange Sportart und Dauer gleich bleiben.
      const passt = alt.sport === sport && Math.round((alt.dauer_s || 0) / 60) === (min || 0);
      await aendere(() => invoke('calendar_save', { entry: { id: alt.id ?? null, datum: $('#k-datum').value, sport, titel: $('#k-titel').value, beschreibung: $('#k-text').value.trim() || null, dauer_s: min ? min * 60 : null,
        distanz_m: passt ? alt.distanz_m ?? null : null, status: alt.status === 'skipped' ? 'skipped' : 'planned', einheit: passt ? alt.einheit ?? null : null } }), 'Eintrag gespeichert.');
      $('#kal-dialog').close();
    });
  };
}
