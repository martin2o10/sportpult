//! Mehrere Benutzer in einer Installation. Jeder hat einen eigenen Datenordner
//! mit Datenbank, Originaldateien und Kopien, dazu eigene Zugaenge.
//!
//! Benutzer 1 liegt direkt im Datenordner der App, so wie vor dieser Funktion.
//! Alle weiteren liegen unter `benutzer/<id>`. Ein laufendes Sportpult gehoert
//! immer genau einem Benutzer: Der Wechsel startet die App neu, damit kein
//! Abgleich im Hintergrund in den falschen Daten landet.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const DATEI: &str = "benutzer.json";
const ORDNER: &str = "benutzer";
const WEG: &str = "geloescht-";
const NAME_MAX: usize = 30;
/// Benutzer 1, dessen Daten schon vor der Benutzerverwaltung da waren.
pub const ERSTER: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Benutzer {
    pub id: u32,
    /// Leer, solange der erste Benutzer noch keinen Namen angegeben hat.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Liste {
    pub aktiv: u32,
    /// Naechste freie Nummer. Nummern werden nie wieder vergeben.
    naechste: u32,
    pub benutzer: Vec<Benutzer>,
}

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Datenordner eines Benutzers.
pub fn ordner(basis: &Path, id: u32) -> PathBuf {
    if id == ERSTER {
        basis.to_path_buf()
    } else {
        basis.join(ORDNER).join(id.to_string())
    }
}

/// Kennung fuer die Zugaenge im Schluesselbund, beim ersten Benutzer keine.
pub fn kennung(id: u32) -> Option<String> {
    (id != ERSTER).then(|| id.to_string())
}

impl Liste {
    /// Liest die Liste. Fehlt sie oder ist sie beschaedigt, entsteht sie aus den
    /// vorhandenen Ordnern, damit kein Benutzer verschwindet.
    pub fn laden(basis: &Path) -> Self {
        let gelesen = fs::read_to_string(basis.join(DATEI)).ok().and_then(|t| serde_json::from_str::<Liste>(&t).ok());
        let mut liste = gelesen.unwrap_or(Liste { aktiv: ERSTER, naechste: 2, benutzer: Vec::new() });
        if !liste.kennt(ERSTER) {
            liste.benutzer.insert(0, Benutzer { id: ERSTER, name: String::new() });
        }
        let mut ids: Vec<u32> = fs::read_dir(basis.join(ORDNER))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .filter(|id| *id > ERSTER)
            .collect();
        ids.sort_unstable();
        for id in ids {
            if !liste.kennt(id) {
                liste.benutzer.push(Benutzer { id, name: format!("Benutzer {id}") });
            }
        }
        let hoechste = liste.benutzer.iter().map(|b| b.id).max().unwrap_or(ERSTER);
        liste.naechste = liste.naechste.max(hoechste + 1);
        if !liste.kennt(liste.aktiv) {
            liste.aktiv = ERSTER;
        }
        liste
    }

    /// Erst unter einem Zwischennamen, damit ein Abbruch nichts beschaedigt.
    fn speichern(&self, basis: &Path) -> Result<(), String> {
        let teil = basis.join(format!("{DATEI}.teil"));
        fs::write(&teil, serde_json::to_string_pretty(self).map_err(e2s)?).map_err(e2s)?;
        fs::rename(&teil, basis.join(DATEI)).map_err(e2s)
    }

    fn kennt(&self, id: u32) -> bool {
        self.benutzer.iter().any(|b| b.id == id)
    }

    pub fn name(&self, id: u32) -> &str {
        self.benutzer.iter().find(|b| b.id == id).map_or("", |b| &b.name)
    }

    /// Bereinigter Name, wenn ihn nicht schon ein anderer Benutzer hat.
    fn pruefen(&self, name: &str, ausser: Option<u32>) -> Result<String, String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err("Bitte einen Namen eingeben".into());
        }
        if name.chars().count() > NAME_MAX {
            return Err(format!("Der Name darf höchstens {NAME_MAX} Zeichen haben"));
        }
        if self.benutzer.iter().any(|b| Some(b.id) != ausser && b.name.to_lowercase() == name.to_lowercase()) {
            return Err(format!("{name} gibt es schon. Bitte einen anderen Namen wählen"));
        }
        Ok(name)
    }
}

/// Legt einen Benutzer an. `eigener` ist der Name des ersten Benutzers, falls er
/// noch keinen hat: sonst liessen sich die beiden nicht unterscheiden.
pub fn anlegen(basis: &Path, name: &str, eigener: Option<&str>) -> Result<u32, String> {
    let mut l = Liste::laden(basis);
    if l.name(ERSTER).is_empty() {
        let eigener = l.pruefen(eigener.unwrap_or(""), Some(ERSTER)).map_err(|e| format!("Dein eigener Name fehlt noch oder passt nicht. {e}"))?;
        l.benennen(ERSTER, eigener);
    }
    let name = l.pruefen(name, None)?;
    let id = l.naechste;
    fs::create_dir_all(ordner(basis, id)).map_err(e2s)?;
    l.naechste += 1;
    l.benutzer.push(Benutzer { id, name });
    l.speichern(basis)?;
    Ok(id)
}

impl Liste {
    fn benennen(&mut self, id: u32, name: String) {
        if let Some(b) = self.benutzer.iter_mut().find(|b| b.id == id) {
            b.name = name;
        }
    }
}

pub fn umbenennen(basis: &Path, id: u32, name: &str) -> Result<(), String> {
    let mut l = Liste::laden(basis);
    let name = l.pruefen(name, Some(id))?;
    l.benennen(id, name);
    l.speichern(basis)
}

