// Sammelt die Lizenztexte aller Bausteine, die in der Windows-App stecken, in
// eine Datei. Sie liegt dem Installer bei (src-tauri/installer.conf.json).
//
//   node werkzeuge/lizenzen.mjs
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const wurzel = join(dirname(fileURLToPath(import.meta.url)), '..');
const ziel = join(wurzel, 'src-tauri', 'DRITTLIZENZEN.txt');
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc'], { cwd: wurzel, maxBuffer: 1 << 28, encoding: 'utf8' }));

// Nur was wirklich in die App kommt: von der App aus ohne Bau- und Testhelfer.
const knoten = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const paket = new Map(meta.packages.map((p) => [p.id, p]));
const app = meta.packages.find((p) => p.name === 'sportpult' && !p.source);
const drin = new Set();
const offen = [app.id];
while (offen.length) {
  const id = offen.pop();
  if (drin.has(id)) continue;
  drin.add(id);
  for (const d of knoten.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) offen.push(d.pkg);
}

// Lizenzen, die sich mit AGPL-3.0 vertragen. Bei "A OR B" genuegt eine davon.
const ERLAUBT = new Set(['MIT', 'MIT-0', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', '0BSD', 'ISC', 'Zlib', 'Unlicense', 'CC0-1.0', 'Unicode-3.0', 'MPL-2.0', 'CDLA-Permissive-2.0', 'BSL-1.0']);
function passt(ausdruck) {
  const t = ausdruck.replaceAll('/', ' OR ').match(/\(|\)|[^\s()]+/g) || [];
  let i = 0;
  const oder = () => { let w = und(); while (t[i] === 'OR') { i++; const r = und(); w = w || r; } return w; };
  const und = () => { let w = eins(); while (t[i] === 'AND') { i++; const r = eins(); w = w && r; } return w; };
  const eins = () => {
    if (t[i] === '(') { i++; const w = oder(); i++; return w; }
    let name = t[i++];
    if (t[i] === 'WITH') { name += ` WITH ${t[i + 1]}`; i += 2; }
    return ERLAUBT.has(name);
  };
  return oder() && i === t.length;
}

const texte = new Map();
const unklar = [];
const fremd = [...drin].map((id) => paket.get(id)).filter((p) => p.source).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
for (const p of fremd) {
  if (!p.license || !passt(p.license)) unklar.push(`${p.name} ${p.version}: ${p.license}`);
  const ordner = dirname(p.manifest_path);
  const dateien = readdirSync(ordner).filter((f) => /^(licen[sc]e|copying|notice|unlicense|copyright)/i.test(f) && statSync(join(ordner, f)).isFile());
  for (const f of dateien) {
    const text = readFileSync(join(ordner, f), 'utf8').replaceAll('\r\n', '\n').trim();
    if (!texte.has(text)) texte.set(text, []);
    texte.get(text).push(`${p.name} ${p.version}`);
  }
  p.ohneDatei = !dateien.length;
}
if (unklar.length) {
  console.error(`Lizenz pruefen, bevor die App weitergegeben wird:\n${unklar.join('\n')}`);
  process.exit(1);
}

const linie = '='.repeat(78);
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;
const zeile = (p) => `${p.name} ${p.version} | ${p.license} | ${p.repository || `https://crates.io/crates/${p.name}`}`;
const ohne = fremd.filter((p) => p.ohneDatei);
writeFileSync(ziel, `Sportpult: Lizenzen der enthaltenen Bausteine

Sportpult selbst steht unter der AGPL-3.0, siehe LICENSE.txt.
Der Schriftzug im Logo ist aus der Schrift Jost gezeichnet (SIL Open Font License 1.1).
Den Quelltext jedes Bausteins gibt es unter der genannten Adresse und auf crates.io.

${fremd.map(zeile).join('\n')}

${linie}
Diese Bausteine liefern keine eigene Lizenzdatei mit. Es gilt die oben genannte Lizenz.
Wo MIT genannt ist, gilt der folgende Text.

${ohne.map((p) => `${p.name} ${p.version}: Copyright (c) ${p.authors.join(', ') || `die Autoren von ${p.name}`}`).join('\n')}

${MIT}

${[...texte].map(([text, wer]) => `${linie}\n${wer.join(', ')}\n${linie}\n\n${text}\n`).join('\n')}`);
console.log(`${fremd.length} Bausteine, ${texte.size} Lizenztexte, ${ohne.length} ohne eigene Datei`);
