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
- Etwa 70-90 % der Ausdauerzeit locker ist bei Ausdauersportlern ueblich; polarisierte Verteilung half auch Freizeitlaeufern [Stöggl 2015].
- 3 Laeufe pro Woche plus 2 Cross-Training-Einheiten (Rad, Rudern) reichen fuer Marathons [FIRST].
- Kein Prozentwert fuer die Umfangssteigerung ist belegt (10-%-Regel ohne Effekt, Buist 2008); Warnschwelle: mehr als 30 % in 2 Wochen [Nielsen 2014], [Ramskov 2018].
- Riegel-Prognose ist fuer Freizeit-Marathons im Median etwa 10 min zu schnell [Vickers 2016].

### Kraft
- Krafttraining verbessert Ausdauerleistung moderat, Maximalkrafttraining am staerksten [Berryman 2018].
- Paralleles Ausdauertraining mindert Maximalkraft kaum, Faser-Hypertrophie leicht, eher bei Laufen als Rad [Lundberg 2022].
- Fortschritt ueber geschaetztes 1RM (Epley, nur bis 10 Wdh.; Schaetzformeln sind unter 10 Wdh. deutlich genauer [LeSuer 1997]) und Wiederholungs-Bestwerte messen, nicht nur ueber das Hoechstgewicht (umgesetzt 2026-12-20).
- Wer eine Uebung ueberwiegend mit mehr als 10 Wdh. macht, bekommt den Verlauf aus Saetzen bis 20 Wdh. Der Zusammenhang mit dem 1RM bleibt eng (20RM: R² 0,92 bis 0,96), der Fehler ist aber groesser als bei 5 oder 10 Wdh. [Reynolds 2006]; die Autoren raten fuer das 1RM selbst zu hoechstens 10 Wdh. Deshalb nur als Vergleich mit sich selbst, im Text als grob gekennzeichnet, nie als Bestleistung (umgesetzt 2027-01-01).

### Mehrere Sportarten
- Nur Einheiten gleicher Absicht vergleichen (locker, lang, Intervall, Test); dafuer braucht die Analyse den Planbezug.
- Keine zwei harten Tage hintereinander, schwere Beinkraft nicht vor langem Lauf (Konvention).

## Regeln der Analyse nach jeder Einheit (Stand 2026-12-30)

Jede Analyse sagt "Gut" und "Besser machen", jeweils mit Bezug: Allgemein, Saisonziel (zeitlich begrenzt, z. B. Marathon mit Datum und Zielzeit) oder Richtung (dauerhaft, z. B. Trailrunning). Ziele liegen nur in der lokalen DB (Tabelle goals), nie im Repo.

