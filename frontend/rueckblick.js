// Jahresrueckblick: ein Satz, ein Bild, das Besondere. Zahlen aus
// crates/analysis/src/rueckblick.rs.

let rueckblickJahr = null;

async function ladeRueckblick() {
  const jahre = await invoke('years_overview'), box = $('#rueckblick-inhalt');
  if (!jahre.length) return box.replaceChildren(nochNichts('Hier siehst du später, was du in einem Jahr alles geschafft hast.'));
  // Im Januar ist das alte Jahr spannender als die ersten Tage des neuen.
  const frisch = new Date().getMonth() === 0 && jahre[0].jahr === new Date().getFullYear() && jahre[1];
  const j = jahre.find((x) => x.jahr === rueckblickJahr) || frisch || jahre[0];
  rueckblickJahr = j.jahr;
  const laeuft = j.jahr === new Date().getFullYear(), std = (s) => `${zahl(s / 3600)} ${Math.round(s / 3600) === 1 ? 'Stunde' : 'Stunden'}`;
  const wahl = el('div', { className: 'zeile links jahreswahl', role: 'group', 'aria-label': 'Jahr' }, ...jahre.map((x) => {
    const b = planKnopf(String(x.jahr), async () => { rueckblickJahr = x.jahr; await ladeRueckblick(); $('.jahreswahl [aria-pressed=true]').focus(); }, 'leise');
    b.setAttribute('aria-pressed', x === j);
    return b;
  }));
  const diff = j.vorher_s ? j.zeit_s - j.vorher_s : 0;
  const vergleich = !j.vorher_s ? '' : Math.abs(diff) < 1800 ? `Das ist fast genau so viel wie ${j.jahr - 1}${laeuft ? ' bis zum selben Tag' : ''}.` : `Das sind ${std(Math.abs(diff))} ${diff > 0 ? 'mehr' : 'weniger'} als ${j.jahr - 1}${laeuft ? ' bis zum selben Tag' : ''}.`;
  const bester = j.monate_s.indexOf(Math.max(...j.monate_s));
  const rekord = (r, wert, name) => r && el('a', { className: 'karte besonderes', href: '#aktivitaet/' + r.id }, sportzeichen(r.sport), el('span', {}, el('b', {}, wert), el('small', {}, `${name} am ${tagMonat(alsTag(r.datum))}`)));
  const fest = (zeichen, wert, name) => el('div', { className: 'karte besonderes' }, symbol(zeichen), el('span', {}, el('b', {}, wert), el('small', {}, name)));
  box.replaceChildren(wahl,
    el('div', { className: 'karte jahressatz' }, el('h2', {}, laeuft ? `${j.jahr} hast du bisher ${std(j.zeit_s)} trainiert.` : `${j.jahr} hast du ${std(j.zeit_s)} trainiert.`), el('p', {}, vergleich),
      figur('Monat für Monat', '', balkendiagramm({ titel: 'Trainingszeit je Monat', beschriftung: (i) => MONATE[i].slice(0, 3), lang: (i) => [MONATE[i], dauer(j.monate_s[i])], werte: j.monate_s.map((s) => ({ running: s / 3600 })), reihen: [['running', 'Stunden']], text: (v) => zahl(v, v % 1 && v < 10 ? 1 : 0), hoehe: 210 }),
        { stufe: 'h3', tabelle: [['Monat', 'Zeit'], () => j.monate_s.map((s, i) => [MONATE[i], dauer(s)])] }),
      el('p', { className: 'hinweis' }, `Dein stärkster Monat war der ${MONATE[bester]}.`)),
    el('div', { className: 'besonderheiten' },
      fest('kalender', `${zahl(j.tage)} ${j.tage === 1 ? 'Tag' : 'Tage'}`, `mit Training, zusammen ${zahl(j.einheiten)} ${j.einheiten === 1 ? 'Einheit' : 'Einheiten'}`),
      j.wochen_am_stueck > 1 ? fest('haken', `${j.wochen_am_stueck} Wochen`, 'am Stück jede Woche trainiert') : '',
      j.distanz_m > 1000 ? fest('analyse', `${zahl(j.distanz_m / 1000)} km`, 'zurückgelegt') : '',
      j.hoehenmeter >= 100 ? fest('hoch', `${zahl(j.hoehenmeter)} m`, 'bergauf') : '',
      rekord(j.laengster_lauf, km(j.laengster_lauf?.wert), 'Längster Lauf') || '', rekord(j.laengste_einheit, dauer(j.laengste_einheit?.wert || 0), 'Längste Einheit') || ''),
    el('details', { className: 'karte klapp' }, el('summary', {}, el('h2', {}, 'Nach Sportart')), zeilenbalken(j.sportarten.map((s) => ({ name: SPORTNAME[s.sport] || 'Andere', unter: `${zahl(s.einheiten)} ${s.einheiten === 1 ? 'Einheit' : 'Einheiten'}${s.distanz_m > 1000 ? `, ${zahl(s.distanz_m / 1000)} km` : ''}`, wert: s.zeit_s, farbe: farbgruppe(s.sport), text: dauer(s.zeit_s) })))),
    el('p', {}, planKnopf('Als Bild teilen', async () => {
      document.querySelector('[name=t-inhalt][value=jahr]').checked = true;
      teilen.inhalt = 'jahr';
      teilen.zurueck = new Date().getFullYear() - j.jahr;
      location.hash = '#teilen';
    }, 'leise')));
}
