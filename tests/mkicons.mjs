// Erzeugt einfache Platzhalter-Icons (PNG, einfarbig) fuer das Tauri-Geruest.
// Nutzung: node tests/mkicons.mjs  (überschreibt src-tauri/icons/*.png)
import { deflateSync } from 'node:zlib';
import { mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = join(root, 'src-tauri', 'icons');
mkdirSync(outDir, { recursive: true });

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}
function png(size, [r, g, b]) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // Bit-Tiefe
  ihdr[9] = 6; // Farbtyp RGBA (tauri-build auf Linux verlangt RGBA)
  const raw = Buffer.alloc(size * (1 + size * 4));
  for (let y = 0; y < size; y++) {
    const row = y * (1 + size * 4);
    raw[row] = 0; // Filter: none
    for (let x = 0; x < size; x++) {
      const p = row + 1 + x * 4;
      raw[p] = r;
      raw[p + 1] = g;
      raw[p + 2] = b;
      raw[p + 3] = 0xff; // Alpha
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function ico(pngBuf) {
  // ICO mit einem eingebetteten PNG (ab Windows Vista gueltig)
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(1, 4);
  const entry = Buffer.alloc(16);
  entry.writeUInt8(0, 0); // 256px
  entry.writeUInt8(0, 1);
  entry.writeUInt8(0, 2);
  entry.writeUInt8(0, 3);
  entry.writeUInt16LE(1, 4);
  entry.writeUInt16LE(32, 6);
  entry.writeUInt32LE(pngBuf.length, 8);
  entry.writeUInt32LE(22, 12);
  return Buffer.concat([header, entry, pngBuf]);
}

function icns(entries) {
  // entries: [[type(4), pngBuffer], ...]
  const parts = [Buffer.from('icns', 'ascii'), Buffer.alloc(4)];
  let total = 8;
  for (const [type, data] of entries) {
    const head = Buffer.alloc(8);
    head.write(type, 0, 'ascii');
    head.writeUInt32BE(data.length + 8, 4);
    parts.push(head, data);
    total += 8 + data.length;
  }
  parts[1].writeUInt32BE(total, 0);
  return Buffer.concat(parts);
}

const color = [0x1f, 0x6f, 0xeb]; // Sportpult-Blau
const pngs = {};
for (const [name, size] of [
  ['32x32.png', 32],
  ['128x128.png', 128],
  ['128x128@2x.png', 256],
  ['512x512.png', 512],
]) {
  pngs[name] = png(size, color);
  writeFileSync(join(outDir, name), pngs[name]);
  console.log('icon geschrieben:', name);
}
writeFileSync(join(outDir, 'icon.ico'), ico(pngs['128x128@2x.png']));
console.log('icon geschrieben: icon.ico');
writeFileSync(
  join(outDir, 'icon.icns'),
  icns([
    ['ic07', pngs['128x128.png']],
    ['ic08', pngs['128x128@2x.png']],
    ['ic09', pngs['512x512.png']],
    ['ic10', pngs['512x512.png']],
  ])
);
console.log('icon geschrieben: icon.icns');
