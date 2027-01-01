// "Mein Plan": Ziel und Rahmen, Phasen, Kalender, Feedback und immer genau ein
// naechster Schritt. Der Schritt steht in der Datenbank und ueberlebt darum den
// Seitenwechsel und das Schliessen der App.

let planStand = null;
let planErstelltSeit = null;
/// Letzte Antwort, die nicht ganz lesbar war, mit Text und Ergebnis.
let planAbgelehnt = null;
const HERKUNFT = { claude: 'von der KI', eingefuegt: 'eingefügt', bearbeitet: 'von dir bearbeitet' };
const zeitpunkt = (iso) => new Date(iso).toLocaleString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }) + ' Uhr';
const hatKey = () => !!verbindungen.claude?.connected;
const aktiveZiele = (ziele) => ziele.filter((z) => z.status === 'active');
const stundenText = (p) => (p.stunden_von || p.stunden_bis ? `${[...new Set([p.stunden_von, p.stunden_bis].filter(Boolean))].map((h) => zahl(h, h % 1 ? 1 : 0)).join(' bis ')} Stunden pro Woche` : '');

const planKnopf = (text, fn, klasse = '') => {
  const b = el('button', { type: 'button', className: klasse }, text);
  b.onclick = () => tue(b, fn);
  return b;
};

async function ladePlan() {
  const [s, ziele, profil, wochen] = await Promise.all([invoke('plan_state'), invoke('goals_list'), invoke('profile_get'), invoke('weeks_overview', { weeks: 8 })]);
  planStand = { ...s, ziele: aktiveZiele(ziele), profil, trainiert: wochen.some((w) => w.dauer_s > 0) };
  const da = !!s.plan;
  zeigeWeg();
  zeigeAbschnitt();
  zeigeOffeneWoche();
  zeigeRat();
  zeigePlanSchritt();
  for (const id of ['#feedback', '#btn-feedback', '#plan-mehr']) $(id).hidden = !da;
  $('#plan-kalender').hidden = !da && !s.letzter_tag;
  zeigeFeedback();
  zeigeAenderungen();
  zeigeUeberPlan();
  await ladePlanWochen();
  setzeVorgabe();
}

// --- Kopf ---------------------------------------------------------------------

/// Ziel und Weg in einer Karte: zugeklappt Ziel, Phase und ein Balken.
function zeigeWeg() {
  const { ziele, profil: p } = planStand, box = $('#plan-weg');
  const heute = tagText(new Date());
  const kommend = ziele.filter((z) => z.target_date >= heute).sort((a, b) => a.target_date.localeCompare(b.target_date));
  const ohneTermin = ziele.filter((z) => !z.target_date);
  box.hidden = !ziele.length;
  if (box.hidden) return;
  const phasen = planStand.abschnitte;
  const zuerst = kommend[0] || ohneTermin[0] || ziele[0];
  const weite = (x) => Math.max(1, alsTag(x.bis) - alsTag(x.von)) / 864e5;
  const balken = phasen.length ? el('span', { className: 'wegbalken', 'aria-hidden': 'true' }, ...phasen.map((x) => {
    // Vergangenes ist gefuellt, die laufende Phase bis heute.
    const anteil = Math.max(0, Math.min(1, (alsTag(heute) - alsTag(x.von)) / 864e5 / weite(x)));
    const voll = el('i', {}), teil = el('span', {}, voll);
    voll.style.width = `${anteil * 100}%`;
    teil.style.flexGrow = weite(x);
    return teil;
  })) : null;
  const zeile = [stundenText(p), p.einheiten ? `${p.einheiten} Einheiten pro Woche` : ''].filter(Boolean).join(', ');
  box.replaceChildren(el('summary', {}, el('h2', {}, zuerst.title), el('span', { className: 'kurztext immer' }, zuerst.target_date >= heute ? wannZiel(zuerst) : ''), balken),
    ...kommend.map((z) => el('p', { className: 'zielzeile' }, symbol('flagge'), el('span', {}, el('b', {}, z.title), ` ${bisZiel(z)}`))),
    ...ohneTermin.map((z) => el('p', { className: 'zielzeile' }, symbol('ziele'), el('span', {}, el('b', {}, z.title)))),
    el('p', { className: 'zeile' }, el('span', { className: 'hinweis' }, zeile || 'Noch keine Zeit pro Woche angegeben.'), el('a', { href: '#ziele' }, 'Ziel und Zeit ändern')));
}

const wannZiel = (z) => bisZiel(z).split(',')[0];

function bisZiel(z) {
  const tage = Math.round((alsTag(z.target_date) - new Date().setHours(0, 0, 0, 0)) / 864e5);
  const wie = tage === 0 ? 'heute' : tage === 1 ? 'morgen' : tage < 21 ? `in ${tage} Tagen` : `in ${Math.floor(tage / 7)} Wochen`;
  return `${wie}, am ${datum(z.target_date + 'T00:00')}`;
}

const laufenderAbschnitt = (phasen) => { const heute = tagText(new Date()); return phasen.find((p) => p.bis >= heute) || phasen.at(-1); };
const wochenZahl = (tage) => { const n = Math.max(1, Math.round(tage / 7)); return `${n} ${n === 1 ? 'Woche' : 'Wochen'}`; };
const tageBis = (von, bis) => Math.round((alsTag(bis) - alsTag(von)) / 864e5) + 1;

