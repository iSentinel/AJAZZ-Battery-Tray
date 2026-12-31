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
    /// Nothing was read for a long time: a device blocks the reading.
    NoAnswer,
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
    /// Menu switch: also show paired AJAZZ Bluetooth devices.
    ReadBluetooth,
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
    /// Menu command: open the file with the user's own device names.
    EditNames,
    /// Notification: the names file could not be made ready.
    NamesFailed,
    /// Notification: another copy of the program runs already.
    AlreadyRunning,
    /// Notification: starting with the system could not be changed.
    StartFailed,
    /// Menu switch: the local API for other programs.
    LocalApi,
    /// Notification: the local API is on; the file path follows.
    ApiStarted,
    /// Notification: the local API could not be started.
    ApiFailed,
    /// Menu command: save a copy of the settings.
    SaveCopy,
    /// Menu command: bring the settings back from the copy.
    RestoreCopy,
    /// Notification: the copy was saved; the folder path follows.
    CopySaved,
    /// Notification: the settings were brought back from the copy.
    CopyRestored,
    /// Notification: the copy could not be saved or brought back.
    CopyFailed,
    /// Notification: there is no copy to bring back.
    NoCopy,
    /// Menu: look for a newer version of this program.
    CheckUpdates,
    /// Notification: there is a newer version; its number follows.
    UpdateFound,
    /// Notification of the daily look: there is a newer version; its
    /// number follows.
    UpdateWaiting,
    /// Menu switch: look for a newer version once a day.
    DailyUpdates,
    /// Notification: there is no newer version.
    NoUpdate,
    /// Notification: looking for a newer version failed.
    UpdateFailed,
    /// Notification: only a part of the copy was written.
    CopyPartial,
    /// Menu: the list of icon colors.
    ColorMenu,
    /// Icon color: green.
    ColorGreen,
    /// Icon color: blue.
    ColorBlue,
    /// Icon color: purple.
    ColorPurple,
    /// Icon color: teal.
    ColorTeal,
    /// Icon color: pink.
    ColorPink,
    /// Icon color: slate.
    ColorSlate,
    /// Title of the menu for the charge on the dock screen.
    ScreenMenu,
    /// Dock screen choice: never.
    ScreenOff,
    /// Dock screen choice: only at a low charge.
    ScreenLow,
    /// Dock screen choice: all the time.
    ScreenAlways,
    /// Dock screen choice: the panel with charge, date and load.
    ScreenPanel,
    /// Menu switch of one notification level; has `{percent}`.
    NotifyBelow,
    /// Menu switch: notification when a receiver is unplugged.
    NotifyUnplugged,
    /// Menu switch: write the battery history files.
    KeepHistory,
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
    /// Menu line: choices of the regular app were not saved here yet.
    TakeOverFailed,
    /// Menu line after a device name: hours left; has `{count}`.
    HoursLeft,
    /// Menu command: open the page with the battery chart.
    ShowChart,
    /// Notification: the battery chart could not be made.
    ChartFailed,
    /// Battery chart: title of the page.
    ChartTitle,
    /// Battery chart: how to read it.
    ChartHint,
    /// Battery chart: the last 24 hours.
    ChartDay,
    /// Battery chart: the last 7 days.
    ChartWeek,
    /// Battery chart: the last 30 days.
    ChartMonth,
    /// Battery chart: the lowest charge; has `{percent}`.
    ChartLowest,
    /// Battery chart: the highest charge; has `{percent}`.
    ChartHighest,
    /// Battery chart: nothing was measured in this time.
    ChartEmpty,
    /// Menu command to close the program.
    Quit,
    /// Menu command: open the program window.
    OpenWindow,
    /// Notification: the window could not be opened.
    WindowFailed,
    /// Window page: devices and how they are read.
    PageBattery,
    /// Window page: clock and screen of the dock.
    PageDock,
    /// Window page: notifications.
    PageAlerts,
    /// Window page: the program itself.
    PageProgram,
    /// Window heading: how often to read.
    IntervalTitle,
    /// Window heading: which devices to read.
    DevicesTitle,
    /// Window heading: choices for one device each.
    EachDeviceTitle,
    /// Every device gets an icon of its own.
    DeviceIcons,
    /// Whether the tray icon shows this device.
    OnIcon,
    /// Whether the device has its own notification levels.
    OwnLevels,
    /// The icon of the device has the color of the program.
    UsualColor,
    /// The device is read as often as the others.
    UsualInterval,
    /// Shown in an empty field for a device name.
    NameHint,
    /// Window heading: general choices.
    GeneralTitle,
    /// Window heading: new versions.
    UpdatesTitle,
    /// Window heading: copy of the settings and the report.
    FilesTitle,
    /// Window heading: other programs.
    OtherTitle,
    /// Word after the version in the menu.
    Experiment,
}

