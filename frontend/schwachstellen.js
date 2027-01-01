// Seite "Schwachstellen" und die kurze Frage nach dem Training. Keine Diagnosen.

const SCHWACH_ART = [['schmerz', 'Schmerzen'], ['krampf', 'Krämpfe'], ['schwaeche', 'Wird schnell müde'], ['steif', 'Ist steif']];
const SCHWACH_STAERKE = ['Gar nicht', 'Leicht', 'Deutlich', 'Stark'];
const SCHWACH_STELLEN = ['Nacken', 'Schulter', 'Ellenbogen', 'Handgelenk', 'Rücken', 'Bauch', 'Hüfte', 'Gesäß', 'Oberschenkel', 'Oberschenkel hinten', 'Knie', 'Schienbein', 'Wade', 'Achillessehne', 'Fuß'];
const SCHWACH_WANN = ['von Anfang an', 'nach längerer Zeit', 'bei hohem Tempo', 'bergauf', 'bergab', 'bei schweren Gewichten', 'erst danach'];
const artWort = (a) => SCHWACH_ART.find(([k]) => k === a)?.[1] || '';

async function ladeSchwachstellen() {
  const s = await invoke('weak_list');
  const offen = s.liste.filter((x) => !x.schwachstelle.beendet).length;
  $('#schwach-satz').textContent = offen ? (offen === 1 ? 'Sportpult achtet auf eine Stelle und fragt nach passenden Trainings kurz nach.' : `Sportpult achtet auf ${offen} Stellen und fragt nach passenden Trainings kurz nach.`)
    : 'Zwickt es irgendwo oder macht etwas schnell schlapp? Trag es ein, dann achtet Sportpult darauf.';
  $('#schwach-liste').replaceChildren(...s.liste.map(schwachKarte));
  $('#schwach-plan').hidden = !s.liste.length;
  $('#schwach-im-plan').checked = s.im_plan;
  $('#btn-schwach-neu').className = s.liste.length ? 'leise' : '';
}

function schwachKarte({ schwachstelle: x, verlauf, satz, uebungen }) {
  const wo = [artWort(x.art), SCHWACH_STAERKE[x.staerke].toLowerCase(), x.sportarten.length ? `bei ${x.sportarten.map((s) => SPORTNAME[s] || 'Andere').join(', ')}` : '', x.wann.join(', ')].filter(Boolean).join(', ');
  const punkte = el('div', { className: 'schwachverlauf', role: 'img', 'aria-label': `Antworten: ${verlauf.map(([d, w]) => `${tagMonat(alsTag(d))} ${SCHWACH_STAERKE[w].toLowerCase()}`).join(', ')}` }, ...verlauf.map(([, w]) => el('i', { className: 'w' + w })));
  return el('article', { className: `karte${x.beendet ? ' ruht' : ''}` }, el('h2', {}, x.stelle), el('p', {}, wo), x.notiz ? el('p', { className: 'hinweis' }, x.notiz) : null,
    verlauf.length ? el('div', {}, punkte, el('p', {}, satz || `${4 - verlauf.length} weitere ${4 - verlauf.length === 1 ? 'Antwort' : 'Antworten'} nach dem Training, dann zeigt sich hier, ob es besser wird.`)) : x.beendet ? null : el('p', { className: 'hinweis' }, 'Nach dem nächsten passenden Training fragt Sportpult auf „Heute“, ob du es wieder gespürt hast.'),
    x.art === 'schmerz' && !x.beendet ? el('p', { className: 'hinweis' }, 'Bleiben die Schmerzen oder werden sie stärker, lass sie ärztlich oder physiotherapeutisch anschauen.') : null,
    uebungen.length ? el('div', {}, el('p', {}, 'Diese Übungen kräftigen die Stelle. Ein Klick fügt sie deinem nächsten Krafttraining hinzu:'), el('div', { className: 'zeile links' }, ...uebungen.map((u) => planKnopf(u.name, () => aendere(() => invoke('exercise_plan', { key: u.key }), (r) => `„${u.name}“ ist jetzt Teil von „${r.titel}“ am ${tagLang(r.datum)}.`), 'leise')))) : null,
    el('div', { className: 'zeile links' }, x.beendet ? null : planKnopf('Ändern', async () => oeffneSchwach(x), 'leise'),
      planKnopf(x.beendet ? 'Ist wieder da' : 'Ist weg', () => aendere(() => invoke('weak_end', { id: x.id, ended: !x.beendet }), x.beendet ? 'Sportpult achtet wieder darauf.' : 'Schön! Sportpult fragt nicht mehr danach.'), 'leise'),
      planKnopf('Löschen', () => aendere(() => invoke('weak_delete', { id: x.id }), 'Gelöscht, auch der Verlauf.'), 'leise')));
}

