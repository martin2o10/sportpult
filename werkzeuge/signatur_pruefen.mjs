// Prueft vor dem Veroeffentlichen, ob die Signatur des Installers zum oeffentlichen
// Schluessel passt, den die App kennt. Sonst wuerde jede installierte App das Update ablehnen.
// Aufruf: SPORTPULT_UPDATE_PUBKEY=... node werkzeuge/signatur_pruefen.mjs <installer> <installer.sig>
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';

// Beide Dateien sind Base64 um das Textformat von minisign; Zeile 2 traegt die Daten.
const zeilen = (text) => Buffer.from(text.trim(), 'base64').toString().split('\n');
const fehler = (text) => { console.error(text); process.exit(1); };

const [installer, sigDatei] = process.argv.slice(2);
const pub = Buffer.from(zeilen(process.env.SPORTPULT_UPDATE_PUBKEY ?? '')[1] ?? '', 'base64');
if (pub.length !== 42) fehler('SPORTPULT_UPDATE_PUBKEY ist kein gueltiger oeffentlicher Schluessel (Inhalt der Datei .key.pub).');

const sig = Buffer.from(zeilen(readFileSync(sigDatei, 'utf8'))[1] ?? '', 'base64');
if (sig.length !== 74 || sig.toString('latin1', 0, 2) !== 'ED') fehler('Die Signatur hat ein unerwartetes Format.');
if (!pub.subarray(2, 10).equals(sig.subarray(2, 10))) fehler('Privater und oeffentlicher Schluessel gehoeren nicht zusammen.');

const key = createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: pub.subarray(10).toString('base64url') }, format: 'jwk' });
const hash = createHash('blake2b512').update(readFileSync(installer)).digest();
if (!verify(null, hash, key, sig.subarray(10))) fehler('Die Signatur passt nicht zum Installer.');
console.log('Signatur passt zum oeffentlichen Schluessel.');
