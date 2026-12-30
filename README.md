# Sportpult

Sportpult ist eine lokal-first Desktop-App fuer deine Sportdaten. Sie holt Aktivitaeten aus Garmin
und dem Concept2 Logbook, vereint sie in einer lokalen SQLite-Datenbank, bewertet jede Einheit mit
Blick auf deine Ziele, zeigt Bestleistungen und fuehrt dich mit einem Trainingsplan aus klaren Einheiten im Kalender.

## Loslegen (Windows)

1. Installer aus dem letzten erfolgreichen Lauf unter Actions laden (Artefakt
   `Sportpult-Windows-Installer`) und starten. Er ist nicht signiert, Windows warnt deshalb:
   "Weitere Informationen", dann "Trotzdem ausfuehren".
2. **Garmin** unter Einstellungen verbinden. Du meldest dich in einem Fenster auf der Garmin-Seite an,
   die App speichert dein Passwort nicht. Danach laedt sie die letzten 10 Jahre und sichert im
   Hintergrund die Originaldateien. Es ist keine offizielle Garmin-Schnittstelle, sie kann ausfallen.
3. **Concept2** mit einem persoenlichen Token verbinden (Logbook: Edit Profile, Applications,
   Concept2 Logbook API).
4. Unter **Mein Plan** Ziel, Zeit pro Woche, Einschraenkungen und Ausruestung eintragen.
5. Plan erstellen: mit eigenem Claude-API-Key direkt in der App, sonst den Auftrag nach claude.ai
   kopieren und die Antwort einfuegen. Die App prueft die Antwort und traegt jede Einheit mit Aufbau,
   Uebungen und Begruendung in den Kalender ein. Einheiten lassen sich verschieben, aufgezeichnete
   Aktivitaeten haken sie ab. Feedback wird mit Uhrzeit gespeichert und zeigt, ob es schon im Plan ist.

**Abgleich:** Taeglich die letzten 30 Tage, woechentlich und per Knopf alle 10 Jahre. Aenderungen an alten
Aktivitaeten kommen so an, Bewertung und Bestleistungen werden neu berechnet. In Garmin geloeschte
Aktivitaeten bleiben lokal und werden markiert, entfernen musst du sie selbst.

**Bilder teilen:** Aktivitaet, Woche, Monat oder Jahr als PNG fuer Beitrag (4:5) oder Story (9:16), auf Wunsch
mit eigenem Foto statt des gezeichneten Motivs. Welche Werte darauf stehen, haengt von der Sportart ab und laesst
sich abwaehlen; Puls, Kalorien und Gewichte sind zunaechst aus. Die App laedt nichts hoch.

**An Claude** gehen nur beim Erstellen oder Kopieren des Plans: Ziele, Profil, Wochenumfang der letzten
8 Wochen und die letzten Einheiten, dazu Plan und Feedback. Strava-Daten sind ausgenommen.

**Datensicherung:** Unter Einstellungen, eine ZIP-Datei mit Datenbank und Originaldateien, ohne Zugaenge. Wie du sie
zurueckspielst, steht in der Datei `LIESMICH.txt` darin.

Es gibt keine eigene Cloud und kein Backend. Nur der Datenabruf von den Quellen braucht
Internet, alles andere laeuft offline. Die App liest nur von den Quellen und schreibt niemals
zurueck. Bestehende Syncs zwischen deinen Konten (z. B. Garmin nach Strava) bleiben unberuehrt.

Lizenz: AGPL-3.0 (Open Core). Das Repository ist von Anfang an oeffentlich. Ein kuratierter
Trainings-Inhaltskatalog gehoert nicht ins Repo.

## Tech-Stack

- Tauri 2 (Desktop-App fuer Windows, macOS, Linux)
- Rust im Backend, schlankes Frontend aus getrenntem HTML, CSS und JavaScript ohne Build-Schritt
- SQLite als einziger lokaler Datenspeicher, Datei liegt im Benutzerprofil
- Oeffentliches Repo: github.com/martin2o10/sportpult

## Projektstruktur

```text
sportpult/
├── crates/core/          Kernlogik: SQLite-Schema, Migrationen, Secret-Handling, Hash
│   ├── migrations/       versionierte SQL-Migrationen
│   └── tests/            deterministische Tests (Schema, Secrets)
├── crates/connectors/    Garmin, Concept2, Strava (nur lesend)
├── crates/sync/          Abgleich, Aenderungserkennung, Vereinigung der Quellen
├── crates/analysis/      Bewertung je Einheit, Ziele, Bestleistungen
├── crates/plan/          Trainingsprofil, Auftrag an die KI, Planformat, Kalender, Feedback
├── src-tauri/            Tauri-App (Commands, Config, Capabilities, Icons)
├── frontend/             HTML, CSS, JavaScript, sauber getrennt
├── tests/                Schema-Check mit node:sqlite (ohne externe Pakete)
└── .github/workflows/    CI-Pipeline
```

## Voraussetzungen und Start

- Rust (stable) und Node.js 24
- Tauri-CLI ueber npm: `npm install`
- Entwicklung starten: `npm run dev`
- App paketieren: `npm run build`

Die SQLite-Datenbank liegt im Benutzerprofil des Betriebssystems unter dem App-data-Verzeichnis
von Sportpult (`sportpult.db`).

## Datenmodell

Die wichtigsten Tabellen:

- `activity`: eine Zeile pro realer Aktivitaet (Startzeit, Dauer, Sportart, Quelle-Master, Distanz, Kalorien, Trainingseffekt u. a.)
- `activity_source_link`: alle Quell-IDs einer Aktivitaet, UNIQUE auf (source, external_id)
- `activity_history`: alte Versionen vor jedem Ueberschreiben (Versionshistorie als JSON-Snapshot)
- `raw_payload`: Rohdaten der Quelle inklusive SHA-256-Hash des Payloads
- `sync_state`: Sync-Status je Quelle, ohne Secrets
- `erg_detail`: Concept2-Erg-Details (Schlaege, Schlagfrequenz, Drag Factor, 500-m-Split u. a.)
- `strength_set`: Kraft-Saetze (Uebung, Wiederholungen, Gewicht)
- `exercise` und `exercise_alias`: Uebungs-Mapping und Muskelgruppen, normalisierte Namen je Quelle
- `daily_health`: Tagesgesundheitswerte (Gewicht in Gramm, Schlaf, Stress, HRV u. a.), Schluessel (date, source)
- `activity_samples`: optionale Messwert-Zeitreihen pro Aktivitaet
- `training_plan_text`: Planfassungen mit der Rueckmeldung, aus der sie entstanden sind
- `original_file`: gesicherte Originaldateien (Ordner `originale` neben der Datenbank)
- `goals`: Ziele mit Typ Richtungsziel (direction) oder Ereignisziel (event)
- `guidelines`: Leitlinien-Regeln als Bedingung plus Aktion (JSON)
- `planned_workouts`: geplante Einheiten
- `insight`: Insight mit Typ, Momentaufnahme, Meldung, Status (pending, accepted, dismissed)
- `chat_message`: Dialoghistorie (Rolle, Inhalt, Kanal, Zeit, Insight-Verweise)
- `secret_store`: lokaler Fallback-Speicher fuer Secrets, nie synchronisiert

Konventionen: Zeitfelder sind ISO 8601 UTC als Text, Datumfelder `YYYY-MM-DD`, JSON-Spalten
speichern JSON als Text.

## Secret-Handling

- API-Keys und Tokens liegen nur lokal: primaer im OS-Keychain (Windows Credential Manager,
  macOS Keychain, Linux Secret Service), Fallback in der Tabelle `secret_store` der lokalen Datenbank.
- Die Wahl ist automatisch (`default_store` in `crates/core/src/secrets.rs`): Keychain, wenn in der
  Umgebung erreichbar, sonst SQLite. Es gibt keine Config-Datei dafuer. Beim ersten Wechsel werden
  vorhandene SQLite-Secrets in den Keychain uebernommen und aus der Datenbank entfernt.
- Niemals im Repo, niemals in Commits, niemals in Logs, niemals in Config-Dateien.
- Der Rust-Typ `Secret` gibt den Wert in Debug und Display nicht aus.

## Tests

- `cargo test --workspace`: alle Crates (die Tauri-App braucht unter Linux WebKitGTK)
- `node tests/schema_check.mjs`: wendet die Migrationen auf eine In-Memory-Datenbank an und prueft Tabellen und Constraints
- CI laeuft bei jedem Push und Pull Request (siehe `.github/workflows/ci.yml`)

Keine Secrets und keine persoenlichen Gesundheitsdaten in Test-Fixtures oder im Repo.

## Roadmap

- M0 Fundament: Repo, Lizenz, CI, Tauri-Geruest, SQLite-Schema, Secret-Handling
- M1 Sync-Vertrag: Sync-Engine mit Lookback (30d, woechentlich 90d), SHA-256-Hash, Upsert, Historie, gestufter Pruefung, Fixture-Tests
- M2 Garmin-Connector: Personal API, frischer 24h-JWT pro Lauf, Dailies/Stress/Gewicht, 429-Backoff ab 1s
- M3 Strava + Concept2 + Vereinigung: Fingerprint, Master-Regel ueber source_priority, automatischer Master-Wechsel, Review-Ansicht
- M4 Kraft auf Satz-Ebene + Insight-Engine: Stagnations-Detektor mit Trendfenster, lokaler Vorschlags-Katalog, Feedback angenommen/verworfen
- M5 Wochen-Digest (lokal gerendert, Datei-Outbox, SMTP spaeter) + Telegram-Bot per Long-Polling mit Inline-Buttons
- M6 Chat: regelbasiert voll funktionsfaehig, optional Mistral API mit eigenem Key (BYO)

Alle Meilensteine M0 bis M6 sind umgesetzt. Dazu kommen eine schlanke UI
(Aktivitaeten, Sync-Status, Insights mit Annehmen/Verwerfen, Review-Ansicht,
Chat) und ein Hintergrund-Scheduler (automatischer Pull als Default: taeglich
30d-Sync + Insights, woechentlich 90d-Erweiterung + Digest in die Outbox).
Telegram-Bot laeuft per Long-Polling als eigener Thread (`telegram_start`).

## Tauri-Commands

`db_init`, `secret_set` (nur erlaubte Schluessel), `secret_is_set`,
`sync_run`, `sync_extended`, `resync_range`, `garmin_health_sync`,
`merge_run`, `insights_run`, `insight_accept`, `insight_dismiss`,
`digest_render`, `chat_ask`, `activities_list`, `sync_states`,
`reviews_list`, `review_resolve`, `scheduler_start`, `scheduler_stop`,
`telegram_start`, `telegram_stop`.

## Lizenz

AGPL-3.0, siehe [LICENSE](LICENSE).