/// Merkt sich, wem der naechste Start gehoert.
pub fn waehlen(basis: &Path, id: u32) -> Result<(), String> {
    let mut l = Liste::laden(basis);
    if !l.kennt(id) {
        return Err("Diesen Benutzer gibt es nicht mehr".into());
    }
    l.aktiv = id;
    l.speichern(basis)
}

/// Loescht einen Benutzer mit allen Daten. `zugaenge` entfernt seine Zugaenge
/// aus dem Schluesselbund. Klappt ein Schritt nicht, bleibt der Benutzer da.
pub fn loeschen(basis: &Path, id: u32, laeuft: u32, zugaenge: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let mut l = Liste::laden(basis);
    if id == ERSTER {
        return Err("Der erste Benutzer lässt sich nicht löschen".into());
    }
    if id == laeuft || !l.kennt(id) {
        return Err("Dieser Benutzer lässt sich gerade nicht löschen".into());
    }
    let (von, weg) = (ordner(basis, id), basis.join(ORDNER).join(format!("{WEG}{id}")));
    let da = von.exists();
    if da {
        // Umbenennen geht ganz oder gar nicht, Loeschen koennte halb enden.
        fs::rename(&von, &weg).map_err(|e| format!("Die Daten lassen sich gerade nicht löschen. Starte Sportpult neu und versuche es noch einmal. ({e})"))?;
    }
    l.benutzer.retain(|b| b.id != id);
    if l.aktiv == id {
        l.aktiv = ERSTER;
    }
    if let Err(e) = zugaenge().and_then(|_| l.speichern(basis)) {
        if da {
            let _ = fs::rename(&weg, &von);
        }
        return Err(e);
    }
    let _ = fs::remove_dir_all(&weg);
    Ok(())
}

/// Beim Start: Reste geloeschter Benutzer entfernen, die noch gesperrt waren.
pub fn aufraeumen(basis: &Path) {
    for e in fs::read_dir(basis.join(ORDNER)).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(WEG) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neu(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sportpult-benutzer-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn vorhandene_daten_gehoeren_dem_ersten_benutzer() {
        let dir = neu("erster");
        let l = Liste::laden(&dir);
        assert_eq!((l.aktiv, l.benutzer.len(), l.name(1)), (1, 1, ""));
        assert_eq!(ordner(&dir, 1), dir);
        assert_eq!(kennung(1), None);
        assert!(anlegen(&dir, "Anna", None).is_err(), "der eigene Name fehlt");
        assert!(anlegen(&dir, "anna", Some("Anna")).is_err(), "gleicher Name");
        assert_eq!(Liste::laden(&dir).benutzer.len(), 1);
        assert_eq!(anlegen(&dir, "  Anna   Lena ", Some("Ben")).unwrap(), 2);
        let l = Liste::laden(&dir);
        assert_eq!((l.aktiv, l.name(1), l.name(2)), (1, "Ben", "Anna Lena"));
        assert_eq!(ordner(&dir, 2), dir.join("benutzer").join("2"));
        assert!(umbenennen(&dir, 2, "BEN").is_err());
        umbenennen(&dir, 1, "ben").unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wechseln_und_loeschen() {
        let dir = neu("loeschen");
        fs::write(dir.join("sportpult.db"), "Daten von Ben").unwrap();
        let anna = anlegen(&dir, "Anna", Some("Ben")).unwrap();
        fs::write(ordner(&dir, anna).join("sportpult.db"), "Daten von Anna").unwrap();
        waehlen(&dir, anna).unwrap();
        assert_eq!(Liste::laden(&dir).aktiv, anna);
        assert!(waehlen(&dir, 9).is_err());
        assert!(loeschen(&dir, anna, anna, || Ok(())).is_err(), "nicht im laufenden Betrieb");
        assert!(loeschen(&dir, ERSTER, anna, || Ok(())).is_err());
        assert!(loeschen(&dir, anna, ERSTER, || Err("Schluesselbund".into())).is_err());
        assert_eq!(fs::read_to_string(ordner(&dir, anna).join("sportpult.db")).unwrap(), "Daten von Anna", "nach einem Fehler ist alles noch da");
        assert_eq!(Liste::laden(&dir).name(anna), "Anna");
        loeschen(&dir, anna, ERSTER, || Ok(())).unwrap();
        assert_eq!((Liste::laden(&dir).aktiv, Liste::laden(&dir).benutzer.len()), (1, 1));
        assert_eq!(fs::read_dir(dir.join("benutzer")).unwrap().count(), 0);
        assert_eq!(fs::read_to_string(dir.join("sportpult.db")).unwrap(), "Daten von Ben");
        // Die Nummer wird nicht wieder vergeben, alte Zugaenge koennten sonst passen.
        assert_eq!(anlegen(&dir, "Anna", None).unwrap(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn beschaedigte_liste_verliert_niemanden() {
        let dir = neu("kaputt");
        anlegen(&dir, "Anna", Some("Ben")).unwrap();
        fs::create_dir_all(dir.join("benutzer").join("geloescht-7")).unwrap();
        fs::write(dir.join(DATEI), "{halb").unwrap();
        let l = Liste::laden(&dir);
        assert_eq!((l.aktiv, l.naechste, l.name(2), l.benutzer.len()), (1, 3, "Benutzer 2", 2));
        aufraeumen(&dir);
        assert_eq!(fs::read_dir(dir.join("benutzer")).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
