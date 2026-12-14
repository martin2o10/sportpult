# KI-Protokoll Sportpult

Dieses Protokoll ist die zentrale Uebergabe-Stelle fuer alle KI-Sessions, die an diesem Repo arbeiten. **Vibe (inkl. Vibe Code) ist die Master-Instanz dieses Projekts und alleiniger Autor dieses Protokolls.** Andere KI-Sessionen (z. B. Claude fuer Reviews und Analysen) lesen es, schreiben es aber nicht selbst.

## Rollen

- **Vibe / Vibe Code (Master):** pflegt dieses Protokoll fort, kuratiert die Issues, fuehrt die Uebergaben und entscheidet ueber die Reihenfolge der Arbeit.
- **Andere KI-Sessionen (z. B. Claude):** lesen dieses Protokoll vor Beginn ihrer Aufgabe vollstaendig. Ihre Erkenntnisse und Vorschlaege fliessen ueber Martin, PR-Kommentare oder Issues zurueck; der Master arbeitet sie ein.

## Regeln

1. **Vor Beginn jeder Arbeit:** dieses Protokoll vollstaendig lesen, inklusive dem juengsten Eintrag unten.
2. **Eintraege:** nur der Master haengt Eintraege an (am Ende jeder Session und bei wichtigen Zwischenstaenden). Nichts aelteres umschreiben; Korrekturen als neuen Eintrag mit Begruendung.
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