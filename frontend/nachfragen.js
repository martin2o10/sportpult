// Nachfragen zu Werten, die nicht zum Ueblichen passen (plausibel.rs).

const zahlAusText = (t) => Number(String(t).trim().replace(/\.(?=\d{3}(\D|$))/g, '').replace(',', '.'));
function zeitAusText(t) {
  const z = String(t).trim().split(':').map(Number);
  return z.length > 1 && z.length < 4 && z.every((n) => Number.isFinite(n) && n >= 0) ? z.reduce((s, n) => s * 60 + n, 0) : NaN;
}
const tempoText = (sport, v) => (sport === 'rowing' ? `${uhrzeit(500 / v)} /500 m` : ['cycling', 'sup'].includes(sport) ? `${zahl(v * 3.6, 1)} km/h` : tempoKm(1000 / v));

/// Was auffaellt, was sonst ueblich ist und was sich korrigieren laesst.
const NACHFRAGE = {
  gewicht: { satz: (f) => `${f.uebung}: ${f.wdh ? `${f.wdh} × ` : ''}${kg(f.wert)} kg`, sonst: (f) => `Sonst waren es bei dieser Übung höchstens ${kg(f.vergleich)} kg.`, feld: 'Richtiges Gewicht in kg', alt: (w) => `${kg(w)} kg` },
  wiederholungen: { satz: (f) => `${f.uebung}: ${zahl(f.wert)} Wiederholungen${f.kg ? ` mit ${kg(f.kg)} kg` : ''}`, sonst: (f) => `Sonst waren es bei dieser Übung höchstens ${zahl(f.vergleich)}.`, feld: 'Richtige Zahl der Wiederholungen', alt: (w) => `${zahl(w)} Wiederholungen` },
  tempo: { satz: (f) => `${f.sport_name}: ${tempoText(f.sport, f.auffaellig)}`, sonst: (f) => `Das wären ${km(f.wert)} in ${uhrzeit(f.zeit_s)}. ${f.vergleich ? `Sonst war dein schnellstes Tempo ${tempoText(f.sport, f.vergleich)}.` : 'So schnell ist kaum jemand.'} War es eine andere Sportart, ändere sie bitte in Garmin.`, feld: 'Richtige Strecke in km', mal: 1000, alt: (w) => km(w) },
  strecke: { satz: (f) => `${f.sport_name}: ${km(f.wert)}`, sonst: (f) => `Sonst waren es höchstens ${km(f.vergleich)}.`, feld: 'Richtige Strecke in km', mal: 1000, alt: (w) => km(w) },
  dauer: { satz: (f) => `${f.sport_name}: ${uhrzeit(f.auffaellig)} Stunden`, sonst: (f) => `Sonst waren es höchstens ${uhrzeit(f.vergleich)}. Lief die Uhr vielleicht weiter?`, feld: 'Richtige Dauer (h:mm:ss)', zeit: true, alt: (w) => uhrzeit(w) },
  hoehenmeter: { satz: (f) => `${f.sport_name}: ${zahl(f.wert)} Höhenmeter`, sonst: (f) => `Sonst waren es höchstens ${zahl(f.vergleich)}.`, feld: 'Richtige Höhenmeter', alt: (w) => `${zahl(w)} Höhenmeter` },
  puls: { satz: (f) => `${f.sport_name}: Puls im Schnitt ${zahl(f.wert)}`, sonst: () => 'Das ist beim Training kaum möglich. Oft sitzt dann der Sensor nicht richtig.', feld: 'Richtiger Puls im Schnitt', alt: (w) => zahl(w) },
  puls_max: { satz: (f) => `${f.sport_name}: höchster Puls ${zahl(f.wert)}`, sonst: (f) => `${f.vergleich ? `Sonst waren es höchstens ${zahl(f.vergleich)}.` : 'Das ist kaum möglich.'} Oft sitzt dann der Sensor nicht richtig.`, feld: 'Richtiger höchster Puls', alt: (w) => zahl(w) },
};

/// Speichert die Antwort. "Rueckgaengig" stellt die Frage wieder.
async function beantworte(fragen, answer, value, text) {
  const ids = fragen.map((f) => f.id), laden = () => ansichten[aktuelleAnsicht()]();
  await invoke('doubt_answer', { ids, answer, value });
  await laden();
  melde(text, false, answer === 'offen' ? false : async () => {
    await invoke('doubt_answer', { ids, answer: 'offen', value: null });
    await laden();
  });
}

