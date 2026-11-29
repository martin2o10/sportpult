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

const expected = [
  'activity', 'activity_source_link', 'activity_history', 'raw_payload',
  'sync_state', 'erg_detail', 'strength_set', 'exercise', 'exercise_alias',
  'daily_health', 'activity_samples', 'goals', 'guidelines',
  'planned_workouts', 'insight', 'chat_message', 'secret_store',
];
const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all().map((r) => r.name);
const missing = expected.filter((t) => !tables.includes(t));
if (missing.length > 0) {
  console.error('Fehlende Tabellen:', missing.join(', '));
  process.exit(1);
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