/// Woran du gerade arbeitest und was danach kommt, in ganzen Saetzen.
function zeigeAbschnitt() {
  const box = $('#plan-abschnitt'), phasen = planStand.abschnitte, heute = tagText(new Date());
  box.hidden = !planStand.plan;
  if (box.hidden) return;
  const p = laufenderAbschnitt(phasen);
  if (!p || p.bis < heute) {
    const wunsch = 'Bitte teile den Weg bis zu meinem Ziel in Trainingsabschnitte ein und beschreibe je Abschnitt, was bei Ausdauer und Kraft dran ist, auch mit Wiederholungen.';
    const schon = neuesFeedback().some((f) => f.text === wunsch);
    return box.replaceChildren(el('h2', {}, 'Dein Trainingsabschnitt'), el('p', {}, phasen.length ? 'Der letzte Trainingsabschnitt deines Plans ist vorbei.' : 'In deinem Plan steht nicht, wie er sich bis zu deinem Ziel aufteilt. Die KI kann das ergänzen.'),
      schon ? el('p', { className: 'hinweis' }, 'Der Wunsch ist vorgemerkt. Oben auf der Seite kommt er in den Plan.') : planKnopf('Abschnitte ergänzen lassen', async () => {
        await invoke('feedback_add', { text: wunsch, week: null });
        await ladePlan();
        $('#plan-schritt').scrollIntoView({ block: 'center' });
        melde('Vorgemerkt. Oben auf der Seite kommt der Wunsch in den Plan.');
      }, 'leise'));
  }
  const spaeter = phasen.slice(phasen.indexOf(p) + 1);
  const wann = p.von > heute ? `Ab ${tagMonat(alsTag(p.von))} für ${wochenZahl(tageBis(p.von, p.bis))}` : tageBis(heute, p.bis) < 7 ? `Noch bis ${tagLang(p.bis)}` : `Die nächsten ${wochenZahl(tageBis(heute, p.bis))}, bis ${tagMonat(alsTag(p.bis))}`;
  const woche = p.typische_woche.length ? `${p.typische_woche.join(', ')}${p.stunden_pro_woche ? `, zusammen etwa ${zahl(p.stunden_pro_woche, p.stunden_pro_woche % 1 ? 1 : 0)} Stunden` : ''}` : '';
  box.replaceChildren(el('h2', {}, `${p.von > heute ? 'Als Nächstes' : 'Jetzt'}: ${p.name}`), el('p', { className: 'wann' }, wann), p.schwerpunkt ? el('p', {}, p.schwerpunkt) : '',
    el('dl', { className: 'inhalt' }, ...[['Ausdauer', p.ausdauer], ['Kraft', p.kraft], ['Typische Woche', woche]].filter(([, t]) => t).flatMap(([n, t]) => [el('dt', {}, n), el('dd', {}, t)])),
    ...(spaeter.length ? [el('details', {}, el('summary', {}, `Danach: ${spaeter.map((x) => x.name).join(', ')}`), el('ol', { className: 'danach' }, ...spaeter.map((x) => el('li', {}, el('span', { className: 'dauer' }, wochenZahl(tageBis(x.von, x.bis))),
      el('span', {}, el('b', {}, x.name), el('small', {}, `ab ${tagMonat(alsTag(x.von))}`), el('span', {}, [x.schwerpunkt, x.kraft && `Kraft: ${x.kraft}`].filter(Boolean).join(' ')))))))] : []));
}

/// Was diese Woche offen blieb und ob der Plan noch zum Training passt.
function zeigeOffeneWoche() {
  const box = $('#plan-woche'), { offen, abweichend } = planStand.woche;
  const kennung = offen.map((o) => o.id).join(',');
  const fragen = abweichend && !naechsteAufgabe() && merker.lesen('abweichung') !== tagText(montagVon(new Date()));
  const zeigen = offen.length && merker.lesen('woche-offen') !== kennung;
  box.hidden = !zeigen && !fragen;
  if (box.hidden) return;
  const teile = [];
  if (zeigen) {
    const alle = async () => {
      await aendere(async () => { for (const o of offen) await (o.auf ? invoke('calendar_move', { id: o.id, to: o.auf }) : invoke('calendar_skip', { id: o.id, skip: true })); }, 'Der Rest der Woche ist angepasst.');
    };
    const lassen = async () => { merker.merken('woche-offen', kennung); box.hidden = true; await ladePlan(); };
    teile.push(el('h2', {}, offen.length === 1 ? 'Eine Einheit ist offen geblieben' : `${offen.length} Einheiten sind offen geblieben`),
      el('p', {}, 'Das ist in Ordnung. So passt der Rest der Woche gut zusammen:'),
      el('ul', { className: 'termine' }, ...offen.map((o) => el('li', {}, sportzeichen(o.sport), el('span', {}, el('b', {}, o.titel), ` vom ${tagName(o.datum)} `, el('b', {}, o.auf ? `auf ${o.auf === tagText(new Date()) ? 'heute' : tagName(o.auf)} verschieben` : 'ausfallen lassen'), el('small', {}, o.grund))))),
      el('div', { className: 'zeile links' }, planKnopf('So übernehmen', alle), planKnopf('Nichts ändern', lassen, 'leise')),
      el('p', { className: 'hinweis' }, 'Du hast doch trainiert? Klick unten auf die Einheit und dann auf „Erledigt“, oder wähle dort die passende Aktivität.'));
  }
  if (fragen) {
    teile.push(el('h2', {}, 'Du trainierst zurzeit anders als geplant'),
      el('p', {}, 'Dein Training zählt trotzdem voll. Wenn du magst, richtet die KI die nächsten Wochen danach, was du wirklich machst.'),
      el('div', { className: 'zeile links' }, planKnopf('Plan darauf abstimmen', async () => {
        await invoke('feedback_add', { text: 'Ich habe zuletzt oft anders trainiert als geplant. Bitte richte die nächsten Wochen danach, was ich wirklich gemacht habe.', week: null });
        await ladePlan();
        $('#plan-schritt').scrollIntoView({ block: 'center' });
      }), planKnopf('Plan so lassen', async () => { merker.merken('abweichung', tagText(montagVon(new Date()))); await ladePlan(); }, 'leise')));
  }
  box.replaceChildren(...teile);
}

