// "Ziel und Rahmen": Unterseite von "Mein Plan". Ziele anlegen, aendern und
// loeschen, dazu Zeit, Ausruestung und Einschraenkungen.

/// Was beim Laden in den Feldern stand, um Aenderungen zu erkennen.
let profilVorher = '';
/// Wird unter "Mein Plan" umgeschaltet, hier nur mitgenommen.
let profilFrei = false;
let zielOffen = null;

async function ladeZielUndRahmen() {
  await Promise.all([ladeZiele(), ladeProfil()]);
  if (location.hash === '#ziele/rahmen') {
    $('#profil-form').scrollIntoView({ block: 'start' });
    $('#p-von').focus({ preventScroll: true });
  }
}

async function ladeZiele() {
  const ziele = await invoke('goals_list');
  const box = $('#ziel-liste');
  box.textContent = '';
  for (const z of ziele) {
    const aktiv = z.status === 'active';
    const teile = [
      z.sport_type ? SPORTNAME[z.sport_type] : '',
      z.target_date ? datum(z.target_date + 'T00:00') : 'dauerhaft',
      z.config?.distance_m ? zahl(z.config.distance_m / 1000, z.config.distance_m % 1000 ? 3 : 0) + ' km' : '',
      z.target_time_s ? 'Zielzeit ' + uhrzeit(z.target_time_s) : '',
      z.status === 'reached' ? 'erreicht' : aktiv ? '' : 'beendet',
    ].filter(Boolean);
    const knopf = (text, fn) => {
      const b = el('button', { className: 'leise', 'aria-label': `${text}: ${z.title}` }, text);
      b.onclick = () => tue(b, fn);
      return b;
    };
    const status = (text, s) => knopf(text, async () => { await invoke('goal_set_status', { id: z.id, status: s }); await rahmenGeaendert(); await ladeZiele(); });
    const loeschen = knopf('Löschen', async () => {
      await aendere(async () => { await invoke('goal_delete', { id: z.id }); return aktiv && rahmenGeaendert(); }, (plan) => 'Ziel gelöscht.' + (plan ? PLAN_NACHZIEHEN : ''), ladeZiele);
    });
    const strecke = el('div', {});
    box.append(el('div', { className: `ziel ${aktiv ? '' : 'ruht'}` },
      el('div', { className: 'zeile' }, el('div', {}, el('h3', {}, z.title), el('p', { className: 'hinweis' }, teile.join(', '))),
        el('div', { className: 'zeile links' }, ...(aktiv ? [knopf('Ändern', async () => zielForm(z)), status('Erreicht', 'reached')] : [status('Wieder aufnehmen', 'active')]), loeschen)),
      strecke));
    if (z.target_date) tue(null, () => zeigeStrecke(z, strecke));
  }
  if (!ziele.length) {
    box.append(el('p', {}, 'Noch kein Ziel. Trag zum Beispiel einen Lauf mit Termin und ein dauerhaftes Kraftziel ein.'));
    $('#ziel-neu').open = true;
  }
}

/// Wettkampfstrecke eines Ziels: Hoehenprofil und Renneinteilung.
async function zeigeStrecke(z, box) {
  const s = await invoke('goal_route', { goalId: z.id });
  const waehlen = el('button', { className: s ? 'text' : 'leise' }, s ? 'Andere Datei wählen' : 'Wettkampfstrecke hinzufügen (GPX)');
  waehlen.onclick = () => tue(waehlen, async () => {
    if (!(await invoke('goal_route_choose', { goalId: z.id }))) return;
    await zeigeStrecke(z, box);
    melde('Strecke gespeichert.');
  });
  if (!s) return box.replaceChildren(waehlen, el('p', { className: 'hinweis' }, 'Viele Veranstalter bieten die Strecke als GPX-Datei an. Sportpult zeigt dir damit das Höhenprofil, teilt das Rennen ein und nimmt die Steigungen in deinen Trainingsplan auf.'));
  const weg = el('button', { className: 'text' }, 'Strecke entfernen');
  weg.onclick = () => tue(weg, async () => { await invoke('goal_route_remove', { goalId: z.id }); await zeigeStrecke(z, box); });
  const p = s.punkte, e = s.einteilung;
  const profil = p.some((x) => x[1] != null) ? figur('Höhenprofil', `${zahl(s.distanz_m / 1000, 1)} km, ${zahl(s.auf_m)} Meter bergauf und ${zahl(s.ab_m)} Meter bergab`, liniendiagramm({
    titel: 'Höhenprofil', x: p.map((x) => x[0]), hoehe: 170, flaeche: true, xText: (i) => `km ${zahl(p[i][0] / 1000, 1)}`, xStriche: striche(0, s.distanz_m / 1000, 8).map((k) => [k * 1000, `${zahl(k, k % 1 ? 1 : 0)} km`]),
    reihen: [{ name: 'Höhe', farbe: 'hoehe', y: p.map((x) => x[1]) }], y: { text: (w) => zahl(w) + ' m' } }), { stufe: 'h4' }) : null;
  const plan = e?.length ? el('details', { open: true }, el('summary', {}, el('h4', {}, 'Renneinteilung')),
    el('p', { className: 'hinweis' }, `${s.aus_prognose ? 'Ohne Zielzeit gerechnet mit deiner Prognose' : 'Für deine Zielzeit'} von ${uhrzeit(s.zielzeit_s)}: überall gleich anstrengend, bergauf also langsamer und bergab schneller.`),
    el('div', { className: 'rollen', tabIndex: 0, role: 'group', 'aria-label': 'Renneinteilung' }, tabelleAus(['Abschnitt', 'Bergauf', 'Bergab', 'Tempo /km', 'Zeit am Ende'],
      e.map((x) => [`km ${zahl(x.von_m / 1000, x.von_m % 1000 ? 1 : 0)} bis ${zahl(x.bis_m / 1000, x.bis_m % 1000 ? 1 : 0)}`, `${zahl(x.auf_m)} m`, `${zahl(x.ab_m)} m`, uhrzeit(x.s_km), uhrzeit(x.durchgang_s)]))), begriffe(['ebenes_tempo'])) : null;
  const karte = streckenbild(p.map((x) => ({ lat: x[2], lon: x[3] })), 240, 'Verlauf der Wettkampfstrecke');
  box.replaceChildren(...[
    s.abweichung != null ? el('p', { className: 'vermerk' }, `Die Datei ist ${zahl(Math.abs(s.abweichung))} % ${s.abweichung > 0 ? 'länger' : 'kürzer'} als die Strecke deines Ziels. Prüfe, ob es die richtige ist.`) : null,
    el('div', { className: 'raster breit-2' }, ...[karte?.bild, profil].filter(Boolean)), plan, el('div', { className: 'zeile links' }, waehlen, weg)].filter(Boolean));
}

