// Prueft, dass alle PNG-Icons RGBA (Farbtyp 6) sind. tauri-build auf Linux
// bricht sonst mit "icon is not RGBA" ab. Nutzung: node tests/icons_check.mjs
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const iconsDir = join(dirname(fileURLToPath(import.meta.url)), '..', 'src-tauri', 'icons');
const pngs = readdirSync(iconsDir).filter((f) => f.endsWith('.png'));
if (pngs.length === 0) {
  console.error('Keine PNG-Icons gefunden in', iconsDir);
  process.exit(1);
}
let bad = 0;
for (const f of pngs) {
  const buf = readFileSync(join(iconsDir, f));
  // PNG-Signatur 8 Bytes, dann IHDR: Laenge(4) + "IHDR"(4) + Breite(4) + Hoehe(4) + Bit-Tiefe(1) + Farbtyp(1)
  const colorType = buf[25];
  const ok = buf.subarray(12, 16).toString('ascii') === 'IHDR' && colorType === 6;
  if (!ok) {
    console.error(`NICHT RGBA: ${f} (Farbtyp ${colorType}, erwartet 6)`);
    bad++;
  } else {
    console.log(`OK RGBA: ${f}`);
  }
}
if (bad > 0) process.exit(1);
console.log('Alle Icons RGBA.');
