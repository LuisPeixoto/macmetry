//! The language of the words Rust writes itself: the menus and what scripts are told.

use objc2_foundation::NSLocale;

/// Whether to write in Portuguese for the chosen setting. `system` follows the Mac's first preferred language: an app
/// opened from the Finder has no `LANG` to go by.
pub fn portuguese(setting: &str) -> bool {
    match setting {
        "pt-BR" => true,
        "en" => false,
        _ => NSLocale::preferredLanguages().firstObject().is_some_and(|first| is_portuguese(&first.to_string())),
    }
}

fn is_portuguese(code: &str) -> bool {
    code == "pt" || code.starts_with("pt-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_language_wins_over_the_system() {
        assert!(portuguese("pt-BR"));
        assert!(!portuguese("en"));
    }

    #[test]
    fn knows_portuguese_from_a_language_code() {
        assert!(is_portuguese("pt-BR") && is_portuguese("pt-PT") && is_portuguese("pt"));
        assert!(!is_portuguese("en-US") && !is_portuguese("ptx"));
    }
}
