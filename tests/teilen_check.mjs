// Prueft die Zeitraeume der teilbaren Bilder: Kalenderwoche, Grenzen, Balken.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const ctx = vm.createContext({ Date });
vm.runInContext(readFileSync(new URL('../frontend/teilen.js', import.meta.url), 'utf8'), ctx);
const z = (art, zurueck, ...tag) => ctx.zeitraum(art, zurueck, new Date(...tag));

const woche = z('woche', 0, 2027, 0, 2);
assert.deepEqual([woche.titel, woche.von, woche.bis], ['Woche 53', '2026-12-28', '2027-01-03']);
assert.equal(woche.neben, '28. Dezember bis 3. Januar 2027');
assert.equal(z('woche', 0, 2024, 11, 30).titel, 'Woche 1');
assert.equal(z('woche', 1, 2027, 0, 4).titel, 'Woche 53');
// Woche der Zeitumstellung
const maerz = z('woche', 0, 2026, 2, 29);
assert.deepEqual([maerz.von, maerz.bis, maerz.platz(maerz.bis)], ['2026-03-23', '2026-03-29', 6]);
// Am 31. einen Monat zurueck darf den Februar nicht ueberspringen
const februar = z('monat', 1, 2028, 2, 31);
assert.deepEqual([februar.titel, februar.von, februar.bis, februar.balken.length], ['Februar 2028', '2028-02-01', '2028-02-29', 29]);
const jahr = z('jahr', 1, 2026, 11, 30);
assert.deepEqual([jahr.von, jahr.bis, jahr.neben, jahr.platz('2025-12-31')], ['2025-01-01', '2025-12-31', '', 11]);
console.log('Zeitraeume in Ordnung');
