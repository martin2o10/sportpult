// Vergleicht die Rechnung von Sportpult mit den Werten von Garmin, auf Knopfdruck.

function verdrahteVergleich() {
  const knopf = $('#btn-vergleich'), box = $('#vergleich-ergebnis');
  knopf.onclick = () => tue(knopf, async () => {
    box.replaceChildren(el('p', { role: 'status' }, 'Sportpult liest deine Originaldateien. Das dauert bis zu einer Minute.'));
    try {
      zeigeVergleich(box, await invoke('garmin_compare'));
    } catch (e) {
      box.textContent = '';
      throw e;
    }
  });
}

function zeigeVergleich(box, r) {
  if (!r.zeilen.length) return box.replaceChildren(el('p', {}, 'Dafür sind noch zu wenige Originaldateien von Garmin geladen. Versuch es später noch einmal.'));
  const prozent = (n) => (n < 0.05 ? '0 %' : `${zahl(n, 1)} %`);
  const name = (n) => (n === 'VO2max' ? begriff('vo2max', n) : n === 'Belastung' ? begriff('belastung', n) : n) || n;
  const zeile = (z) => el('tr', { title: `${zahl(z.anzahl)} Einheiten verglichen, neun von zehn liegen unter ${prozent(z.meist)}` },
    el('th', { scope: 'row' }, name(z.name)), el('td', {}, z.urteil), el('td', {}, prozent(z.typisch)));
  const teile = [
    el('p', {}, `Verglichen mit ${zahl(r.einheiten)} Einheiten aus den letzten zwei Jahren:`),
    el('div', { className: 'rollen' }, el('table', {},
      el('thead', {}, el('tr', {}, ...['Wert', 'Ergebnis', 'Übliche Abweichung'].map((t) => el('th', { scope: 'col' }, t)))),
      el('tbody', {}, ...r.zeilen.map(zeile)))),
  ];
  const da = (n) => r.zeilen.some((z) => z.name.startsWith(n));
  if (da('Bestzeit')) teile.push(el('p', { className: 'hinweis' }, 'Bei Bestzeiten zählt Sportpult Pausen mit, Garmin nicht.'));
  if (da('Belastung')) teile.push(el('p', { className: 'hinweis' }, 'Die Belastung hat bei Garmin eine andere Skala. Verglichen wird deshalb, ob beide deine Einheiten ähnlich gewichten.'));
  teile.push(el('p', { className: 'hinweis' }, 'Auch Garmin schätzt manche Werte nur. Eine Abweichung heißt also nicht, dass Sportpult falsch liegt.'));
  box.replaceChildren(...teile);
}
