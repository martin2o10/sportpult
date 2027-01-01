// Plan als PDF speichern und ausgefuellte Blaetter zurueck in die App lesen.
// Das Foto liest die KI: mit Key direkt, sonst ueber claude.ai.

/// Handyfotos sind zu gross fuer die KI. Sie dreht sich dabei auch richtig.
async function fotoVerkleinern(datei) {
  const url = await new Promise((ok, nein) => {
    const r = new FileReader();
    r.onload = () => ok(r.result);
    r.onerror = nein;
    r.readAsDataURL(datei);
  });
  const bild = new Image();
  bild.src = url;
  await bild.decode().catch(() => { throw 'Dieses Bild kann Sportpult nicht öffnen. Speichere das Foto als JPG und versuch es noch einmal.'; });
  const f = Math.min(1, 2200 / Math.max(bild.naturalWidth, bild.naturalHeight));
  const c = el('canvas', { width: Math.round(bild.naturalWidth * f), height: Math.round(bild.naturalHeight * f) });
  c.getContext('2d').drawImage(bild, 0, 0, c.width, c.height);
  return c.toDataURL('image/jpeg', 0.85).split(',')[1];
}

function oeffneBlatt() {
  zeigeBlattWahl();
  $('#blatt-dialog').showModal();
}

function zeigeBlattWahl() {
  const box = $('#blatt-inhalt');
  if (hatKey()) {
    const datei = el('input', { type: 'file', id: 'blatt-foto', accept: 'image/*' }), stand = el('p', { role: 'status' });
    datei.onchange = () => datei.files[0] && tue(datei, async () => {
      stand.textContent = 'Die KI liest dein Blatt. Das dauert meist unter einer Minute.';
      try {
        zeigeFunde(await invoke('sheet_photo', { jpegBase64: await fotoVerkleinern(datei.files[0]) }));
      } finally {
        stand.textContent = '';
        datei.value = '';
      }
    });
    return box.replaceChildren(el('p', {}, 'Wähl ein Foto deines ausgefüllten Trainingsblatts. Es geht dafür an die KI.'), el('label', { htmlFor: 'blatt-foto' }, 'Foto'), datei, stand);
  }
  const feld = el('textarea', { id: 'blatt-antwort', rows: 3 });
  const lesen = planKnopf('Weiter', async () => zeigeFunde(await invoke('sheet_read', { content: feld.value })));
  feld.addEventListener('paste', () => setTimeout(() => feld.value.trim().length > 40 && lesen.click()));
  box.replaceChildren(el('ol', { className: 'planschritte' },
    el('li', { className: 'dran' }, el('h3', {}, 'Auftrag mitnehmen'), planKnopf('Auftrag kopieren und claude.ai öffnen', async () => {
      await navigator.clipboard.writeText(await invoke('sheet_prompt'));
      melde('Der Auftrag ist kopiert.');
      await invoke('open_link', { ziel: 'claude' });
    })),
    el('li', { className: 'dran' }, el('h3', {}, 'Foto dazulegen'), el('p', {}, 'Drück dort Strg + V, zieh dein Foto in das Textfeld und drück Enter. Das geht auch am Handy, wenn du dort in claude.ai angemeldet bist.')),
    el('li', { className: 'dran' }, el('h3', {}, 'Antwort hier einfügen'), el('label', { htmlFor: 'blatt-antwort', className: 'nur-vorlesen' }, 'Antwort der KI'), feld, lesen)));
}

const satzText = (u) => [u.wiederholungen ? `${u.saetze || 1} × ${u.wiederholungen}` : u.sekunden ? `${u.saetze || 1} × ${u.sekunden} Sekunden` : '', kiloText(u.gewicht_kg), u.notiz].filter(Boolean).join(', ');

/// Vorschau: eingetragen wird nur, was angehakt ist.
function zeigeFunde({ funde, fehler }) {
  const zeilen = funde.map((f) => {
    const b = f.blatt, an = el('input', { type: 'checkbox', checked: true });
    const minuten = f.activity_id ? null : el('input', { type: 'number', min: 1, max: 1440, value: b.dauer_min ? Math.round(b.dauer_min) : '' });
    const wie = [b.strecke_km ? `${zahl(b.strecke_km, 1)} km` : '', empfundenText(b.empfinden)].filter(Boolean).join(', ');
    return { f, an, minuten, zeile: el('li', {}, el('label', { className: 'schalter' }, an, ' ', el('b', {}, f.titel), ` am ${tagLang(f.datum)}`),
      f.activity_id ? el('p', { className: 'hinweis' }, 'Diese Einheit ist schon aufgezeichnet. Deine Werte kommen als Notiz dazu.') : el('label', { className: 'minuten' }, 'Dauer in Minuten ', minuten),
      wie ? el('p', {}, wie) : null, b.uebungen.length ? el('ul', {}, ...b.uebungen.map((u) => el('li', {}, [u.name, satzText(u)].filter(Boolean).join(': ')))) : null, b.notiz ? el('p', {}, `Notiz: ${b.notiz}`) : null) };
  });
  const eintragen = planKnopf('Eintragen', async () => {
    const sheets = zeilen.filter((z) => z.an.checked).map(({ f, minuten }) => {
      if (minuten && !minuten.value) throw `Bitte trag bei „${f.titel}“ die Dauer ein.`;
      return { ...f, blatt: { ...f.blatt, dauer_min: minuten ? Number(minuten.value) : f.blatt.dauer_min } };
    });
    if (!sheets.length) throw 'Bitte wähl mindestens eine Einheit aus.';
    const saved = await invoke('sheet_save', { sheets });
    $('#blatt-dialog').close();
    const neu = async () => { await ladeStand(); await ansichten[aktuelleAnsicht()](); };
    await neu();
    melde(sheets.length === 1 ? 'Eingetragen. Die Einheit ist erledigt.' : `${sheets.length} Einheiten sind eingetragen.`, false, async () => { await invoke('sheet_undo', { saved }); await neu(); });
  });
  $('#blatt-inhalt').replaceChildren(zeilen.length ? el('p', {}, 'Stimmt das so?') : '', el('ul', { className: 'funde' }, ...zeilen.map((z) => z.zeile)), ...fehler.map((t) => el('p', { className: 'warnung' }, t)),
    el('div', { className: 'zeile links' }, zeilen.length ? eintragen : null, planKnopf('Noch einmal lesen', async () => zeigeBlattWahl(), 'leise')));
}

function verdrahteBlaetter() {
  $('#btn-pdf').onclick = (ev) => tue(ev.currentTarget, async () => {
    const pfad = await invoke('plan_pdf');
    if (pfad) melde(`Gespeichert: ${pfad}. Zum Drucken öffnet sich die Datei von selbst.`);
  });
  $('#btn-blatt').onclick = oeffneBlatt;
}
