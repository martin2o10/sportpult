#!/usr/bin/env python3
"""Fuellt einen leeren Datenordner mit erfundenen Beispieldaten im Stand 0.2.4.

  python3 tests/beispieldaten.py <ordner>/app.sportpult
  XDG_DATA_HOME=<ordner> target/debug/sportpult

Vitalwerte kommen danach mit --gesundheit dazu, ihre Tabellen legt erst die App an.

Alles hier ist ausgedacht: Orte, Zeiten, Gewichte. Beim Start fuehrt die App
das Update selbst aus, die Daten pruefen es also gleich mit.
"""
import datetime as dt
import json
import math
import random
import sqlite3
import sys
import zipfile
from pathlib import Path

random.seed(7)
ziel = Path(sys.argv[1])
nur_gesundheit = "--gesundheit" in sys.argv
ziel.mkdir(parents=True, exist_ok=nur_gesundheit)
wurzel = Path(__file__).resolve().parent.parent
db = sqlite3.connect(ziel / "sportpult.db")


def gesundheit():
    heute = dt.date.today()
    for i in range(500):
        d = (heute - dt.timedelta(days=i)).isoformat()
        welle = math.sin(i / 9)
        tief, rem = random.uniform(0.9, 1.6), random.uniform(1.1, 1.9)
        leicht = random.uniform(3.4, 4.8)
        werte = {
            "ruhepuls": 51 + i / 120 + welle * 1.5 + random.uniform(-1.5, 1.5), "hrv": 52 - i / 60 - welle * 4 + random.uniform(-5, 5),
            "schlaf_tief_h": tief, "schlaf_rem_h": rem, "schlaf_leicht_h": leicht, "schlaf_wach_h": random.uniform(0.1, 0.6), "schlaf_h": tief + rem + leicht,
            "schlafwert": random.randint(62, 91), "schlaf_von": random.randint(-75, 10), "schlaf_bis": random.randint(380, 440),
            "stress": 28 + welle * 6 + random.uniform(-4, 4), "akku_hoch": random.randint(70, 98), "schritte": random.randint(4000, 15000),
            "intensiv_min": random.randint(0, 90), "kcal_aktiv": random.randint(200, 1100), "etagen": random.randint(2, 25),
            "atmung_schlaf": 13.5 + random.uniform(-0.6, 0.6), "spo2_schlaf": random.randint(93, 97),
        }
        if i % 3 == 0:
            kg = 75 + i / 150 + random.uniform(-0.6, 0.6)
            werte |= {"gewicht_kg": kg, "fett_prozent": 17 + i / 200 + random.uniform(-0.4, 0.4), "muskeln_kg": 34 + random.uniform(-0.3, 0.3)}
        if i % 7 == 0:
            werte |= {"vo2max": 49 - i / 120, "fitnessalter": 33 + i / 200}
        for k, z in werte.items():
            db.execute("INSERT OR REPLACE INTO gesundheit_tag VALUES (?, ?, ?)", (d, k, z))
    d = heute.isoformat()
    phasen = [(-40, 1), (-10, 0), (35, 1), (70, 2), (95, 1), (150, 0), (200, 1), (230, 2), (270, 3), (278, 1), (330, 2), (375, 1)]
    db.execute("INSERT OR REPLACE INTO gesundheit_tag VALUES (?, 'schlaf_von', -40), (?, 'schlaf_bis', 405)", (d, d))
    akku = [(m, 45 + m / 9 if m < 405 else 90 - (m - 405) / 12) for m in range(0, 1080, 10)]
    stress = [(m, max(4, (14 if m < 405 else 34) + 12 * math.sin(m / 50) + random.uniform(-8, 8))) for m in range(0, 1080, 10) if not 700 < m < 780]
    for art, p in (("schlafphasen", phasen), ("akku", akku), ("stress", stress)):
        db.execute("INSERT OR REPLACE INTO gesundheit_verlauf VALUES (?, ?, ?)", (d, art, json.dumps([[m, round(z)] for m, z in p])))
    db.commit()


if nur_gesundheit:
    gesundheit()
    sys.exit()

STAND = 10
for sql in sorted((wurzel / "crates/core/migrations").glob("*.sql"))[:STAND]:
    db.executescript(sql.read_text())
db.execute(f"PRAGMA user_version = {STAND}")

JETZT = dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
iso = lambda t: t.strftime("%Y-%m-%dT%H:%M:%SZ")
nr = 1000


def einfuegen(tabelle, **werte):
    return db.execute(
        f"INSERT INTO {tabelle} ({','.join(werte)}) VALUES ({','.join('?' * len(werte))})", list(werte.values())
    ).lastrowid


