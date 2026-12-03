use std::{borrow::Cow, cell::Cell, collections::HashMap, fmt::Display, sync::LazyLock};

use chrono::{Datelike, NaiveDate};
use eframe::egui::{Align, Layout, RichText, Ui};
use unicode_bidi::BidiInfo;

use crate::model::Language;

thread_local! {
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

pub fn set(language: Language) {
    LANGUAGE.set(language);
}

pub fn rtl() -> bool {
    LANGUAGE.get() == Language::Arabic
}

static ARABIC: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    include_str!("locale/ar.tsv")
        .trim_start_matches('\u{feff}')
        .lines()
        .chain(include_str!("locale/focus-ar.tsv").lines())
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

pub fn translate(key: &str) -> &str {
    if rtl() {
        ARABIC.get(key).copied().unwrap_or(key)
    } else {
        key
    }
}

pub fn visual(text: &str) -> Cow<'_, str> {
    if !text.chars().any(|c| matches!(c, '\u{0600}'..='\u{08ff}')) {
        return Cow::Borrowed(text);
    }
    let mut display = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            display.push('\n');
        }
        let shaped =
            arabic::reshape_with(line, arabic::Direction::Logical, arabic::Options::plain());
        let bidi = BidiInfo::new(&shaped, None);
        let mut mirrored = String::with_capacity(shaped.len());
        for (offset, letter) in shaped.char_indices() {
            // The bidi engine handles ordering, but leaves mirrored punctuation to the renderer.
            let letter = if bidi.levels[offset].is_rtl() {
                match letter {
                    '(' => ')',
                    ')' => '(',
                    '[' => ']',
                    ']' => '[',
                    '{' => '}',
                    '}' => '{',
                    _ => letter,
                }
            } else {
                letter
            };
            mirrored.push(letter);
        }
        for paragraph in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            for run in runs {
                if levels[run.start].is_rtl() {
                    display.extend(mirrored[run].chars().rev());
                } else {
                    display.push_str(&mirrored[run]);
                }
            }
        }
    }
    Cow::Owned(display)
}

pub fn text(key: impl AsRef<str>) -> String {
    visual(translate(key.as_ref())).into_owned()
}

pub fn rich(key: impl AsRef<str>) -> RichText {
    RichText::new(text(key))
}

pub fn user_text(value: impl AsRef<str>) -> String {
    visual(value.as_ref()).into_owned()
}

pub fn message(key: &str, args: &[&dyn Display]) -> String {
    let template = translate(key);
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    for arg in args {
        let Some((before, after)) = rest.split_once("{}") else {
            break;
        };
        result.push_str(before);
        use std::fmt::Write;
        let _ = write!(result, "{arg}");
        rest = after;
    }
    result.push_str(rest);
    result
}

pub fn row<R>(
    ui: &mut Ui,
    wrap: bool,
    draw: impl FnOnce(&mut Ui) -> R,
) -> eframe::egui::InnerResponse<R> {
    if rtl() {
        ui.allocate_ui_with_layout(
            eframe::egui::vec2(
                ui.available_size_before_wrap().x,
                ui.spacing().interact_size.y,
            ),
            Layout::right_to_left(Align::Center).with_main_wrap(wrap),
            draw,
        )
    } else if wrap {
        ui.horizontal_wrapped(draw)
    } else {
        ui.horizontal(draw)
    }
}

pub fn align() -> Align {
    if rtl() { Align::RIGHT } else { Align::LEFT }
}

const MONTHS: [&str; 12] = [
    "كانون الثاني",
    "شباط",
    "آذار",
    "نيسان",
    "أيار",
    "حزيران",
    "تموز",
    "آب",
    "أيلول",
    "تشرين الأول",
    "تشرين الثاني",
    "كانون الأول",
];

pub fn month_year(day: NaiveDate) -> String {
    format!("{} {}", MONTHS[day.month0() as usize], day.year())
}

pub fn date(day: NaiveDate, pattern: &str) -> String {
    if !rtl() {
        return day.format(pattern).to_string();
    }
    let month = MONTHS[day.month0() as usize];
    let date = format!("{} {month}", day.day());
    let date = if pattern.contains("%Y") {
        format!("{date} {}", day.year())
    } else {
        date
    };
    if pattern.contains("%A") || pattern.contains("%a") {
        let weekday = translate(crate::model::DAYS[day.weekday().num_days_from_monday() as usize]);
        format!("{weekday}، {date}")
    } else {
        date
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_joins_and_preserves_timer_digit_order() {
        let shown = visual("بب 25:00");
        assert_eq!(shown, "25:00 \u{fe90}\u{fe91}");
        assert_eq!(visual("بب (ب)"), "(\u{fe8f}) \u{fe90}\u{fe91}");
        assert_eq!(visual("Study 25:00"), "Study 25:00");
    }

    #[test]
    fn language_persists_and_legacy_preferences_default_to_english() {
        use crate::model::Preferences;
        let mut value = serde_json::to_value(Preferences::default()).unwrap();
        value.as_object_mut().unwrap().remove("language");
        let mut prefs: Preferences = serde_json::from_value(value).unwrap();
        assert_eq!(prefs.language, Language::English);
        prefs.language = Language::Arabic;
        let prefs: Preferences =
            serde_json::from_value(serde_json::to_value(prefs).unwrap()).unwrap();
        set(prefs.language);
        assert_eq!(translate("Study plan"), "خطة الدراسة");
        assert_eq!(message("Set time for {}", &[&"OS"]), "حدد وقت لـ OS");
        set(Language::English);
    }
}
