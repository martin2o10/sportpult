#!/usr/bin/env python3
"""Druckt eine erfundene KI-Antwort im Planformat, passend zum heutigen Tag.

  python3 tests/beispielplan.py > antwort.txt      zum Einfuegen unter "Mein Plan"
  python3 tests/beispielplan.py angepasst          derselbe Plan nach einem Feedback

Alles hier ist ausgedacht und gehoert zu den Daten aus beispieldaten.py.
"""
import datetime as dt
import json
import sys

ANGEPASST = "angepasst" in sys.argv
heute = dt.date.today()
montag = heute - dt.timedelta(days=heute.weekday())
tag = lambda woche, wt: (montag + dt.timedelta(days=7 * woche + wt)).isoformat()
renntag = heute + dt.timedelta(days=150)


def teil(name, minuten, wie, vorgabe, mal=None, pause=None):
    t = {"teil": name, "dauer_min": minuten, "intensitaet": wie, "vorgabe": vorgabe}
    return {**t, "mal": mal, "pause_min": pause} if mal else t


def einheit(woche, wt, sport, titel, zweck, minuten, wie, warum, **mehr):
    return {"datum": tag(woche, wt), "sportart": sport, "titel": titel, "zweck": zweck, "dauer_min": minuten, "intensitaet": wie, "warum": warum, **mehr}


einheiten = []
for w, (lang, mal, leicht) in enumerate([(14, 5, False), (16, 6, False), (18, 6, False), (12, 4, True), (18, 5, False)]):
    locker = 40 if leicht else 50
    lauftag = 1 if not ANGEPASST or w == 0 else 2
    einheiten += [
        einheit(w, lauftag, "Laufen", "Lauf mit Tempowechseln", "Schneller werden", 25 + 5 * mal, "hart",
                "Kurze schnelle Stücke verbessern deine Ausdauer, ohne dich lange zu belasten.", strecke_km=round((25 + 5 * mal) / 5.8, 1),
                aufbau=[teil("Einlaufen", 15, "locker", "Ganz ruhig beginnen."), teil("Schnelle Stücke", 3, "hart", "So schnell, dass du nur einzelne Wörter sagen kannst.", mal, 2),
                        teil("Auslaufen", 10, "locker", "Locker auslaufen, bis der Puls ruhig ist.")]),
        einheit(w, 2 if lauftag == 1 else 1, "Krafttraining", "Krafttraining: ganzer Körper", "Kraft aufbauen", 50, "mittel", "Kräftige Beine und ein stabiler Rumpf helfen dir auf den letzten Kilometern.",
                uebungen=[{"name": n, "saetze": 2 if leicht else 3, "wiederholungen": r, "reserve": 2, "pause_s": p, "hinweis": h} for n, r, p, h in [
                    ("Kniebeuge mit Langhantel", "8", 120, "Rücken gerade, Knie zeigen über die Füße."), ("Bankdrücken", "8", 120, "Die Schulterblätter bleiben hinten."),
                    ("Rudern vorgebeugt", "10", 90, "Den Ellbogen nah am Körper führen."), ("Unterarmstütz", "40 Sekunden", 60, "Der Bauch bleibt fest.")]]),
        einheit(w, 4, "Rudern", "Ruhig rudern", "Grundlage aufbauen", locker, "locker", "Rudern trainiert die Ausdauer und schont dabei die Gelenke.",
                aufbau=[teil("Einrudern", 10, "locker", "Mit wenig Druck beginnen."), teil("Gleichmäßig rudern", locker - 15, "locker", "Du kannst in ganzen Sätzen reden."), teil("Ausrudern", 5, "locker", "Immer leichter werden.")]),
        einheit(w, 6, "Laufen", "Langer Lauf", "Ausdauer für den Marathon", round(lang * 6.3), "locker", "Der lange Lauf bereitet dich am besten auf den Marathon vor.", strecke_km=lang,
                aufbau=[teil("Ruhig laufen", round(lang * 6.3) - 20, "locker", "So langsam, dass du dich unterhalten kannst."), teil("Etwas zügiger", 20, "mittel", "Etwa das Tempo, das du im Marathon laufen willst.")]),
    ]
einheiten = [e for e in einheiten if e["datum"] >= heute.isoformat()]

phase = lambda name, von, bis, was, h, woche, ausdauer, kraft: {"name": name, "von": von.isoformat(), "bis": bis.isoformat(), "schwerpunkt": was, "stunden_pro_woche": h, "typische_woche": woche, "ausdauer": ausdauer, "kraft": kraft}
a, b, c = montag + dt.timedelta(days=62), renntag - dt.timedelta(days=50), renntag - dt.timedelta(days=15)
eins = dt.timedelta(days=1)
plan = {
    "sportpult_plan": 1,
    "kurzfassung": "Du baust zuerst ruhig Ausdauer auf und behältst zweimal pro Woche etwas Kraft und Rudern bei. Jede vierte Woche ist leichter.",
    "annahmen": ["Du kannst zurzeit 14 Kilometer am Stück laufen."],
    "aenderungen": ["Der schnelle Lauf liegt jetzt am Mittwoch, das Krafttraining dafür am Dienstag."] if ANGEPASST else [],
    "feedback": [{"nr": 1, "antwort": "Ab nächster Woche ist der Dienstag frei vom Laufen. Der schnelle Lauf liegt am Mittwoch."}] if ANGEPASST else [],
    "phasen": [
        phase("Grundlage", montag, a, "Ruhige Kilometer sammeln und die Kraft halten.", 5, ["2 Läufe", "1 Krafttraining", "1 ruhige Rudereinheit"], "Ruhige Läufe, der lange Lauf wächst auf 18 Kilometer.", "Muskeln aufbauen, 3 Sätze mit 8 bis 12 Wiederholungen."),
        phase("Aufbau", a + eins, b, "Die langen Läufe werden länger, ein schneller Lauf pro Woche bleibt.", 6.5, ["3 Läufe", "1 Krafttraining"], "Der lange Lauf wächst auf 26 Kilometer.", "Schwerer heben, 4 Sätze mit 5 bis 6 Wiederholungen."),
        phase("Marathon-Tempo", b + eins, c, "Längere Stücke in dem Tempo, das du im Rennen laufen willst.", 7, ["3 Läufe, einer davon bis 30 Kilometer", "1 kurzes Krafttraining"], "Lange Läufe mit Stücken im Renntempo.", "Kraft halten, 2 Sätze mit 5 Wiederholungen."),
        phase("Erholen vor dem Rennen", c + eins, renntag, "Weniger Umfang, damit du ausgeruht startest.", 3.5, ["3 kurze Läufe"], "Kurze Läufe mit wenigen schnellen Minuten.", "Nur leichte Übungen für den Rumpf."),
    ],
    "wochen": [{"montag": tag(w, 0), "motto": m, "leichter": w == 3} for w, m in enumerate(["Ruhig einsteigen", "Gewohnheit aufbauen", "Etwas mehr", "Erholen", "Weiter aufbauen"])],
    "einheiten": einheiten,
    "anpassen_wenn": ["Du bist zwei Wochen lang nach jedem Lauf noch am nächsten Tag müde.", "Du hast Schmerzen, die beim Laufen stärker werden."],
}
print("```json\n" + json.dumps(plan, ensure_ascii=False, indent=1) + "\n```")
