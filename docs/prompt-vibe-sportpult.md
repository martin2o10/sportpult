AUFTRAG: Review-Funde in sportpult beheben (Repo martin2o10/sportpult, Basis main @ 74f37d5)

KONTEXT
Sportpult ist eine lokal-first Desktop-App (Tauri 2, Rust-Workspace, SQLite), die
Sportdaten aus Garmin, Strava und Concept2 sammelt und vereint. Ein Code-Review hat
Fehler gefunden, die vor dem ersten echten Sync-Lauf behoben sein müssen. Die
Konzept-Entscheidungen unten gelten unverändert und sind der Maßstab.

KONZEPT (nicht verhandelbar)
- Sync: Pull, Lookback 30 Tage, wöchentlich 90 Tage, SHA-256 über den Roh-Payload,
  Stufe 1 Hash über die Liste, Stufe 2 Detail nur bei Hash-Änderung (in den ersten
  14 Tagen nach Aufzeichnung Details immer), Upsert über (source, external_id), alte
  Version VOR dem Überschreiben in activity_history, Rohdaten IMMER speichern,
  manuelle Funktion "Zeitraum neu abgleichen".
- Vereinung: Fingerprint Startzeit ±180 s + Sportart + Dauer; die ursprüngliche
  Quelle gewinnt (Garmin für Uhr-Aufzeichnungen, Concept2 für Ergs, Strava nur ohne
  primäres Pendant); Ränge in source_priority; automatischer Master-Wechsel;
  Mehrdeutiges in merge_review statt blind zu mergen.
- Die App schreibt NIE zu den Quellen zurück.
- Secrets nur lokal, nie im Repo, in Commits, Logs, Fehlermeldungen oder sync_state.
  Keine echten Gesundheitsdaten in Fixtures.
- KI nie Pflicht: alles funktioniert regelbasiert ohne Mistral.

ARBEITSREGELN
- Arbeite auf einem neuen Branch `fix/review-2026-11` (von main). Kein Push auf main.
- Ein Commit pro Paket (P1 … P11), Commit-Text auf Deutsch, Paketnummer vorn.
- Erst den fehlschlagenden Test schreiben, dann den Fix. Jeder Fund unten bekommt
  mindestens einen Test, der ohne den Fix rot ist.
- Nach jedem Paket: `cargo test --workspace` und `cargo check --workspace` grün,
  `node tests/schema_check.mjs` grün. Neue Migrationen nur als neue Datei
  (0003_…, 0004_…), bestehende Migrationen NIE ändern.
- Wo unten "PRÜFEN" steht: gegen die offizielle API-Doku oder eine aktuelle
  Referenz-Umsetzung verifizieren und die Quelle im Commit-Text nennen. Nicht raten.
  Wenn nicht verifizierbar: Code so lassen, TODO mit Begründung, im Bericht melden.
- Keine neuen Abhängigkeiten ohne Begründung im Bericht.
- Am Ende: Bericht je Paket (was geändert, welche Tests neu, was offen/unsicher),
  Zahl der Tests vorher/nachher.

PAKETE (in dieser Reihenfolge)

P1 – CI rot: PNG-Icons sind RGB statt RGBA
  Belegt: `cargo check --workspace` auf Linux bricht ab mit
  "proc macro panicked … icon src-tauri/icons/32x32.png is not RGBA" (exit 101).
  Windows nutzt icon.ico und ist deshalb grün.
  Fix: tests/mkicons.mjs erzeugt PNG-Farbtyp 6 (RGBA, 4 Bytes/Pixel), Icons neu
  erzeugen und committen. Alternativ `npx tauri icon`.
  Akzeptanz: Job "Tauri-App kompilieren" grün; `file src-tauri/icons/*.png` zeigt RGBA.

