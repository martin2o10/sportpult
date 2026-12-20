# Sportwissen fuer Sportpult (Faktencheck 2026-12-20)

Diese Datei haelt fest, welche sportfachlichen Regeln Sportpult verwenden darf und woher sie stammen.
Fruehere Inhalte im Repo (Zielbereiche, Empfehlungen) stammten aus einer KI-Session ohne Quellenpruefung.
Neue Regeln kommen nur mit Quelle hierher; ohne Quelle werden Werte gezeigt, aber nicht bewertet.

Urteile: **belegt** (Quelle stuetzt es), **Konvention** (verbreitete Trainerpraxis ohne harte Studienlage),
**unbelegt** (nicht als Regel verwenden), **falsch**.

## Gepruefte Annahmen aus dem Code

| # | Annahme | Urteil | Folge im Code |
|---|---|---|---|
| E1 | Drag Factor 100-120 empfehlen | unbelegt als Regel. Concept2: Start mit Damper 3-5, kein bester Wert [C2-Damper]; Olympioniken 112-130 [C2-Olympians] | Drag nur anzeigen und fuer Vergleichbarkeit nutzen |
| E2 | Zuglaenge 135-145 cm als Ziel | falsch. Concept2: "there is no perfect drive length", abhaengig von Groesse, Beinlaenge, Beweglichkeit [C2-Drive] | entfernt, nur Wert und Vergleich mit eigener Historie |
| E3 | Spitzenkraft-Ziel in N | falsch als Absolutziel. Kraft folgt aus Leistung und Schlagzahl (Arbeit pro Schlag = W x 60 / spm); Concept2 nennt keine Zielwerte [C2-Force] | nur Vergleich mit aehnlichen Einheiten |
| E4 | Peak-Position 40-45 % (Kleshnev) | unbelegt. Primaerquelle nicht zugaenglich, Sekundaerquelle nennt "unter 40 %" [Biomex] | entfernt |
| E5 | Concept2-Logbook liefert Zuglaenge/Kraft | falsch. Schlagdaten nur t, d, p, spm, hr | Technikwerte nur aus PM5-Bluetooth |
| E6 | Vergleich mit dem Schnitt der letzten Einheiten | falsch als Methode (mischt locker, Intervall, Test) | nur aehnliche Einheiten: Dauer +-20 %, Schlagzahl +-2, Drag +-10 |
| E7 | Pace-Streuung <=3 s gleichmaessig, <=6 s leicht schwankend | unbelegt | nur Wert ohne Wertung |
| L1 | Lauf-Pace = Dauer / 1000 / km | falsch (Rechenfehler) | Dauer / km in s, Ausgabe m:ss |

## Regeln, die verwendet werden duerfen

### Erg (Concept2)
- Watt = 2,80 / (Pace in s pro m)^3 [C2-Watts]. 2:00/500 m = 203 W.
- Arbeit pro Schlag (J) = Watt x 60 / Schlagzahl.
- Ablauf Beine, Rumpf, Arme; Rueckweg umgekehrt [C2-Tech], [BR-Tech]. Schienbein am Catch nicht ueber senkrecht [C2-Tech].
  Ruecklage bis etwa "11 Uhr" [BR-Tech]. Freilauf etwa doppelt so lang wie der Zug [BR-Tech].
- Zonen (UT2 usw.) sind Konvention mit verschiedenen Definitionen (HFmax oder Herzfrequenzreserve) [FMR], [WCBC]; die App muss eine waehlen und anzeigen.

### Laufen
- Etwa 70-90 % der Ausdauerzeit locker ist bei Ausdauersportlern ueblich; polarisierte Verteilung half auch Freizeitlaeufern [Stoeggl 2015].
- 3 Laeufe pro Woche plus 2 Cross-Training-Einheiten (Rad, Rudern) reichen fuer Marathons [FIRST].
- Kein Prozentwert fuer die Umfangssteigerung ist belegt (10-%-Regel ohne Effekt, Buist 2008); Warnschwelle: mehr als 30 % in 2 Wochen [Nielsen 2014], [Ramskov 2018].
- Riegel-Prognose ist fuer Freizeit-Marathons im Median etwa 10 min zu schnell [Vickers 2016].

### Kraft
- Krafttraining verbessert Ausdauerleistung moderat, Maximalkrafttraining am staerksten [Berryman 2018].
- Paralleles Ausdauertraining mindert Maximalkraft kaum, Faser-Hypertrophie leicht, eher bei Laufen als Rad [Lundberg 2022].
- Fortschritt ueber geschaetztes 1RM (Epley, nur bis 10 Wdh.; Schaetzformeln sind unter 10 Wdh. deutlich genauer [LeSuer 1997]) und Wiederholungs-Bestwerte messen, nicht nur ueber das Hoechstgewicht (umgesetzt 2026-12-20).

