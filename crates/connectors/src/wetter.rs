//! Wettervorhersage von Open-Meteo (CC BY 4.0, ohne Konto). Uebertragen werden
//! nur auf 0,1 Grad gerundete Koordinaten, also auf etwa zehn Kilometer genau, und
//! fuer Laender ausserhalb von orte.rs der eingetippte Ortsname. Nie Trainings oder Angaben zur Person.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{HttpClient, HttpError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Ort {
    /// Leer, wenn der Ort mehrere hat.
    #[serde(default)]
    pub plz: String,
    pub name: String,
    /// Land und Region zur Unterscheidung gleicher Namen.
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stunde {
    /// Ortszeit
    pub zeit: NaiveDateTime,
    pub grad: f64,
}

fn rund(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn url_wert(text: &str) -> String {
    text.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn holen(http: &dyn HttpClient, url: &str) -> Result<Value, HttpError> {
    let r = http.get(url, &[("accept", "application/json")])?;
    if r.status != 200 {
        return Err(HttpError::Status { status: r.status, body: String::new() });
    }
    serde_json::from_str(&r.body).map_err(|_| HttpError::Transport("unerwartete Antwort".into()))
}

pub fn orte(http: &dyn HttpClient, name: &str) -> Result<Vec<Ort>, HttpError> {
    let v = holen(http, &format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=20&language=de&format=json", url_wert(name)))?;
    let text = |o: &Value, k: &str| o[k].as_str().unwrap_or_default().to_string();
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let kreis = [text(o, "admin3"), text(o, "admin2")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            let region = [kreis, text(o, "admin1"), text(o, "country")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Ort { plz: String::new(), name: o["name"].as_str()?.to_string(), region, lat: rund(o["latitude"].as_f64()?), lon: rund(o["longitude"].as_f64()?) })
        })
        .collect())
}

/// Stuendliche gefuehlte Temperatur fuer sieben Tage. Sie enthaelt Luftfeuchte
/// und Sonne und passt darum besser zur Belastung als die Lufttemperatur.
pub fn vorhersage(http: &dyn HttpClient, ort: &Ort) -> Result<Vec<Stunde>, HttpError> {
    let v = holen(http, &format!("https://api.open-meteo.com/v1/forecast?latitude={:.1}&longitude={:.1}&hourly=apparent_temperature&forecast_days=7&timezone=auto", ort.lat, ort.lon))?;
    let (zeiten, grade) = (v["hourly"]["time"].as_array(), v["hourly"]["apparent_temperature"].as_array());
    Ok(zeiten
        .into_iter()
        .flatten()
        .zip(grade.into_iter().flatten())
        .filter_map(|(z, g)| Some(Stunde { zeit: NaiveDateTime::parse_from_str(z.as_str()?, "%Y-%m-%dT%H:%M").ok()?, grad: g.as_f64()? }))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HttpResponse;
    use std::cell::RefCell;

    struct Mock(&'static str, RefCell<String>);
    impl HttpClient for Mock {
        fn get(&self, url: &str, _: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
            *self.1.borrow_mut() = url.into();
            Ok(HttpResponse { status: 200, body: self.0.into(), headers: vec![] })
        }
        fn post_form(&self, _: &str, _: &[(&str, &str)], _: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
            unreachable!()
        }
    }

    #[test]
    fn ort_wird_gerundet_und_uebertragen() {
        let m = Mock(r#"{"results":[{"name":"Musterstadt","latitude":50.1234,"longitude":8.5678,"country":"Deutschland","admin1":"Hessen","admin3":"Musterkreis"}]}"#, RefCell::default());
        let o = orte(&m, "Bad Müster & Co").unwrap();
        assert_eq!(o, vec![Ort { plz: String::new(), name: "Musterstadt".into(), region: "Musterkreis, Hessen, Deutschland".into(), lat: 50.1, lon: 8.6 }]);
        assert!(m.1.borrow().contains("name=Bad%20M%C3%BCster%20%26%20Co&count"));
    }

    #[test]
    fn vorhersage_ueberspringt_luecken() {
        let m = Mock(r#"{"hourly":{"time":["2026-07-01T06:00","2026-07-01T07:00"],"apparent_temperature":[17.5,null]}}"#, RefCell::default());
        let s = vorhersage(&m, &Ort { plz: String::new(), name: "x".into(), region: String::new(), lat: 50.1, lon: 8.6 }).unwrap();
        assert!(s.len() == 1 && s[0].grad == 17.5);
        assert!(m.1.borrow().contains("latitude=50.1&longitude=8.6&"));
    }

    #[test]
    fn leere_antwort_ist_kein_fehler() {
        assert!(orte(&Mock("{}", RefCell::default()), "xyz").unwrap().is_empty());
    }
}