// --- Der naechste Schritt -------------------------------------------------------

const AUFGABE = {
  neu: ['Deinen Plan erstellen', 'Plan erstellen lassen', 'Dein Plan'],
  anpassen: ['Dein Feedback in den Plan bringen', 'Plan mit diesem Feedback anpassen', 'Dein angepasster Plan'],
  weiter: ['Die nächsten vier Wochen planen', 'Nächste vier Wochen planen', 'Dein fortgesetzter Plan'],
  umwandeln: ['Deinen Plan in einen Kalender umwandeln', 'In Kalender umwandeln', 'Dein Plan als Kalender'],
};

const neuesFeedback = () => {
  const ab = tagText(montagVon(new Date()));
  return planStand.feedback.filter((f) => !f.plan_id && !f.beendet_at && (!f.woche || f.woche >= ab));
};

/// Was als Naechstes dran ist: Art der Aufgabe oder null.
function naechsteAufgabe() {
  const s = planStand;
  if (s.vorschlag) return 'vorschlag';
  if (!s.ziele.length && s.offen?.art !== 'umwandeln') return s.plan && !neuesFeedback().length ? null : 'ziel';
  if (s.offen) return s.offen.art;
  if (!s.plan) return 'neu';
  if (neuesFeedback().length) return 'anpassen';
  if (!s.plan.in_einheiten) return 'umwandeln';
  const bald = tagText(plusTage(new Date(), 7));
  return !s.letzter_tag || s.letzter_tag < bald ? 'weiter' : null;
}

/// Meldung fuer die Uebersicht: was los ist, was zu tun ist, Knopf und eine
/// Kennung zum Ausblenden. Null, wenn nichts zu tun ist.
function offenerSchritt() {
  const offen = planStand.woche.offen.map((o) => o.id).join(',');
  const a = naechsteAufgabe() || (offen && merker.lesen('woche-offen') !== offen ? 'woche' : null);
  if (!a || a === 'ziel' || (!planStand.plan && a !== 'vorschlag')) return null;
  if (planErstelltSeit) return null;
  const wartet = a !== 'vorschlag' && planStand.offen && !hatKey();
  const vorbei = !planStand.letzter_tag || planStand.letzter_tag < tagText(new Date());
  const [text, tun, knopf] = wartet ? ['Die Antwort der KI fehlt noch.', 'Hol sie aus claude.ai und füge sie unter „Plan“ ein. Dort kannst du auch abbrechen.', 'Antwort einfügen'] : {
    anpassen: ['Dein Feedback ist noch nicht im Plan.', 'Unter „Plan“ lässt du es in den Plan einarbeiten.', 'Plan anpassen'],
    umwandeln: ['Dein Plan steht noch nicht im Kalender.', 'Bisher ist er nur ein Text. Unter „Plan“ machst du daraus einzelne Einheiten.', 'Zur Umwandlung'],
    woche: ['Diese Woche ist noch etwas offen.', 'Unter „Plan“ steht, wie der Rest der Woche gut zusammenpasst.', 'Vorschlag ansehen'],
    weiter: [vorbei ? 'Im Kalender stehen keine Einheiten mehr.' : 'Dein Plan endet bald.', 'Unter „Plan“ lässt du die nächsten vier Wochen planen.', 'Nächste Wochen planen'],
    neu: ['Ein neuer Plan ist angefangen.', 'Unter „Plan“ machst du ihn fertig.', 'Weitermachen'],
    vorschlag: ['Dein neuer Plan ist fertig.', 'Schau ihn dir an. Er gilt erst, wenn du ihn übernimmst.', 'Plan ansehen'],
  }[a];
  // Kommt etwas Neues dazu, aendert sich die Kennung und die Meldung erscheint wieder.
  const kennung = [a, planStand.plan?.id, planStand.vorschlag?.seit, planStand.offen?.seit, a === 'weiter' && vorbei, ...(a === 'woche' ? [offen] : []), ...neuesFeedback().map((f) => f.id)].join('|');
  return { text, tun, knopf, kennung };
}