function oeffneSchwach(x = {}) {
  const f = $('#schwach-form');
  f.reset();
  f.alt = x;
  $('#schwach-titel').textContent = x.id ? 'Schwachstelle ändern' : 'Wo meldet sich dein Körper?';
  $('#s-stelle').value = x.stelle || '';
  $('#s-notiz').value = x.notiz || '';
  for (const r of f.querySelectorAll('[name=s-art]')) r.checked = r.value === x.art;
  for (const r of f.querySelectorAll('[name=s-staerke]')) r.checked = Number(r.value) === x.staerke;
  for (const r of f.querySelectorAll('[name=s-sport]')) r.checked = !!x.sportarten?.includes(r.value);
  for (const r of f.querySelectorAll('[name=s-wann]')) r.checked = !!x.wann?.includes(r.value);
  $('#schwach-dialog').showModal();
}

/// Kurze Frage auf "Heute", ein Klick genuegt.
async function zeigeSchwachFrage(box) {
  const q = await invoke('weak_question');
  box.hidden = !q;
  if (!q) return;
  const tag = q.datum === tagText(new Date()) ? 'heute' : q.datum === tagText(plusTage(new Date(), -1)) ? 'gestern' : `am ${tagName(q.datum)}`;
  box.replaceChildren(el('h2', {}, `${q.stelle}: Hast du ${tag} beim Training etwas gespürt?`), el('p', { className: 'hinweis' }, `${q.sport}, es geht um: ${artWort(q.art)}`),
    el('div', { className: 'zeile links' }, ...SCHWACH_STAERKE.map((t, i) => planKnopf(t, () => aendere(() => invoke('weak_answer', { id: q.id, activity: q.activity_id, date: q.datum, level: i }), 'Danke, notiert. Den Verlauf siehst du unter „Ich“, „Schwachstellen“.'), 'leise'))));
}

/// Hinweis in einer geplanten Einheit, die zu einer Schwachstelle passt.
async function schwachHinweis(x) {
  const s = (await invoke('weak_list')).liste.map((y) => y.schwachstelle).filter((y) => !y.beendet && (!y.sportarten.length || y.sportarten.includes(x.sport)));
  return s.length ? el('p', { className: 'vermerk' }, el('b', {}, `Achte auf: ${s.map((y) => y.stelle).join(', ')}. `), x.sport === 'strength' ? 'Fang leicht an und nimm Gewicht heraus, sobald du es spürst.' : 'Fang ruhig an und mach langsamer, sobald du es spürst.') : null;
}

function verdrahteSchwachstellen() {
  const wahl = (name, art, liste) => liste.map(([k, n]) => el('label', {}, el('input', { type: art, name, value: k, required: art === 'radio' }), ' ' + n));
  $('#s-art').append(...wahl('s-art', 'radio', SCHWACH_ART));
  $('#s-staerke').append(...wahl('s-staerke', 'radio', SCHWACH_STAERKE.map((t, i) => [i, t]).slice(1)));
  $('#s-sport').append(...wahl('s-sport', 'checkbox', PLANBAR.filter(([k]) => k !== 'other')));
  $('#s-wann').append(...wahl('s-wann', 'checkbox', SCHWACH_WANN.map((t) => [t, t])));
  $('#s-stellen').append(...SCHWACH_STELLEN.map((t) => el('option', { value: t })));
  $('#btn-schwach-neu').onclick = () => oeffneSchwach();
  const an = (name) => [...document.querySelectorAll(`[name=${name}]:checked`)].map((r) => r.value);
  $('#schwach-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const spot = { id: ev.target.alt.id ?? null, stelle: $('#s-stelle').value, art: an('s-art')[0], staerke: Number(an('s-staerke')[0]), sportarten: an('s-sport'), wann: an('s-wann'), notiz: $('#s-notiz').value || null };
      await aendere(() => invoke('weak_save', { spot }), 'Gespeichert. Sportpult achtet ab jetzt darauf.');
      $('#schwach-dialog').close();
    });
  };
  $('#schwach-im-plan').onchange = (ev) => tue(ev.target, async () => {
    await invoke('weak_plan_set', { on: ev.target.checked });
    melde(ev.target.checked ? 'Der nächste Auftrag an die KI enthält deine Schwachstellen.' : 'Die KI erfährt nichts von deinen Schwachstellen.');
  });
}
