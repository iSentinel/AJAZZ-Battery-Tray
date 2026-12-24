//! Every text the tray shows, in English, Russian and Ukrainian.
//!
//! Technical parts stay in English in all languages: device names such
//! as `2.4 GHz dock 3151:5007 #1` and error details from the system.
//! To add a language, add a variant to [`Language`] and one more text to
//! every line of [`text`].

/// A language of the tray texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// English (also used when the system language is not supported).
    English,
    /// Russian.
    Russian,
    /// Ukrainian.
    Ukrainian,
}

impl Language {
    /// All languages, in menu order.
    pub const ALL: [Language; 3] = [Self::English, Self::Russian, Self::Ukrainian];

    /// Two-letter code used in the settings file: `en`, `ru` or `uk`.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
            Self::Ukrainian => "uk",
        }
    }

    /// The language for a two-letter code, if it is supported.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// The language for a system locale name such as `ru-RU` or `uk_UA`.
    /// Anything unsupported gives English.
    pub fn from_locale(locale: &str) -> Self {
        let code: String = locale.chars().take(2).collect();
        Self::from_code(&code.to_lowercase()).unwrap_or(Self::English)
    }

    /// The language's own name, for the language menu.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский",
            Self::Ukrainian => "Українська",
        }
    }
}

/// A text of the tray. Some contain `{percent}`, `{seconds}` or
/// `{count}`; fill
/// those in with [`with_number`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    /// First line of the tooltip.
    Title,
    /// Shown when no supported device is plugged in.
    NothingFound,
    /// Word before an error detail.
    Problem,
    /// Shown until the first reading is done.
    Reading,
    /// An older value; has `{percent}`.
    LastKnown,
    /// A device that gave no value yet.
    NoValueYet,
    /// A receiver that was unplugged.
    Unplugged,
    /// Notification: battery fell below `{percent}`.
    LowBattery,
    /// Notification: a working receiver was unplugged.
    ReceiverDisconnected,
    /// Clock result: how many docks took the time; has `{count}`.
    ClockSent,
    /// Clock result: how many docks did not take it; has `{count}`.
    ClockMissed,
    /// Clock result: no dock is plugged in.
    ClockNoDock,
    /// Notification on exit: a dock screen may still show the charge.
    ScreenNotRestored,
    /// Start of the clock result line in the menu.
    ClockNote,
    /// Added when the dock clock would be set again after a restart.
    ClockReturns,
    /// Added when the charge would be shown on the dock screen again
    /// after a restart.
    ScreenReturns,
    /// Notification: the settings file could not be written.
    SaveFailed,
    /// Added to it when the keyboard would be read again after a restart.
    KeyboardReturns,
    /// Title of notifications that are not about one device.
    ProgramName,
    /// Menu switch for the AULA L99 keyboard.
    ReadKeyboard,
    /// Menu command to set the dock clock now.
    SyncClockNow,
    /// Menu switch for keeping the dock clock set.
    AutoClock,
    /// Menu command to save the diagnostic report.
    SaveReport,
    /// Report result: saved; the file path is added after it.
    ReportSaved,
    /// Report result: the file could not be written.
    ReportFailed,
    /// Title of the menu for the charge on the dock screen.
    ScreenMenu,
    /// Dock screen choice: never.
    ScreenOff,
    /// Dock screen choice: only at a low charge.
    ScreenLow,
    /// Dock screen choice: all the time.
    ScreenAlways,
    /// Menu switch of one notification level; has `{percent}`.
    NotifyBelow,
    /// Menu choice of the interval; has `{seconds}`.
    ReadEvery,
    /// Menu switch for starting together with Windows.
    StartWithWindows,
    /// Menu switch for starting when the user signs in (macOS).
    StartAtSignIn,
    /// Title of the language menu.
    LanguageMenu,
    /// Language choice "same as Windows".
    Automatic,
    /// Menu command to read now.
    Refresh,
    /// Menu command to open the folder with the battery history files.
    OpenHistory,
    /// Menu line: the battery history could not be written.
    HistoryFailed,
    /// Menu line after a device name: hours left; has `{count}`.
    HoursLeft,
    /// Menu command to close the program.
    Quit,
    /// Word after the version in the menu.
    Experiment,
}