function zeigePlanSchritt() {
  const box = $('#plan-schritt'), art = naechsteAufgabe();
  box.hidden = !art;
  if (!art) return box.replaceChildren();
  if (art === 'vorschlag') return box.replaceChildren(...vorschlagSchritt());
  if (art === 'ziel') return box.replaceChildren(...ersteSchritte(1));
  if (planErstelltSeit) return box.replaceChildren(titel('Die KI schreibt gerade'), feedbackNeu(), el('p', { id: 'plan-laeuft' }));
  if (planStand.offen && !hatKey()) return box.replaceChildren(...warteSchritt(art));
  if (art === 'neu' && !planStand.plan) return box.replaceChildren(...ersteSchritte(3));
  box.replaceChildren(titel(AUFGABE[art][0]), feedbackNeu(), ...einleitung(art), auftragKnopf(art), ...(planAbgelehnt ? [fehlerKasten()] : []), wohin());
}

const titel = (t) => el('h2', { tabIndex: -1 }, t);

function einleitung(art) {
  if (art === 'anpassen') return [el('p', {}, hatKey() ? 'Ein Klick genügt. Die KI schreibt den Plan um und du siehst ihn dir an, bevor er gilt.' : 'Der Plan ändert sich erst, wenn die KI dein Feedback eingearbeitet hat. Das sind drei kurze Schritte, Sportpult führt dich durch.')];
  if (art === 'umwandeln') {
    const n = planStand.aus_text;
    if (planStand.ist_antwort) return [el('p', {}, 'Dein eingefügter Text ist schon ein fertiger Plan von der KI. Sportpult kann ihn sofort eintragen.'),
      planKnopf('In den Kalender eintragen', async () => ergebnis(await invoke('plan_reuse', { id: planStand.plan.id }), planStand.fassungen[0].text)), el('p', { className: 'hinweis' }, 'Klappt das nicht, lass ihn dir von der KI neu schreiben:')];
    return [el('p', {}, 'Dein eingefügter Plan ist noch Fließtext. Die KI überträgt ihn in einzelne Einheiten mit Aufbau und Übungen, ohne ihn inhaltlich zu ändern. Der Text bleibt unter „Frühere Fassungen“ erhalten.'),
      n ? el('p', {}, `Ohne KI geht es auch: Sportpult hat im Text ${n} kommende ${n === 1 ? 'Einheit' : 'Einheiten'} mit Tag und Sportart gefunden, allerdings ohne Aufbau. `,
        planKnopf('Direkt eintragen', async () => ergebnis(await invoke('plan_reuse', { id: planStand.plan.id })), 'text')) : null].filter(Boolean);
  }
  if (art === 'weiter') return [el('p', {}, `${planStand.letzter_tag ? `Genau geplant ist bis ${tagLang(planStand.letzter_tag)}.` : 'Im Kalender stehen keine Einheiten mehr.'} Für die nächsten vier Wochen schaut die KI auch darauf, was du zuletzt wirklich gemacht hast.`)];
  return [el('p', {}, 'Die KI schreibt einen ganz neuen Plan. Er ersetzt die kommenden Einheiten, was du selbst eingetragen hast, bleibt.')];
}

function wohin() {
  return el('p', { className: 'hinweis' }, 'An die KI (Claude von Anthropic) gehen deine Ziele, dein Rahmen, dein Feedback, die letzten acht Trainingswochen und deine Notizen dazu. Strava-Daten gehen nie mit.');
}

/// Mit API-Key ein Klick, sonst kopieren und die Seite der KI oeffnen.
function auftragKnopf(art) {
  return hatKey() ? planKnopf(AUFGABE[art][1], () => direktErstellen(art)) : planKnopf('Auftrag kopieren und claude.ai öffnen', () => kopieren(art));
}

async function kopieren(art) {
  // Erst kopieren: Der Browser darf fehlen, der Auftrag nicht.
  await navigator.clipboard.writeText(await invoke('plan_prompt', { kind: art }));
  planAbgelehnt = null;
  await ladePlan();
  $('#plan-schritt h2').focus({ preventScroll: true });
  try {
    await invoke('open_link', { ziel: 'claude' });
  } catch {
    melde('Der Auftrag ist kopiert, aber der Browser ließ sich nicht öffnen. Öffne claude.ai bitte selbst.', true);
  }
}

async function direktErstellen(art) {
  planErstelltSeit = Date.now();
  planAbgelehnt = null;
  zeigePlanSchritt();
  zeigePlanLaeuft();
  try {
    const [r, text] = await invoke('plan_generate', { kind: art });
    planErstelltSeit = null;
    await ergebnis(r, text);
  } finally {
    planErstelltSeit = null;
    if (aktuelleAnsicht() === 'plan') await ladePlan();
  }
}

function zeigePlanLaeuft() {
  const p = $('#plan-laeuft');
  if (!planErstelltSeit) return;
  if (p) p.textContent = `Seit ${uhrzeit((Date.now() - planErstelltSeit) / 1000)} min. Das dauert meist einige Minuten, du kannst solange andere Seiten ansehen.`;
  setTimeout(zeigePlanLaeuft, 1000);
}