impl Text {
    /// Every text, in the order of the list above. A test goes through
    /// it, so a text without wording in some language is found.
    ///
    /// The length is tied to the last text, `Experiment`: add new texts
    /// above it and to this list, otherwise the program does not build.
    pub const ALL: [Text; Text::Experiment as usize + 1] = [
        Text::Title,
        Text::NothingFound,
        Text::Problem,
        Text::Reading,
        Text::LastKnown,
        Text::NoValueYet,
        Text::NoAnswer,
        Text::Unplugged,
        Text::LowBattery,
        Text::ReceiverDisconnected,
        Text::ClockSent,
        Text::ClockMissed,
        Text::ClockNoDock,
        Text::ScreenNotRestored,
        Text::ClockNote,
        Text::ClockReturns,
        Text::ScreenReturns,
        Text::SaveFailed,
        Text::KeyboardReturns,
        Text::ProgramName,
        Text::ReadKeyboard,
        Text::ReadBluetooth,
        Text::SyncClockNow,
        Text::AutoClock,
        Text::SaveReport,
        Text::ReportSaved,
        Text::ReportFailed,
        Text::EditNames,
        Text::NamesFailed,
        Text::AlreadyRunning,
        Text::StartFailed,
        Text::LocalApi,
        Text::ApiStarted,
        Text::ApiFailed,
        Text::SaveCopy,
        Text::RestoreCopy,
        Text::CopySaved,
        Text::CopyRestored,
        Text::CopyFailed,
        Text::NoCopy,
        Text::CheckUpdates,
        Text::UpdateFound,
        Text::UpdateWaiting,
        Text::DailyUpdates,
        Text::NoUpdate,
        Text::UpdateFailed,
        Text::CopyPartial,
        Text::ColorMenu,
        Text::ColorGreen,
        Text::ColorBlue,
        Text::ColorPurple,
        Text::ColorTeal,
        Text::ColorPink,
        Text::ColorSlate,
        Text::ScreenMenu,
        Text::ScreenOff,
        Text::ScreenLow,
        Text::ScreenAlways,
        Text::ScreenPanel,
        Text::NotifyBelow,
        Text::NotifyUnplugged,
        Text::KeepHistory,
        Text::ReadEvery,
        Text::StartWithWindows,
        Text::StartAtSignIn,
        Text::LanguageMenu,
        Text::Automatic,
        Text::Refresh,
        Text::OpenHistory,
        Text::HistoryFailed,
        Text::TakeOverFailed,
        Text::HoursLeft,
        Text::ShowChart,
        Text::ChartFailed,
        Text::ChartTitle,
        Text::ChartHint,
        Text::ChartDay,
        Text::ChartWeek,
        Text::ChartMonth,
        Text::ChartLowest,
        Text::ChartHighest,
        Text::ChartEmpty,
        Text::Quit,
        Text::OpenWindow,
        Text::WindowFailed,
        Text::PageBattery,
        Text::PageDock,
        Text::PageAlerts,
        Text::PageProgram,
        Text::IntervalTitle,
        Text::DevicesTitle,
        Text::EachDeviceTitle,
        Text::DeviceIcons,
        Text::OnIcon,
        Text::OwnLevels,
        Text::UsualColor,
        Text::UsualInterval,
        Text::NameHint,
        Text::GeneralTitle,
        Text::UpdatesTitle,
        Text::FilesTitle,
        Text::OtherTitle,
        Text::Experiment,
    ];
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
        Text::NoAnswer => (
            "no answer. Plug the dock in again or restart this program",
            "нет ответа. Переподключите док или перезапустите программу",
            "немає відповіді. Перепідключіть док або перезапустіть програму",
        ),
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
        Text::AlreadyRunning => (
            "The program is already running. Look for its icon in the tray.",
            "Программа уже запущена. Её значок находится в трее.",
            "Програма вже запущена. Її значок знаходиться в треї.",
        ),
        Text::StartFailed => (
            "Starting together with the system could not be changed.",
            "Не удалось изменить запуск вместе с системой.",
            "Не вдалося змінити запуск разом із системою.",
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
        _ => ("", "", ""),
    }
}

