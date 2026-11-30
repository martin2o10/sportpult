//! P7b: Telegram-Fehler enthalten weder URL noch Bot-Token.

use sportpult_digest::telegram::telegram_fehler_sicher;

#[test]
fn telegram_fehler_enthaelt_keine_url_mit_token() {
    let err = telegram_fehler_sicher("getUpdates", 401);
    let s = err.to_string();
    assert!(!s.contains("api.telegram.org"), "keine URL im Fehler: {}", s);
    assert!(!s.contains("bot123456:ABC"), "kein Token: {}", s);
    assert!(s.contains("HTTP 401"), "Status bleibt erhalten: {}", s);
    let err2 = telegram_fehler_sicher("sendMessage", 0);
    assert!(!err2.to_string().contains("api.telegram.org"));
}