/// Ohne API-Key: sichtbar warten, bis die Antwort eingefuegt ist.
function warteSchritt(art) {
  const feld = el('textarea', { id: 'plan-antwort', rows: 4, 'aria-describedby': 'plan-antwort-hilfe' });
  const pruefen = planKnopf('Antwort übernehmen', () => uebernehmen(feld.value));
  // Nach dem Einfuegen ist nichts mehr zu tun.
  feld.addEventListener('paste', () => setTimeout(() => feld.value.trim().length > 40 && pruefen.click()));
  if (planAbgelehnt) feld.value = planAbgelehnt.text;
  const seit = planStand.offen.seit ? ` (${zeitpunkt(planStand.offen.seit)})` : '';
  return [titel(`${AUFGABE[art][0]}: Die Antwort der KI fehlt noch`), feedbackNeu(), el('ol', { className: 'planschritte' },
    el('li', { className: 'fertig' }, el('h3', {}, 'Auftrag kopiert'), el('p', {}, `Er liegt in der Zwischenablage${seit}. `, planKnopf('Noch einmal kopieren', async () => { await navigator.clipboard.writeText(await invoke('plan_prompt', { kind: art })); melde('Der Auftrag ist wieder in der Zwischenablage.'); }, 'text'))),
    el('li', { className: 'dran' }, el('h3', {}, 'In claude.ai einfügen und abschicken'), el('p', {}, 'Klick dort in das Textfeld, drück Strg + V und dann Enter. Warte, bis die Antwort fertig ist. ', planKnopf('claude.ai öffnen', () => invoke('open_link', { ziel: 'claude' }), 'text'))),
    el('li', { className: 'dran' }, el('h3', {}, 'Antwort kopieren und hier einfügen'), el('p', { id: 'plan-antwort-hilfe' }, 'Kopiere die ganze Antwort mit dem Kopieren-Zeichen darunter, klick in dieses Feld und drück Strg + V. Sportpult zeigt dir den Plan dann zum Ansehen.'),
      el('label', { htmlFor: 'plan-antwort' }, 'Antwort der KI'), feld, ...(planAbgelehnt ? [fehlerKasten()] : []),
      el('div', { className: 'zeile links' }, pruefen, planKnopf('Abbrechen', async () => { await invoke('plan_request_cancel'); planAbgelehnt = null; await ladePlan(); melde('Abgebrochen. An deinem Plan hat sich nichts geändert.'); }, 'leise')))),
  el('p', { className: 'hinweis' }, 'Du kannst die Seite wechseln oder Sportpult schließen, dieser Schritt bleibt stehen. Der Umweg ist nötig, weil Sportpult ohne API-Key nicht selbst auf die KI zugreifen darf. Mit einem Key unter ', el('a', { href: '#verbindungen' }, 'Einstellungen'), ' entfällt er.')];
}

async function uebernehmen(text, trotzdem = false) {
  await ergebnis(await invoke('plan_answer', { content: text, partial: trotzdem }), text);
}

async function ergebnis(r, text) {
  if (r.vorschlag) {
    planAbgelehnt = null;
    if (aktuelleAnsicht() !== 'plan') return melde('Dein neuer Plan ist fertig. Unter „Plan“ kannst du ihn ansehen und übernehmen.');
    await ladePlan();
    window.scrollTo(0, 0);
    return $('#plan-schritt h2').focus({ preventScroll: true });
  }
  if (r.gespeichert) {
    planAbgelehnt = null;
    return fertigMelden(r);
  }
  planAbgelehnt = { ...r, text };
  if (aktuelleAnsicht() !== 'plan') return melde('Die Antwort der KI ließ sich nicht ganz lesen. Unter „Plan“ steht, was fehlt.', true);
  await ladePlan();
  $('#plan-fehler').focus();
}

async function fertigMelden(r) {
  if (aktuelleAnsicht() === 'plan') {
    await ladePlan();
    window.scrollTo(0, 0);
  }
  melde(r.einheiten ? `Dein Plan ist da: ${r.einheiten} ${r.einheiten === 1 ? 'Einheit steht' : 'Einheiten stehen'} im Kalender.` : 'Gespeichert. Im Kalender steht dafür keine neue Einheit.');
}

function fehlerKasten() {
  const a = planAbgelehnt;
  return el('div', { id: 'plan-fehler', className: 'fehlerkasten', role: 'alert', tabIndex: -1 }, el('h3', {}, symbol('achtung'), 'Das ließ sich nicht ganz lesen'),
    el('ul', {}, ...a.fehler.slice(0, 6).map((f) => el('li', {}, f)), ...(a.fehler.length > 6 ? [el('li', {}, `und ${a.fehler.length - 6} weitere Stellen.`)] : [])),
    el('p', {}, 'Gespeichert ist noch nichts, dein bisheriger Plan gilt weiter.', hatKey() ? '' : ' Kopiere die Bitte um Korrektur, füge sie im selben Gespräch in claude.ai ein und hol die neue Antwort hierher.'),
    el('div', { className: 'zeile links' }, hatKey() ? null : planKnopf('Bitte um Korrektur kopieren', async () => { await navigator.clipboard.writeText(a.korrektur); melde('Kopiert. Füge sie im selben Gespräch in claude.ai ein.'); }),
      a.einheiten ? planKnopf(`Nur die ${a.einheiten} lesbaren Einheiten übernehmen`, () => uebernehmen(a.text, true), 'leise') : null));
}

