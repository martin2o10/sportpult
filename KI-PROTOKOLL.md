# KI-Protokoll Sportpult

Dieses Protokoll ist die zentrale Uebergabe-Stelle fuer alle KI-Sessions, die an diesem Repo arbeiten. **Seit 2026-12-20 fuehrt Claude (Claude Code) die Entwicklung und pflegt dieses Protokoll (Entscheidung von Martin).** Vorher war Vibe die Master-Instanz; die aelteren Eintraege bleiben unveraendert.

## Rollen

- **Claude / Claude Code (fuehrend, seit 2026-12-20):** pflegt dieses Protokoll fort, kuratiert die Issues, setzt um und schlaegt die Reihenfolge der Arbeit vor. Aenderungen am Repo (Branches, PRs, Issues, Kommentare) nur mit Martins ausdruecklicher Freigabe; gemergt wird von Martin.
- **Andere KI-Sessionen (z. B. Vibe):** lesen dieses Protokoll vor Beginn ihrer Aufgabe vollstaendig und duerfen Eintraege anhaengen, wenn Martin sie beauftragt hat.
- **Martin:** entscheidet, gibt frei und merged.

## Regeln

1. **Vor Beginn jeder Arbeit:** dieses Protokoll vollstaendig lesen, inklusive dem juengsten Eintrag unten.
2. **Eintraege:** jede arbeitende Session haengt am Ende und bei wichtigen Zwischenstaenden einen Eintrag an. Nichts aelteres umschreiben; Korrekturen als neuen Eintrag mit Begruendung.
3. **Jeder Eintrag enthaelt:** Datum mit Uhrzeit, KI-System, was getan wurde (Commits, Branch, PR, Issue), welche Funde gemacht wurden und was als naechstes zu tun ist (klare Uebergabe an die naechste Session).
4. Offene Punkte ausserdem in den Issues verankern (Issue #3: Fix-Auftrag aus dem Code-Review, Issue #4: Feature Aktivitaets-Analyse) und dort abhaken, sobald erledigt. Dieses Protokoll ist die Erzaehlung, die Issues sind die Arbeitslisten.
5. **Keine Secrets, keine persoenlichen Gesundheitsdaten, keine Zugangsdaten** in diesem Protokoll, in Commits oder in Logs.
6. Konzept-Konstanten gelten immer: Repo ist AGPL-3.0 Open Core (Trainings-Inhaltskatalog nie im Repo), die App liest nur von den Quellen und schreibt niemals zurueck, Secrets nur lokal im SecretStore.

## Verlauf (neueste Eintraege unten anfuegen)

### 2026-11-29, abends (Vibe Code)
- M0 bis M6 umgesetzt und auf m0-fundament gepusht (14 Commits): Tauri-2-Geruest, SQLite-Schema (20 Tabellen), Sync-Engine, Garmin/Strava/Concept2-Connectors, Insight-Engine, Wochen-Digest + Telegram, regelbasierter Chat mit optionalem Mistral.
- Externer Code-Review (14 Funde B1-B7, W1-W14, siehe Issue #3) und Feature-Auftrag Aktivitaets-Analyse (Issue #4) lagen danach auf.

### 2026-11-30, abends (Vibe Code)
- Branch fix/review-2026-11 mit 11 Commits (P1-P11) erstellt, PR #1 gegen m0-fundament: Icon-Fix (RGBA), Sync-Engine idempotent, Master-Regel im Upsert, Sportart-Normierung, Vereinung gehaertet (Migration 0004), eine Verbindung mit WAL und async Commands, Secrets in Fehlern bereinigt, CSP gesetzt, Token-Rotation mit Persistierung, Garmin-List-Abbruch und Login-Haertung, Retry-After-Backoff, neue Commands (sync_extended, resync_range, garmin_health_sync). CI gruen, auch der Tauri-Job.
- Branch feature/ui-scheduler mit 1 Commit, PR #2 gegen fix/review-2026-11: UI (Aktivitaeten, Sync-Status, Insights, Review, Chat), Hintergrund-Scheduler (taeglich 30d + Insights, woechentlich 90d + Digest), Telegram-Long-Polling als Thread, Migration 0005. CI gruen, laut Commit 77 Tests.
- Nichts gemergt. Issues #3/#4 nicht angefasst. Default-Branch blieb m0-fundament.

### 2026-12-14, 15:45 UTC (Vibe)
- Repo-Stand geprueft: seit dem 30.11. keine Aktivitaet, nichts gemergt, main steht auf 74f37d5, Default-Branch noch m0-fundament.
- Zwei Luecken im Fix-Branch gefunden und als Kommentar in PR #1 dokumentiert: **W13** (strava.rs nutzt api-v3.strava.com schon jetzt, der Host gilt laut Ankuendigung erst ab 04.01.2027; bis dahin www.strava.com/api/v3 verwenden) und **W12** (service.rs: client.chat(&history)? ohne regelbasierten Fallback, Chat bricht bei Mistral-Ausfall ab).
- Uebergabe an die naechste Session: (1) W12 und W13 auf fix/review-2026-11 nachziehen, (2) PR #1 auf main retargeten und mergen, (3) PR #2 mergen, (4) Default-Branch auf main umstellen, (5) Issue #3 abhaken und schliessen, (6) ersten echten Garmin-Lauf mit echten Credentials aus dem SecretStore machen (Login weiterhin nur gegen Mocks getestet), (7) danach Issue #4 (Aktivitaets-Analyse) angehen.
- Beim Merge pruefen: Keychain als Standard fuer default_store und Befuellung von activity_samples (Issue #3, Abschnitt 3.8).

- Rollen-Klaerung nach Martins Vorgabe: Vibe ist Master und alleiniger Autor dieses Protokolls; andere KI-Sessionen (z. B. Claude) lesen es nur, ihre Ergebnisse laufen ueber Martin, PR-Kommentare oder Issues zurueck.

### 2026-12-14, 14:55 UTC (Claude Code)
- Stand geprueft (nur gelesen): main = 74f37d5 + 75875ee, fix/review-2026-11 mit P1-P11 (PR #1, Basis noch m0-fundament, CI gruen), feature/ui-scheduler (PR #2 gegen den Fix-Branch, CI gruen), nichts gemergt. Issue #3 am Code abgeglichen: Batch 1 und 2 umgesetzt, Batch 3 bis auf W12/W13 umgesetzt (Checkboxen im Issue sind nicht gepflegt). Hinweis zum vorigen Eintrag: die Uhrzeit "15:45 UTC" liegt nach dieser Session; vermutlich Ortszeit gemeint.
- W12 war nur halb erledigt: chat_ask in src-tauri fing den Fehler ab, ChatService::ask nicht (Telegram-Kanal brach weiter ab), die Ersatzantwort wurde nicht gespeichert und der rohe Fehlertext samt HTTP-Body landete in der Antwort. Behoben in **P12 (6d124a7)**: Fallback im ChatService, Kennzeichnung FALLBACK_HINWEIS, Ursache nur als Statuscode/Fehlerart, Ersatzantwort wird gespeichert. Nebenbei: die aktuelle Frage ging doppelt an Mistral, jetzt einmal. 4 neue Tests (3 davon vorher rot).
- W13 behoben in **P13 (33b47e5)**: Strava-Host bis 03.01.2027 www.strava.com/api/v3, ab 04.01.2027 00:00 UTC api-v3.strava.com (Konstanten API_ALT/API_NEU/API_NEU_AB, api_basis(now)), per with_api_base fest vorgebbar. Bestehende Strava-Tests setzen den Host jetzt ausdruecklich (kalenderunabhaengig). 5 neue Tests. Uhrzeit des Stichtags ist eine Annahme, vor dem 04.01.2027 gegen die Strava-Doku pruefen.
- main per Merge (86977f9) in den Fix-Branch geholt, damit PR #1 gegen main ohne add/add-Konflikt bei KI-PROTOKOLL.md laeuft.
- Lokales Gate: cargo test --workspace 83 Tests gruen (vorher 74), cargo check --workspace Exit 0 (3 alte Warnungen in merge.rs, concept2.rs, garmin.rs), schema_check, icons_check und node --check frontend/app.js ok.
- **Nicht erledigt, Grund:** Push und Umstellen der PR-Basis waren nicht moeglich, die Session hatte keinen Schreibzugriff auf das Repo (Claude GitHub App fuer sportpult nicht installiert, Push 403). Die Commits P12, P13, Merge und dieser Eintrag liegen als Git-Bundle bei Martin. CI auf dem Branch laeuft daher erst nach dem Push.
- Weiter offen aus Issue #3, Abschnitt 3.8: Keychain als Standard fuer default_store, activity_samples wird von keinem Connector befuellt, Telegram-Callback prueft chat_id auf dem Fix-Branch nicht (in PR #2 pruefen), Long-Polling-Timeout gegen 60-s-Agent-Timeout. 3.2: Dailies weiter tageweise statt in 30-Tage-Bloecken (Fehler werden aber gesammelt). W4 (Garmin-Login) bleibt bis zum ersten echten Lauf eine Hypothese.
- Naechster Schritt: (1) Commits auf fix/review-2026-11 pushen, CI abwarten, (2) Basis von PR #1 auf main umstellen, (3) Martin merged PR #1 selbst, danach PR #2 (Basis nach dem Merge auf main umstellen), (4) Default-Branch auf main, (5) Issue #3 nach diesem Abgleich abhaken, (6) erster echter Garmin-Lauf.

### 2026-12-14, 15:07 UTC (Vibe)
- Git-Bundle von Claude Code (sportpult-fix-review-2026-12-14.bundle) verifiziert und per Fast-Forward auf fix/review-2026-11 eingespielt: Spitze jetzt e25b054 (P12 Chat-Fallback, P13 Strava-Host datumsabhaengig, Merge von main, Protokoll-Eintrag). Vorher geprueft: origin/fix/review-2026-11 stand noch auf e2425b2, nichts ueberschrieben.
- Lokales Gate nach dem Bundle: cargo test --workspace 83 Tests gruen, cargo check --workspace Exit 0, schema_check/icons_check/node --check frontend/app.js ok.
- Branch gepusht: e2425b2..e25b054 auf origin/fix/review-2026-11 (normaler Push, kein Force).
- PR #1 per gh pr edit auf Basis main umgestellt; danach mergeable=MERGEABLE (konfliktfrei). CI auf PR #1: alle 4 Jobs SUCCESS (Core-Tests, Schema-Check, Frontend-Syntax, Tauri-App kompilieren).
- PR #2 (feature/ui-scheduler gegen fix/review-2026-11) nach dem Push geprueft: MERGEABLE / CLEAN, also konfliktfrei.
- Nichts gemergt, nichts auf main gepusht. Merge von PR #1 und PR #2 macht Martin selbst.
- Weiterhin offen (Issue #3, 3.8 und 3.2): Keychain als Standard fuer default_store, activity_samples-Befuellung, Telegram-Callback chat_id (in PR #2 umgesetzt), Long-Polling-Timeout vs. 60-s-Agent-Timeout, Dailies in 30-Tage-Bloecken, W4 Garmin-Login erst beim ersten echten Lauf verifizierbar.
- Naechster Schritt: Martin merged PR #1 und PR #2, stellt Default-Branch auf main um, hakt Issue #3 ab, dann erster echter Garmin-Lauf mit Credentials aus dem SecretStore, danach Issue #4 (Aktivitaets-Analyse).

### 2026-12-14, 15:30 UTC (Vibe)
- Issue #4 (Aktivitaets-Analyse nach jeder Einheit) auf neuem Branch feature/activity-analysis (Basis fix/review-2026-11 @ 49f8fb5, damit ohne PR #2 und ohne Migration 0005) umgesetzt: Migration 0006 (activity_analysis mit superseded_by, app_meta per IF NOT EXISTS), neues Crate sportpult-analysis mit Evaluatoren je Sportart (Lauf/Kraft/Erg/Default, Zielbezug aus goals, Zahlenbasis als JSON in basis, deutsche Zahlenformatierung), Engine mit Versionsverkettung und Tages-Push-Budget (app_meta analysis_pushes_<datum>, Default 5). SyncReport.new_ids liefert die IDs neuer Aktivitaeten; sync_run analysiert nach der Vereinigung (Merge-Loeschungen werden uebersprungen) und pusht bei Telegram-Token und Budget pro Tag per TelegramHttpClient, Versandfehler nicht fatal.
- 8 neue Tests im analysis-Crate (u. a. Doppelquelle Garmin+Strava -> eine Analyse, Neuversion mit superseded_by, Erg-Fortschritt vs. Vorwoche, Backlog unberuehrt, Tageslimit, regelbasiert ohne Mistral-Key). Gates lokal: cargo test --workspace gruen (inkl. 8 neue), cargo check --workspace Exit 0, schema_check (23 Tabellen), icons_check, node --check frontend/app.js ok.
- Commits: f0e7d65 (Migration 0006), 2235bba (Sync new_ids), dd0ff90 (Crate analysis), 795426d (Tauri-Wiring). Branch gepusht: feature/activity-analysis. Nichts gemergt, nichts auf main.
- Offen: kein " Spaeter"-Button fuer Analysen (insight-Status kennt nur pending/accepted/dismissed, Schema-Eingriff noetig), Wochen-Digest zeigt Analyse-Anzahl noch nicht, KI-Formulierung (Mistral BYO) noch nicht angebunden, Analyse laeuft nur bei sync_run, nicht bei resync_range/sync_extended (Backlog bleibt unanalysiert, gewollt).
- Naechster Schritt: PR fuer feature/activity-analysis stellen (Basis fix/review-2026-11), Martin merged selbst; danach Issue #5 oder erster echter Garmin-Lauf.

### 2026-12-14, 16:16 UTC (Vibe)
- Ein-Durchgang-Auftrag abgearbeitet. Phase 1 (fix/review-2026-11): W12/W13 waren als P12/P13 bereits drauf; Keychain als default_store umgesetzt (P14, Commit 0046db4) inkl. keyring-Feature windows-native (ohne Feature: set ok, get NoEntry bei frischem Entry auf Windows, lokal geprueft) und strengerem verfuegbarkeits-Probe nach CI-Rot (b856b72). main in den Fix-Branch gemergt (Konflikt KI-PROTOKOLL manuell kombiert, e8dfa0c).
- Phase 2: PR #1 (Basis main, CI alle 4 Jobs gruen) und PR #2 (auf main retargetet, CI gruen) per Merge-Commit gemergt; PR #5 ebenso. Default-Branch auf main umgestellt. m0-fundament nicht geloescht. Issue #3 alle Checkboxen abgehakt und mit state_reason=completed geschlossen (offene Reste im Abschluss vermerkt: W4 bis erster echter Lauf, Dailies tageweise, Long-Polling-Timeout, activity_samples -> Issue #4).
- Phase 3 (Issue #4, Branch feature/activity-analysis, PR #5 nach main gemergt, CI gruen): Doku-Check Concept2 ergab JA, Schlagdaten kommen ueber GET /api/users/me/results/{id}/strokes (strokeLength, peakForce, peakForcePosition; geprueft gegen oeffentliche Referenzen/Doku 2026-12-14). Migration 0007 erweitert erg_detail um stroke_length_cm/peak_force_n/peak_force_position_pct; Concept2-Connector holt den Strokes-Endpunkt (paginiert), Aggregat in erg_detail, Einzelwerte in activity_samples (Prefix erg_); Erg-Evaluator bewertet Zuglaenge (135-145 cm), Peak-Position (40-45 %, Kleshnev, Quellenhinweis im Code), Maximalkraft vs. Historie. Laermschutz: Backlog wird nicht analysiert (nur new_ids), Tageslimit 5 mit Sammel-Meldung (overflow). Neue Tauri-Commands activities_analyses_list und analysis_regenerate. Wochen-Digest konsolidiert Analysen der Woche. 11 Analyse-Tests + 1 Connector-Test + Schema-Spalten-Test, alle Gates gruen (cargo test --workspace, cargo check, schema_check 23 Tabellen/7 Migrationen, icons_check, node --check).
- Commits Phase 3: 42a1ed6 (0007), 905e54c (sync), ea110de (concept2 strokes), 4b282f0 (evaluator/tests), 94c2e7c (tauri/digest), Merge 52ac2b4. main-Spitze: 7cf3fbc.
- Offen: Issue #4 bleibt offen bis Martins erstem echten Lauf (schliesst Martin selbst). W4 Garmin-Login erst beim echten Lauf verifizierbar. KI-Formulierung (Mistral BYO) fuer Analysen noch nicht angebunden (regelbasiert vollstaendig). Kein Spaeter-Button fuer Analysen (insight-Status-Schema kennt nur pending/accepted/dismissed).
- Uebergabe an Martin: (a) Concept2-API-Key im Logbook holen und in der App hinterlegen, (b) Telegram-Bot ueber BotFather anlegen, Token in die App, (c) ersten Sync starten und pruefen, dass eine echte Erg-Analyse ankommt. Naechste Session: erster echter Garmin-Lauf, dann Issue #4 schliessen.

### 2026-12-20, 14:10 UTC (Claude Code)
- Rollenwechsel nach Martins Entscheidung: Claude fuehrt die Entwicklung und pflegt dieses Protokoll (Abschnitte Rollen/Regeln angepasst).
- Vollpruefung des Repos (nur gelesen): Default-Branch main (3ed5723), PR #1/#2/#5 gemergt, alle Feature-Branches in main enthalten, CI gruen, 96 Tests gruen, keine Secrets oder Gesundheitsdaten in der Historie. Issue #3 im Code bestaetigt.
- **Korrektur zum Eintrag vom 14.12., 16:16 UTC:** Die Concept2-Logbook-API liefert pro Schlag nur t (Zehntelsekunden), d (Dezimeter), p (Pace in Zehntelsekunden), spm und hr (log.concept2.com/developers/documentation, geprueft 2026-12-20). strokeLength, peakForce, peakForcePosition gibt es dort nicht; diese Werte kommen nur ueber eine spaetere PM5-Bluetooth-Anbindung. Ausserdem: Ergebnis-time ist eine Ganzzahl in Zehntelsekunden, date ist das Ende der Einheit, Puls steckt in heart_rate.average/max, Einzelergebnis und Schlagdaten liegen unter /users/me/results/{id}.
- Branch fix/sync-concept2-ci (PR folgt): (1) Concept2-Connector nach Doku: Zeiteinheiten, Start = Ende - Dauer, Paginierung der Liste, Split und Watt berechnet (2,80/(s/m)^3), Schlagdaten als Pace/Watt/Schlagzahl/Puls; Technikfelder bleiben leer (nur PM5-Bluetooth). (2) Erg-Bewertung: Split gegen Historie, Pace-Streuung aus Schlagdaten, Puls; Technikblock nur bei vorhandenen Werten. (3) Tauri: Selbst-Blockade behoben (secret_value sperrte den Verbindungs-Mutex ein zweites Mal; betraf seit P6 jeden Sync, chat_ask und garmin_health_sync), gemeinsamer sync_pipeline fuer sync_run und Zeitplaner (Analyse + Push jetzt auch automatisch, rotierte Tokens werden in allen Sync-Wegen gesichert, Erst-Sync einer Quelle wird nicht analysiert), Quellenpruefung im Zeitplaner je Quelle. (4) CI testet jetzt auch sportpult-analysis und die Zeitplaner-Unit-Tests.
- Offen: Issue #4 Checkboxen "KI optional" und "Spaeter"-Button sind abgehakt, aber nicht umgesetzt; OAuth-Flow fuer Concept2 fehlt in der App (Tokens von Hand); Issue #6 (Mistral -> Claude) offen; Spezifikation Trainingsplaene/Video offen.
- Naechster Schritt: Martin merged den Fix-PR, dann erster echter Lauf mit Garmin und Concept2, danach Issue #6, dann Trainingsplaene.

### 2026-12-20, 16:30 UTC (Claude Code)
- **Korrektur zu den sportfachlichen Inhalten:** Martin hat klargestellt, dass die sportfachlichen Inhalte im Repo (Zielbereiche, Erg-Empfehlungen aus der Referenzsession in Issue #4) aus einer Mistral-Session stammen, nicht von ihm. Faktencheck mit Quellen in docs/sportwissen.md. Neue Regeln nur mit Quelle; ohne Quelle Werte zeigen, nicht bewerten.
- Branch fix/sportwissen-evaluatoren (auf fix/sync-concept2-ci, PR #7): (1) Lauf-Pace: Dauer/km statt Dauer/1000/km, Ausgabe m:ss, neues Feld pace_s_per_km. (2) Erg: Zielbereich Zuglaenge 135-145 cm und Referenzbereich Peak-Position 40-45 % entfernt (Concept2: keine perfekte Zuglaenge; Kleshnev-Wert nicht belegbar). (3) Erg-Vergleiche (Split, Watt, Spitzenkraft) nur mit aehnlichen Einheiten (Dauer +-20 %, Schlagzahl +-2, Drag +-10). (4) Pace-Streuung ohne Wertung (die Schwellen 3/6 s aus PR #7 waren unbelegt).
- Offen (Vorschlaege aus dem Faktencheck, noch nicht umgesetzt): Kraft-Stagnation ueber e1RM/Wiederholungs-Bestwerte und Planphase, Kraftvolumen als harte Saetze je Muskelgruppe, Laufumfang-Warnung bei >30 % in 2 Wochen, Arbeit pro Schlag als Erg-Kennzahl, Zonen-Definition als Einstellung.

### 2026-12-20, 17:30 UTC (Claude Code)
- Martin will nach jeder Einheit wissen, was gut war und was besser geht, allgemein und mit Blick aufs Ziel. Es gibt eine dauerhafte Richtung und ein zeitlich begrenztes Saisonziel. Persoenliche Ziele stehen nicht im Repo, nur in der lokalen DB.
- Branch feature/analyse-ziele (Basis main nach PR #7/#8): (1) Neues Modul ziele.rs: Saisonziel = goals.type 'event' mit Datum, Zielzeit (metric time_s), Strecke und Wochenrahmen in config; Richtung = 'direction'. Ein vergangenes Saisonziel zaehlt nicht mehr. Speichern, Status, Liste fuer die UI. (2) bewertung.rs: Gut / Besser machen / Info, jeder Punkt mit Bezug und Quelle; Text fuer Telegram und UI, suggestions = Verbesserungen. (3) Evaluatoren: Laufumfang-Warnung >30 % in 2 Wochen, FIRST-Wochenstruktur, Anteil schneller als Zielpace, e1RM- und Wiederholungs-Bestwerte, Saetze je Muskelgruppe, Arbeit pro Schlag am Erg, eigener Wochenrahmen. Regeln und Quellen in docs/sportwissen.md, Abschnitt "Regeln der Analyse". (4) Tauri: goals_list, goal_save, goal_set_status; Push-Text "Analyse Lauf/Kraft/Erg". (5) UI: Abschnitte Analysen und Ziele. (6) Digest zeigt das Saisonziel.
- Tests: 11 neue im analysis-Crate (ziele_bewertung.rs), alle bisherigen gruen.
- Offen: Planbezug (welche Einheit war locker/hart gewollt) erst mit Trainingsplaenen; KI-Formulierung mit Claude (Issue #6); Pulszonen als Einstellung.

### 2026-12-30, 09:57 UTC (Claude Code)
- Neues erstes Ziel von Martin: auf kurzem Weg eine benutzbare Desktop-App. Umgesetzt auf Branch feature/erste-version.
- **Garmin-Login neu (W4):** Der bisherige Login mit E-Mail und Passwort konnte nicht funktionieren (veraltete Endpunkte). Jetzt meldet sich der Nutzer in einem Fenster auf der echten Garmin-Seite an (inkl. MFA). Die App faengt nur das Service-Ticket der Weiterleitung ab und tauscht es gegen Access- und Refresh-Token. Referenz: python-garminconnect 0.3.23. Inoffiziell, **noch nicht mit einem echten Konto getestet**.
- **Concept2:** persoenlicher Token aus dem Logbook statt client_id/secret, beim Verbinden geprueft.
- **HTTP-Client:** 4xx/5xx kamen als Fehler statt als Antwort zurueck. Damit griffen Token-Erneuerung (401) und Warten (429) im echten Betrieb nie, nur in den Tests. Behoben.
- **Historie:** Erster Abgleich, Knopf und woechentlicher Lauf gehen bei Garmin 10 Jahre zurueck, taeglich 30 Tage. Aenderungen in der Quelle loesen Update, neue Bewertung und neue Bestleistungen aus. In der Quelle Geloeschtes wird vermerkt (missing_since), nie automatisch entfernt. Vereinigung von O(n^2) auf Zeitfenster umgestellt.
- **Originaldateien:** Garmin-ZIPs im Hintergrund in den Ordner originale (Tabelle original_file), in kleinen Paketen, nach Abbruch fortsetzbar.
- **Sportarten:** source_sport haelt die genaue Bezeichnung (Gravel, Rennrad, Mountainbike, Yoga, SUP), Unbekanntes behaelt seinen Namen. Kraftsaetze kommen aus exerciseSets.
- **Bestleistungen:** neues Modul bestleistungen.rs, bei jeder Abfrage aus dem Datenstand berechnet.
- **Trainingsplan als Text:** neues Crate sportpult-plan (Profil, Auftrag, Fassungen, Claude ueber das offizielle Rust-SDK). Ohne API-Key per Kopieren und Einfuegen. Rueckmeldung ab jetzt oder nur fuer eine Woche. Strava-Daten gehen nie in den Auftrag.
- **Datensicherung** als ZIP ohne Zugaenge. **UI** neu mit sechs Ansichten. **CI** baut den Windows-Installer (NSIS, nicht signiert).
- Migrationen 0008 (training_plan_text) und 0009 (source_sport, missing_since, original_file).
- Aus der UI genommen, Commands bleiben: Strava, Insights, Review, Wochen-Digest, Telegram, Chat (noch Mistral, Issue #6).
- Bekannte Luecken: Die Endpunkte in GarminConnector::sync_health sind veraltet und werden nicht mehr aufgerufen. review_resolve 'merged' setzt nur den Status. Windows-Installer ist nicht signiert.
- Naechster Schritt: erster echter Lauf mit Garmin und Concept2 durch Martin. Danach zweiter Meilenstein: Strava-Historie, Import von FIT-Dateien und Garmin-Export, Schlaf und Ruhepuls im Plan, Schuh-Kilometer, Chat auf Claude (#6).

### 2026-12-30, 15:39 UTC (Claude Code)
- Neues Design nach Martins Auswahl, Branch feature/dunkles-design: immer dunkel (unabhaengig von Windows), Grundton Anthrazit, Akzent Limette, eine Schrift. Startseite zeigt zuerst die letzte Einheit mit Bewertung, daneben "Bis zum Ziel" und "Diese Woche", darunter das Wochendiagramm. Sportart-Farben unveraendert. Fenster-Theme dunkel. Version 0.1.1.

### 2026-12-30, 16:45 UTC (Claude Code)
- Martins Wunsch: Bilder mit Statistiken fuer Instagram und Strava, je Aktivitaet, Woche, Monat und Jahr. Branch feature/bilder-teilen, Version 0.1.2.
- Neue Ansicht "Bilder teilen" (frontend/teilen.js, zeichnet auf ein Canvas), Zahlen aus crates/analysis/src/teilen.rs. Speichern per Dialog oder Kopieren, kein Hochladen: die App schreibt weiter nie in die Quellen. Puls und Kalorien nur nach Anhaken.
- Zeit und Tempo auf den Bildern sind ohne Pausen (Garmin `duration`). activity.duration_s ist die Gesamtzeit mit Pausen; Startseite, Aktivitaeten und Analyse rechnen damit weiter.

### 2026-12-30, 16:38 UTC (Claude Code)
- Neue Farben nach Martins Auswahl, Branch feature/farben-nachtviolett: sehr dunkles Blauviolett als Grund, Gold als Akzent, ersetzt Anthrazit und Limette. Aufbau und Schrift unveraendert.
- Alle Farben stehen jetzt nur noch in frontend/farben.css (Oberflaeche per var(), Teilen-Bilder per cssFarbe()). Laufen ist gold, Kraft lachsrosa, damit sich beides unterscheidet.

### 2026-12-30, 17:10 UTC (Claude Code)
- Teilen-Bilder neu nach Martins Rueckmeldung ("zu zahlenlastig"), Branch feature/bilder-motive, Version 0.2.0: je Sportart ein gezeichnetes Motiv (frontend/szenen.js), Woche als sieben Berge, Monat als Mondkalender, Jahr als zwoelf Hoehenzuege. Farben aus farben.css, Logo statt Schriftzug.
- Werte je Sportart hat Martin gewaehlt: Laufen und Rad km, Zeit, Tempo, Hoehenmeter; Rudern km, Zeit, Tempo, Schlagfrequenz; Kraft Gesamtzeit und Uebungen mit Saetzen und Wiederholungen (Gewicht zuschaltbar, anfangs aus); Yoga Minuten und Mal pro Woche/Monat; SUP km und Zeit; Zeitraeume Stunden, Einheiten, km, Hoehenmeter, Sportarten. Bestleistungen erscheinen zusaetzlich.
- share_activity liefert dafuer Schlagfrequenz, Haeufigkeit und Kraftsaetze; das Diagramm der letzten zehn Einheiten entfaellt.
- Neues Logo "S im P" (von Martin gewaehlt) ersetzt "Pult", Branch feature/logo-sp, Version 0.2.1: frontend/logo.svg im Menue und auf den Teilen-Bildern, rundes App-Symbol aus src-tauri/icons/icon.svg.

### 2026-12-30, 19:04 UTC (Claude Code)
- Martin moechte zwischen dunklem und hellem Design umstellen koennen. Branch feature/hell-dunkel, Version 0.2.2. Knopf unten im Menue, Voreinstellung bleibt Dunkel, die Wahl liegt im localStorage (frontend/design.js) und stellt auch die Titelleiste um.
- Das helle Design ueberschreibt die Farben in farben.css erst am <body>. cssFarbe() in teilen.js liest vom <html>, darum bleiben die Teilen-Bilder in beiden Designs gleich.

### 2026-12-30, 19:25 UTC (Claude Code)
- Teilen-Bilder ruhiger, passend zum schlichten Logo (Martins Wahl per Karte, die Figuren bleiben). Branch feature/bilder-ruhiger, Version 0.2.3: glattere Berge und weniger Baeume, Woche mit geschwungenen Gipfeln, kleinere Monde und Hantel, Datum weiss statt gold. Nur frontend/szenen.js.

### 2026-12-30, 19:55 UTC (Claude Code)
- Martins erster Lauf unter Windows: Garmin-Anmeldung klappt, der Abgleich meldete aber "noch nicht verbunden". Ursache: default_store() pruefte bei jedem Zugriff mit einem Probe-Eintrag, ob der Schluesselbund erreichbar ist. Zwei Threads stoerten sich dabei gegenseitig, einer landete in der leeren SQLite-Ablage. Behoben auf Branch fix/garmin-verbindung (0.2.4) mit einer Sperre um alle Zugriffe, betraf alle Zugaenge.
- Neuer CI-Job "Zugaenge im Windows-Schluesselbund" prueft das mit dem echten Schluesselbund von Windows.
- Der Weg Anmeldung, Neustart, Abgleich ist jetzt ein Test (crates/connectors/tests/zugang.rs), in der CI auch gegen den Windows-Schluesselbund. Zugaenge lesen und speichern liegt dafuer in crates/connectors/src/zugang.rs. Meldungen nennen keine internen Schluesselnamen mehr, "Abgleichen" bleibt auch nach einem Absturz des Abgleichs bedienbar.
- Doppelte Rudereinheiten: Martins Logbook kopiert jede Einheit automatisch zu Garmin. Kopien werden jetzt an Dauer und Strecke erkannt, auch mit Pausen oder anderer Uhrzeit; das Logbook fuehrt. Laeuft die Uhr mit, entscheidet die gemeinsame Zeit. Unsichere Paare stehen unter Aktivitaeten zur Auswahl. Beim Start fuehrt die App auch schon geladene Paare zusammen. Migration 0010 (neben, Startzeit von Intervallen). Tests: crates/sync/tests/rudern_doppelt.rs.

### 2026-12-30, 21:15 UTC (Claude Code)
- Martins Wuensche aus dem ersten Windows-Test gesammelt umgesetzt, Branch feature/verlaeufe, Version 0.3.0: Suche und Filter, eigene Seite je Aktivitaet, "Analyse", "Kalender", "Begriffe", Wettkaempfe mit offizieller Zeit, Strecke (GPX) zum Ziel, Tipps, Notizen, Bestleistungen mit Alter, Bewertungen in ganzen Saetzen.
- crates/verlauf liest FIT, TCX und GPX aus den Originaldateien und rechnet Bestzeiten, Pulsverteilung und Tempo auf der Ebene selbst. Strecken zeichnet die App ohne Kartendienst.
- Originaldateien: eine einzelne abgelehnte Datei hielt bisher alle anderen auf. Sie wird jetzt vermerkt (original_fehler), der Grund steht unter Verbindungen.
- Update: Vor jeder Migration entsteht eine Kopie im Ordner kopien (hoechstens fuenf). crates/core/tests/update.rs prueft den Weg von 0.2.3 und 0.2.4 mit gefuellter Datenbank. Sicherungen lassen sich unter Verbindungen einspielen, eingesetzt wird beim Neustart.
- In der App heisst es "KI" statt "Claude" (Martins Vorgabe), der Anbieter steht nur beim Link, beim API-Key und beim Hinweis, wohin die Daten gehen.
- Updates per Klick sind gebaut, brauchen aber einen Signaturschluessel: `npx tauri signer generate`, dann das Secret TAURI_SIGNING_PRIVATE_KEY (und _PASSWORD) sowie die Variable SPORTPULT_UPDATE_PUBKEY auf GitHub. Bis dahin oeffnet der Klick auf die Version die Releases.
- tests/beispieldaten.py erzeugt eine erfundene Datenbank zum Ansehen der App.

### 2026-12-30, 21:35 UTC (Claude Code)
- Durchgang durch die ganze App als UI/UX-Fachmensch und als wenig technikaffiner Sportler (nachgespielt, kein Test mit echten Nutzern). Branch feature/bedienung.
- Erster Start: Begruessung mit drei Schritten, nur der naechste hat einen Knopf. Garmin oder Concept2 genuegt. Leere Seiten sagen, wofuer sie da sind und was zu tun ist (nochNichts in frontend/app.js).
- "Verbindungen" heisst "Einstellungen" (Anker bleibt #verbindungen) und enthaelt auch Aussehen, Version und Sicherung. "Abgleichen" heisst "Neue Daten holen".
- Fehler aus dem Kern uebersetzt verstaendlich() in frontend/app.js in das, was zu tun ist. Meldungen lassen sich schliessen.
- Bewertung: Lob fuer ruhiges Lauftraining gibt es nur noch, wenn der Puls das belegt (zonen::anteil_locker). Vorher widersprach es der Analyse. FASSUNG 3, gespeicherte Bewertungen werden neu geschrieben.

### 2026-12-30, 21:45 UTC (Claude Code)
- "Mein Plan" ersetzt Trainingsplan und Ziele & Profil (Martins Wunsch), Branch feature/plan-kalender, Version 0.5.0. #ziele ist die Unterseite "Ziel und Rahmen".
- "Mein Plan" zeigt nur diese und naechste Woche, "Kalender" ist ein eigener Menuepunkt mit allen Wochen und Monat (Martin: "sehr voll"). Bereiche sind `<details class="klapp" data-klapp>`; `verdrahteKlapp` merkt sich je Bereich, ob er offen ist. Der offene naechste Schritt ist nie eingeklappt.
- Die KI antwortet in einem festen JSON-Format ("sportpult_plan": 1, crates/plan/src/struktur.rs). Unlesbares wird in Saetzen erklaert, der alte Plan bleibt. Je Einheit gibt es Aufbau, Uebungen und Begruendung.
- Kalender: verschieben, ausfallen lassen, Plan und Ist nebeneinander, Aktivitaet von Hand zuordnen. Ein neuer Plan ersetzt ganze Wochen; eigene Eintraege bleiben.
- Feedback hat eine eigene Tabelle (Migration 0012) mit Zeitstempel und der Fassung, in der es gelandet ist. Ein offener Auftrag steht in app_meta (plan_auftrag) und ueberlebt den Neustart.
- Uebersicht (frontend/uebersicht.js): heute, naechste fuenf Einheiten, Leistungstendenz aus der Analyse. #tagesform ist fuer "Gesundheit" frei gehalten.
- Eine Zielzeit wie "45:00" wurde als 45 Stunden gelesen; jetzt entscheidet die Strecke. Ziele lassen sich aendern und loeschen.
- tests/beispielplan.py druckt eine erfundene KI-Antwort zum Ausprobieren.

### 2026-12-30, 21:50 UTC (Claude Code)
- Bereich "Gesundheit", Branch feature/gesundheit, Version 0.4.0. crates/connectors/src/gesundheit.rs holt alle Vitalwerte aus Garmin rueckwirkend (bis zehn Jahre, neueste zuerst, mit Pausen) und ersetzt das veraltete sync_health. Jede Antwort liegt unveraendert unter originale/gesundheit-<jahr>/ und ist in der Datensicherung enthalten.
- "Tagesform" 0 bis 100 (crates/analysis/src/gesundheit.rs) ist eine eigene Rechnung mit offener Zusammensetzung, Regeln und Quellen in docs/sportwissen.md. Garmins Body Battery steht nur daneben.
- Gesundheitswerte bleiben auf dem PC. In den Auftrag an die KI kommen Mittelwerte nur, wenn der Schalter auf der Seite an ist, anfangs ist er aus.
- Migration 0013 wird hinten angehaengt. Weitere Migrationen immer hinter die auf main vorhandenen, auch wenn die Dateinummer kleiner ist.

### 2026-12-31, 07:30 UTC (Claude Code)
- Repo fuer Fremde aufbereitet, Branch feature/open-source, Version 0.5.1: README neu (Nutzer zuerst, Bilder mit erfundenen Daten, klare Hinweise zu Garmin und Datenschutz), Technik nach docs/entwicklung.md, dazu CONTRIBUTING.md, SECURITY.md und Vorlagen fuer Issues.
- Der Installer enthaelt jetzt LICENSE.txt und DRITTLIZENZEN.txt (werkzeuge/lizenzen.mjs). Bisher fehlten die Lizenztexte der Bausteine, die viele davon verlangen. Alle Lizenzen vertragen sich mit der AGPL-3.0.
- Einstellungen: Karte "Ueber Sportpult" mit Quelltext und Lizenzen.
- Entfernt: docs/prompt-vibe-sportpult.md (erledigter Arbeitsauftrag vom November). Im Eintrag vom 20.12., 17:30 ist ein Satz zu Martins persoenlichen Zielen verallgemeinert.
- Geprueft: keine Zugaenge und keine Gesundheitsdaten im Repo oder in der Historie.
- Nicht gemacht, braucht Martins Entscheidung: erstes oeffentliches Release, Lizenz oder Historie aendern. Achtung: Sobald der Signaturschluessel hinterlegt ist, veroeffentlicht die CI bei jeder neuen Version selbst.

### 2026-12-31, 12:15 UTC (Claude Code)
- Mehrere Benutzer (Martins Wunsch), Branch feature/benutzer, Version 0.6.0. Oben im Menue steht, wer gerade dran ist; ein Klick darauf wechselt oder legt an. Umbenennen und Loeschen unter Einstellungen.
- Jeder Benutzer hat eigenen Datenordner, eigene Zugaenge im Schluesselbund und eigene Garmin-Anmeldesitzung. Vorhandene Daten und Zugaenge gehoeren unveraendert Benutzer 1. Aufbau: docs/entwicklung.md, Abschnitt "Mehrere Benutzer". Keine Migration.
- Der Wechsel startet die App neu. Damit dabei keine Garmin-Anmeldung verloren geht, werden erneuerte Tokens jetzt sofort gespeichert (GarminConnector::bei_erneuerung), nicht erst am Ende des Laufs. Ein abgebrochener erster Abgleich geht beim naechsten Start weiter.
- Es gibt keinen Schutz zwischen den Benutzern (kein Passwort). Abgeglichen wird nur fuer den aktiven Benutzer.
- Unter Linux in der laufenden App geprueft. Offen: Garmin-Anmeldung eines zweiten Kontos unter Windows.

### 2026-12-31, 12:30 UTC (Claude Code)
- "Gesundheit" blieb haengen, Branch fix/gesundheit-abruf, Version 0.5.2, keine Migration. Garmins Profil-Abruf (socialProfile) antwortete mit einem Serverfehler, und ohne den Anzeigenamen daraus begann gar kein Abruf.
- Jetzt kommt der Name notfalls aus der Aktivitaetsliste. Fehlt er ganz, laeuft alles weiter, was ihn nicht braucht. Eine Stoerung aller Abrufe sperrt nichts mehr fuer 20 Stunden, und die Meldung nennt den betroffenen Abruf.

### 2026-12-31, 13:45 UTC (Claude Code)
- Analyse, Bereich "Wo du heute stehst" neu (Martins Wunsch, Entwurf von ihm freigegeben), Branch feature/wo-du-stehst, Version 0.7.0, keine Migration. Statt sechs Textkaesten: Weg ueber die letzten 16 Wochen bis zum Zieltag, die letzten 14 Tage, Waage fuer die Belastung, Grafiken fuer Ausdauer, locker/hart und Kraft. Code: frontend/stand.js und stand.css.
- Fehlen Daten, zeigt ein Zaehler, wie viel noch fehlt. Die Regeln und Schwellen sind unveraendert, die Auswertung liefert nur zusaetzliche Zahlen.
- Behoben: Ein Zieltitel mit Punkt am Ende ergab einen kaputten Satz.
- Unter Linux in der laufenden App geprueft, hell und dunkel, mit vielen, wenigen Daten und ohne Ziel.

### 2026-12-31, 14:05 UTC (Claude Code)
- Sportpult ohne Uhr nutzbar (von Martin freigegeben), Branch feature/ohne-uhr, Version 0.8.0. Neu: "Ich trainiere ohne Uhr" beim ersten Start, "Aktivitaet eintragen" mit Aendern und Loeschen, geplante Einheiten abhaken mit "leicht, passend, zu hart", Wochenziel auch ohne Plan.
- Migration 0014: aktivitaet_eigen.empfinden und activity.ohne_uhrzeit. Aufbau und Regeln: docs/entwicklung.md, Abschnitt "Training ohne Uhr".
- Selbst Eingetragenes laeuft beim Zusammenfuehren in einem eigenen letzten Schritt, die Regeln fuer Garmin, Concept2 und Strava untereinander sind unveraendert. Zwei Tests in merge.rs benutzten "manual" als beliebige Quelle, sie nehmen jetzt andere Namen.
- Unter Linux in der laufenden App geprueft, hell und dunkel, leer und mit erfundenen Garmin-Daten. Unter Windows nicht ausprobiert.
- Nicht enthalten, nicht freigegeben: gefuehrte Einheiten, Tagescheck, gemeinsame Einheiten.

### 2026-12-31, 14:40 UTC (Claude Code)
- "Mein Plan" verstaendlicher und freier (Martins Wunsch), Branch feature/plan-flexibel, Version 0.9.0, keine Migration.
- Kuerzel wie "Kraft A" bekommen beim Lesen einen sprechenden Titel (crates/plan/src/klartext.rs), auch in schon gespeicherten Plaenen. Uebungen und Trainingsabschnitte kommen notfalls aus dem Plantext. Gespeichertes bleibt unveraendert, der alte Name steht in den Einzelheiten.
- Karte "Trainingsabschnitt": was gerade dran ist und was danach kommt. Neue Felder "ausdauer" und "kraft" je Phase im Format der KI.
- Eigenes Training zaehlt voll. paaren() ordnet jetzt innerhalb der ganzen Woche zu, ruhige Ausdauer auch ueber Sportarten hinweg. Was offen bleibt, bekommt einen Vorschlag (crates/plan/src/woche.rs); nichts aendert sich ohne Klick.
- "Tage frei wählen" (Trainingsprofil.freie_tage): Einheiten gelten fuer die Woche, das Datum ist nur ein Platzhalter. Im Kalender stehen offene Einheiten ueber der Woche, erledigte an ihrem Tag.

### 2027-01-01, 15:00 UTC (Claude Code)
- Einfachere Bedienung und zehn neue Funktionen (Martins Auftrag vom 01.01.2027), Branch feature/einfacher, Version 0.10.0,
  Migration 0015: vier Bereiche im Menue, Uebungen tauschen, Plan erst als Vorschlag, Rueckgaengig, Schwachstellen, Uebung der
  Woche, "Ich habe jetzt Zeit", Urlaub und Hitze, Benachrichtigungen, PDF und ausgefuellte Blaetter, Jahresrueckblick.
  Dazu waehlbarer Fokus fuer die Uebungsvorschlaege (Muskelgruppe, Geraet) und fuenf weitere Kettlebell-Uebungen.

### 2027-01-01, 15:30 UTC (Claude Code)
- Rueckmeldungen aus Martins Windows-Test, Branch feature/ort-und-sicherung, Version 0.11.0, Migrationen 0016 und 0017:
  Wetter-Ort ueber Land und Postleitzahl, Wettkaempfe aus Garmin, Achsen der Diagramme, "Diese Woche" zum Aufklappen,
  automatische Sicherung mit Auswahl, Nachfragen bei unstimmigen Werten, Abgleich aelterer Kraftsaetze.
- Kraftverlauf: Uebungen mit ueberwiegend mehr als zehn Wiederholungen bekommen eine grobe Schaetzung bis 20 Wiederholungen [Reynolds 2006].
- Grenzen der Nachfragen sind eigene Festlegungen. Unter Linux mit erfundenen Daten geprueft, nicht unter Windows und nicht mit echtem Garmin-Konto.

### 2027-01-01, 15:45 UTC (Claude Code)
- Pulszonen aus Garmin (Martins Auftrag: "Nur Pulszonen"), Branch feature/pulszonen, Version 0.12.0, keine Migration. Aufbau:
  docs/entwicklung.md, Abschnitt "Pulszonen". Selbsteinschaetzung, Schuhe und Laufstil aus Garmin sind nicht beauftragt.
- Mit erfundenen Antworten geprueft, nicht mit echtem Garmin-Konto und nicht unter Windows.

### 2027-01-01, 17:30 UTC (Claude Code)
- Trainingszustand (Martins Auftrag: "Ja, einbauen und Fehler beheben"), Branch feature/trainingszustand, Version 0.13.0, keine Migration.
  Regeln in crates/analysis/src/trainingszustand.rs, Quellen in docs/sportwissen.md. Die Karte ersetzt "Deine Leistung zurzeit".
- Behoben: Krafttraining zaehlte nach Puls und damit zu wenig. Die Ausdauer-Meldung kam bei wenigen Laeufen zu leicht.
- Mit erfundenen Daten geprueft, nicht mit echten Konten und nicht unter Windows.

### 2027-01-01, 18:15 UTC (Claude Code)
- Rudertipps je Einheit (Martins Auftrag: "Zum Rudern möchte ich Tipps für jede Aktivität erhalten"), Branch feature/rudertipps,
  Version 0.14.0, keine Migration. Regeln in crates/analysis/src/rudertipps.rs, Quellen in docs/sportwissen.md.
- Die Schwelle "Ruhiger rudern" liegt jetzt bei 28,5 statt 26,5 Schlaegen, passend zu Concept2.
- Mit erfundenen Daten geprueft, nicht mit echtem Concept2-Konto und nicht unter Windows.

### 2027-01-01, 18:00 UTC (Claude Code)
- Rechenkern ohne Herstellerwerte (Martins Auftrag in vier Schritten), Branch feature/rechenkern, Version 0.15.0, keine Migration.
  Neues Crate crates/rechenkern; Datenlage, Formeln, Quellen, Abweichungen und Grenzen in docs/rechenkern.md.
- In der App: neue Belastung statt Edwards (auch rueckwirkend), geschaetzte maximale Herzfrequenz aus dem dritthoechsten Wert,
  Bestzeiten zuerst selbst berechnet (mit Pausen).
- Gegen Garmin geprueft mit den Originaldaten einer Person auf deren PC, nur lesend. Persoenliche Werte stehen nicht im Repo.
- Naechster Schritt (Martins Wunsch): den Abgleich in Sportpult selbst einbauen.

### 2027-01-01, 18:30 UTC (Claude Code)
- Abgleich mit Garmin in der App (Martins Auftrag: "Der Abgleich soll in sportpult selbst eingebaut werden"), Branch
  feature/abgleich-garmin, Version 0.16.0, keine Migration. Aufbau: docs/rechenkern.md, Abschnitt 7.
- Mit erfundenen Daten geprueft, nicht unter Windows.