| Regel | Bezug | Wertung | Quelle |
|---|---|---|---|
| Laufumfang letzte 14 Tage gegen die 14 Tage davor: ueber +30 % "besser machen", 0 bis 30 % "gut"; nur ab 5 km Vergleichsbasis (eigene Festlegung) | Allgemein | ja | [Nielsen 2014] |
| Laengster Lauf der letzten 6 Wochen | Allgemein | Einordnung | - |
| Massstab ist die aktuelle Form: Vergleich mit den letzten 12 Wochen und dem Bestwert der letzten 12 Monate. Aeltere Rekorde stehen nur daneben, mit ihrem Alter | Allgemein | - | eigene Festlegung |
| Erg-Split gegen aehnliche Einheiten der letzten 12 Wochen (E6), erst ab 2 % Unterschied | Allgemein | gut; langsamer nur als Info (ohne Plan unklar, ob gewollt) | eigene Festlegung |
| Tempo bei gleichem Puls (Meter je Herzschlag, auf die Ebene umgerechnet) gegen 12 Wochen, erst ab 3 % Unterschied | Allgemein | gut | Schwelle eigene Festlegung |
| Entkopplung: Meter je Herzschlag zweite gegen erste Haelfte | Allgemein | Einordnung | - |
| e1RM-Bestwert je Uebung (Epley, 1-10 Wdh.), Wiederholungs-Bestwert ohne Zusatzgewicht | Allgemein | gut | [LeSuer 1997] |
| Saetze je Muskelgruppe (7 Tage) | Allgemein | nur Info, Zielmenge haengt vom Plan ab | - |
| Laeufe pro Woche (4-Wochen-Schnitt) gegen 3; Rad/Erg zaehlen als Cross-Training gegen 2 | Saisonziel Lauf | ja | [FIRST] |
| Anteil Laufzeit schneller als Zielpace (4 Wochen, ab 3 Laeufen): ueber 30 % "besser machen". Schneller als Wettkampfpace ist sicher nicht locker; der Anteil ist also eine Untergrenze fuer harte Zeit | Saisonziel Lauf | ja | [Stöggl 2015] |
| Lauftraining ueberwiegend ruhig (4 Wochen): Lob nur, wenn mindestens 70 % der gemessenen Laufzeit in den Pulszonen 1 und 2 liegen. Langsamer als Zielpace allein genuegt nicht | Saisonziel Lauf | ja | [Stöggl 2015] |
| Pace gegen Zielpace der Einheit | Saisonziel | nur Info (ohne Plan unklar, ob locker oder schnell gewollt) | Rechnung |
| Kraft parallel zum Ausdauerziel | Saisonziel | gut | [Berryman 2018] |
| Wochenstunden und Trainingstage gegen den eigenen Rahmen | Saisonziel | nur bei Ueberschreitung | eigene Vorgabe |
| Hoehenmeter heute und in 6 Wochen | Richtung Trail | nur Info; waehrend eines Lauf-Saisonziels hat dieses Vorrang | - |

Bewusst noch nicht bewertet, weil der Planbezug fehlt: ob eine Einheit locker, lang, Intervall oder Test sein sollte; zwei harte Tage hintereinander; schwere Beinkraft vor dem langen Lauf.

## Regeln fuer den Plan (Stand 2026-12-30)

| Regel | Quelle |
|---|---|
| Hinweis, wenn ein geplanter Lauf mehr als 10 % laenger ist als der laengste der 30 Tage davor. Bei 5.205 Laeufern gab es darueber mehr Ueberlastungsverletzungen, das Verhaeltnis von Woche zu Woche sagte dagegen nichts aus. Beobachtungsstudie, kein Beweis fuer den Einzelnen | [Frandsen 2025]; erst ab 5 km und mit 0,2 km Spielraum: eigene Festlegung |
| Vor dem Wettkampf hoechstens 21 Tage weniger Umfang, etwa 41 bis 60 % weniger; Haeufigkeit und Intensitaet bleiben | [Wang 2023] |
| Etwa jede vierte Woche leichter, laengster Lauf vor dem Marathon hoechstens 30 bis 32 km | Uebliche Praxis in Trainingsplaenen, nicht durch Studien belegt |
| Keine zwei harten Tage hintereinander | Konvention, siehe oben |
| Nach einer Einheit fragt die App "leicht, passend oder zu hart". Waren zuletzt mehrere zu hart, soll die KI kuerzer oder ruhiger planen, waren mehrere leicht, darf sie behutsam steigern; eine einzelne Angabe aendert nichts | Eigene Festlegung, nicht belegt |
| Ohne Uhr plant die KI nach Dauer und beschreibt die Anstrengung ueber das Sprechen, ohne Vorgaben zu Puls, Tempo oder Strecke | Eigene Festlegung: die Werte koennte niemand pruefen |
| "Wie geplant" heisst: Dauer hoechstens 20 % daneben | Eigene Festlegung, wie bei TrainingPeaks |
| Eine Aktivitaet gilt als geplante Einheit bei gleicher Sportart am selben Tag, sonst in derselben Woche mit 50 bis 200 % der Dauer. Eine harte Einheit wird hoechstens zwei Tage daneben so abgehakt | Eigene Festlegung, von Hand aenderbar |
| Ruhiges Rudern, Radfahren, Schwimmen, Wandern oder SUP ersetzt eine ruhige Ausdauereinheit am selben Tag oder bis zwei Tage daneben, wenn sie sonst offen bliebe (70 bis 150 % der Dauer). Kraft und harte Einheiten werden so nicht ersetzt | Cross-Training neben drei Laeufen reicht auch fuer Marathons [FIRST]; Grenzen: eigene Festlegung |
| Von mehreren offenen Einheiten einer Woche wird hoechstens eine nachgeholt, nur an einem freien Tag und eine harte nie neben einem harten Tag | Konvention. Kurze Luecken unter sieben Tagen sind bei Marathonlaeufern haeufig; erst laengere gingen in einer Beobachtungsstudie mit schlechteren Zielzeiten einher [Feely 2023] |
| "Du trainierst zurzeit anders als geplant": von mindestens drei Einheiten in 14 Tagen blieb die Haelfte offen, oder drei eigene machen ein Drittel der Zeit aus | Eigene Festlegung |
| Je Phase ein Bereich fuer Wiederholungen: schwere Saetze mit wenigen Wiederholungen fuer Maximalkraft; Muskelaufbau gelingt ueber einen breiten Bereich, 8 bis 12 sind praktisch. Dass viele Wiederholungen gezielt die Kraftausdauer verbessern, ist nur schwach belegt | [Schoenfeld 2021] |
| Schweres Krafttraining und Spruenge verbessern die Laufoekonomie wenig bis moderat, mittlere Gewichte ohne grosse Anstrengung nicht nachweisbar | [Llanos-Lagos 2024] |