const zahlAus = (id) => ($(id).value === '' ? null : Number($(id).value));
const PLAN_NACHZIEHEN = ' Damit dein Plan dazu passt, steht unter „Plan“ der nächste Schritt.';

/// Sekunden je Kilometer, die in der Sportart ueberhaupt vorkommen.
const MOEGLICH = { running: [150, 900], cycling: [55, 400], rowing: [160, 480], swimming: [600, 3600], sup: [240, 1200], hiking: [400, 2400] };

/// Zielzeit aus "3:59:00", "45:00", "3:59" oder "50". Bei zwei Zahlen ist
/// h:mm oder mm:ss gemeint; die Strecke entscheidet, was ueberhaupt geht.
function zielzeitAus(text, meter, sport) {
  const t = text.trim();
  if (!t) return null;
  const n = t.split(':').map(Number);
  if (!/^\d+(:[0-5]?\d){0,2}$/.test(t)) return NaN;
  if (n.length === 3) return n[0] * 3600 + n[1] * 60 + n[2];
  if (n.length === 1) return n[0] * 60;
  const kurz = n[0] * 60 + n[1], lang = kurz * 60;
  const [von, bis] = MOEGLICH[sport] || [55, 2400];
  const passt = (s) => meter && s / (meter / 1000) >= von && s / (meter / 1000) <= bis;
  if (passt(kurz) !== passt(lang)) return passt(kurz) ? kurz : lang;
  return n[0] < 10 ? lang : kurz;
}

function zeitInWorten(s) {
  const h = Math.floor(s / 3600), min = Math.floor(s / 60) % 60, sek = Math.round(s % 60);
  return [h && `${h} ${h === 1 ? 'Stunde' : 'Stunden'}`, min && `${min} ${min === 1 ? 'Minute' : 'Minuten'}`, sek && `${sek} Sekunden`].filter(Boolean).join(' ');
}

/// Fuellt das Formular, ohne Ziel leer.
function zielForm(z) {
  const form = $('#ziel-form');
  form.reset();
  zielOffen = z || null;
  $('#ziel-form-titel').textContent = z ? `„${z.title}“ ändern` : 'Ziel hinzufügen';
  if (z) {
    form.querySelector(`[name=ziel-art][value=${z.target_date ? 'event' : 'direction'}]`).checked = true;
    $('#ziel-titel').value = z.title;
    $('#ziel-sport').value = z.sport_type || '';
    $('#ziel-datum').value = z.target_date || '';
    $('#ziel-km').value = z.config?.distance_m ? z.config.distance_m / 1000 : '';
    $('#ziel-zeit').value = z.target_time_s ? uhrzeit(z.target_time_s).replace(/^(\d+:\d+)$/, '0:$1').replace(/^0:(\d):/, '0:0$1:') : '';
    $('#ziel-neu').open = true;
    $('#ziel-titel').focus();
  }
  form.dispatchEvent(new Event('change'));
}