P2 – Sync-Engine: Kraftsätze, Historie, Rohdaten (crates/sync/src/engine.rs, upsert)
  a) Kraftsätze werden bei jedem Detailabruf erneut eingefügt (3 → 6 beim zweiten
     Lauf). Fix: in derselben Transaktion vorher
     `DELETE FROM strength_set WHERE activity_id=? AND source=?`.
  b) Im 14-Tage-Fenster schreibt jeder Detailabruf eine Historienzeile und zählt als
     "changed", auch ohne Änderung. Fix: Detail-Hash vergleichen; Historie + UPDATE
     nur bei echter Änderung; sonst "unchanged". Test
     `aktives_fenster_prueft_details_immer` entsprechend anpassen.
  c) raw_payload wird überschrieben (UNIQUE source+external_id), alte Rohfassung geht
     verloren; raw_payload.hash enthält den Listen-Hash, payload aber das Detail.
     Fix (Migration 0003): Spalten `list_hash` und `detail_hash`; alte Rohfassung vor
     dem Überschreiben aufbewahren (eigene Tabelle raw_payload_history oder
     anhängendes Modell mit UNIQUE(source, external_id, detail_hash)).
  Akzeptanz: Wiederholter Sync mit gleichem Payload → Zahl Kraftsätze und
  Historienzeilen bleibt gleich; geänderter Payload → genau eine Historienzeile und
  alte Rohfassung abrufbar.

P3 – Master-Regel: nachrangige Quelle überschreibt den Master (BLOCKER)
  Belegt: Garmin- und Strava-Aktivität gemergt (Master garmin, 10000 m). Danach
  Strava-Sync: die Garmin-Zeile hat 9800 m und Strava-Dauer, source_master bleibt
  "garmin".
  Fix: In upsert die Felder von `activity` nur schreiben, wenn die Quelle laut
  source_priority mindestens so gut ist wie source_master. Nachrangige Quellen
  aktualisieren nur raw_payload und activity_source_link. Saubere Variante: normierte
  Werte je Quelle in `activity_source_data` (Migration) speichern und `activity` per
  Master-Regel daraus ableiten; dann kann ein Master-Wechsel auch die Werte
  übernehmen.
  Akzeptanz: Test "Garmin + Strava → Merge → erneuter Strava-Sync" lässt Werte und
  Master unverändert; "Strava zuerst, Garmin später" wechselt Master UND Werte auf
  Garmin.

P4 – Normierung in den Connectors (Sportart, Zeit, Dauer)
  a) Sportarten passen nie: Garmin typeKey "running", Strava "run"/"Run",
     Concept2 fest "rowing", Garmin "indoor_rowing". Fix: eine zentrale
     Abbildung Quell-Sportart → kanonische Sportart (z. B. running, cycling, rowing,
     strength, swimming, other) in crates/sync, alle Connectors nutzen sie. Die
     Quell-Sportart bleibt im raw_payload erhalten.
  b) Dauer: für den Fingerprint immer Gesamtzeit (Strava elapsed_time, Garmin
     elapsedDuration bzw. duration). PRÜFEN: Feldnamen in der Garmin-Antwort.
  c) Concept2 `date` ist "YYYY-MM-DD HH:MM:SS" in Ortszeit, Zeitzone in eigenem
     Feld (PRÜFEN). Fix: in RFC 3339 UTC umrechnen.
  d) Nie auf Utc::now() zurückfallen (garmin.rs parse_garmin_time, merge.rs ActRow,
     engine.rs in_detail_window). Unlesbare Zeit → SyncError::InvalidData, Eintrag
     überspringen und zählen.
  Akzeptanz: Fixtures im echten Format je Quelle (anonymisiert, erfundene Werte);
  Garmin-Lauf + Strava-"Run" desselben Trainings werden gemergt; Concept2-Zeit
  landet korrekt in UTC.