### Mehrere Sportarten
- Nur Einheiten gleicher Absicht vergleichen (locker, lang, Intervall, Test); dafuer braucht die Analyse den Planbezug.
- Keine zwei harten Tage hintereinander, schwere Beinkraft nicht vor langem Lauf (Konvention).

## Regeln der Analyse nach jeder Einheit (Stand 2026-12-20)

Jede Analyse sagt "Gut" und "Besser machen", jeweils mit Bezug: Allgemein, Saisonziel (zeitlich begrenzt, z. B. Marathon mit Datum und Zielzeit) oder Richtung (dauerhaft, z. B. Trailrunning). Ziele liegen nur in der lokalen DB (Tabelle goals), nie im Repo.

| Regel | Bezug | Wertung | Quelle |
|---|---|---|---|
| Laufumfang letzte 14 Tage gegen die 14 Tage davor: ueber +30 % "besser machen", 0 bis 30 % "gut"; nur ab 5 km Vergleichsbasis (eigene Festlegung) | Allgemein | ja | [Nielsen 2014] |
| Laengster Lauf der letzten 6 Wochen | Allgemein | Einordnung | - |
| Erg-Split schneller als aehnliche Einheiten (E6) | Allgemein | gut; langsamer nur als Info (ohne Plan unklar, ob gewollt) | - |
| e1RM-Bestwert je Uebung (Epley, 1-10 Wdh.), Wiederholungs-Bestwert ohne Zusatzgewicht | Allgemein | gut | [LeSuer 1997] |
| Saetze je Muskelgruppe (7 Tage) | Allgemein | nur Info, Zielmenge haengt vom Plan ab | - |
| Laeufe pro Woche (4-Wochen-Schnitt) gegen 3; Rad/Erg zaehlen als Cross-Training gegen 2 | Saisonziel Lauf | ja | [FIRST] |
| Anteil Laufzeit schneller als Zielpace (4 Wochen, ab 3 Laeufen): ueber 30 % "besser machen". Schneller als Wettkampfpace ist sicher nicht locker; der Anteil ist also eine Untergrenze fuer harte Zeit | Saisonziel Lauf | ja | [Stoeggl 2015] |
| Pace gegen Zielpace der Einheit | Saisonziel | nur Info (ohne Plan unklar, ob locker oder schnell gewollt) | Rechnung |
| Kraft parallel zum Ausdauerziel | Saisonziel | gut | [Berryman 2018] |
| Wochenstunden und Trainingstage gegen den eigenen Rahmen | Saisonziel | nur bei Ueberschreitung | eigene Vorgabe |
| Hoehenmeter heute und in 6 Wochen | Richtung Trail | nur Info; waehrend eines Lauf-Saisonziels hat dieses Vorrang | - |

Bewusst noch nicht bewertet, weil der Planbezug fehlt: ob eine Einheit locker, lang, Intervall oder Test sein sollte; zwei harte Tage hintereinander; schwere Beinkraft vor dem langen Lauf; Pulszonen (Definition muss erst als Einstellung gewaehlt werden).

## Quellen
- [C2-Damper] https://concept2.com/blog/what-damper-setting-should-i-use
- [C2-Olympians] https://www.concept2.com/blog/the-damper-and-drag-of-olympians
- [C2-Drive] https://www.concept2.com/blog/drive-length
- [C2-Force] https://www.concept2.com/blog/ergdata-feature-enhanced-force-curve
- [C2-Tech] https://concept2.com/training/rowing-technique
- [C2-Watts] https://concept2.com/training/watts-calculator
- [BR-Tech] https://www.britishrowing.org/indoor-rowing/go-row-indoor/how-to-indoor-row/british-rowing-technique/
- [WCBC] https://www.wolfson.cam.ac.uk/sites/default/files/2019-11/wcbc_erging_0.pdf
- [FMR] https://fastermastersrowing.com/masters-rowing-training-basics/
- [Biomex] https://biomex.studio/rowing/
- [FIRST] https://www.furman.edu/first/services-training-programs/
- [Nielsen 2014] https://vbn.aau.dk/da/publications/excessive-progression-in-weekly-running-distance-and-risk-of-runn
- [Ramskov 2018] https://vbn.aau.dk/ws/files/284775170/e000333.full.pdf
- [Vickers 2016] https://pmc.ncbi.nlm.nih.gov/articles/PMC5000509
- [Stoeggl 2015] https://pmc.ncbi.nlm.nih.gov/articles/PMC4621419/
- [Berryman 2018] https://pubmed.ncbi.nlm.nih.gov/28459360/
- [Lundberg 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC9474354
- [LeSuer 1997] LeSuer et al., Accuracy of prediction equations for predicting 1RM performance, J Strength Cond Res 11(4), 1997: https://www.unm.edu/~rrobergs/478PredictionAccuracy.pdf