/// One text in English, Russian and Ukrainian, in this order.
type Translations = (&'static str, &'static str, &'static str);

/// Texts about devices: tooltip and state lines.
/// Other texts give empty strings here; [`text`] never asks for them.
fn state_texts(text: Text) -> Translations {
    match text {
        Text::Title => (
            "AJAZZ battery (Rust experiment)",
            "Заряд AJAZZ (эксперимент на Rust)",
            "Заряд AJAZZ (експеримент на Rust)",
        ),
        Text::NothingFound => (
            "No supported dock or cabled mouse found",
            "Док или мышь на кабеле не найдены",
            "Док або мишу на кабелі не знайдено",
        ),
        Text::Problem => ("Problem", "Проблема", "Проблема"),
        Text::Reading => (
            "reading the battery...",
            "читаю заряд...",
            "зчитую заряд...",
        ),
        Text::LastKnown => (
            "last known {percent}% (asleep?)",
            "последнее известное {percent}% (спит?)",
            "останнє відоме {percent}% (спить?)",
        ),
        Text::NoValueYet => ("no value yet", "значения пока нет", "значення поки немає"),
        Text::Unplugged => (
            "receiver unplugged",
            "приёмник отключён",
            "приймач відключено",
        ),
        _ => ("", "", ""),
    }
}

/// Texts about the result of "set the dock clock now". Other texts give
/// empty strings here.
fn clock_texts(text: Text) -> Translations {
    match text {
        Text::ClockSent => (
            "Docks that took the time: {count}. Check the clock on the screen.",
            "Доков, принявших время: {count}. Проверьте часы на экране.",
            "Доків, що прийняли час: {count}. Перевірте годинник на екрані.",
        ),
        Text::ClockMissed => (
            "Docks that did not take the time: {count}.",
            "Доков, не принявших время: {count}.",
            "Доків, що не прийняли час: {count}.",
        ),
        Text::ScreenNotRestored => (
            "The clock of a dock screen could not be brought back before closing. The dock may still show the charge.",
            "Не удалось вернуть часы на экран дока перед выходом. На доке мог остаться заряд.",
            "Не вдалося повернути годинник на екран дока перед виходом. На доку міг залишитися заряд.",
        ),
        Text::ClockNoDock => (
            "No dock found; the time was not sent.",
            "Док не найден, время не отправлено.",
            "Док не знайдено, час не надіслано.",
        ),
        Text::ClockNote => ("Dock clock", "Часы дока", "Годинник дока"),
        _ => ("", "", ""),
    }
}

/// Texts about the diagnostic report. Other texts give empty strings
/// here.
fn report_texts(text: Text) -> Translations {
    match text {
        Text::SaveReport => (
            "Save diagnostic report",
            "Сохранить отчёт диагностики",
            "Зберегти звіт діагностики",
        ),
        Text::ReportSaved => (
            "Diagnostic report saved:",
            "Отчёт диагностики сохранён:",
            "Звіт діагностики збережено:",
        ),
        Text::ReportFailed => (
            "The diagnostic report could not be saved.",
            "Не удалось сохранить отчёт диагностики.",
            "Не вдалося зберегти звіт діагностики.",
        ),
        _ => ("", "", ""),
    }
}

/// Texts of the notifications. Other texts give empty strings here.
fn notice_texts(text: Text) -> Translations {
    match text {
        Text::LowBattery => (
            "Low battery: below {percent}%. Time to charge.",
            "Низкий заряд: ниже {percent}%. Пора заряжать.",
            "Низький заряд: нижче {percent}%. Час заряджати.",
        ),
        Text::ReceiverDisconnected => (
            "Receiver disconnected.",
            "Приёмник отключён.",
            "Приймач відключено.",
        ),
        Text::ClockReturns => (
            "The dock clock will then be set by itself again: turn that off once more.",
            "Часы дока тогда снова будут выставляться сами: выключите это ещё раз.",
            "Годинник дока тоді знову виставлятиметься сам: вимкніть це ще раз.",
        ),
        Text::ScreenReturns => (
            "The charge will then be shown on the dock screen again: turn that off once more.",
            "Заряд тогда снова будет показываться на экране дока: выключите это ещё раз.",
            "Заряд тоді знову показуватиметься на екрані дока: вимкніть це ще раз.",
        ),
        Text::SaveFailed => (
            "The settings could not be saved. They work until the program is closed; \
             after a restart the earlier choices come back.",
            "Не удалось сохранить настройки. Они действуют, пока программа открыта; \
             после перезапуска вернутся прежние.",
            "Не вдалося зберегти налаштування. Вони діють, доки програма відкрита; \
             після перезапуску повернуться попередні.",
        ),
        Text::KeyboardReturns => (
            "The AULA keyboard will then be read again: turn it off once more.",
            "Клавиатура AULA тогда снова будет опрашиваться: выключите её ещё раз.",
            "Клавіатура AULA тоді знову опитуватиметься: вимкніть її ще раз.",
        ),
        Text::ProgramName => (
            "AJAZZ Battery Tray",
            "AJAZZ Battery Tray",
            "AJAZZ Battery Tray",
        ),
        _ => ("", "", ""),
    }
}

/// Texts of the "charge on the dock screen" menu. Other texts give
/// empty strings here.
fn screen_texts(text: Text) -> Translations {
    match text {
        Text::ScreenMenu => (
            "Charge on the dock screen",
            "Заряд на экране дока",
            "Заряд на екрані дока",
        ),
        Text::ScreenOff => ("Off", "Выключено", "Вимкнено"),
        Text::ScreenLow => ("At 25% and below", "При 25% и ниже", "При 25% і нижче"),
        Text::ScreenAlways => ("Always", "Всегда", "Завжди"),
        _ => ("", "", ""),
    }
}

/// Texts of the menu lines. Other texts give empty strings here.
fn menu_texts(text: Text) -> Translations {
    match text {
        Text::ReadKeyboard => (
            "Also read AULA L99 keyboard (05AC:024F)",
            "Читать также клавиатуру AULA L99 (05AC:024F)",
            "Читати також клавіатуру AULA L99 (05AC:024F)",
        ),
        Text::SyncClockNow => (
            "Sync dock time now",
            "Синхронизировать время дока",
            "Синхронізувати час дока",
        ),
        Text::AutoClock => (
            "Auto-sync dock clock (5 min)",
            "Автосинхронизация часов дока (5 мин)",
            "Автосинхронізація годинника дока (5 хв)",
        ),
        Text::NotifyBelow => (
            "Notify below {percent}%",
            "Уведомлять ниже {percent}%",
            "Сповіщати нижче {percent}%",
        ),
        Text::ReadEvery => (
            "Read every {seconds} seconds",
            "Опрашивать каждые {seconds} с",
            "Опитувати кожні {seconds} с",
        ),
        Text::StartAtSignIn => (
            "Start at sign-in",
            "Запускать при входе в систему",
            "Запускати під час входу в систему",
        ),
        Text::StartWithWindows => (
            "Start with Windows",
            "Запускать вместе с Windows",
            "Запускати разом із Windows",
        ),
        Text::LanguageMenu => ("Language", "Язык", "Мова"),
        Text::Automatic => ("Automatic", "Автоматически", "Автоматично"),
        Text::Refresh => ("Refresh now", "Обновить сейчас", "Оновити зараз"),
        Text::OpenHistory => (
            "Open battery history folder",
            "Открыть папку с историей заряда",
            "Відкрити теку з історією заряду",
        ),
        Text::HoursLeft => (
            "about {count} h left at the recent rate",
            "осталось около {count} ч при недавнем расходе",
            "залишилося близько {count} год за недавньої витрати",
        ),
        Text::HistoryFailed => (
            "The battery history could not be written.",
            "Не удалось записать историю заряда.",
            "Не вдалося записати історію заряду.",
        ),
        Text::Quit => ("Exit", "Выход", "Вихід"),
        Text::Experiment => ("experiment", "эксперимент", "експеримент"),
        _ => ("", "", ""),
    }
}

/// The text in the given language.
pub fn text(language: Language, text: Text) -> &'static str {
    // Every text is named here, so a new one cannot be forgotten.
    let translations = match text {
        Text::Title
        | Text::NothingFound
        | Text::Problem
        | Text::Reading
        | Text::LastKnown
        | Text::NoValueYet
        | Text::Unplugged => state_texts(text),
        Text::ClockSent
        | Text::ClockMissed
        | Text::ClockNoDock
        | Text::ClockNote
        | Text::ScreenNotRestored => clock_texts(text),
        Text::LowBattery
        | Text::ReceiverDisconnected
        | Text::ClockReturns
        | Text::ScreenReturns
        | Text::SaveFailed
        | Text::KeyboardReturns
        | Text::ProgramName => notice_texts(text),
        Text::ReadKeyboard | Text::SyncClockNow | Text::AutoClock | Text::NotifyBelow => {
            menu_texts(text)
        }
        Text::ScreenMenu | Text::ScreenOff | Text::ScreenLow | Text::ScreenAlways => {
            screen_texts(text)
        }
        Text::SaveReport | Text::ReportSaved | Text::ReportFailed => report_texts(text),
        Text::ReadEvery
        | Text::StartWithWindows
        | Text::StartAtSignIn
        | Text::LanguageMenu
        | Text::Automatic
        | Text::Refresh
        | Text::OpenHistory
        | Text::HistoryFailed
        | Text::HoursLeft
        | Text::Quit
        | Text::Experiment => menu_texts(text),
    };
    in_language(language, translations)
}

/// Pick the wording for one language out of the three.
fn in_language(language: Language, translations: Translations) -> &'static str {
    let (english, russian, ukrainian) = translations;
    match language {
        Language::English => english,
        Language::Russian => russian,
        Language::Ukrainian => ukrainian,
    }
}

/// The text with its `{percent}` or `{seconds}` place filled in.
pub fn with_number(language: Language, key: Text, number: u32) -> String {
    let number = number.to_string();
    let template = text(language, key);
    template
        .replace("{percent}", &number)
        .replace("{seconds}", &number)
        .replace("{count}", &number)
}