P5 – Vereinung robust machen (crates/sync/src/merge.rs, Migration)
  a) merge_review wird bei jedem Lauf neu angelegt (3 Läufe → 3 Einträge). Fix:
     UNIQUE(activity_id, candidate_source, candidate_external_id) + INSERT OR IGNORE;
     status 'ignored' respektieren; candidate_external_id = echte externe ID.
  b) Garmin und Concept2 haben beide Rang 1 → jede Erg-Einheit landet im Review.
     Fix: Einträge ('rowing','concept2',1), ('rowing','garmin',2) (nach P4 kanonisch).
  c) Bei Dreiergruppen wird nur ranked[1] erfasst → alle gleichrangigen Kandidaten.
  d) Gruppenbildung vergleicht nur mit dem ersten Eintrag der letzten Gruppe; eine
     dazwischenliegende Aktivität anderer Sportart verhindert echte Paare. Fix: je
     Aktivität alle Kandidaten im Fenster ±180 s per SQL suchen; nur Paare aus
     VERSCHIEDENEN Quellen; symmetrische Dauer-Toleranz.
  e) DELETE der Dublette löscht per CASCADE deren Historie und Reviews und setzt
     planned_workouts.activity_id auf NULL; erg_detail (PK activity_id) kollidiert,
     wenn der Master auch eins hat. Fix: Historie, Reviews, planned_workouts vorher
     umhängen; erg_detail zusammenführen statt UPDATE.
  Akzeptanz: Merge 3× hintereinander ist idempotent; Test mit Dreiergruppe,
  dazwischenliegender Aktivität, erg_detail an beiden Zeilen, planned_workout.

P6 – Tauri: UI-Thread und Datenbankzugriff (src-tauri/src/lib.rs)
  a) Synchrone Commands laufen in Tauri 2 auf dem Hauptthread; sync_run blockiert mit
     Netz und sleep die Oberfläche. Fix: async fn + tauri::async_runtime::spawn_blocking
     für sync_run, merge_run, insights_run, chat_ask; Fortschritt per Event.
  b) Jeder Command öffnet eine neue Verbindung und spielt Migrationen ein, kein
     busy_timeout, kein WAL. Fix: Migration einmal beim Start; Verbindung im
     Tauri-State hinter Mutex; PRAGMA journal_mode=WAL und busy_timeout; Vereinung
     serialisiert.
  c) Strava-Ratelimiter schläft bei 1000/Tag bis Mitternacht. Fix: abbrechen mit
     klarer Meldung statt schlafen.
  Akzeptanz: cargo check grün; zwei gleichzeitige Commands erzeugen kein SQLITE_BUSY.

P7 – Secrets (Sicherheit)
  a) Command secret_get gibt jedes Secret (auch garmin_password) ans Frontend; dazu
     csp: null und withGlobalTauri. Fix: secret_get entfernen, secret_is_set(key) ->
     bool einführen; secret_set nur für eine feste Liste erlaubter Schlüssel; CSP in
     tauri.conf.json setzen.
  b) Telegram-Bot-Token steht in der URL; ureq-Transportfehler enthalten die URL und
     damit den Token. Fix: Token als Secret; Fehler über eigene Abbildung ohne URL.
  c) HttpError::Status und die Connector-Fehler hängen den ganzen Antwort-Body (und
     URL) an; das landet in sync_state.last_error und im Frontend (z. B. SSO-HTML mit
     E-Mail). Fix: nur Statuscode + Endpunkt (ohne Query), Body höchstens gekürzt und
     nie bei 400/401/403 der Auth-Endpunkte.
  Akzeptanz: Test mit präpariertem Body/URL, der Token, Passwort und E-Mail enthält:
  weder sync_state.last_error noch der an Tauri zurückgegebene Fehler enthält sie.
  Test, dass Debug/Display eines Connectors keine Secrets zeigt.

P8 – OAuth-Tokens Strava/Concept2
  Neue Refresh-Tokens werden nur im Speicher gehalten und gehen nach dem Lauf
  verloren; das Strava-Access-Token wird ohne Ablaufprüfung benutzt; kein Refresh
  bei 401; Concept2 erneuert bei jedem Lauf (expires_at immer None).
  Fix: Connector gibt neue Tokens (access, refresh, expires_at) zurück oder bekommt
  einen Speicher-Callback; nach jedem Refresh sofort im SecretStore sichern;
  expires_at speichern und vor jedem Aufruf prüfen; bei 401 einmal erneuern und
  wiederholen. PRÜFEN: Rotationsverhalten bei Strava und Concept2 laut Doku.
  Akzeptanz: Test über zwei Läufe mit Token-Rotation im Mock; Test 401 → Refresh → ok.

