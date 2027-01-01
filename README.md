<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="96" alt=""></p>

# Sportpult

Sportpult sammelt deine Trainings aus Garmin und dem Concept2 Logbook auf deinem eigenen PC, sagt dir
nach jeder Einheit, was gut war und was besser geht, und führt dich mit einem Trainingsplan zu deinem Ziel.
Es gibt kein Konto, keine Cloud und keine Werbung.

*Sportpult is a free, local-first desktop app for your training data (Garmin, Concept2). The app and its
documentation are in German for now.*

![Die Seite Heute mit erfundenen Beispieldaten](docs/bilder/uebersicht.png)

> **Früher Stand.** Sportpult entsteht gerade und wird bisher vor allem von einer Person unter Windows genutzt.
> Rechne mit Fehlern und verlass dich nicht auf Sportpult als einzige Kopie deiner Daten.

## Was es kann

- **Aktivitäten** aus bis zu zehn Jahren: Laufen, Rad, Rudern, Kraft, Yoga, SUP und mehr, mit Strecke,
  Verläufen, Zwischenzeiten und Pulszonen
- **Bewertung** nach jeder Einheit in ganzen Sätzen, bezogen auf dein Ziel. Die Regeln und ihre Quellen stehen
  offen in [docs/sportwissen.md](docs/sportwissen.md)
- **Plan**: Trainingsplan nach deiner Zeit, deinen Einschränkungen und deiner Ausrüstung. Jede Übung lässt sich
  tauschen, jeder neue Plan kommt erst als Vorschlag, und jede Änderung lässt sich zurücknehmen
- **Auf Papier**: die nächsten vier Wochen als PDF mit Platz für Notizen. Ein Foto des ausgefüllten Blatts kommt mit
  Hilfe der KI zurück in die App
- **Übung der Woche**: jede Woche eine neue Kraftübung, passend zu deinen Geräten und auf Wunsch mit Fokus auf eine Muskelgruppe oder ein Gerät
- **„Ich habe jetzt Zeit“**: eine passende Einheit für 15 bis 90 Minuten
- **Erinnerungen** unter Windows, höchstens eine am Tag
- **Auch ohne Uhr**: Trainings selbst eintragen, geplante Einheiten abhaken und sagen, ob es leicht, passend oder zu
  hart war, dazu ein Wochenziel
- **Gesundheit**: Schlaf, Ruhepuls und weitere Werte von der Uhr, dazu eine offen erklärte Tagesform
- **Bestleistungen**, **Jahresrückblick**, **Bilder zum Teilen** und eine **Datensicherung** per Knopf oder automatisch,
  auf Wunsch nur mit einem Teil der Daten
- **Nachfragen**: Passt ein Wert nicht zu dem, was du sonst machst, etwa ein Tippfehler beim Gewicht, fragt Sportpult nach

| Kalender | Aktivität |
|---|---|
| ![Kalender](docs/bilder/kalender.png) | ![Aktivität](docs/bilder/aktivitaet.png) |

Alle Bilder zeigen erfundene Daten.

## Installieren (Windows)