/// Texts of the "charge on the dock screen" menu and of the Bluetooth
/// switch. Other texts give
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
        Text::ScreenPanel => (
            "Always, with date, CPU and RAM",
            "Всегда, с датой, CPU и RAM",
            "Завжди, з датою, CPU та RAM",
        ),
        Text::ReadBluetooth => (
            "Also show AJAZZ Bluetooth devices",
            "Показывать также устройства AJAZZ по Bluetooth",
            "Показувати також пристрої AJAZZ через Bluetooth",
        ),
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
        _ => ("", "", ""),
    }
}

/// The wording groups; each knows its own texts and gives empty
/// wording for the others.
const GROUPS: [fn(Text) -> Translations; 13] = [
    state_texts,
    clock_texts,
    notice_texts,
    menu_texts,
    screen_texts,
    report_texts,
    file_texts,
    color_texts,
    copy_texts,
    update_texts,
    chart_texts,
    window_texts,
    own_choice_texts,
];

/// The text in the given language.
pub fn text(language: Language, text: Text) -> &'static str {
    // The first group that knows the text gives the wording. A test
    // goes through `Text::ALL` and fails for a text no group knows.
    let mut wordings = GROUPS.iter().map(|group| group(text));
    let translations = wordings.find(|known| !known.0.is_empty());
    in_language(language, translations.unwrap_or(("", "", "")))
}

/// Texts about newer versions of this program. Other texts give empty
/// strings here.
fn update_texts(text: Text) -> Translations {
    match text {
        Text::CheckUpdates => (
            "Check for a new version",
            "Проверить новую версию",
            "Перевірити нову версію",
        ),
        Text::UpdateFound => (
            "A new version is available, its page is opened:",
            "Есть новая версия, открыта её страница:",
            "Є нова версія, відкрито її сторінку:",
        ),
        Text::UpdateWaiting => (
            "A new version is available. \"Check for a new version\" in the program window opens its page:",
            "Есть новая версия. Её страницу откроет «Проверить новую версию» в окне программы:",
            "Є нова версія. Її сторінку відкриє «Перевірити нову версію» у вікні програми:",
        ),
        Text::DailyUpdates => (
            "Check for a new version every day",
            "Проверять новую версию каждый день",
            "Перевіряти нову версію щодня",
        ),
        Text::NoUpdate => (
            "No newer version was found.",
            "Более новой версии нет.",
            "Новішої версії немає.",
        ),
        Text::UpdateFailed => (
            "Could not check for a new version. Is there an internet connection?",
            "Не удалось проверить новую версию. Есть ли подключение к интернету?",
            "Не вдалося перевірити нову версію. Чи є підключення до інтернету?",
        ),
        _ => ("", "", ""),
    }
}

