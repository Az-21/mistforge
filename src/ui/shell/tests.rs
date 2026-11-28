//! Seed parsing and clock reroll tests for the shell helpers.

use super::{parse_seed, seed_error_message};

#[test]
fn valid_seed_text_parses_as_u64() {
    assert_eq!(parse_seed("0"), Ok(0));
    assert_eq!(parse_seed("42"), Ok(42));
    assert_eq!(
        parse_seed(" 18446744073709551615 "),
        Ok(u64::MAX),
        "the whole u64 range should be accepted with surrounding whitespace"
    );
}

#[test]
fn invalid_seed_text_reports_the_range_message() {
    for text in ["", "  ", "-1", "1.5", "abc", "18446744073709551616"] {
        assert_eq!(
            parse_seed(text),
            Err(seed_error_message()),
            "invalid seed text should keep the last valid seed and explain the range"
        );
    }
}