**Fertige App:** Unter [Releases](https://github.com/martin2o10/sportpult/releases/latest) die Datei mit der Endung
`-setup.exe` laden und öffnen. Neue Versionen holst du danach in der App unter **Ich**, **Einstellungen**, „Version und Updates“.

Der Installer hat kein Windows-Zertifikat, deshalb warnt Windows: „Weitere Informationen“, dann „Trotzdem ausführen“.

**Selbst bauen**, auch für macOS und Linux (dort noch nicht getestet): siehe [docs/entwicklung.md](docs/entwicklung.md).

## Loslegen

1. Unter **Ich**, **Einstellungen** Garmin oder Concept2 verbinden, eins von beiden genügt. Ohne Uhr wählst du beim ersten Start
   „Ich trainiere ohne Uhr“ und trägst deine Trainings selbst ein.
2. Unter **Ich**, **Ziel und Zeit** dein Ziel, Zeit pro Woche, Einschränkungen und Ausrüstung eintragen.
3. Unter **Plan** den Plan erstellen lassen: Sportpult schreibt den Auftrag, du kopierst ihn zu claude.ai und die Antwort zurück.
   Mit einem eigenen API-Key von Anthropic geht es direkt in der App. Ohne KI trägst du deinen Plan selbst ein.

## Wichtig zu Garmin

Garmin bietet Privatleuten keine offizielle Schnittstelle an. Du meldest dich in einem Fenster auf der echten
Garmin-Seite an, danach ruft Sportpult deine Daten so ab, wie es die Garmin-App am Handy tut. Dafür gibt es
**keine Erlaubnis von Garmin**. Das heißt für dich:

- Der Zugang kann jederzeit ohne Vorwarnung ausfallen.
- Es kann gegen die Nutzungsbedingungen von Garmin verstoßen, im schlimmsten Fall sperrt Garmin dein Konto.
  Du benutzt die Verbindung auf eigene Verantwortung.
- Sportpult liest nur. Es ändert und löscht bei Garmin nichts.

Die Verbindung zu Concept2 läuft über deren offizielle Schnittstelle.

## Deine Daten

- Alles liegt in einer Datei auf deinem PC (unter Windows in `%APPDATA%\app.sportpult`). Die Datei ist nicht verschlüsselt.
- Mehrere Personen können Sportpult am selben PC nutzen, jede mit eigenen Daten und Anmeldungen. Ein Passwort gibt es
  dabei nicht: Wer den PC benutzt, kann zu jedem Benutzer wechseln.
- Dein Garmin-Passwort speichert Sportpult nicht. Zugänge liegen im Schlüsselbund des Betriebssystems und,
  nur wenn der nicht erreichbar ist, in der lokalen Datenbank.
- Sportpult schickt nichts an die Entwickler und misst nicht, wie du die App nutzt.
- **An die KI** (Claude von Anthropic) geht nur dann etwas, wenn du einen Plan erstellst oder den Auftrag selbst
  kopierst: Ziele, Profil mit deinen Einschränkungen, Wochenumfänge, die letzten Einheiten
  mit Puls, Gewichten und deinen Angaben dazu (Gefühl, Notizen), Plan und Feedback.
  Gesundheitswerte wie Schlaf oder Ruhepuls und deine Schwachstellen sind nur dabei, wenn du sie freigibst. Ein Foto deines
  Trainingsblatts geht nur auf deinen Klick an die KI. Ohne KI funktioniert alles andere genauso.
- **An den Wetterdienst Open-Meteo** geht die ungefähre Lage deines Ortes, aber nur, wenn du einen Ort einträgst. Außerhalb von
  Deutschland, Österreich, der Schweiz, Liechtenstein und Luxemburg geht für die Suche auch der Ortsname dorthin.
  Wetterdaten von [Open-Meteo.com](https://open-meteo.com), Postleitzahlen von [GeoNames](https://www.geonames.org), beide Lizenz CC BY 4.0.

Sportpult stellt keine Diagnosen und ersetzt keinen ärztlichen Rat.

## Mitmachen

Fehler und Ideen gern als [Issue](https://github.com/martin2o10/sportpult/issues), bitte **ohne echte
Trainings- oder Gesundheitsdaten und ohne Zugänge**. Wie du mitentwickelst, steht in
[CONTRIBUTING.md](CONTRIBUTING.md), Sicherheitslücken bitte nach [SECURITY.md](SECURITY.md) melden.

Ein großer Teil des Codes ist mit KI-Werkzeugen entstanden. Das Arbeitsprotokoll dazu ist
[KI-PROTOKOLL.md](KI-PROTOKOLL.md).

## Lizenz

[AGPL-3.0](LICENSE): Du darfst Sportpult benutzen, weitergeben und verändern. Gibst du eine veränderte Version
weiter oder bietest sie über das Netz an, muss auch deren Quelltext offen sein. Es gibt keine Gewährleistung.
Ein kuratierter Katalog mit Trainingsinhalten gehört nicht zu diesem Projekt.

Garmin, Concept2, Strava und Claude sind Marken ihrer Inhaber. Sportpult ist ein unabhängiges Projekt und
mit keinem dieser Unternehmen verbunden.
