# Rechenkern: Auswertung ohne Werte vom Hersteller

Stand 2027-01-01, Code: `crates/rechenkern`. Ziel: Sportpult rechnet selbst, aus Daten, die fast jede Sport-App liefert.
Fertige Werte einer Uhr (Belastung, VO2max, Schwelle) gehen in keine Rechnung ein. Sie dienen nur zum Vergleich.

## 1. Was Apps und Uhren liefern

| Quelle | Inhalt |
|---|---|
| [Health Connect](https://developer.android.com/health-and-fitness/health-connect/data-types) (Android) | Einheiten, Strecke, Tempo, Hoehe, Puls, Watt, Ruhepuls, HRV (RMSSD), Schlaf, Gewicht, VO2max |
| [Google Health, Fitbit](https://developers.google.com/health/data-types) | aehnlich |
| [Polar AccessLink](https://www.polar.com/accesslink-api/) | Einheiten mit Verlauf und Route, FIT, TCX, GPX, Puls, Zonen, Schlaf, Ruhepuls, eigene Belastung |
| [Suunto](https://www.suunto.com/en-gb/Support/faq-articles/suunto-app/what-type-of-files-can-i-export-from-the-suunto-app/), [Coros](https://support.coros.com/hc/en-us/articles/360043975752-Exporting-Workout-Data-and-Uploading-to-3rd-Party-Apps) | Dateien je Einheit: FIT und GPX |
| Ueberblick ueber viele Anbieter | [open-wearables](https://www.mintlify.com/yocxy2/open-wearables/features/provider-support) |

Ergebnis: **immer** Sportart, Datum, Dauer. **Meist** Strecke, Puls, GPS mit Hoehe. **Oft** Schlaf, Ruhepuls, Gewicht.
**Manchmal** HRV, Watt, Kraftsaetze. Belastung, Bereitschaft und Trainingszustand sind je Hersteller eigene Formeln und
nicht vergleichbar. Die Schnittstellen von Apple und Strava wurden nicht im Original gelesen.

## 2. Was sich daraus berechnen laesst

Die vollstaendige Liste steht als Code in `katalog.rs`. `moeglich(daten)` sagt, was mit einer Quelle geht und wie gut.
Jede Rechnung nimmt das Beste, was da ist, und meldet die Guete (`Genau`, `Mittel`, `Grob`).

## 3. Formeln

| Wert | Rechnung | Quelle |
|---|---|---|
| Maximale Herzfrequenz | dritthoechster Hoechstwert aus einem Jahr, ab zehn Einheiten, bei zu wenigen aus zwei Jahren | eigene Festlegung |
| Pulsreserve x | (Puls - Ruhepuls) / (Maximum - Ruhepuls). Sie entspricht etwa dem Anteil der Sauerstoffreserve. Ruhepuls ohne Messung: 60 | [Swain 1998](https://scilit.com/publications/710169dbecb637b2212f2ae0d9ca9a5e) |
| Maximum auf dem Rad | 0,95 mal Laufen | eigene Festlegung, am Vergleich geprueft; dass es Unterschiede gibt: [Millet 2009](https://read.qxmd.com/read/19290675/) |
| Belastung | Mittel von 0,25 · x · e^(4x), mal 120 · (1 - e^(-Minuten/120)). Lange Einheiten zaehlen je Minute weniger. | Form angelehnt an das [EPOC-Modell von Firstbeat](https://www.wanarun.net/blog/wp-content/uploads/2013/07/EPOC_white_paper.pdf) (Herstellerpapier), Zahlen am Vergleich bestimmt |
| Belastung ohne Puls | Anstrengung 1 bis 10 wird zu x = 0,4 + 0,06 · Anstrengung; ohne Angabe nur nach Dauer (grob) | eigene Festlegung |
| Belastung Kraft | Minuten · Anstrengung / 2, nie nach Puls | [Haddad 2017](https://pmc.ncbi.nlm.nih.gov/articles/PMC5673663/), siehe sportwissen.md |
| Schwellenpuls | 73 % und 87 % der Pulsreserve | [165 Freizeitlaeufer](https://pmc.ncbi.nlm.nih.gov/articles/PMC12354492/), dort rund 3,4 Schlaege mittlerer Fehler an der zweiten Schwelle |
| VO2max aus Laeufen | Sauerstoffbedarf des Tempos auf der Ebene, geteilt durch x; Median aus mindestens vier Laeufen | ACSM-Formel, aus Lehrbuchwissen, nicht im Original gelesen |
| Hoehenmeter | geglaettet, Schwelle gegen Rauschen; springende GPS-Hoehe wird staerker geglaettet und gilt als grob | eigene Festlegung |
| Tempo auf der Ebene | Energiebedarf je Steigung | [Minetti 2002], siehe sportwissen.md |
| Energie | Watt, sonst beim Laufen 1 kcal je kg und km, sonst aus Puls und VO2max (grob) | Lehrbuchwissen |

## 4. Vergleich mit Garmin

Geprueft an den Originaldateien **einer** Person aus mehreren Jahren, auf deren eigenem PC. Hier stehen nur Abweichungen,
keine persoenlichen Werte. Garmins Werte sind ein Massstab, nicht die Wahrheit. Abweichung in Prozent, n = Einheiten.

| Wert | typisch | 90 % liegen unter | n |
|---|---|---|---|
| Strecke | 0,0 | 0,0 | 878 |
| Bestzeit 1 km / 5 km / 10 km | 0,0 / 0,0 / 0,6 | 1,5 / 4,6 / 8,4 | 94 / 93 / 65 |
| Beste 5 / 20 Minuten Watt | 0,1 / 0,2 | 0,3 / 0,3 | 55 / 52 |
| Normalisierte Leistung | 0,1 | 1,3 | 221 |
| Tempo auf der Ebene | 0,5 | 2,1 | 157 |
| Hoehenmeter mit Luftdruckmesser | 3,9 | 11,4 | 544 |
| Hoehenmeter bei springender Hoehe (grob) | 32,1 | 73,0 | 45 |
| Energie Laufen / Rad mit Watt | 4,6 / 4,5 | 17,3 / 4,8 | 679 / 55 |
| Schwellenpuls | 0,7 | 1,8 | 131 |
| Schwellentempo | 4,0 | 11,0 | 97 |
| VO2max | 3,4 | 8,7 | 501 |
| Belastung mit Pulsverlauf, auf Garmins Skala gebracht | 18,8 | 45,2 | 302 |
| Belastung nur mit mittlerem Puls | 20,8 | 49,3 | |

Bei der Belastung zaehlt die Reihenfolge der Einheiten: Rangkorrelation 0,91, vorher (Edwards) 0,86. In Wochensummen stieg
der Zusammenhang von 0,86 auf 0,94. Die Daten wurden zeitlich geteilt; beide Haelften ergaben fuer sich fast dieselben Zahlen.

## 5. Grenzen

- Nur eine Person. Fuer andere koennen die Abweichungen groesser sein. Persoenlich angepasste Zahlen stehen nicht im Code.
- **VO2max:** Die Hoehe passt, kleine Aenderungen sind nicht ablesbar. Wer immer den persoenlichen Mittelwert raet, liegt nur
  etwa 2 % daneben; der Zusammenhang im Verlauf ist 0,6. Deshalb zeigt die App diesen Wert nicht.
  Auch Uhren weichen vom Labor ab, im Mittel rund [6 %](https://pmc.ncbi.nlm.nih.gov/articles/PMC9286863/) bis
  [8 %](https://link.springer.com/article/10.1007/s00421-025-05923-x).
- Bestzeiten: Sportpult zaehlt Pausen mit, Garmin nicht. Daher kommen die groesseren Abweichungen.
- Die Tagesform blieb unveraendert: Garmins Bereitschaft enthaelt die Belastung schon per Definition und taugt nicht als Ziel.
- Nicht uebernommen: Kalorien nach der Pulsformel von Keytel (46 % zu hoch).

## 6. Wo die App den Kern nutzt

Belastung und geschaetzte maximale Herzfrequenz, und damit Wochenvergleich, Trainingszustand und Tagesform. Bestzeiten kommen zuerst aus
der eigenen Rechnung. Die uebrigen Werte sind fertig und geprueft, aber noch in keiner Ansicht.

## 7. Abgleich in der App

Unter "Einstellungen", "Rechnet Sportpult wie Garmin?". Er laeuft nur auf Knopfdruck und nur auf dem eigenen PC, liest die
Originaldateien der letzten zwei Jahre und speichert nichts. Gezeigt werden Abweichungen, keine persoenlichen Werte. Urteil nach der
ueblichen Abweichung: unter 2 % fast gleich, unter 8 % nah dran, unter 25 % grob aehnlich (eigene Festlegung).
Code: `crates/analysis/src/abgleich.rs`. Ohne App: `cargo run --release -p sportpult-analysis --example abgleich`. Die Tabelle in
Abschnitt 4 stammt aus einem frueheren Lauf ueber alle Jahre, mit einigen Werten mehr.