P9 – Garmin-Connector
  a) list blättert die gesamte Historie (Abbruch erst bei leerer Seite). Fix:
     Abbruch, sobald der älteste Eintrag einer Seite vor `from` liegt (Liste ist
     absteigend), oder Datumsparameter nutzen (PRÜFEN).
  b) Login vermutlich nicht lauffähig: ureq ohne Feature "cookies" (CSRF hängt an
     Session-Cookie), DI-Token-Austausch sendet nur `ticket`, kein User-Agent, kein
     MFA-Pfad. Fix: PRÜFEN gegen eine aktuelle Referenz-Umsetzung (z. B. garth bzw.
     python-garminconnect), Cookie-Jar aktivieren, fehlende Parameter ergänzen, MFA
     erkennen und mit klarer Meldung abbrechen. Kein echter Login in Tests.
  c) sync_health: `if let Ok(..)` verschluckt Fehler inkl. 429; Dailies älter als 30
     Tage werden nie geholt; keine Rohdaten in raw_payload; keine Transaktion.
     Fix: Fehler zählen und in sync_state melden, Rohdaten speichern, Transaktion.
     PRÜFEN, ob "Dailies in 30-Tage-Fenstern" einen Bereichsabruf je 30 Tage meint.
  Akzeptanz: Mock mit 3 Seiten, von denen nur die erste im Fenster liegt → genau 1
  bzw. 2 Abrufe; Test für 429 in sync_health.

P10 – Rate-Limits und Fehler mitten im Lauf
  a) HttpResponse um Header erweitern; Retry-After und Strava X-RateLimit-Usage
     auswerten; exponentieller Backoff (min. 1 s); Strava-Zähler über Läufe hinweg in
     sync_state.stats.
  b) Ein fehlgeschlagener Detailabruf bricht den ganzen Lauf ab. Fix: fehlgeschlagene
     IDs sammeln, weitermachen, im Report und sync_state ausweisen.
  c) Lücken: from = min(now − 30 d, last_success_at), damit eine längere Pause der App
     keine Lücke erzeugt.
  Akzeptanz: Test "429 beim 3. Detailabruf" → übrige Einträge importiert, Fehler in
  sync_state, nächster Lauf holt den fehlenden nach.

P11 – Konzept verdrahten, Chat-Fallback, Kleinkram
  a) Commands für sync_extended (90 Tage), resync_range(from, to) mit
     Eingabeprüfung (from < to, nicht in der Zukunft) und Garmin-Health ergänzen.
  b) chat_ask: bei Mistral-Fehler auf rule_based_answer zurückfallen und kennzeichnen.
  c) rules.rs: unwrap() durch Fehlerbehandlung ersetzen.
  d) Telegram: Callback nur aus self.chat_id akzeptieren; ureq-Timeout größer als
     Long-Polling-Timeout.
  e) tests/schema_check.mjs: explizite Liste der 19 Tabellen inkl. source_priority
     und merge_review (sqlite_sequence nicht mitzählen) plus Prüfung der neuen
     UNIQUE-Constraints.
  f) Doppeltes activity_json in engine.rs und merge.rs zusammenlegen;
     update_sync_state nutzt opts.now.

ZUSÄTZLICHE TESTS (falls nicht schon in den Paketen enthalten)
- Leere Datenbank: merge_run, digest_render, chat_ask, insights_run laufen ohne Fehler.
- Detail ändert sich bei gleichem Listen-Hash außerhalb der 14 Tage: erwartetes
  Verhalten (wird übersehen) per Test festschreiben und kommentieren.
- Reproduktion der Review-Funde als Regressionstest (Werte aus dem Review):
  Garmin g1 07:00:00Z 3600 s 10000 m mit 3 Kraftsätzen; Strava s1 07:00:30Z 3500 s
  9800 m; sync garmin, sync strava, merge, sync strava, sync garmin →
  erwartet: 1 Aktivität, Master garmin, 10000 m, 3600 s, 3 Kraftsätze.

AUSGABE
Bericht auf Deutsch: je Paket Commit-Hash, Änderungen, neue Tests, offene
PRÜFEN-Punkte mit Quelle oder Begründung, Testzahl vorher (44) und nachher. Nichts
auf main pushen und keinen PR mergen; Martin entscheidet.
