// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Clovercut contributors
//! Saved timeline numbers retain their exact value through JSON.
// Adapted from Concat bcfbeca3.
use serde_json::{Value, json};

#[test]
fn saved_timeline_numbers_reopen_bit_for_bit() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..200_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = (state >> 11) as f64 / (1u64 << 53) as f64 * 10_000.0;
        let encoded = serde_json::to_string(&json!({"start":value})).unwrap();
        let decoded: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            decoded["start"].as_f64().map(f64::to_bits),
            Some(value.to_bits()),
            "{encoded}"
        );
    }
}