def strecke(km, hoehe, runde):
    """Rundkurs um einen erfundenen Ort mit sanften Huegeln."""
    n = int(km * 1000 / 12)
    r = km * 1000 / (2 * math.pi)
    for i in range(n + 1):
        w = 2 * math.pi * i / n
        rr = r * (1 + 0.22 * math.sin(3 * w + runde) + 0.1 * math.sin(7 * w))
        h = 400 + hoehe * (0.5 - 0.5 * math.cos(2 * w)) + hoehe * 0.18 * math.sin(5 * w + runde) + hoehe * 0.05 * math.sin(17 * w)
        yield 47.0 + rr * math.sin(w) / 111000, 11.0 + rr * math.cos(w) / 76000, h


def tcx(start, km, sekunden, puls, hoehe, runde, takt, sport):
    punkte = list(strecke(km, hoehe, runde))
    zeilen, t, m = [], 0.0, 0.0
    basis = sekunden / (len(punkte) - 1)
    for i, (la, lo, h) in enumerate(punkte):
        if i:
            steig = (h - punkte[i - 1][2]) / 12
            t += basis * (1 + 2.5 * steig + 0.08 * math.sin(i / 25) + random.uniform(-0.05, 0.05))
            m += 12.0
        anteil = i / len(punkte)
        p = puls - 14 * math.exp(-anteil * 25) + 7 * anteil + 5 * math.sin(i / 60)
        zeilen.append(
            f"<Trackpoint><Time>{iso(start + dt.timedelta(seconds=round(t)))}</Time><Position><LatitudeDegrees>{la:.6f}</LatitudeDegrees>"
            f"<LongitudeDegrees>{lo:.6f}</LongitudeDegrees></Position><AltitudeMeters>{h:.1f}</AltitudeMeters><DistanceMeters>{m:.1f}</DistanceMeters>"
            f"<HeartRateBpm><Value>{p:.0f}</Value></HeartRateBpm><Cadence>{takt + random.randint(-2, 2)}</Cadence></Trackpoint>"
        )
    return (
        '<?xml version="1.0"?><TrainingCenterDatabase xmlns="http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2"><Activities>'
        f'<Activity Sport="{sport}"><Lap><TotalTimeSeconds>{t:.0f}</TotalTimeSeconds><DistanceMeters>{m:.0f}</DistanceMeters><Track>'
        + "".join(zeilen) + "</Track></Lap></Activity></Activities></TrainingCenterDatabase>"
    ), t, m


