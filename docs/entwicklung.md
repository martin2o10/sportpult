# Entwicklung

Texte in der App sind Deutsch mit Umlauten, Kommentare im Code Deutsch in Umschrift (ae, oe, ue).

## Tech-Stack

- Tauri 2 (Desktop-App fuer Windows, macOS, Linux)
- Rust im Backend, schlankes Frontend aus getrenntem HTML, CSS und JavaScript ohne Build-Schritt
- SQLite als einziger lokaler Datenspeicher, Datei liegt im Benutzerprofil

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
├── crates/verlauf/       FIT-Dateien lesen, Verlaeufe, Strecken
├── crates/rechenkern/    Kennwerte aus Standarddaten jeder Quelle (docs/rechenkern.md)
├── crates/insights/      Stagnations-Erkennung (zurzeit nicht in der Oberflaeche)
├── crates/digest/        Wochenbericht und Telegram (zurzeit nicht in der Oberflaeche)
├── crates/chat/          Chat (zurzeit nicht in der Oberflaeche, siehe Issue #6)
├── src-tauri/            Tauri-App (Commands, Config, Capabilities, Icons)
├── frontend/             HTML, CSS, JavaScript, sauber getrennt
├── tests/                Pruefungen mit Node, erfundene Beispieldaten
├── werkzeuge/            Lizenzliste fuer den Installer
└── .github/workflows/    CI-Pipeline
```

## Voraussetzungen und Start

- Rust (stable) und Node.js 24
- Unter Linux ausserdem die Pakete aus dem Job `tauri-check` in `.github/workflows/ci.yml`
- `npm install` holt die Tauri-CLI
- `npm run dev` startet die App
- `npm run build` baut einen Installer fuer das eigene Betriebssystem

Wer einen Installer weitergibt, muss die Lizenzen der Bausteine beilegen, so wie die CI:

```text
node werkzeuge/lizenzen.mjs
npx tauri build --bundles nsis --config src-tauri/installer.conf.json
```

Das Skript bricht ab, wenn ein neuer Baustein eine Lizenz hat, die noch nicht als vertraeglich mit der
AGPL-3.0 eingetragen ist.

### Mit Beispieldaten starten (Linux)

`tests/beispieldaten.py` und `tests/beispielplan.py` erzeugen erfundene Daten, Anleitung jeweils oben in der
Datei. So laesst sich alles ohne eigenes Garmin-Konto ausprobieren.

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

## Mehrere Benutzer

- `benutzer.json` im Datenordner der App nennt alle Benutzer und den aktiven (`src-tauri/src/benutzer.rs`).
- Benutzer 1 liegt direkt im Datenordner, so wie vor dieser Funktion. Weitere liegen unter `benutzer/<id>`, jeder mit
  eigener Datenbank, `originale` und `kopien`. Nummern werden nie wieder vergeben.
- Zugaenge im Keychain: Benutzer 1 unter `app.sportpult`, weitere unter `app.sportpult.benutzer.<id>`.
- Ein Prozess gehoert genau einem Benutzer. Der Wechsel startet die App neu, damit kein Hintergrundlauf in die falsche
  Datenbank schreibt. Wer einen Pfad braucht, nimmt `daten_ordner(app)`, nie `app_data_dir()`.
- Die Oberflaeche merkt sich Einstellungen ueber `merker` in `frontend/design.js`, nicht direkt ueber `localStorage`.

## Training ohne Uhr

- Selbst eingetragene Aktivitaeten liegen in `activity` mit `source_master` und Link `manual` (`crates/sync/src/eigene.rs`)
  und zaehlen ueberall mit. Nur sie lassen sich in der App aendern und loeschen.
- Ohne Uhrzeit steht `start_time` auf 12 Uhr Ortszeit und `ohne_uhrzeit` auf 1. Die Oberflaeche zeigt dann nur den Tag
  (`wannText`).
- Kommt dieselbe Einheit spaeter von einem Geraet, geht der Eintrag darin auf (`eigene_abgleichen` in `merge.rs`): gleicher
  Tag, gleiche Sportart, Dauer hoechstens 25 % oder zehn Minuten daneben. Ist es weniger eindeutig, fragt die App unter
  "Vielleicht doppelt". Was beim Eintragen schon da war, wird nie von selbst zusammengelegt.
- "Ich trainiere ohne Uhr" steht als `ohne_uhr` in `app_meta` und gilt, solange keine Quelle verbunden ist. In der
  Oberflaeche blendet `.mit-uhr` dann aus, was Messwerte braucht (`frontend/eintragen.js`).

## Mitreden, Hinweise, Papier und Wetter

- **Vorschlag:** Ein neuer Plan liegt als `plan_vorschlag` in `app_meta`, bis der Nutzer ihn annimmt (`ablauf.rs`). Eigene
  Festlegungen und gesperrte Uebungen (`mitreden.rs`) gelten fuer jeden neuen Plan, egal was die KI schreibt.
- **Rueckgaengig:** `undo_mark` haelt die Tabellen des Plans in TEMP-Tabellen fest, `undo` stellt sie wieder her
  (`rueckgaengig.rs`). In der Oberflaeche laeuft jede Aenderung ueber `aendere()` in `frontend/mitreden.js`.
- **Hinweise:** `hinweise.rs` entscheidet, was heute zu sagen ist: hoechstens einmal am Tag und nie ab 21 Uhr. Zeigen, Symbol
  neben der Uhr und Autostart stehen in `src-tauri/src/benachrichtigung.rs`. Das Fenster entsteht unsichtbar und erscheint
  erst am Ende des Setups. Vor `app.restart()` immer `neustart_vorbereiten` aufrufen. Unter Linux gibt es kein Symbol.
- **Papier:** `pdf.rs` schreibt PDF ohne Bibliothek, `blatt.rs` setzt die Seiten, `zettel.rs` liest die Antwort der KI zum Foto.
  Die Nummer auf dem Blatt ist die id in `planned_workouts`.
- **Wetter:** Open-Meteo, nur mit eingetragenem Ort. Uebertragen werden auf 0,1 Grad gerundete Koordinaten. Den Ort sucht orte.rs
  ohne Internet in einer Liste von GeoNames (werkzeuge/plz.py), weil Open-Meteo viele Postleitzahlen nicht kennt. Nur bei
  "Anderes Land" geht der Ortsname an Open-Meteo.

## Pulszonen

Die Art `pulszonen` in `gesundheit.rs` (Connectors) holt Garmins Zonen je Sportart und legt sie als `garmin_pulszonen` in
`app_meta` ab. `zonen::einteilung` entscheidet, was gilt: eigene Angabe im Profil, dann Garmin, dann Schaetzung. Die
Belastung rechnet `crates/rechenkern` aus Pulsreserve und Dauer, "locker" bleibt fest bei 82 % der maximalen Herzfrequenz.

## Nachfragen, Korrekturen und automatische Sicherung

- **Korrekturen in Garmin:** Der Listeneintrag enthaelt alles ausser den Kraftsaetzen und wird bei jedem Abgleich verglichen
  (taeglich 30 Tage, woechentlich und per Knopf zehn Jahre). Saetze prueft die Engine bis 90 Tage immer, im ersten Jahr
  hoechstens einmal taeglich, danach monatlich (`kraft_faellig` in `crates/sync/src/engine.rs`). "Neu von Garmin laden" holt
  eine Aktivitaet sofort und laesst `sync_state` stehen.
- **Nachfragen:** `crates/analysis/src/plausibel.rs` laeuft nach jedem Abgleich. Auffaelliges steht in `plausibel` und setzt
  `fraglich` am Satz oder an der Aktivitaet. Jede Abfrage fuer Bestleistungen oder Vergleiche muss `fraglich = 0` verlangen.
  Korrekturen ueberleben den Abgleich, bis die Quelle selbst einen anderen Wert liefert.
- **Sicherung:** `automatik.rs` laeuft mit dem Zeitplaner. Jede neue Tabelle gehoert in eine der Listen in `sicherung.rs`, ein Test
  prueft das. Eine Teilsicherung ersetzt beim Einspielen nur ihre Tabellen und heisst innen `sportpult-teil.db`, damit
  fruehere Versionen sie nicht fuer vollstaendig halten.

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
- `node tests/teilen_check.mjs`, `node tests/begriffe_check.mjs`, `node tests/icons_check.mjs`
- Die CI laeuft bei jedem Push und Pull Request

## Versionen veroeffentlichen

Der Job `update-bereitstellen` legt nach jedem Merge auf main mit neuer Versionsnummer (`src-tauri/tauri.conf.json`)
ein oeffentliches Release an. Die App fragt dort auf Knopfdruck nach `latest.json`.

- Auf GitHub hinterlegt: die Secrets `TAURI_SIGNING_PRIVATE_KEY` und `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` sowie die
  Variable `SPORTPULT_UPDATE_PUBKEY`. Ohne sie entsteht ein Installer ohne Updates und kein Release.
- `werkzeuge/signatur_pruefen.mjs` bricht vor dem Release ab, wenn die Schluessel nicht zusammengehoeren.
- Der Schluessel darf nicht wechseln: Installierte Apps nehmen nur Updates an, die zu ihrem Schluessel passen.