## Pause und Hitze, Schwachstellen, spontane Einheiten (Stand 2027-01-01)

| Regel | Quelle |
|---|---|
| Nach mindestens zehn Tagen ohne Training werden die Einheiten der ersten Woche kuerzer und ruhig, ab 14 Tagen auch die der zweiten. Ausdauer laesst bei weniger als vier Wochen Pause schon nach, Kraft haelt laenger | [Mujika 2000]; die Anteile (70 %, ab 14 Tagen 50 % und 70 %) sind eine eigene Festlegung, in Anlehnung an die stufenweise Rueckkehr in [CSCCa 2019] |
| Hinweis bei Hitze ab 25 Grad gefuehlter Temperatur am Tag, dazu die kuehlste Stunde zwischen 6 und 21 Uhr. Ab 20 Grad zur kuehlsten Stunde nach Gefuehl statt nach Tempo laufen, ab 30 Grad verlegen | Beste Marathonzeiten bei 10 bis 17,5 Grad Lufttemperatur [Mantzios 2022]. Die drei Schwellen sind eigene Festlegungen |
| "Mindestens so viele Sekunden mehr pro Kilometer": 0,3 % je Grad ueber 15, auf 5 Sekunden aufgerundet | Eigene Festlegung. [Mantzios 2022] fand etwa 0,2 % je Grad, gemessen an der WBGT; langsamere Laeufer verlieren mehr [Ely 2007] |
| Krafttraining mit mindestens zwei Beinuebungen nicht am Tag vor dem langen Lauf (laengster Lauf der Woche ab 75 Minuten) | Ueberwiegend Konvention. Studien zeigen gemischte Folgen fuer das Laufen am naechsten Tag [Kraft vor Laufen 2022] |
| Uebung der Woche: zwei von drei staerken Huefte, Waden oder Rumpf | Angeleitetes Training fuer Huefte und Rumpf senkte bei 325 Laufanfaengern die Zahl der Verletzungen [Huefte und Rumpf 2024]. Fuer erfahrene Laeufer ist das damit nicht gezeigt |
| Schwachstellen: nur Angaben des Nutzers und sein Verlauf, keine Ursachen und keine Diagnose. Bei Schmerzen immer der Rat, sie anschauen zu lassen | Eigene Festlegung |
| "Ich habe jetzt Zeit": muede bedeutet ruhig, hart nur ohne harten Tag davor und danach | Konvention, siehe oben |