function nachfrageZeile(f, mitLink) {
  const n = NACHFRAGE[f.art];
  const box = el('div', { className: 'vermerk nachfrage' });
  const stand = () => {
    const korrigieren = el('button', { type: 'button', className: 'leise' }, 'Korrigieren');
    korrigieren.onclick = () => {
      const feld = el('input', { id: `n-${f.id}`, inputMode: n.zeit ? 'text' : 'decimal', autocomplete: 'off', required: true });
      const form = el('form', { className: 'zeile links' }, el('label', { htmlFor: feld.id }, n.feld), feld, el('button', {}, 'Speichern'), planKnopf('Abbrechen', stand, 'text'));
      form.onsubmit = (ev) => {
        ev.preventDefault();
        const w = n.zeit ? zeitAusText(feld.value) : zahlAusText(feld.value) * (n.mal || 1);
        if (!(w > 0)) return melde(n.zeit ? 'Bitte die Dauer so eintragen: 1:05:00' : 'Bitte eine Zahl eintragen.', true);
        tue(form.querySelector('button'), () => beantworte([f], 'korrigiert', w, `Korrigiert auf ${n.alt(w)}.${QUELLEN[f.quelle] ? ` In ${QUELLEN[f.quelle]} bleibt der alte Wert stehen.` : ''}`));
      };
      knoepfe.replaceWith(form);
      feld.focus();
    };
    const knoepfe = el('div', { className: 'zeile links' },
      planKnopf('Stimmt so', () => beantworte([f], 'stimmt', null, 'Alles klar, der Wert zählt wieder mit.'), 'leise'), korrigieren,
      planKnopf('Nicht werten', () => beantworte([f], 'nicht', null, 'Der Wert bleibt stehen, zählt aber nicht in Bestleistungen und Vergleichen.'), 'text'));
    box.replaceChildren(el('p', {}, el('b', {}, n.satz(f)), ', ', mitLink ? el('a', { href: '#aktivitaet/' + f.activity_id }, datum(f.start)) : datum(f.start)), el('p', { className: 'hinweis' }, n.sonst(f)), knoepfe);
  };
  stand();
  return box;
}

/// Auf "Heute": hoechstens drei auf einmal, die neuesten zuerst.
async function zeigeNachfragen(box) {
  const alle = await invoke('doubts_list', { id: null });
  box.hidden = !alle.length;
  if (!alle.length) return;
  const rest = alle.slice(3);
  box.replaceChildren(el('h2', {}, alle.length === 1 ? 'Stimmt dieser Wert?' : 'Stimmen diese Werte?'),
    el('p', { className: 'hinweis' }, 'Das passt nicht zu dem, was du sonst machst. Bis du antwortest, zählt es nicht in Bestleistungen und Vergleichen.'),
    ...alle.slice(0, 3).map((f) => nachfrageZeile(f, true)),
    rest.length ? el('details', {}, el('summary', {}, rest.length === 1 ? 'Eine weitere Frage' : `${zahl(rest.length)} weitere Fragen`), ...rest.map((f) => nachfrageZeile(f, true))) : '',
    alle.length > 1 ? planKnopf('Alle stimmen so', () => beantworte(alle, 'stimmt', null, `${zahl(alle.length)} Werte bestätigt. Sie zählen wieder mit.`), 'text') : '');
}

/// Auf der Seite einer Aktivitaet: offene Fragen und was er geantwortet hat.
async function nachfrageKarte(id) {
  const alle = await invoke('doubts_list', { id });
  const antwort = (f) => {
    const n = NACHFRAGE[f.art];
    const text = f.antwort === 'korrigiert' ? `Von dir korrigiert: ${n.alt(f.neu)} statt ${n.alt(f.wert)}${f.uebung ? ` (${f.uebung})` : ''}.` : `${n.satz(f)} zählt nicht in Bestleistungen und Vergleichen.`;
    return el('p', {}, text, ' ', planKnopf('Zurücknehmen', () => beantworte([f], 'offen', null, 'Zurückgenommen.'), 'text'));
  };
  const offen = alle.filter((f) => !f.antwort), fertig = alle.filter((f) => f.antwort && f.antwort !== 'stimmt');
  if (!offen.length && !fertig.length) return null;
  return el('div', { className: 'karte' }, offen.length ? el('h2', {}, offen.length === 1 ? 'Stimmt dieser Wert?' : 'Stimmen diese Werte?') : null,
    offen.length ? el('p', { className: 'hinweis' }, 'Bis du antwortest, zählt das nicht in Bestleistungen und Vergleichen.') : null, ...offen.map((f) => nachfrageZeile(f, false)), ...fertig.map(antwort));
}
