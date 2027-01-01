// Seite "Übungen": Uebung der Woche, Katalog mit Anleitung und was der Nutzer
// nicht mag. Die Zeichnungen kommen aus figuren.js.

/// Zeichnung, Schritte, Fehler und Video zu einer Uebung aus dem Katalog.
function anleitung(u) {
  return [uebungsBild(u), el('ol', { className: 'anleitung-schritte' }, ...u.schritte.map((t) => el('li', {}, t))),
    el('p', {}, el('b', {}, 'Achte darauf:')), el('ul', {}, ...u.fehler.map((t) => el('li', {}, t))),
    planKnopf('Video dazu suchen (öffnet YouTube)', () => invoke('exercise_video', { key: u.key }), 'text')];
}

const einplanen = (u) => planKnopf('In mein nächstes Krafttraining', () => aendere(() => invoke('exercise_plan', { key: u.key }), (r) => `„${u.name}“ ist jetzt Teil von „${r.titel}“ am ${tagLang(r.datum)}, mit zwei Sätzen.`));
const GEWICHT = (u) => (u.gewicht ? 'mit Gewicht' : 'ohne Gewicht');

/// Karte auf "Heute": Bild, ein Satz, ein Knopf.
async function zeigeWochenUebung(box) {
  const w = await invoke('exercise_week'), u = w.uebung;
  box.hidden = false;
  box.replaceChildren(el('h2', {}, `Übung der Woche: ${u.name}`), uebungsBild(u), el('p', {}, u.warum),
    el('div', { className: 'zeile links' }, planKnopf('So geht sie', async () => { location.hash = '#uebungen'; }, 'leise'), w.im_plan ? el('span', { className: 'bestaetigt' }, symbol('haken'), 'Steht in deinem Plan') : null));
}

let uebungenAlle = false;

// --- Fokus ------------------------------------------------------------------------

const MUSKELGRUPPEN = ['Beine', 'Hüfte', 'Waden', 'Rumpf', 'Brust', 'Schultern', 'Rücken', 'Arme'];
const GERAETE_NAMEN = { 'sz-stange': 'SZ-Stange', kasten: 'Kasten oder Stufe', ohne: 'Ohne Geräte' };
const geraetName = (g) => GERAETE_NAMEN[g] || g[0].toUpperCase() + g.slice(1);

const imFokus = (u, f) => (!f.bereich || u.bereich === f.bereich)
  && (!f.geraet || (f.geraet === 'ohne' ? !u.geraete.length : u.geraete.flat().includes(f.geraet)));

/// Zwei Auswahlfelder. Was zusammen keine Uebung ergibt, laesst sich nicht waehlen.
function zeigeFokus(l) {
  const f = l.fokus, da = l.uebungen.filter((x) => x.passt && !x.gesperrt).map((x) => x.uebung);
  const zahlText = (n) => `${n} ${n === 1 ? 'Übung' : 'Übungen'}`;
  const fuelle = (id, feld, egal, werte, name) => {
    const s = $(id);
    s.replaceChildren(el('option', { value: '' }, egal), ...werte.map((w) => {
      const n = da.filter((u) => imFokus(u, { ...f, [feld]: w })).length;
      return el('option', { value: w, disabled: !n && f[feld] !== w }, `${name(w)} (${n ? zahlText(n) : 'keine Übung'})`);
    }));
    s.value = f[feld];
    s.onchange = () => tue(null, async () => {
      const neu = { ...f, [feld]: s.value };
      try {
        await aendere(() => invoke('exercise_focus', { focus: neu }), neu.bereich || neu.geraet ? 'Dein Fokus ist gespeichert.' : 'Die Übungen sind wieder gemischt.');
      } catch (e) { s.value = f[feld]; throw e; }
    });
  };
  fuelle('#fokus-bereich', 'bereich', 'Alle gemischt', MUSKELGRUPPEN, (w) => w);
  fuelle('#fokus-geraet', 'geraet', 'Alles, was ich habe', [...l.ausruestung, 'ohne'], geraetName);
  const n = da.filter((u) => imFokus(u, f)).length;
  $('#fokus-satz').textContent = !f.bereich && !f.geraet ? 'Ohne Fokus sind die Übungen gemischt, und zwei von drei helfen dir beim Laufen.'
    : n ? `Zu deinem Fokus ${n === 1 ? 'passt eine Übung' : `passen ${n} Übungen`}. ${n === 1 ? 'Sie bleibt, bis du etwas anderes wählst.' : 'Jede Woche kommt eine davon, danach beginnt die Reihe von vorn.'}`
      : 'Zu deinem Fokus gibt es gerade keine Übung, die du magst. Deshalb sind die Vorschläge gemischt.';
}

