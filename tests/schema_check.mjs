// Schema-Check ohne externe Pakete: wendet alle Migrationen auf eine
// In-Memory-SQLite-Datenbank an (node:sqlite) und prueft Tabellen und Constraints.
// Nutzung: node tests/schema_check.mjs
import { DatabaseSync } from 'node:sqlite';
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const migDir = join(root, 'crates', 'core', 'migrations');
const files = readdirSync(migDir).filter((f) => f.endsWith('.sql')).sort();
if (files.length === 0) {
  console.error('Keine Migrationen gefunden in', migDir);
  process.exit(1);
}

const db = new DatabaseSync(':memory:');
db.exec('PRAGMA foreign_keys = ON;');
for (const f of files) {
  db.exec(readFileSync(join(migDir, f), 'utf8'));
}

// Explizite Liste aller 21 Fach-Tabellen (sqlite_sequence und
// __rusqlite_migration zaehlen nicht mit), Review P11e.
const expected = [
  'activity', 'activity_source_link', 'activity_history', 'raw_payload',
  'raw_payload_history', 'sync_state', 'erg_detail', 'strength_set',
  'exercise', 'exercise_alias', 'daily_health', 'activity_samples',
  'goals', 'guidelines', 'planned_workouts', 'insight', 'chat_message',
  'secret_store', 'source_priority', 'merge_review', 'app_meta', 'activity_analysis', 'training_plan_text', 'plan_feedback', 'original_file', 'plausibel',
  'datei_auswertung', 'original_fehler', 'aktivitaet_eigen', 'ziel_strecke',
  'gesundheit_tag', 'gesundheit_verlauf', 'gesundheit_abruf',
  'uebung_wunsch', 'schwachstelle', 'schwachstelle_eintrag',
];
const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all().map((r) => r.name);
const missing = expected.filter((t) => !tables.includes(t));
if (missing.length > 0) {
  console.error('Fehlende Tabellen:', missing.join(', '));
  process.exit(1);
}
const extra = tables.filter((t) => !expected.includes(t) && t !== 'sqlite_sequence' && t !== '__rusqlite_migration');
if (extra.length > 0) {
  console.error('Unerwartete zusaetzliche Tabellen:', extra.join(', '));
  process.exit(1);
}

// UNIQUE-Constraints pruefen (P11e)
const uniques = [
  ['activity_source_link', ['source', 'external_id']],
  ['raw_payload', ['source', 'external_id']],
  ['exercise', ['canonical_name']],
  ['exercise_alias', ['source', 'raw_name']],
  ['plausibel', ['activity_id', 'art', 'satz']],
  ['merge_review', ['activity_id', 'candidate_source', 'candidate_external_id']],
  ['source_priority', ['sport_type', 'source']],
];
for (const [table, cols] of uniques) {
  // table kommt aus der festen Liste oben, Interpolation sicher
  const idx = db.prepare(`PRAGMA index_list("${table}")`).all();
  const hasUnique = idx.some((ix) => {
    if (!ix.unique) return false;
    const colsHave = db.prepare(`PRAGMA index_info("${ix.name}")`).all().map((c) => c.name);
    return cols.every((c) => colsHave.includes(c));
  });
  if (!hasUnique) {
    console.error(`UNIQUE (${cols.join(', ')}) fehlt auf ${table}`);
    process.exit(1);
  }
}

db.prepare(
  "INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES ('2026-01-01T10:00:00Z', 1800, 'running', 'garmin')"
).run();
db.prepare(
  "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (1, 'garmin', 'x1')"
).run();
let dupBlocked = false;
try {
  db.prepare(
    "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (1, 'garmin', 'x1')"
  ).run();
} catch {
  dupBlocked = true;
}
if (!dupBlocked) {
  console.error('UNIQUE (source, external_id) in activity_source_link greift nicht');
  process.exit(1);
}

db.prepare(
  "INSERT INTO goals (type, title) VALUES ('direction', 'Allgemeine Kraft')"
).run();
let badGoalBlocked = false;
try {
  db.prepare("INSERT INTO goals (type, title) VALUES ('quatsch', 'kaputt')").run();
} catch {
  badGoalBlocked = true;
}
if (!badGoalBlocked) {
  console.error('CHECK (type) in goals greift nicht');
  process.exit(1);
}

console.log('Schema OK:', tables.length, 'Tabellen, Migrationen:', files.join(', '));
