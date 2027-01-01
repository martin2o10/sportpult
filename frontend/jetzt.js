// "Ich habe jetzt Zeit": Zeit und Lust waehlen, sofort steht eine passende
// Einheit da. Gerechnet wird in crates/plan/src/jetzt.rs.

let jetztListe = [];
let jetztNr = 0;

const jetztWert = (name) => document.querySelector(`[name=${name}]:checked`).value;

async function zeigeJetzt() {
  jetztListe = await invoke('now_options', { minutes: Number(jetztWert('jetzt-zeit')), mood: jetztWert('jetzt-lust') });
  jetztNr = 0;
  zeichneJetzt();
}

function zeichneJetzt() {
  const v = jetztListe[jetztNr], e = v.einheit;
  const x = { sport: e.sport, titel: e.titel, datum: e.datum, dauer_s: e.dauer_min * 60, distanz_m: e.strecke_km * 1000, einheit: e };
  $('#jetzt-vorschlag').replaceChildren(el('div', { className: 'kopf' }, sportzeichen(e.sport), el('div', {}, el('h3', {}, e.titel), el('p', { className: 'hinweis' }, umfang(x), ' ', stufe(e.intensitaet)))), el('p', {}, v.grund),
    e.uebungen.length ? el('p', {}, el('b', {}, 'Übungen: '), e.uebungen.map((u) => u.name).join(', ')) : aufbauListe(e.aufbau),
    el('div', { className: 'zeile links' }, planKnopf('Das mache ich', () => nimmJetzt(v)), jetztListe.length > 1 ? planKnopf('Etwas anderes', async () => { jetztNr = (jetztNr + 1) % jetztListe.length; zeichneJetzt(); }, 'leise') : null));
}

async function nimmJetzt(v) {
  const x = await aendere(() => invoke('now_take', { unit: v.einheit, plan: v.plan_id }), 'Los geht’s! Die Einheit steht für heute in deinem Kalender.');
  $('#jetzt-dialog').close();
  if (x) await zeigeEinheit(x);
}

function verdrahteJetzt() {
  for (const r of document.querySelectorAll('[name=jetzt-zeit], [name=jetzt-lust]')) r.onchange = () => tue(null, zeigeJetzt);
}

const jetztKnopf = (klasse) => planKnopf('Ich habe jetzt Zeit', async () => { await zeigeJetzt(); $('#jetzt-dialog').showModal(); }, klasse);