/// Beim ersten Mal: drei Schritte, der aktuelle ist hervorgehoben.
function ersteSchritte(dran) {
  const { ziele, profil: p } = planStand;
  const rahmen = !!(stundenText(p) || p.einheiten);
  if (dran === 3 && !rahmen) dran = 2;
  const li = (n, t, ...inhalt) => el('li', { className: n < dran ? 'fertig' : n === dran ? 'dran' : '', ...(n === dran ? { 'aria-current': 'step' } : {}) }, el('h3', {}, t), ...inhalt);
  const angabe = (name, wert) => el('li', {}, el('b', {}, `${name}: `), wert || 'keine Angabe');
  return [titel('In drei Schritten zu deinem Plan'), el('p', {}, 'Am Ende steht ein Kalender mit klaren Einheiten, der zu deinem Ziel und deiner Woche passt.'), el('ol', { className: 'planschritte' },
    li(1, 'Dein Ziel', ziele.length ? el('p', {}, ziele.map((z) => z.title).join(', '), '. ', el('a', { href: '#ziele' }, 'Ändern')) : el('a', { href: '#ziele', className: 'knopf' }, 'Ziel eintragen')),
    li(2, 'Deine Zeit und Ausrüstung', dran < 2 ? el('p', {}, 'Wie viele Stunden du hast, was du an Geräten hast und was nicht geht.')
      : rahmen ? el('ul', { className: 'grundlage' }, angabe('Zeit', [stundenText(p), p.einheiten ? `${p.einheiten} Einheiten` : ''].filter(Boolean).join(', ')), angabe('Ausrüstung', p.ausruestung), angabe('Einschränkungen', p.einschraenkungen), angabe('Wünsche', p.sonstiges),
        angabe('Bisheriges Training', planStand.trainiert ? 'aus deinen Aktivitäten der letzten acht Wochen' : 'noch nichts geladen, die KI beginnt dann vorsichtig'), el('li', {}, el('a', { href: '#ziele/rahmen' }, 'Ändern')))
        : el('a', { href: '#ziele/rahmen', className: 'knopf' }, 'Zeit und Ausrüstung angeben')),
    li(3, 'Plan erstellen', ...(dran < 3 ? [el('p', {}, 'Die KI macht daraus Phasen bis zum Ziel und genaue Einheiten für vier Wochen.')]
      : [el('p', {}, hatKey() ? 'Die KI schreibt den Plan, und du siehst ihn dir an, bevor er gilt.' : 'Sportpult hat den Auftrag an die KI schon geschrieben. Du fügst ihn in claude.ai nur ein und holst die Antwort hierher.'), auftragKnopf('neu'), ...(planAbgelehnt ? [fehlerKasten()] : []), wohin()]))),
  el('p', {}, 'Du hast schon einen fertigen Plan? ', planKnopf('Eigenen Plan einfügen', eigenerPlan, 'text'))];
}

// --- Feedback -------------------------------------------------------------------

function feedbackStatus(f) {
  const offen = planStand.offen;
  if (f.beendet_at) return ['ruht', 'gilt nicht mehr'];
  if (f.plan_id) return ['drin', `im Plan vom ${zeitpunkt(f.plan_vom)} berücksichtigt`];
  if (f.woche && f.woche < tagText(montagVon(new Date()))) return ['ruht', 'nicht mehr nötig, die Woche ist vorbei'];
  if (offen?.feedback.includes(f.id)) return ['wartet', planErstelltSeit ? 'bei der KI, sie schreibt gerade' : 'kopiert, wartet auf die Antwort der KI'];
  return ['neu', 'neu, noch nicht im Plan'];
}

const nochOffen = (f) => ['neu', 'wartet'].includes(feedbackStatus(f)[0]);

function feedbackEintrag(f) {
  const [klasse, text] = feedbackStatus(f);
  const weg = f.beendet_at ? null : planKnopf(f.plan_id ? 'Gilt nicht mehr' : 'Löschen', async () => {
    await aendere(() => invoke('feedback_remove', { id: f.id }), f.plan_id ? 'Beim nächsten Anpassen gilt dieses Feedback nicht mehr.' : 'Feedback gelöscht.');
  }, 'text');
  weg?.setAttribute('aria-label', `${weg.textContent}: ${f.text.slice(0, 40)}`);
  return el('li', { className: klasse }, el('div', { className: 'zeile' }, el('time', { dateTime: f.created_at }, zeitpunkt(f.created_at)), el('span', { className: `schild ${klasse}` }, symbol(klasse === 'drin' ? 'haken' : 'neutral'), text)),
    el('p', {}, f.text), f.woche ? el('small', {}, `Gilt nur für die Woche ab ${tagMonat(alsTag(f.woche))}.`) : null, f.antwort ? el('p', { className: 'antwort' }, el('b', {}, 'Antwort der KI: '), f.antwort) : null, weg);
}

/// Neues Feedback steht beim naechsten Schritt, nicht versteckt darunter.
function feedbackNeu() {
  const neu = planStand.feedback.filter(nochOffen);
  return neu.length ? el('ul', { className: 'feedbackliste' }, ...neu.map(feedbackEintrag)) : '';
}

function zeigeFeedback() {
  const alt = planStand.feedback.filter((f) => !nochOffen(f)), neu = planStand.feedback.length - alt.length;
  $('#feedback-alt').replaceChildren(...alt.map(feedbackEintrag));
  $('#feedback-frueher').hidden = !alt.length;
  const drin = alt.filter((f) => f.plan_id && !f.beendet_at).length;
  $('#feedback-kurz').textContent = [neu ? `${neu} noch nicht im Plan` : '', drin ? `${drin} im Plan berücksichtigt` : ''].filter(Boolean).join(', ') || 'Sag, was am Plan nicht passt';
}