function verdrahteZiele() {
  const form = $('#ziel-form');
  const art = () => form.querySelector('[name=ziel-art]:checked').value;
  const zeit = () => zielzeitAus($('#ziel-zeit').value, zahlAus('#ziel-km') * 1000, $('#ziel-sport').value);
  const anzeigen = () => {
    form.classList.toggle('dauerhaft', art() === 'direction');
    $('#ziel-datum').required = art() === 'event';
    const s = zeit(), strecke = zahlAus('#ziel-km');
    const tempo = s && strecke && ['running', 'hiking'].includes($('#ziel-sport').value) ? `, also ${uhrzeit(s / strecke)} Minuten pro Kilometer` : '';
    $('#ziel-zeit-text').textContent = Number.isNaN(s) ? 'Schreib die Zeit zum Beispiel als 3:59:00 oder 45:00.' : s ? `Das sind ${zeitInWorten(s)}${tempo}.` : '';
  };
  form.addEventListener('change', anzeigen);
  form.addEventListener('input', anzeigen);
  anzeigen();
  $('#ziel-abbrechen').onclick = () => { zielForm(null); $('#ziel-neu').open = false; };
  form.onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      const termin = art() === 'event', strecke = zahlAus('#ziel-km'), s = zeit();
      if (termin && Number.isNaN(s)) throw 'Die Zielzeit ist nicht lesbar. Schreib sie zum Beispiel als 3:59:00 oder 45:00.';
      await invoke('goal_save', { goal: {
        id: zielOffen?.id ?? null, kind: art(), title: $('#ziel-titel').value, sport_type: $('#ziel-sport').value || null,
        target_date: termin ? $('#ziel-datum').value : null, target_time_s: termin ? s : null,
        distance_m: termin && strecke ? strecke * 1000 : null, budget: zielOffen?.config?.budget ?? null,
      } });
      zielForm(null);
      $('#ziel-neu').open = false;
      const plan = await rahmenGeaendert();
      await ladeZiele();
      melde('Ziel gespeichert.' + (plan ? PLAN_NACHZIEHEN : ' Unten gibst du an, wie viel Zeit du hast. Danach entsteht dein Plan.'));
    });
  };
  $('#profil-form').onsubmit = (ev) => {
    ev.preventDefault();
    tue(ev.submitter, async () => {
      if ($('#ziel-neu').open && $('#ziel-titel').value.trim()) throw 'Dein Ziel oben ist noch nicht gespeichert. Klick dort zuerst auf „Ziel speichern“.';
      await profilSpeichern();
      location.hash = '#plan';
    });
  };
}

const profilWerte = () => ({
  stunden_von: zahlAus('#p-von'), stunden_bis: zahlAus('#p-bis'), einheiten: zahlAus('#p-einheiten'), hfmax: zahlAus('#p-hfmax'),
  einschraenkungen: $('#p-einschraenkungen').value, ausruestung: $('#p-ausruestung').value, sonstiges: $('#p-sonstiges').value, freie_tage: profilFrei,
});

/// Speichert nur, wenn sich etwas geaendert hat.
async function profilSpeichern() {
  const neu = profilWerte(), text = JSON.stringify(neu);
  if (text === profilVorher) return false;
  await invoke('profile_save', { profile: neu });
  // Der Maximalpuls aendert die Auswertung, nicht den Plan.
  const ohnePuls = (t) => JSON.stringify({ ...JSON.parse(t), hfmax: null });
  if (ohnePuls(text) !== ohnePuls(profilVorher)) await rahmenGeaendert();
  profilVorher = text;
  return true;
}

/// Wer die Seite ueber das Menue verlaesst, verliert keine Eingaben.
async function verlasseZiele() {
  if (profilVorher && $('#profil-form').checkValidity() && (await profilSpeichern())) melde('Deine Angaben sind gespeichert.');
}

/// Deutlich hoehere Messungen heissen: Der Wert in Garmin ist vermutlich nur aus dem Alter berechnet.
function pulsHinweis({ garmin, gemessen }) {
  if (!garmin) return 'Leer lassen, wenn du sie nicht kennst. Dann nimmt Sportpult den Wert aus Garmin oder schätzt sie aus deinen Aufzeichnungen.';
  const satz = `In Garmin steht ${zahl(garmin)}. Lass das Feld leer, dann gelten dieser Wert und deine Pulszonen aus Garmin.`;
  return gemessen > garmin + 3 ? `${satz} Gemessen wurden aber schon ${zahl(gemessen)}. Prüf den Wert am besten in Garmin.` : satz;
}

async function ladeProfil() {
  const [p, puls] = await Promise.all([invoke('profile_get'), invoke('max_pulse_hint')]);
  $('#p-von').value = p.stunden_von ?? '';
  $('#p-bis').value = p.stunden_bis ?? '';
  $('#p-einheiten').value = p.einheiten ?? '';
  $('#p-hfmax').value = p.hfmax ?? '';
  $('#p-hfmax-hinweis').textContent = pulsHinweis(puls);
  $('#p-einschraenkungen').value = p.einschraenkungen;
  $('#p-ausruestung').value = p.ausruestung;
  $('#p-sonstiges').value = p.sonstiges;
  profilFrei = p.freie_tage;
  profilVorher = JSON.stringify(profilWerte());
}