async function ladeUebungen() {
  const [w, l, wuensche] = await Promise.all([invoke('exercise_week'), invoke('exercises_list'), invoke('exercise_wishes')]);
  const u = w.uebung;
  $('#uebung-woche').replaceChildren(el('h2', {}, `Übung der Woche: ${u.name}`), el('p', {}, `${u.warum} Sie geht ${GEWICHT(u)}. Mach ${u.saetze} Sätze mit ${u.wiederholungen}${/Sekunden/.test(u.wiederholungen) ? '' : ' Wiederholungen'}${u.je_seite ? ' je Seite' : ''}.`), ...anleitung(u),
    el('div', { className: 'zeile links' }, w.im_plan ? el('span', { className: 'bestaetigt' }, symbol('haken'), 'Steht in deinem Plan') : einplanen(u)), el('p', { className: 'hinweis' }, 'Jeden Montag kommt eine neue Übung, die zu deiner Ausrüstung passt.'));
  zeigeFokus(l);
  const gewaehlt = l.fokus.bereich || l.fokus.geraet;
  $('#uebung-liste-titel').textContent = gewaehlt ? 'Übungen zu deinem Fokus' : 'Alle Kraftübungen';
  const zeige = l.uebungen.filter((x) => (uebungenAlle || x.passt) && !x.gesperrt && imFokus(x.uebung, l.fokus));
  const fehlen = l.uebungen.filter((x) => !x.passt && imFokus(x.uebung, l.fokus)).length;
  $('#uebung-liste').replaceChildren(...MUSKELGRUPPEN.map((b) => {
    const da = zeige.filter((x) => x.uebung.bereich === b);
    return da.length ? el('section', {}, el('h3', {}, b), ...da.map(({ uebung: x, passt }) => {
      const d = el('details', { className: 'uebung' }, el('summary', {}, el('b', {}, x.name), el('small', {}, ` ${[GEWICHT(x), x.laufen ? 'hilft beim Laufen' : '', passt ? '' : 'Gerät fehlt dir'].filter(Boolean).join(', ')}`)));
      // Die Zeichnungen entstehen erst beim Aufklappen.
      d.ontoggle = () => { if (d.open && d.children.length === 1) d.append(el('p', {}, x.warum), ...anleitung(x), el('div', { className: 'zeile links' }, einplanen(x), planKnopf('Mag ich nicht', () => aendere(() => invoke('exercise_dislike', { name: x.name }), `„${x.name}“ kommt in keinen Plan mehr.`), 'leise'))); };
      return d;
    })) : '';
  }));
  $('#uebung-alle-zeile').hidden = !fehlen;
  $('#uebung-alle').checked = uebungenAlle;
  const fest = wuensche.filter((x) => !x.gesperrt && (x.saetze || x.wiederholungen || x.gewicht_kg)), weg = wuensche.filter((x) => x.gesperrt);
  const zeile = (x, text, knopf, fn, meldung) => el('li', { className: 'zeile' }, el('span', {}, el('b', {}, x.name), text ? ` ${text}` : ''), planKnopf(knopf, () => aendere(fn, meldung), 'leise'));
  $('#uebung-wuensche').hidden = !fest.length && !weg.length;
  $('#uebung-wuensche').replaceChildren(el('h2', {}, 'Was du festgelegt hast'),
    ...(weg.length ? [el('h3', {}, 'Mag ich nicht'), el('ul', { className: 'wunschliste' }, ...weg.map((x) => zeile(x, '', 'Wieder erlauben', () => invoke('exercise_allow', { name: x.name }), `„${x.name}“ darf wieder in deinen Plan.`)))] : []),
    ...(fest.length ? [el('h3', {}, 'Immer so'), el('ul', { className: 'wunschliste' }, ...fest.map((x) => zeile(x, mengeText({ ...x, wiederholungen: x.wiederholungen || '' }), 'Nicht mehr festlegen', () => invoke('exercise_wish_remove', { name: x.name }), `Bei „${x.name}“ entscheidet wieder der Plan.`)))] : []));
}

function verdrahteUebungen() {
  $('#uebung-alle').onchange = (ev) => { uebungenAlle = ev.target.checked; tue(null, ladeUebungen); };
  invoke('exercises_list').then((l) => $('#a-uebung-namen').replaceChildren(...new Set([...l.uebungen.map((x) => x.uebung.name), ...UEBUNGEN])).valueOf()).catch(() => {});
}