/// Oeffnet das Feedback mit Bezug auf eine Einheit.
function feedbackZu(x) {
  feedbackVorgabe = `Zu „${x.titel}“ am ${tagLang(x.datum)}: `;
  if (aktuelleAnsicht() === 'plan') setzeVorgabe();
  else location.hash = '#plan';
}
let feedbackVorgabe = '';

function setzeVorgabe() {
  if (!feedbackVorgabe) return;
  const f = $('#plan-feedback');
  if ($('#feedback').hidden) melde('Feedback kannst du geben, sobald du einen Plan hast.');
  else {
    $('#feedback').open = true;
    f.value = feedbackVorgabe;
    f.scrollIntoView({ block: 'center' });
    f.focus({ preventScroll: true });
  }
  feedbackVorgabe = '';
}

/// Ziel oder Rahmen geaendert: Das ist auch Feedback, damit der Weg derselbe ist.
async function rahmenGeaendert() {
  const s = await invoke('plan_state');
  const text = 'Ich habe Ziel oder Rahmen geändert. Bitte stimm den Plan darauf ab.';
  if (!s.plan || s.feedback.some((f) => !f.plan_id && f.text === text)) return !!s.plan;
  await invoke('feedback_add', { text, week: null });
  return true;
}

/// Eine Zeile. Einmal aufgeklappt gilt sie als gelesen und fehlt beim naechsten Besuch.
function zeigeAenderungen() {
  const p = planStand.plan, box = $('#plan-geaendert');
  const liste = p?.aenderungen || [], ki = p?.struktur?.aenderungen || [];
  // Beim ersten Plan ist alles neu, das sagt nichts.
  const gelesen = merker.lesen('plan-gelesen') === String(p?.id);
  box.hidden = !p || gelesen || planStand.fassungen.length < 2 || !(liste.some((a) => a.art !== 'neu') || ki.length);
  if (box.hidden) return;
  const WORT = { neu: 'Neu', entfallen: 'Entfällt', verschoben: 'Verschoben', geaendert: 'Geändert' };
  const zeile = (a) => el('li', {}, sportzeichen(a.sport), el('span', {}, el('b', {}, `${WORT[a.art]}: `), `${tagLang(a.datum)}, ${a.titel}`, a.text ? el('small', {}, a.text) : null));
  const n = liste.length;
  box.open = false;
  box.ontoggle = () => { if (box.open) merker.merken('plan-gelesen', p.id); };
  box.replaceChildren(klappKopf('Dein Plan wurde angepasst', n ? `${n} ${n === 1 ? 'Einheit hat' : 'Einheiten haben'} sich geändert` : 'im Kalender ist alles gleich geblieben'),
    ki.length ? el('ul', {}, ...ki.map((t) => el('li', {}, t))) : '', n ? el('ul', { className: 'termine' }, ...liste.map(zeile)) : '');
}

// --- Weniger Wichtiges --------------------------------------------------------------

function zeigeUeberPlan() {
  const { plan: p, hinweise } = planStand;
  $('#plan-geprueft').hidden = !hinweise.length;
  const achtung = hinweise.filter((h) => h.ton === 'achtung').length;
  $('#plan-geprueft').replaceChildren(klappKopf('Von Sportpult geprüft', achtung ? `${achtung} ${achtung === 1 ? 'Hinweis' : 'Hinweise'}` : 'alles in Ordnung'), el('ul', { className: 'geprueft' }, ...hinweise.map((h) => el('li', {}, symbol(h.ton === 'gut' ? 'haken' : 'achtung', h.ton === 'gut' ? 'ok' : 'warnung'), el('span', {}, el('span', { className: 'nur-vorlesen' }, h.ton === 'gut' ? 'In Ordnung: ' : 'Beachten: '), h.text)))),
    hinweise.some((h) => h.ton === 'achtung') ? el('p', { className: 'hinweis' }, 'Wenn dich etwas davon stört, schreib es als Feedback.') : '');
  if (!p) return;
  const s = p.struktur;
  // Bleibt sichtbar, solange die Einheiten nur aus einem Text stammen.
  $('#btn-plan-umwandeln').hidden = !!s?.phasen.length;
  const punkte = (t, l) => (l?.length ? [el('h3', {}, t), el('ul', {}, ...l.map((x) => el('li', {}, x)))] : []);
  $('#plan-ueber').replaceChildren(el('p', { className: 'hinweis' }, `Fassung vom ${zeitpunkt(p.created_at)}, ${HERKUNFT[p.origin]}.`), s?.kurzfassung ? el('p', {}, s.kurzfassung) : '', ...punkte('Angenommen hat die KI', s?.annahmen), ...punkte('Wann du den Plan anpassen solltest', s?.anpassen_wenn));
  $('#plan-fassungen').replaceChildren(...planStand.fassungen.map((f, i) => {
    const text = el('div', { className: 'plantext' });
    const d = el('details', {}, el('summary', {}, `${zeitpunkt(f.created_at)}, ${HERKUNFT[f.origin]}${i ? '' : ' (gilt jetzt)'}`), text);
    d.ontoggle = () => {
      if (!d.open || text.children.length) return;
      text.replaceChildren(...planBausteine(f.text), ...(i ? [planKnopf('Diese Fassung wieder verwenden', async () => {
        if (await frage('Frühere Fassung verwenden?', 'Ihre kommenden Einheiten ersetzen die jetzigen im Kalender. Dein jetziger Plan bleibt in der Liste und lässt sich genauso zurückholen.', 'Fassung verwenden')) fertigMelden(await invoke('plan_reuse', { id: f.id }));
      }, 'leise')] : []));
    };
    return d;
  }));
}

