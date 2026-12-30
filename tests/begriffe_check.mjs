// Jeder Begriff, auf den Rust oder die Oberflaeche verweist, muss im Lexikon stehen.
import fs from 'node:fs';
const lies = (d, e) => fs.readdirSync(d).filter((f) => f.endsWith(e)).map((f) => fs.readFileSync(`${d}/${f}`, 'utf8')).join('\n');
const lexikon = fs.readFileSync('frontend/lexikon.js', 'utf8');
const bekannt = new Set([...lexikon.matchAll(/^\s{2}(\w+): [[{]/gm)].map((m) => m[1]));
const text = lies('crates/analysis/src', '.rs') + lies('frontend', '.js');
const genannt = new Set();
const sauber = text.replace(/===\s*'\w+'/g, '');
for (const m of sauber.matchAll(/"?begriffe?"?(?::|\()\s*(?:vec!|json!|&)?\(?\[([^\]]*)\]/g)) for (const k of m[1].matchAll(/['"](\w+)['"]/g)) genannt.add(k[1]);
const fehlt = [...genannt].filter((k) => !bekannt.has(k));
console.log(`${genannt.size} genannte, ${bekannt.size} erklaerte Begriffe`);
if (fehlt.length || genannt.size < 5) { console.error('Ohne Erklaerung:', fehlt); process.exit(1); }