def einheit(start, sport, name, sekunden, km=None, puls=None, hoehe=None, art=None, quelle="garmin", datei=None, bewertet=True):
    global nr
    nr += 1
    if datei:
        text, sekunden, m = tcx(start, km, sekunden, puls, hoehe, datei[0], datei[1], sport)
        km = m / 1000
        rel = f"{start.year}/{nr}.zip"
        pfad = ziel / "originale" / rel
        pfad.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(pfad, "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr(f"{nr}.tcx", text)
        einfuegen("original_file", source=quelle, external_id=str(nr), path=rel, byte_size=pfad.stat().st_size)
    aid = einfuegen(
        "activity", start_time=iso(start), duration_s=sekunden + (180 if quelle == "garmin" else 0), sport_type=sport, source_master=quelle,
        distance_m=km * 1000 if km else None, calories_kcal=round(sekunden / 60 * 9), name=name, avg_heart_rate=puls,
        max_heart_rate=puls + 18 if puls else None, elevation_gain_m=hoehe, source_sport=art,
    )
    einfuegen("activity_source_link", activity_id=aid, source=quelle, external_id=str(nr))
    if quelle == "garmin":
        einfuegen("raw_payload", source=quelle, external_id=str(nr), hash=str(nr), payload=json.dumps({"duration": sekunden}))
    if bewertet and start > JETZT - dt.timedelta(days=60):
        einfuegen("activity_analysis", activity_id=aid, kind={"running": "run", "strength": "strength", "rowing": "erg"}.get(sport, "general"),
                  verdict="bankdrücken langhantel: geschaetztes 1RM", basis="{}")
    return aid


UEBUNGEN = [("barbell back squat", 60), ("barbell bench press", 50), ("barbell deadlift", 80), ("lat pulldown", 45), ("barbell shoulder press", 30), ("push up", None)]
uebung = {n: einfuegen("exercise", canonical_name=n) for n, _ in UEBUNGEN}
heute = JETZT.replace(hour=17, minute=10, second=0)
if heute > JETZT:
    heute -= dt.timedelta(days=1)

for tag in range(420, -1, -1):
    start = heute - dt.timedelta(days=tag)
    fort = 1 - tag / 420
    wt = tag % 7
    if tag % 61 == 60:
        continue
    datei = tag < 100
    if wt == 0:
        km = 10 + (tag // 7) % 3 * 2
        einheit(start, "running", "Hausrunde am Fluss" if km == 10 else "Lauf im Gelände", km * (365 - 25 * fort), km, 148, 90 if km == 10 else 260,
                "running" if km == 10 else "trail_running", datei=(1 if km == 10 else 2, 84) if datei else None)
    elif wt == 1:
        aid = einheit(start, "strength", "Krafttraining", 3300, puls=112, art="strength_training")
        s = 0
        for name, kg in UEBUNGEN[:: 1 if tag % 2 else 2]:
            for satz in range(3):
                s += 1
                einfuegen("strength_set", activity_id=aid, exercise_id=uebung[name], set_number=s, reps=8 - satz % 2 if kg else 15,
                          weight_kg=round(kg * (0.85 + 0.2 * fort) / 2.5) * 2.5 if kg else None,
                          performed_at=iso(start + dt.timedelta(minutes=4 * s)), source="garmin")
    elif wt == 3 and tag < 160:
        m, split = 6000, 138 - 10 * fort
        zeit = m / 500 * split
        aid = einheit(start, "rowing", "6000m row", zeit, 6, 146, quelle="concept2")
        einfuegen("erg_detail", activity_id=aid, source="concept2", external_id=str(nr), distance_m=m, duration_s=zeit, stroke_count=int(zeit / 60 * 23),
                  stroke_rate_avg=23, drag_factor=118, split_500m_s=split, avg_power_w=2.8 / (split / 500) ** 3)
        stuecke = [{"type": "distance", "time": round(zeit * 2 * f), "distance": 1200, "stroke_rate": 22 + i % 3, "heart_rate": {"average": 138 + 4 * i}}
                   for i, f in enumerate([1.02, 1.0, 1.0, 0.99, 0.99])]
        einfuegen("raw_payload", source="concept2", external_id=str(nr), hash=str(nr),
                  payload=json.dumps({"type": "rower", "distance": m, "time": round(zeit * 10), "workout_type": "FixedDistanceSplits", "workout": {"splits": stuecke}}))
        if tag < 14:
            for i in range(int(zeit / 3)):
                for feld, wert in (("erg_pace_s500", split + 3 * math.sin(i / 20)), ("erg_power_w", 2.8 / (split / 500) ** 3), ("erg_spm", 22 + i // 90 % 3), ("erg_hr", 130 + 22 * (1 - math.exp(-i / 90)))):
                    einfuegen("activity_samples", activity_id=aid, seq=i, ts=iso(start + dt.timedelta(seconds=3 * i)), field=feld, value=wert)
    elif wt == 4:
        einheit(start, "yoga", "Yoga", 1800, puls=88, art="yoga")
    elif wt == 5 and tag % 2:
        einheit(start, "cycling", "Runde über die Dörfer", 40 * 60 * 2.2, 42, 134, 380, "gravel_cycling" if tag % 4 == 1 else "road_biking",
                datei=(3, 80) if datei else None)
    elif wt == 6 and 90 < tag < 220:
        einheit(start, "sup", "Abends auf dem See", 4200, 5.2, 98, 0, "stand_up_paddleboarding_v2")

einheit(heute - dt.timedelta(days=74, hours=6), "running", "Stadtlauf Halbmarathon", 21.2 * 318, 21.2, 171, 110, "running", datei=(4, 88))
einheit(heute - dt.timedelta(days=9 * 365), "running", "Alter Lauf", 10.02 * 262, 10.02, 176, 40, "running")

renntag = (JETZT + dt.timedelta(days=150)).date().isoformat()
einfuegen("goals", type="event", title="Beispiel-Marathon", sport_type="running", metric="time_s", target_value=14400, target_date=renntag,
          config=json.dumps({"distance_m": 42195, "budget_h_min": 6, "budget_h_max": 8}))
einfuegen("goals", type="direction", title="Kräftiger werden", description="Zweimal pro Woche Krafttraining", sport_type="strength")
db.execute("INSERT INTO app_meta (key, value) VALUES ('training_profile', ?), ('last_backup', ?)",
           (json.dumps({"stunden_von": 6, "stunden_bis": 8, "einheiten": 4, "ausruestung": "Langhantel, Bank, Rudergerät"}), iso(JETZT)))
einfuegen("training_plan_text", content="## Woche 1\n\n- **Montag:** 10 km locker\n- **Mittwoch:** Krafttraining\n- **Sonntag:** 16 km ruhig", origin="eingefuegt")
montag = (JETZT - dt.timedelta(days=JETZT.weekday())).date()
for tage, sport, titel, km in [(7, "running", "Lockerer Lauf", 10), (9, "strength", "Krafttraining", None), (11, "rowing", "Ruhig rudern", 6), (13, "running", "Langer Lauf", 18)]:
    einfuegen("planned_workouts", planned_at=(montag + dt.timedelta(days=tage)).isoformat(), sport_type=sport, title=titel,
              distance_m=km * 1000 if km else None, duration_s=3600)
for q in ("garmin", "concept2"):
    einfuegen("sync_state", source=q, last_sync_at=iso(JETZT), last_success_at=iso(JETZT))
db.commit()
print(db.execute("SELECT COUNT(*) FROM activity").fetchone()[0], "Aktivitäten")