/// Texts of the battery history, its chart and the switch for unplugged
/// receivers. Other texts give empty strings here.
fn chart_texts(text: Text) -> Translations {
    match text {
        Text::NotifyUnplugged => (
            "Notify when a receiver is unplugged",
            "Уведомлять об отключении приёмника",
            "Сповіщати про відключення приймача",
        ),
        Text::KeepHistory => (
            "Keep battery history",
            "Записывать историю заряда",
            "Записувати історію заряду",
        ),
        Text::ShowChart => (
            "Show battery chart",
            "Показать график заряда",
            "Показати графік заряду",
        ),
        Text::ChartFailed => (
            "The battery chart could not be made.",
            "Не удалось создать график заряда.",
            "Не вдалося створити графік заряду.",
        ),
        Text::ChartTitle => ("Battery history", "История заряда", "Історія заряду"),
        Text::ChartHint => (
            "Hold the pointer over the line to see a value. A gap in the line: nothing was measured.",
            "Наведите указатель на линию, чтобы увидеть значение. Разрыв линии: измерений не было.",
            "Наведіть вказівник на лінію, щоб побачити значення. Розрив лінії: вимірювань не було.",
        ),
        Text::ChartDay => ("Last 24 hours", "Последние 24 часа", "Останні 24 години"),
        Text::ChartWeek => ("Last 7 days", "Последние 7 дней", "Останні 7 днів"),
        Text::ChartMonth => ("Last 30 days", "Последние 30 дней", "Останні 30 днів"),
        Text::ChartLowest => ("Lowest: {percent}%", "Минимум: {percent}%", "Мінімум: {percent}%"),
        Text::ChartHighest => ("Highest: {percent}%", "Максимум: {percent}%", "Максимум: {percent}%"),
        Text::ChartEmpty => (
            "Nothing was measured in this time.",
            "За это время измерений нет.",
            "За цей час вимірювань немає.",
        ),
        _ => ("", "", ""),
    }
}