Die Uebungen (crates/plan/daten/uebungen.json) sind selbst beschriebene, allgemein bekannte Uebungen, keine Therapie.
Der Fokus (Muskelgruppe, Geraet) grenzt nur die Auswahl ein. Ablauf von "Aufstehen mit Gewicht ueber dem Kopf": [ACE](https://www.acefitness.org/resources/everyone/exercise-library/388/turkish-get-up/), dort als fortgeschritten eingestuft, daher der Hinweis, zuerst ohne Gewicht zu ueben.

## Regeln der Seite "Analyse", der Tipps und der Wettkampfstrecke (Stand 2026-12-30)

| Regel | Quelle |
|---|---|
| Pulszonen in % der maximalen Herzfrequenz: bis 72, 82, 87, 92, 100. Mit Garmin gelten stattdessen die dort eingestellten Zonen. Als locker gilt immer alles unter 82 % der maximalen Herzfrequenz, denn darauf bezieht sich der uebliche Anteil. Die maximale Herzfrequenz: eigene Angabe, sonst Garmin, sonst der dritthoechste Wert eines Jahres | [Olympiatoppen 2024] |
| Anteil locker in 4 Wochen gegen 70 bis 90 % | [Stöggl 2015] |
| Belastung nach Pulsreserve und Dauer, ohne Puls nach Anstrengung (Formel und Vergleich mit Garmin: rechenkern.md). Krafttraining immer Minuten mal Anstrengung (1 bis 10) geteilt durch 2, weil der Puls sie dort schlecht abbildet (Zusammenhang mit Edwards nur r = 0,52); ohne Angabe der eigene uebliche Wert, sonst 5 (eigene Festlegung). Nur ein Vergleich mit den vier Wochen davor, keine Aussage zum Verletzungsrisiko, weil das Verhaeltnis von akuter zu chronischer Belastung dafuer umstritten ist | [Foster 2017], [Haddad 2017], [Impellizzeri 2020] |
| Prognose nach Riegel mit Exponent 1,07; fuer Marathon aus kuerzeren Laeufen zusaetzlich 10 bis 20 Minuten Spanne, weil die Rechnung bei Freizeitlaeufern oft zu schnell ist | [Vickers 2016] |
| Tempo auf der Ebene aus dem Energiebedarf je Steigung, Steigung auf 45 % begrenzt; Bergab-Vorteil hoechstens 15 % | [Minetti 2002], Grenze eigene Festlegung |
| Renneinteilung: gleichmaessige Anstrengung nach demselben Modell | [Minetti 2002] |
| Einsteiger am Ergometer: Hebelstufe 3 bis 5, Technik vor Tempo, Drag-Faktor ohne besten Wert | [C2-Damper], [C2-Einstieg], [C2-Tech] |

Fehlen Daten, gibt es keine Aussage. Die Begriffe in der App (frontend/lexikon.js) sind Erklaerungen, keine Bewertungen. Nichts davon ersetzt aerztlichen Rat.

## Rudertipps je Einheit (Stand 2027-01-01)

Nur aus den Daten dieser Einheit, ohne Aussage zur Technik im einzelnen Zug, denn Kraftkurve und Zuglaenge liefert das Logbook
nicht (E5). Hoechstens zwei Beobachtungen, dazu der Drag-Faktor und ein Vorschlag. Alle Grenzwerte sind eigene Festlegungen.
Code: crates/analysis/src/rudertipps.rs.

| Regel | Quelle |
|---|---|
| Einteilung ab 8 Minuten: erstes gegen letztes Viertel, ab 2 % Unterschied im Tempo. Gleichmaessig oder am Ende schneller ist gut, "Fly and Die" nicht. Ein Sprung ueber 8 % nur am Anfang oder Ende gilt als Ein- oder Ausrudern, staendige Wechsel als Absicht: dann keine Aussage | [C2-Einteilung], dort fuer Wettkaempfe |
| Intervalle: erstes gegen letztes, nur wenn alle gleich lang sind und es mindestens drei gibt | [C2-Einteilung] |
| Zweite Haelfte mit mindestens 1,5 Schlaegen pro Minute mehr, aber nicht schneller: zwei Schlaege herunter und mehr Beinkraft. Steigt das Tempo mit der Schlagzahl nicht, leidet laut Concept2 die Technik | [C2-Schlagzahl] |
| Schlagzahl im Schnitt ueber 28,5 ab 20 Minuten: ruhiger rudern. Concept2 nennt 24 bis 28 fuer gleichmaessige Einheiten (vorher galt hier 26,5 aus einer einzelnen Einsteigereinheit) | [C2-Schlagzahl] |
| Schlagzahl schwankt um 4 oder mehr (zehntes bis neunzigstes Prozent der halben Minuten): eine feste Zahl ueben | [C2-Langsam] |
| Puls ab 20 Minuten: ohne die ersten fuenf Minuten zweite gegen erste Haelfte, ab 5 % hoeher bei nicht hoeherem Tempo | Rechnung |
| Drag-Faktor gegen den Median der letzten zehn Einheiten (ab drei), ab 10 Unterschied (wie E6). Bei niedrigem Drag waren Schlagzahl und Puls bei gleicher Leistung hoeher (Drag 100 gegen 150, nur 12 Ruderer) | [Kane 2008] |
| Drag ueber 140 ab 20 Minuten: eine Stufe niedriger probieren. Unter 90: wenig Widerstand, verlangt einen schnellen Beginn des Zugs. Kein bester Wert (E1) | [C2-Damper] |
| Dasselbe Tempo mit zwei Schlaegen weniger als Uebung, nicht unter 20 | [C2-Langsam] |

## Regeln des Trainingszustands (Stand 2027-01-01)

Ein Wort aus Training, Leistung und Erholung der letzten Wochen, keine Zahl. Die Zusammensetzung ist eine eigene Festlegung.

| Regel | Quelle |
|---|---|
| Training nach Erholung (Herzratenvariabilitaet, Gefuehl) und Tempo bei gleichem Puls anzupassen half 30 Freizeitlaeufern mehr als ein fester Plan (10 km: 6,2 gegen 2,9 %). Das stuetzt die Auswahl der Zeichen, nicht die einzelnen Woerter | [Nuuttila 2022] |
| Schlechte Erholung erst ab zwei Zeichen: Ruhepuls hoeher, Herzratenvariabilitaet niedriger (Wochenmittel gegen den Normalbereich), unter sechs Stunden Schlaf, Training fuehlt sich schwer an. Kein einzelner Wert belegt Ermuedung | [Buchheit 2014]; Gefuehl [Saw 2016]; Grenzen eigene Festlegung |
| Leistung: Median von mindestens vier Einheiten der letzten sechs Wochen gegen mindestens vier der drei Monate davor. Die Aenderung muss 2 % (Rudern 4 % in Watt) und 1,645 Standardfehler der eigenen Streuung uebersteigen. In einer Simulation mit 3 % Streuung und je vier Laeufen sinken Fehlmeldungen so von 39 auf etwa 10 % | Streuung [Buchheit 2014], Grenzen eigene Festlegung |
| Rudern: Watt je Herzschlag, nur ab 15 Minuten, ohne Pausen, Puls unter 87 % des Maximums und hoechstens 6 % neben dem ueblichen | eigene Festlegung |
| Kraft: mittlere Aenderung der geschaetzten Maximalkraft ueber alle vergleichbaren Uebungen, ab +2,5 oder -5 % | eigene Festlegung |
| Rad ohne Wattmesser: keine Aussage. VO2max wird nicht gezeigt: der Rechenkern kann sie schaetzen, kleine Aenderungen sind aber nicht ablesbar (rechenkern.md) | - |
| Kein Fitness-Ermuedungs-Modell, weil es instabil ist und schlecht vorhersagt | [Imbach 2022] |

## Regeln der Seite "Gesundheit" (Stand 2026-12-30)

| Regel | Quelle |
|---|---|
| Tagesform 0 bis 100: Herzratenvariabilitaet 35 %, Schlaf 25 %, Ruhepuls 20 %, Training der letzten drei Tage 20 %. Fehlende Teile verteilen ihr Gewicht. Gewichte und Grenzen (70 und 45) sind eigene Festlegungen, nicht belegt, und so in der App gekennzeichnet | eigene Festlegung |
| Herzratenvariabilitaet (logarithmiert) und Ruhepuls nur gegen den eigenen Mittelwert der letzten 60 Tage, ab 14 Messungen. Hohe Werte heben weniger, als niedrige senken, weil ein hoher Wert nicht immer bessere Erholung heisst | [Buchheit 2014] |
| Wochenmittel erst ab 4 Messungen, weil Einzeltage um 10 bis 20 % schwanken | [Buchheit 2014] |
| Training nach Herzratenvariabilitaet zu steuern bringt in Studien hoechstens kleine Vorteile. Die Tagesform ist darum ein Hinweis, keine Vorschrift | [Dueking 2021] |
| Mindestens 7 Stunden Schlaf fuer Erwachsene | [Watson 2015] |
| Gewicht: Vergleich zweier Wochenmittel, ohne Wertung | - |
| Ohne Messung der letzten Nacht oder ohne genug Vergleichswerte gibt es keine Tagesform | eigene Festlegung |

Garmins eigene Werte (Body Battery, Stress, Trainingsbereitschaft) stehen unveraendert daneben und fliessen nicht in die Tagesform ein. Keine Diagnosen.

## Quellen
- [Mantzios 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC8677617
- [Ely 2007] https://experts.umn.edu/en/publications/impact-of-weather-on-marathon-running-performance/
- [Mujika 2000] https://pubmed.ncbi.nlm.nih.gov/10966148/
- [CSCCa 2019] https://dxpprod.nsca.com/contentassets/202023e9d6c440dab582d9d87c0f3729/cscca_and_nsca_joint_consensus_guidelines_for.1.pdf
- [Kraft vor Laufen 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC9385928
- [Huefte und Rumpf 2024] https://pubmed.ncbi.nlm.nih.gov/38724071/
- [Buchheit 2014] https://pmc.ncbi.nlm.nih.gov/articles/PMC3936188/
- [Dueking 2021] https://pubmed.ncbi.nlm.nih.gov/34489178/
- [Watson 2015] https://pmc.ncbi.nlm.nih.gov/articles/PMC4434546/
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
- [Stöggl 2015] https://pmc.ncbi.nlm.nih.gov/articles/PMC4621419/
- [Berryman 2018] https://pubmed.ncbi.nlm.nih.gov/28459360/
- [Lundberg 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC9474354
- [LeSuer 1997] LeSuer et al., Accuracy of prediction equations for predicting 1RM performance, J Strength Cond Res 11(4), 1997: https://www.unm.edu/~rrobergs/478PredictionAccuracy.pdf
- [Reynolds 2006] Reynolds et al., Prediction of one repetition maximum strength from multiple repetition maximum testing and anthropometry, J Strength Cond Res 20(3), 584-592, 2006: https://www.unm.edu/~rrobergs/478RMStrengthPrediction.pdf
- [Olympiatoppen 2024] https://olt-skala.nif.no/olt_2024_en.pdf
- [Minetti 2002] https://air.unimi.it/handle/2434/14705
- [Foster 2017] https://doi.org/10.3389/fnins.2017.00612
- [Haddad 2017] https://pmc.ncbi.nlm.nih.gov/articles/PMC5673663/
- [Nuuttila 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC9473708
- [Saw 2016] https://pmc.ncbi.nlm.nih.gov/articles/PMC4789708
- [Imbach 2022] https://pmc.ncbi.nlm.nih.gov/articles/PMC8799698
- [Impellizzeri 2020] https://pmc.ncbi.nlm.nih.gov/articles/PMC7534938/
- [C2-Einteilung] https://concept2.co.uk/node/117
- [C2-Schlagzahl] https://www.concept2.com/news/rowing-stroke-rate-explained
- [C2-Langsam] https://www.concept2.com/blog/low-stroke-rates-rowing-faster-by-going-slower
- [Kane 2008] https://commons.nmu.edu/hper_publication/1
- [C2-Einstieg] https://concept2.co.uk/node/109
- [Frandsen 2025] https://pmc.ncbi.nlm.nih.gov/articles/PMC12421110/
- [Wang 2023] https://pubmed.ncbi.nlm.nih.gov/37163550/
- [Feely 2023] https://pmc.ncbi.nlm.nih.gov/articles/PMC9871827
- [Schoenfeld 2021] https://pmc.ncbi.nlm.nih.gov/articles/PMC7927075/
- [Llanos-Lagos 2024] https://pmc.ncbi.nlm.nih.gov/articles/PMC11052887
