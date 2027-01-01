// Mehrere Benutzer: anlegen, wechseln, umbenennen, loeschen. Jeder hat eigene
// Daten und Zugaenge. Der Wechsel startet Sportpult neu.

let nutzer = { active: 1, users: [] };
const aktiverNutzer = () => nutzer.users.find((u) => u.id === nutzer.active);
const zeichenFuer = (u) => el('span', { className: 'nutzerzeichen', 'aria-hidden': 'true' }, u?.name ? [...u.name][0].toUpperCase() : symbol('benutzer'));

/// Laeuft vor allem anderen. Liefert false, wenn die Seite gleich neu laedt,
/// weil sich die Oberflaeche noch an jemand anderen erinnert.
async function ladeBenutzer() {
  nutzer = await invoke('users_list');
  if (merker.nutzer !== nutzer.active) {
    localStorage.setItem('benutzer', nutzer.active);
    if (Number(localStorage.getItem('benutzer')) === nutzer.active) {
      location.reload();
      return false;
    }
  }
  zeigeBenutzer();
  return true;
}

function zeigeBenutzer() {
  const ich = aktiverNutzer(), knopf = $('#btn-benutzer');
  knopf.replaceChildren(zeichenFuer(ich), el('span', { className: 'name' }, ich?.name || 'Benutzer'));
  knopf.setAttribute('aria-label', ich?.name ? `Benutzer: ${ich.name}. Wechseln oder anlegen` : 'Benutzer anlegen');
  // Solange nur einer Sportpult nutzt, genuegt der Eintrag unter den Einstellungen.
  knopf.hidden = nutzer.users.length < 2;
  knopf.title = nutzer.users.length > 1 ? 'Benutzer wechseln' : 'Weiteren Benutzer anlegen';

  $('#nutzer-wahl').replaceChildren(...nutzer.users.map((u) => {
    const aktiv = u.id === nutzer.active;
    const b = el('button', { type: 'button', disabled: aktiv }, zeichenFuer(u), el('span', { className: 'name' }, u.name || 'Du'), aktiv ? el('small', {}, 'gerade aktiv') : null);
    b.onclick = () => { $('#nutzer-dialog').close(); tue(b, () => wechsle(u)); };
    return el('li', {}, b);
  }));
  // Solange der erste Benutzer keinen Namen hat, fragt das Formular danach.
  const ohneNamen = nutzer.users.some((u) => u.id === 1 && !u.name);
  $('#nutzer-wahl').hidden = ohneNamen;
  $('#nutzer-eigen-zeile').hidden = !ohneNamen;
  $('#nutzer-eigen').required = ohneNamen;

  $('#nutzer-verwalten').replaceChildren(...nutzer.users.map((u) => {
    const feld = el('input', { value: u.name, maxLength: 30, required: true, placeholder: 'Dein Name', 'aria-label': u.name ? `Name von ${u.name}` : 'Dein Name' });
    const f = el('form', { className: 'zeile links nutzerzeile' }, feld, el('button', { type: 'submit', className: 'leise' }, 'Name speichern'));
    f.onsubmit = (ev) => {
      ev.preventDefault();
      tue(ev.submitter, async () => {
        await invoke('user_rename', { id: u.id, name: feld.value });
        await ladeBenutzer();
        melde('Name gespeichert.');
      });
    };
    if (u.id === nutzer.active) f.append(el('small', {}, 'gerade aktiv'));
    else if (u.id !== 1) {
      const weg = el('button', { type: 'button', className: 'text', 'aria-label': `${u.name} löschen` }, 'Löschen');
      weg.onclick = () => tue(weg, () => loesche(u));
      f.append(weg);
    }
    return el('li', {}, f);
  }));
}

async function wechsle(u) {
  // Angaben unter "Ziel und Rahmen" speichern sich sonst beim Verlassen der Seite.
  if (aktuelleAnsicht() === 'ziele') await verlasseZiele();
  await invoke('user_switch', { id: u.id });
}

async function loesche(u) {
  const text = `Alle Aktivitäten, Gesundheitswerte, Ziele, Pläne, Originaldateien und Zugänge von ${u.name} werden von diesem PC gelöscht. Das lässt sich nicht rückgängig machen. Bei Garmin und Concept2 bleibt alles erhalten.`;
  if (!(await frage(`${u.name} löschen?`, text, 'Endgültig löschen'))) return;
  await invoke('user_delete', { id: u.id });
  merker.vergessen(u.id);
  await ladeBenutzer();
  melde(`${u.name} ist gelöscht.`);
}

function verdrahteBenutzer() {
  const oeffnen = () => {
    $('#nutzer-form').reset();
    $('#nutzer-fehler').textContent = '';
    $('#nutzer-neu').open = nutzer.users.length < 2;
    $('#nutzer-dialog').showModal();
  };
  $('#btn-benutzer').onclick = oeffnen;
  $('#btn-nutzer-neu').onclick = () => { oeffnen(); $('#nutzer-neu').open = true; $('#nutzer-eigen-zeile input:required, #nutzer-name').focus(); };
  $('#nutzer-form').onsubmit = async (ev) => {
    ev.preventDefault();
    const knopf = $('#nutzer-form button');
    knopf.disabled = true;
    $('#nutzer-fehler').textContent = '';
    try {
      const id = await invoke('user_add', { name: $('#nutzer-name').value, ownName: $('#nutzer-eigen').value || null });
      await wechsle({ id });
    } catch (e) {
      // Im Dialog, denn die Meldung der Seite liegt dahinter.
      $('#nutzer-fehler').textContent = verstaendlich(e);
      knopf.disabled = false;
    }
  };
}
