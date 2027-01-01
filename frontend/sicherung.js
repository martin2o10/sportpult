// Datensicherung: von Hand und automatisch (automatik.rs).

const SICHERUNG_ARTEN = [['training', 'Trainings und Auswertungen'], ['gesundheit', 'Gesundheitswerte'], ['plan', 'Ziele, Plan und Angaben zu dir'], ['originale', 'Originaldateien von Garmin (braucht am meisten Platz)']];
const INTERVALLE = [['taeglich', 'Jeden Tag'], ['woechentlich', 'Jede Woche'], ['monatlich', 'Jeden Monat']];

async function ladeSicherung() {
  const [letzte, s] = await Promise.all([invoke('backup_last'), invoke('backup_auto_get')]);
  $('#sicherung-stand').textContent = letzte ? `Letzte Sicherung ${vor(letzte)}` : 'Noch keine Sicherung gespeichert';
  zeigeAutomatik(s);
}

function zeigeAutomatik(s) {
  const e = s.einstellung, box = $('#auto-sicherung');
  const speichern = async (neu, text) => {
    try {
      const bytes = await invoke('backup_auto_set', { settings: { ...e, ...neu } });
      melde(bytes ? `${text} Eine Sicherung ist schon gespeichert (${groesse(bytes)}).` : text);
    } finally {
      await ladeSicherung();
    }
  };
  const ordnerWaehlen = async (text) => {
    const ordner = await invoke('backup_auto_folder');
    if (ordner) await speichern({ an: true, ordner }, text);
  };
  if (!e.an) {
    return box.replaceChildren(el('h3', {}, 'Automatisch sichern'), el('p', {}, 'Wähle einmal einen Ordner, am besten auf einer anderen Festplatte oder in deiner Cloud. Danach sichert Sportpult von selbst, solange es läuft.'),
      planKnopf('Automatische Sicherung einrichten', () => (e.ordner ? speichern({ an: true }, 'Automatische Sicherung eingeschaltet.') : ordnerWaehlen('Automatische Sicherung eingerichtet.'))));
  }
  const wahl = el('select', { id: 'auto-intervall' }, ...INTERVALLE.map(([k, n]) => el('option', { value: k }, n)));
  wahl.value = e.intervall;
  wahl.onchange = () => tue(wahl, () => speichern({ intervall: wahl.value }, 'Gespeichert.'));
  const haken = SICHERUNG_ARTEN.map(([k, n]) => {
    const h = el('input', { type: 'checkbox', checked: e.arten[k] });
    h.onchange = () => tue(h, () => speichern({ arten: { ...e.arten, [k]: h.checked } }, 'Auswahl gespeichert.'));
    return el('label', { className: 'haken-zeile' }, h, ' ' + n);
  });
  const heute = tagText(new Date());
  const stand = s.fehler ? el('p', { className: 'vermerk' }, el('b', {}, 'Die letzte Sicherung hat nicht geklappt. '), s.fehler, ' Sportpult versucht es jede Stunde wieder.')
    : el('p', {}, s.zuletzt ? `Zuletzt gesichert ${vor(s.zuletzt)}. ` : '', s.naechste ? `Nächste Sicherung: ${s.naechste <= heute ? 'heute' : datum(s.naechste)}.` : '');
  box.replaceChildren(el('h3', {}, 'Automatisch sichern'), stand,
    el('p', { className: 'pfad' }, 'Ordner: ', el('b', {}, e.ordner)),
    el('div', { className: 'zeile links' }, el('label', { htmlFor: 'auto-intervall' }, 'Wie oft?'), wahl),
    el('fieldset', { className: 'auto-arten' }, el('legend', {}, 'Was soll gesichert werden?'), ...haken),
    el('p', { className: 'hinweis' }, `Die neuesten ${s.behalten} Sicherungen bleiben im Ordner, ältere automatische löscht Sportpult.`),
    el('div', { className: 'zeile links' }, planKnopf('Jetzt sichern', async () => {
      const bytes = await invoke('backup_auto_now').finally(ladeSicherung);
      melde(`Gesichert (${groesse(bytes)}).`);
    }, 'leise'), planKnopf('Anderer Ordner', () => ordnerWaehlen('Ordner geändert.'), 'leise'), planKnopf('Ausschalten', () => speichern({ an: false }, 'Automatische Sicherung ausgeschaltet. Vorhandene Sicherungen bleiben.'), 'text')));
}

/// Auf "Heute", wenn seit Tagen keine Sicherung mehr klappt.
async function zeigeSicherungFehlt(box) {
  const s = await invoke('backup_auto_get');
  box.hidden = !s.dringend;
  if (!s.dringend) return;
  box.replaceChildren(el('h2', {}, 'Die automatische Sicherung klappt nicht'), el('p', {}, s.fehler), el('a', { href: '#verbindungen', className: 'knopf' }, 'Zu den Einstellungen'));
}

function verdrahteSicherung() {
  $('#btn-sicherung').onclick = (ev) => tue(ev.currentTarget, async () => {
    const r = await invoke('backup_create');
    if (!r) return;
    await ladeSicherung();
    melde(`Sicherung gespeichert: ${r.path} (${groesse(r.bytes)})`);
  });
  $('#btn-zurueckspielen').onclick = (ev) => tue(ev.currentTarget, async () => {
    const r = await invoke('backup_choose');
    if (!r) return;
    const wo = nutzer.users.length > 1 ? `bei ${aktiverNutzer().name}` : 'in Sportpult';
    const drin = SICHERUNG_ARTEN.filter(([k]) => r.arten[k]).map(([, n]) => `„${n.replace(/ \(.*/, '')}“`).join(', ');
    const was = r.ganz
      ? `Die Sicherung enthält ${zahl(r.activities)} Aktivitäten, ${zahl(r.goals)} Ziele und ${zahl(r.plans)} Planfassungen${r.newest ? `, zuletzt vom ${datum(r.newest)}` : ''}. Sie ersetzt alles, was jetzt ${wo} steht.`
      : `Die Sicherung enthält nur einen Teil: ${drin}. Nur das wird ${wo} ersetzt, alles andere bleibt.`;
    if (!(await frage('Sicherung einspielen?', `${was} Vorher legt Sportpult eine Kopie des jetzigen Stands im Datenordner ab. Garmin und Concept2 bleiben verbunden.`, 'Einspielen und neu starten'))) return;
    await invoke('backup_restore');
  });
}
