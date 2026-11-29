//! SHA-256-Hilfsfunktion fuer die Aenderungserkennung im Sync (ab M1).

use sha2::{Digest, Sha256};

/// SHA-256 als Hexstring in Kleinbuchstaben.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}
