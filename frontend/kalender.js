// Kalender: Geplantes und Erledigtes nebeneinander, ein Monat je Seite.

let kalenderMonat = null;
const PLANBAR = [['running', 'Laufen'], ['cycling', 'Rad'], ['rowing', 'Rudern'], ['strength', 'Kraft'], ['yoga', 'Yoga'], ['sup', 'SUP'], ['swimming', 'Schwimmen'], ['hiking', 'Wandern'], ['other', 'Andere']];

async function ladeKalender() {
  const heute = new Date();
  kalenderMonat ??= new Date(heute.getFullYear(), heute.getMonth(), 1);
  const m = kalenderMonat;
  const von = plusTage(m, -((m.getDay() + 6) % 7));
  const letzter = new Date(m.getFullYear(), m.getMonth() + 1, 0);
  const wochen = Math.ceil((Math.round((letzter - von) / 864e5) + 1) / 7);
  const bis = plusTage(von, wochen * 7 - 1);
  const d = await invoke('calendar_range', { from: tagText(von), to: tagText(bis) });
  if (kalenderMonat !== m) return;
  $('#kal-titel').textContent = `${MONATE[m.getMonth()]} ${m.getFullYear()}`;
  const zeilen = [];
  for (let w = 0; w < wochen; w++) {
    let geplant = 0, erledigt = 0;
    const zellen = [];
    for (let t = 0; t < 7; t++) {
      const tag = plusTage(von, w * 7 + t), k = tagText(tag);
      const p = d.planned.filter((e) => e.datum === k), e = d.done.filter((x) => x.datum === k);
      geplant += p.reduce((s, x) => s + (x.dauer_s || 0), 0);
      erledigt += e.reduce((s, x) => s + x.zeit_s, 0);
      const neu = el('button', { type: 'button', className: 'kal-neu', 'aria-label': `Einheit am ${tagMonat(tag)} planen` }, '+');
      neu.onclick = () => oeffneEintrag({ datum: k });
      zellen.push(el('td', { className: [tag.getMonth() !== m.getMonth() ? 'fremd' : '', k === tagText(heute) ? 'heute' : ''].join(' ').trim() },
        el('div', { className: 'kal-tag' }, el('span', {}, el('span', { className: 'nur-vorlesen' }, k === tagText(heute) ? 'Heute, ' : ''), String(tag.getDate())), neu),
        ...p.filter((x) => x.status !== 'done' || !x.activity_id).map((x) => geplantKnopf(x, k < tagText(heute))), ...e.map((x) => erledigtLink(x, p.find((y) => y.activity_id === x.id)))));
    }
    zellen.push(el('td', { className: 'kal-summe' }, erledigt ? el('b', {}, dauer(erledigt)) : '–', geplant ? el('small', {}, `geplant ${dauer(geplant)}`) : null));
    zeilen.push(el('tr', {}, ...zellen));
  }
  $('#kal-gitter').replaceChildren(el('table', { className: 'kalender' }, el('caption', { className: 'nur-vorlesen' }, $('#kal-titel').textContent),
    el('thead', {}, el('tr', {}, ...['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So', 'Woche'].map((t) => el('th', { scope: 'col' }, t)))), el('tbody', {}, ...zeilen)));
}

function geplantKnopf(x, vorbei) {
  const stand = x.status === 'skipped' ? 'ausgelassen' : x.status === 'done' ? 'erledigt' : vorbei ? 'nicht aufgezeichnet' : 'geplant';
  const b = el('button', { type: 'button', className: `kal-eintrag geplant ${x.status === 'skipped' ? 'aus' : ''}` }, sportzeichen(x.sport), el('span', {}, x.titel, el('small', {}, [x.dauer_s ? dauer(x.dauer_s) : '', stand].filter(Boolean).join(', '))));
  b.onclick = () => oeffneEintrag(x);
  return b;
}

function erledigtLink(x, plan) {
  return el('a', { className: 'kal-eintrag fertig', href: '#aktivitaet/' + x.id }, sportzeichen(x.sport),
    el('span', {}, plan ? plan.titel : x.art, el('small', {}, `${[dauer(x.zeit_s), km(x.distanz_m)].filter(Boolean).join(', ')}, erledigt`)), symbol('haken', 'ok'));
}

function oeffneEintrag(x) {
  const f = $('#kal-form');
  f.eintrag = x;
  $('#kal-dialog-titel').textContent = x.id ? 'Geplante Einheit' : 'Einheit planen';
  $('#k-datum').value = x.datum;
  $('#k-sport').value = PLANBAR.some(([s]) => s === x.sport) ? x.sport : 'running';
  $('#k-titel').value = x.titel || '';
  $('#k-minuten').value = x.dauer_s ? Math.round(x.dauer_s / 60) : '';
  $('#k-text').value = x.beschreibung || '';
  $('#k-aus').checked = x.status === 'skipped';
  $('#k-aus').parentElement.hidden = !x.id;
  $('#k-loeschen').hidden = !x.id;
  $('#kal-dialog').showModal();
}

function verdrahteKalender() {
  $('#k-sport').append(...PLANBAR.map(([v, n]) => el('option', { value: v }, n)));
  const blaettern = (n) => () => {
    kalenderMonat = n ? new Date(kalenderMonat.getFullYear(), kalenderMonat.getMonth() + n, 1) : null;
    tue(null, ladeKalender);
  };
  $('#kal-frueher').onclick = blaettern(-1);
  $('#kal-spaeter').onclick = blaettern(1);
  $('#kal-heute').onclick = blaettern(0);
  $('#kal-planen').onclick = () => oeffneEintrag({ datum: tagText(new Date()) });
  $('#k-loeschen').onclick = (ev) => tue(ev.currentTarget, async () => {
    await invoke('calendar_delete', { id: $('#kal-form').eintrag.id });
    $('#kal-dialog').close();
    await ladeKalender();
    melde('Eintrag gelöscht.');
  });
  $('#kal-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const alt = $('#kal-form').eintrag;
      await invoke('calendar_save', { entry: { id: alt.id ?? null, datum: $('#k-datum').value, sport: $('#k-sport').value, titel: $('#k-titel').value, beschreibung: $('#k-text').value.trim() || null,
        dauer_s: $('#k-minuten').value ? Number($('#k-minuten').value) * 60 : null, distanz_m: alt.distanz_m ?? null, status: $('#k-aus').checked ? 'skipped' : 'planned' } });
      $('#kal-dialog').close();
      await ladeKalender();
      melde('Eintrag gespeichert.');
    });
  };
}
