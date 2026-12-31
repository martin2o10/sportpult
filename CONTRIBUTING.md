# Mitmachen bei Sportpult

Schön, dass du helfen willst. Deutsch und Englisch sind beide in Ordnung.

## Fehler und Ideen

Bitte als [Issue](https://github.com/martin2o10/sportpult/issues/new/choose). Alles dort ist öffentlich:
**Keine Zugänge, keine Datenbank, keine Originaldateien und keine Bildschirmfotos mit deinen Trainings- oder
Gesundheitsdaten.** Sicherheitslücken bitte nicht als Issue, sondern nach [SECURITY.md](SECURITY.md).

## Code

1. Bei größeren Änderungen vorher ein Issue aufmachen, damit niemand umsonst arbeitet.
2. Eigenen Branch anlegen, Pull Request gegen `main`. Aufbau, Start und Tests stehen in
   [docs/entwicklung.md](docs/entwicklung.md).
3. Die Prüfungen der CI müssen grün sein. Zu einem behobenen Fehler gehört ein Test, der ihn vorher zeigt.

## Was immer gilt

- Sportpult liest nur von Garmin, Concept2 und anderen Quellen und schreibt nie zurück.
- Zugänge bleiben auf dem Gerät: nie ins Repo, in Logs oder in Fehlermeldungen.
- Testdaten sind erfunden, nie echte Trainings oder Gesundheitswerte.
- Sportliche Regeln brauchen eine Quelle in [docs/sportwissen.md](docs/sportwissen.md). Ohne Quelle zeigt die App
  den Wert, bewertet ihn aber nicht.
- Texte in der App sind ganze, verständliche Sätze ohne unerklärte Abkürzungen.
- Alles außer dem Erstellen von Plänen funktioniert ohne KI.
- Vorhandene Datenbank-Migrationen nie ändern, immer eine neue anhängen.
- Neue Abhängigkeiten nur mit Begründung und mit einer Lizenz, die sich mit der AGPL-3.0 verträgt.

KI-Werkzeuge sind erlaubt. Du bist aber dafür verantwortlich, dass du verstehst und geprüft hast, was du einreichst.

## Lizenz deiner Beiträge

Mit deinem Beitrag stellst du ihn unter die Lizenz des Projekts, [AGPL-3.0](LICENSE), und bestätigst, dass du das darfst.
