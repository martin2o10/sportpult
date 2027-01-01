//! Plan direkt mit Claude erstellen (eigener API-Key aus dem SecretStore).

use anthropic::types::beta::messages::{
    BetaBase64ImageSource, BetaBase64ImageSourceMediaType, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig, BetaStopReason,
    MessageCreateParams,
};
use anthropic::{ApiErrorKind, CallError, Client};

use crate::{auftrag::Auftrag, PlanFehler};

pub const MODELL: &str = "claude-opus-5-6";

/// Schickt den Auftrag und liefert den Plantext. Gestreamt, damit lange
/// Antworten nicht an einem Timeout scheitern.
pub async fn plan_erstellen(client: &Client, auftrag: &Auftrag) -> Result<String, PlanFehler> {
    let params = MessageCreateParams::new(MODELL, [BetaMessageParam::user(auftrag.text.as_str())], 32000)
        .system(auftrag.regeln.as_str())
        .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::High));
    senden(client, params).await
}

/// Liest ein Foto ausgefuellter Trainingsblaetter, siehe zettel.rs.
pub async fn foto_lesen(client: &Client, auftrag: &str, jpeg_base64: String) -> Result<String, PlanFehler> {
    let bild = BetaBase64ImageSource::builder().data(jpeg_base64).media_type(BetaBase64ImageSourceMediaType::Jpeg).build();
    let inhalt = vec![BetaContentBlockParam::image(bild), BetaContentBlockParam::text(auftrag)];
    let params = MessageCreateParams::new(MODELL, [BetaMessageParam::user(inhalt)], 8000);
    senden(client, params).await
}

async fn senden(client: &Client, params: MessageCreateParams) -> Result<String, PlanFehler> {
    let params = params
        .add_beta("server-side-fallback-2026-07-01")
        .fallbacks(BetaFallbacksParam::Default);
    let stream = client
        .beta()
        .messages()
        .create_stream(params)
        .accumulate()
        .await
        .map_err(|e| PlanFehler::Claude(aufruf_text(&e)))?;
    let message = stream
        .final_message()
        .await
        .map_err(|_| PlanFehler::Claude("Die Verbindung brach während der Antwort ab. Bitte noch einmal versuchen.".into()))?;
    match message.stop_reason {
        Some(BetaStopReason::Refusal) => {
            return Err(PlanFehler::Claude("Die KI hat diese Anfrage abgelehnt. Bitte Angaben prüfen oder anders formulieren.".into()))
        }
        Some(BetaStopReason::MaxTokens) => {
            return Err(PlanFehler::Claude("Die Antwort war zu lang und wurde abgeschnitten. Bitte noch einmal versuchen.".into()))
        }
        _ => {}
    }
    let text = message.text().trim().to_string();
    if text.is_empty() {
        return Err(PlanFehler::Claude("Leere Antwort. Bitte noch einmal versuchen.".into()));
    }
    Ok(text)
}

/// Verstaendliche Ursache ohne Antwortinhalt.
fn aufruf_text(e: &CallError) -> String {
    match e {
        CallError::Api(a) => match a.kind() {
            ApiErrorKind::Authentication => "Der API-Key wird nicht akzeptiert. Bitte neu eintragen.".into(),
            ApiErrorKind::RateLimit => "Anfragelimit erreicht. Bitte später noch einmal versuchen.".into(),
            k => format!("Anfrage fehlgeschlagen ({k:?}). Guthaben und API-Key in der Konsole von Anthropic prüfen."),
        },
        CallError::Timeout(_) => "Zeitüberschreitung. Bitte noch einmal versuchen.".into(),
        _ => "Keine Verbindung zur KI. Bitte Internetverbindung prüfen.".into(),
    }
}
