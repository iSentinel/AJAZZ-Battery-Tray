//! What the panel on the dock screen says, in the language of the user.
//!
//! Only characters of the panel's own font may be used here, see
//! `ajazz-core/fonts/make_fonts.py`.

use crate::texts::Language;
use ajazz_core::panel::{has_glyphs, Panel};

/// Two letters for each day of the week, Monday first.
fn day_names(language: Language) -> [&'static str; 7] {
    match language {
        Language::English => ["MO", "TU", "WE", "TH", "FR", "SA", "SU"],
        Language::Russian => ["ПН", "ВТ", "СР", "ЧТ", "ПТ", "СБ", "ВС"],
        Language::Ukrainian => ["ПН", "ВТ", "СР", "ЧТ", "ПТ", "СБ", "НД"],
    }
}

/// The word for a mouse whose model is not known.
fn mouse_word(language: Language) -> &'static str {
    match language {
        Language::English => "Mouse",
        Language::Russian => "Мышь",
        Language::Ukrainian => "Миша",
    }
}

/// The panel for a mouse with this charge.
///
/// `weekday` counts from Monday as 0; `day_month` is the date such as
/// `24.12`; `model` is what the mouse calls itself, such as
/// `AJAZZ AJ159 APEX` (shown without the maker's name); `load` is the processor and memory use in percent, if known.
pub fn panel(
    language: Language,
    (weekday, day_month): (usize, &str),
    (model, charge): (Option<&str>, u8),
    load: Option<(u8, u8)>,
) -> Panel {
    let day = day_names(language)[weekday % 7];
    let short = model.map(|model| model.trim_start_matches("AJAZZ "));
    // A model that is only a number has characters the panel cannot draw.
    let known = short.filter(|model| has_glyphs(model));
    let label = known.unwrap_or(mouse_word(language));
    Panel {
        date: format!("{day} {day_month}"),
        label: label.to_owned(),
        charge,
        load,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_and_label_follow_the_language() {
        let shown = panel(Language::Russian, (3, "24.12"), (None, 87), None);
        assert_eq!((&*shown.date, &*shown.label), ("ЧТ 24.12", "Мышь"));
    }

    #[test]
    fn a_known_model_takes_the_place_of_the_word_mouse() {
        let label = |model| panel(Language::English, (3, "24.12"), (Some(model), 87), None).label;
        assert_eq!(label("AJAZZ AJ159 APEX"), "AJ159 APEX");
        assert_eq!(label("AJAZZ AJ179 APEX"), "AJ179 APEX");
        assert_eq!(label("AJAZZ mouse (model 1234)"), "Mouse");
    }

    #[test]
    fn every_day_and_label_can_be_drawn() {
        for language in Language::ALL {
            for weekday in 0..7 {
                let shown = panel(language, (weekday, "24.12"), (None, 87), None);
                assert!(has_glyphs(&shown.date) && has_glyphs(&shown.label));
            }
        }
    }
}