/// Texts about the files this program keeps, its name, and the
/// short menu words.
fn file_texts(text: Text) -> Translations {
    match text {
        Text::LanguageMenu => ("Language", "Язык", "Мова"),
        Text::Automatic => ("Automatic", "Автоматически", "Автоматично"),
        Text::Refresh => ("Refresh now", "Обновить сейчас", "Оновити зараз"),
        Text::Quit => ("Exit", "Выход", "Вихід"),
        Text::Experiment => ("experiment", "эксперимент", "експеримент"),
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
        Text::EditNames => (
            "Edit names, levels and intervals as a text file",
            "Имена, уровни и интервалы в текстовом файле",
            "Імена, рівні та інтервали в текстовому файлі",
        ),
        Text::NamesFailed => (
            "The file with device names could not be written.",
            "Не удалось записать файл с именами устройств.",
            "Не вдалося записати файл з іменами пристроїв.",
        ),
        Text::ProgramName => (
            "AJAZZ Battery Tray",
            "AJAZZ Battery Tray",
            "AJAZZ Battery Tray",
        ),
        _ => ("", "", ""),
    }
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

/// The texts of the dock screen choices, in the order of
/// `settings::SCREEN_MODES`.
pub const SCREEN_TEXTS: [Text; 4] = [
    Text::ScreenOff,
    Text::ScreenLow,
    Text::ScreenAlways,
    Text::ScreenPanel,
];

/// The texts of the icon colors, in the order of `IconColor::ALL`.
pub const COLOR_TEXTS: [Text; 6] = [
    Text::ColorGreen,
    Text::ColorBlue,
    Text::ColorPurple,
    Text::ColorTeal,
    Text::ColorPink,
    Text::ColorSlate,
];

/// Texts of the icon color list and of the local API.
fn color_texts(text: Text) -> Translations {
    match text {
        Text::LocalApi => (
            "Local API for other programs (this computer only)",
            "Локальный API для других программ (только этот компьютер)",
            "Локальний API для інших програм (лише цей комп'ютер)",
        ),
        Text::ApiStarted => (
            "The local API is on. Address and token:",
            "Локальный API включён. Адрес и токен:",
            "Локальний API увімкнено. Адреса і токен:",
        ),
        Text::ApiFailed => (
            "The local API could not be started. Port 18789 may be in use.",
            "Не удалось запустить локальный API. Возможно, порт 18789 занят.",
            "Не вдалося запустити локальний API. Можливо, порт 18789 зайнятий.",
        ),
        Text::ColorMenu => ("Icon color", "Цвет значка", "Колір значка"),
        Text::ColorGreen => ("Green", "Зелёный", "Зелений"),
        Text::ColorBlue => ("Blue", "Синий", "Синій"),
        Text::ColorPurple => ("Purple", "Фиолетовый", "Фіолетовий"),
        Text::ColorTeal => ("Teal", "Бирюзовый", "Бірюзовий"),
        Text::ColorPink => ("Pink", "Розовый", "Рожевий"),
        Text::ColorSlate => ("Slate", "Серо-синий", "Сіро-синій"),
        _ => ("", "", ""),
    }
}

/// Texts about the copy of the settings.
fn copy_texts(text: Text) -> Translations {
    match text {
        Text::SaveCopy => (
            "Save a copy of the settings",
            "Сохранить копию настроек",
            "Зберегти копію налаштувань",
        ),
        Text::RestoreCopy => (
            "Restore the settings from the copy",
            "Восстановить настройки из копии",
            "Відновити налаштування з копії",
        ),
        Text::CopySaved => (
            "A copy of the settings was saved:",
            "Копия настроек сохранена:",
            "Копію налаштувань збережено:",
        ),
        Text::CopyRestored => (
            "The settings were restored from the copy.",
            "Настройки восстановлены из копии.",
            "Налаштування відновлено з копії.",
        ),
        Text::CopyFailed => (
            "The copy of the settings could not be written.",
            "Не удалось записать копию настроек.",
            "Не вдалося записати копію налаштувань.",
        ),
        Text::NoCopy => (
            "There is no copy of the settings to restore.",
            "Копии настроек для восстановления нет.",
            "Копії налаштувань для відновлення немає.",
        ),
        Text::CopyPartial => (
            "Only a part of the settings was written and the earlier files could not be put back. Please check the settings.",
            "Записана только часть настроек, и прежние файлы вернуть не удалось. Проверьте настройки.",
            "Записано лише частину налаштувань, і попередні файли повернути не вдалося. Перевірте налаштування.",
        ),
        _ => ("", "", ""),
    }
}

/// Texts of the program window. Other texts give empty strings here.
fn window_texts(text: Text) -> Translations {
    match text {
        Text::OpenWindow => ("Open the window", "Открыть окно", "Відкрити вікно"),
        Text::WindowFailed => (
            "The program window could not be opened. All settings are in the icon menu now.",
            "Не удалось открыть окно программы. Все настройки теперь в меню значка.",
            "Не вдалося відкрити вікно програми. Усі налаштування тепер у меню значка.",
        ),
        Text::PageBattery => ("Battery", "Заряд", "Заряд"),
        Text::PageDock => ("Dock", "Док", "Док"),
        Text::PageAlerts => ("Notifications", "Уведомления", "Сповіщення"),
        Text::PageProgram => ("Program", "Программа", "Програма"),
        Text::IntervalTitle => (
            "How often to read",
            "Как часто опрашивать",
            "Як часто опитувати",
        ),
        Text::DevicesTitle => ("Devices", "Устройства", "Пристрої"),
        Text::GeneralTitle => ("General", "Общее", "Загальне"),
        Text::UpdatesTitle => ("New versions", "Новые версии", "Нові версії"),
        Text::FilesTitle => (
            "Settings copy and report",
            "Копия настроек и отчёт",
            "Копія налаштувань і звіт",
        ),
        Text::OtherTitle => ("Other programs", "Другие программы", "Інші програми"),
        _ => ("", "", ""),
    }
}

/// Texts of the window about one device each. Other texts give empty
/// strings here.
fn own_choice_texts(text: Text) -> Translations {
    match text {
        Text::EachDeviceTitle => ("Each device", "Каждое устройство", "Кожен пристрій"),
        Text::DeviceIcons => (
            "Separate icon for each device",
            "Отдельный значок для каждого устройства",
            "Окремий значок для кожного пристрою",
        ),
        Text::OnIcon => (
            "Show on the tray icon",
            "Показывать на значке",
            "Показувати на значку",
        ),
        Text::OwnLevels => (
            "Own notification levels",
            "Свои уровни уведомлений",
            "Власні рівні сповіщень",
        ),
        Text::UsualColor => ("as in the program", "как у программы", "як у програми"),
        Text::UsualInterval => (
            "Read as often as the others",
            "Опрашивать как остальные",
            "Опитувати як інші",
        ),
        Text::NameHint => (
            "type a name, then Enter",
            "введите имя и нажмите Enter",
            "введіть ім'я та натисніть Enter",
        ),
        Text::TakeOverFailed => (
            "Not everything from the regular app could be taken over. Trying again.",
            "Не всё из обычной версии удалось перенести. Попытка повторится.",
            "Не все зі звичайної версії вдалося перенести. Спроба повториться.",
        ),
        _ => ("", "", ""),
    }
}