/// Zeigt die gaengigen Zeichen aus KI-Antworten (#, -, **) als Gliederung.
function planBausteine(text) {
  const fett = (zeile) => zeile.split(/\*\*(.+?)\*\*/).map((t, i) => (i % 2 ? el('b', {}, t) : t));
  const out = [];
  let liste = null;
  for (const roh of text.split('\n')) {
    const zeile = roh.trim();
    const punkt = zeile.match(/^[-*•]\s+(.*)/);
    if (punkt) {
      if (!liste) out.push((liste = el('ul', {})));
      liste.append(el('li', {}, ...fett(punkt[1])));
      continue;
    }
    liste = null;
    const titel = zeile.match(/^#{1,6}\s+(.*)/);
    if (titel) out.push(el('h3', {}, titel[1].replaceAll('**', '')));
    else if (zeile && !/^[-*_]{3,}$/.test(zeile)) out.push(el('p', {}, ...fett(zeile)));
  }
  return out;
}

const eigenerPlan = async () => $('#eigen-dialog').showModal();

function verdrahtePlan() {
  $('#btn-feedback').onclick = () => {
    $('#feedback').open = true;
    $('#feedback').scrollIntoView({ block: 'start' });
    $('#plan-feedback').focus({ preventScroll: true });
  };
  const gilt = () => document.querySelector('[name=gilt]:checked').value;
  for (const r of document.querySelectorAll('[name=gilt]')) r.onchange = () => ($('#woche-vorlagen').hidden = !gilt());
  for (const b of document.querySelectorAll('#woche-vorlagen button')) {
    b.onclick = () => {
      const f = $('#plan-feedback');
      f.value = f.value.trim() ? `${f.value.trim()} ${b.textContent}.` : b.textContent + '.';
      f.focus();
    };
  }
  $('#feedback-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      await invoke('feedback_add', { text: $('#plan-feedback').value, week: gilt() || null });
      // Ein schon kopierter Auftrag kennt das neue Feedback nicht.
      const veraltet = planStand.offen && !hatKey();
      ev.target.reset();
      $('#woche-vorlagen').hidden = true;
      await ladePlan();
      $('#feedback').open = merker.lesen('klapp-feedback') === 'auf';
      window.scrollTo(0, 0);
      $('#plan-schritt h2')?.focus({ preventScroll: true });
      melde(veraltet ? 'Gespeichert. Der kopierte Auftrag kennt es noch nicht: Kopiere ihn noch einmal, oder bring es danach in den Plan.' : 'Feedback gespeichert. Hier steht, wie es in den Plan kommt.');
    });
  };
  $('#btn-plan-neu').onclick = (ev) => tue(ev.currentTarget, async () => {
    if (!planStand.ziele.length) throw 'Trag zuerst ein Ziel ein.';
    if (!(await frage('Ganz neuen Plan erstellen?', 'Für kleinere Wünsche reicht Feedback. Ein neuer Plan ersetzt alle kommenden Einheiten, sobald er da ist. Bis dahin bleibt alles, wie es ist.', 'Neuen Plan erstellen'))) return;
    await (hatKey() ? direktErstellen('neu') : kopieren('neu'));
    window.scrollTo(0, 0);
  });
  $('#btn-plan-umwandeln').onclick = (ev) => tue(ev.currentTarget, async () => {
    await (hatKey() ? direktErstellen('umwandeln') : kopieren('umwandeln'));
    window.scrollTo(0, 0);
  });
  $('#btn-plan-eigen-oeffnen').onclick = eigenerPlan;
  $('#eigen-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const r = await invoke('plan_own', { content: $('#plan-eigen-text').value });
      $('#eigen-dialog').close();
      if (r.vorschlag) { $('#plan-eigen-text').value = ''; return ergebnis(r, ''); }
      if (!r.gespeichert) return melde(`Der Plan ist noch nicht gespeichert. ${r.fehler[0]} Dein Text steht noch im Feld.`, true);
      $('#plan-eigen-text').value = '';
      await ladePlan();
      window.scrollTo(0, 0);
      melde(r.einheiten ? `Plan gespeichert. ${r.einheiten} Einheiten stehen im Kalender.` : 'Plan gespeichert. Tage mit Sportart hat Sportpult darin nicht gefunden, die KI kann ihn aber umwandeln.');
    });
  };
  $('#btn-plan-text').onclick = (ev) => tue(ev.currentTarget, async () => {
    await navigator.clipboard.writeText(planStand.fassungen[0].text.replaceAll('**', ''));
    melde('Plan als Text kopiert.');
  });
  $('#btn-plan-datei').onclick = (ev) => tue(ev.currentTarget, async () => melde('Gespeichert unter ' + (await invoke('plan_export'))));
}
