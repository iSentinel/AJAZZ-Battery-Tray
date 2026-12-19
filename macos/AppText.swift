import Foundation

/// UI-only strings; HID diagnostics and persisted data keep stable English keys.
enum AppText {
    private static let translations: [String: [String: String]] = [
        "Checking 2.4 GHz receiver…": [
            "ru": "Проверка приёмника 2,4 ГГц…",
            "uk": "Перевірка приймача 2,4 ГГц…"],
        "Refresh now": ["ru": "Обновить сейчас", "uk": "Оновити зараз"],
        "Battery history chart...": [
            "ru": "График заряда...", "uk": "Графік заряду..."],
        "Open battery history folder...": [
            "ru": "Открыть папку истории...", "uk": "Відкрити теку історії..."],
        "Device diagnostics...": [
            "ru": "Диагностика устройства...", "uk": "Діагностика пристрою..."],
        "Check connected Bluetooth battery...": [
            "ru": "Проверить батарею Bluetooth...", "uk": "Перевірити батарею Bluetooth..."],
        "Copy diagnostic report": [
            "ru": "Копировать отчёт диагностики", "uk": "Копіювати звіт діагностики"],
        "Settings": ["ru": "Настройки", "uk": "Налаштування"],
        "Notifications": ["ru": "Уведомления", "uk": "Сповіщення"],
        "Low battery notifications": [
            "ru": "Уведомления о низком заряде", "uk": "Сповіщення про низький заряд"],
        "Battery notification thresholds": [
            "ru": "Пороги заряда", "uk": "Пороги заряду"],
        "Below %d%%": ["ru": "Ниже %d%%", "uk": "Нижче %d%%"],
        "Notify on receiver disconnect": [
            "ru": "Уведомлять об отключении приёмника",
            "uk": "Сповіщати про відключення приймача"],
        "Record battery history": [
            "ru": "Записывать историю заряда", "uk": "Записувати історію заряду"],
        "Refresh interval": [
            "ru": "Интервал обновления", "uk": "Інтервал оновлення"],
        "%d seconds": ["ru": "%d сек.", "uk": "%d с"],
        "Sync dock time now": [
            "ru": "Синхронизировать часы док-станции",
            "uk": "Синхронізувати годинник док-станції"],
        "Auto-sync dock clock (5 min)": [
            "ru": "Автосинхронизация часов (5 мин.)",
            "uk": "Автосинхронізація годинника (5 хв)"],
        "Dock clock: not yet synchronized": [
            "ru": "Часы док-станции: не синхронизированы",
            "uk": "Годинник док-станції: не синхронізовано"],
        "Dock clock: command sent at %@": [
            "ru": "Часы док-станции: команда отправлена в %@",
            "uk": "Годинник док-станції: команду надіслано о %@"],
        "Dock clock: unable to send at %@": [
            "ru": "Часы док-станции: ошибка отправки в %@",
            "uk": "Годинник док-станції: помилка надсилання о %@"],
        "Start at login": [
            "ru": "Запускать при входе в систему",
            "uk": "Запускати під час входу в систему"],
        "Start at login (approval needed)": [
            "ru": "Автозапуск (нужно разрешение)",
            "uk": "Автозапуск (потрібен дозвіл)"],
        "Open Login Items settings...": [
            "ru": "Открыть настройки автозапуска...",
            "uk": "Відкрити налаштування автозапуску..."],
        "Language": ["ru": "Язык", "uk": "Мова"],
        "Diagnostics": ["ru": "Диагностика", "uk": "Діагностика"],
        "Quit AJAZZ Battery Tray": [
            "ru": "Выйти из AJAZZ Battery Tray",
            "uk": "Вийти з AJAZZ Battery Tray"],
        "AJAZZ APEX receiver not found": [
            "ru": "Приёмник AJAZZ APEX не найден",
            "uk": "Приймач AJAZZ APEX не знайдено"],
        "Receiver found; battery status unavailable": [
            "ru": "Приёмник найден, заряд неизвестен",
            "uk": "Приймач знайдено, заряд невідомий"],
        "Unable to copy diagnostic report": [
            "ru": "Не удалось скопировать отчёт",
            "uk": "Не вдалося скопіювати звіт"],
        "The macOS clipboard is unavailable.": [
            "ru": "Буфер обмена macOS недоступен.",
            "uk": "Буфер обміну macOS недоступний."],
        "AJAZZ APEX — Device diagnostics": [
            "ru": "AJAZZ APEX — Диагностика устройства",
            "uk": "AJAZZ APEX — Діагностика пристрою"],
        "Unable to change Start at Login": [
            "ru": "Не удалось изменить автозапуск",
            "uk": "Не вдалося змінити автозапуск"],
        "Install the app in Applications, then try again.": [
            "ru": "Переместите программу в «Программы» и повторите.",
            "uk": "Перемістіть програму до «Програми» й повторіть."],
        "AJAZZ APEX: low battery": [
            "ru": "AJAZZ APEX: низкий заряд",
            "uk": "AJAZZ APEX: низький заряд"],
        "Mouse battery is at %d%%.": [
            "ru": "Заряд мыши — %d%%.", "uk": "Заряд миші — %d%%."],
        "AJAZZ APEX: receiver disconnected": [
            "ru": "AJAZZ APEX: приёмник отключён",
            "uk": "AJAZZ APEX: приймач відключено"],
        "The 2.4 GHz / 8K receiver is no longer detected.": [
            "ru": "Приёмник 2,4 ГГц / 8K больше не обнаружен.",
            "uk": "Приймач 2,4 ГГц / 8K більше не виявлено."],
        "AJAZZ APEX — Battery history": [
            "ru": "AJAZZ APEX — История заряда",
            "uk": "AJAZZ APEX — Історія заряду"],
        "Last 24 hours": ["ru": "Последние 24 часа", "uk": "Останні 24 години"],
        "Last 7 days": ["ru": "Последние 7 дней", "uk": "Останні 7 днів"],
        "Last 30 days": ["ru": "Последние 30 дней", "uk": "Останні 30 днів"],
        "Refresh": ["ru": "Обновить", "uk": "Оновити"],
        "Open CSV folder": [
            "ru": "Открыть папку CSV", "uk": "Відкрити теку CSV"],
        "No observations for the selected period": [
            "ru": "За выбранный период нет измерений",
            "uk": "За вибраний період немає вимірювань"],
        "no data": ["ru": "нет данных", "uk": "немає даних"],
        "Latest: %@  •  Minimum: %@": [
            "ru": "Последний: %@  •  Минимум: %@",
            "uk": "Останній: %@  •  Мінімум: %@"],
        "Receiver absent: %d  •  %d observations": [
            "ru": "Нет связи: %d  •  %d измерений",
            "uk": "Немає зв'язку: %d  •  %d вимірювань"],
        "AJAZZ APEX — Bluetooth battery check": [
            "ru": "AJAZZ APEX — Проверка Bluetooth",
            "uk": "AJAZZ APEX — Перевірка Bluetooth"],
        "Read selected battery": ["ru": "Прочитать заряд", "uk": "Зчитати заряд"],
        "Find connected AJAZZ mice": [
            "ru": "Найти подключённые мыши AJAZZ",
            "uk": "Знайти підключені миші AJAZZ"],
        "Choose Find to inspect connected mice.": [
            "ru": "Нажмите «Найти», чтобы проверить мышь.",
            "uk": "Натисніть «Знайти», щоб перевірити мишу."],
        "Manual check of already connected AJAZZ Bluetooth mice.": [
            "ru": "Проверка уже подключённых мышей AJAZZ по Bluetooth.",
            "uk": "Перевірка вже підключених мишей AJAZZ через Bluetooth."],
        "No scanning, pairing, background polling or settings writes.": [
            "ru": "Без сканирования, сопряжения и изменения настроек.",
            "uk": "Без сканування, спарювання та зміни налаштувань."],
        "Checking Bluetooth access...": [
            "ru": "Проверка доступа Bluetooth...", "uk": "Перевірка доступу Bluetooth..."],
        "Bluetooth is not available or permission is denied.": [
            "ru": "Bluetooth недоступен или нет разрешения.",
            "uk": "Bluetooth недоступний або немає дозволу."],
        "Enable Bluetooth and grant this app Bluetooth access.": [
            "ru": "Включите Bluetooth и разрешите приложению доступ.",
            "uk": "Увімкніть Bluetooth і дозвольте програмі доступ."],
        "No connected AJAZZ mouse exposing Battery Service (180F).": [
            "ru": "Нет подключённой мыши AJAZZ с сервисом 180F.",
            "uk": "Немає підключеної миші AJAZZ із сервісом 180F."],
        "Select a connected AJAZZ mouse to read Battery Level.": [
            "ru": "Выберите мышь, чтобы прочитать заряд.",
            "uk": "Виберіть мишу, щоб зчитати заряд."],
        "Reading Battery Level from selected mouse...": [
            "ru": "Чтение заряда выбранной мыши...",
            "uk": "Зчитування заряду вибраної миші..."],
        "Battery Service timed out or is unavailable.": [
            "ru": "Время ожидания истекло или сервис недоступен.",
            "uk": "Час очікування вичерпано або сервіс недоступний."],
        "Selected mouse could not be connected for a read.": [
            "ru": "Не удалось подключиться к выбранной мыши.",
            "uk": "Не вдалося підключитися до вибраної миші."],
        "Standard Battery Service is not readable.": [
            "ru": "Стандартный сервис батареи недоступен для чтения.",
            "uk": "Стандартний сервіс батареї недоступний для зчитування."],
        "Battery Level (2A19) is not exposed.": [
            "ru": "Характеристика заряда (2A19) недоступна.",
            "uk": "Характеристика заряду (2A19) недоступна."],
        "No valid Battery Level was returned.": [
            "ru": "Действительный заряд не получен.",
            "uk": "Дійсний заряд не отримано."],
        "Bluetooth battery: %d%% (experimental)": [
            "ru": "Заряд Bluetooth: %d%% (экспериментально)",
            "uk": "Заряд Bluetooth: %d%% (експериментально)"],
        "Check for updates...": [
            "ru": "Проверить обновления...", "uk": "Перевірити оновлення..."],
        "Automatically check for updates": [
            "ru": "Автоматически проверять обновления",
            "uk": "Автоматично перевіряти оновлення"],
        "You have the latest version.": [
            "ru": "У вас последняя версия.", "uk": "У вас остання версія."],
        "Update check failed; try again later.": [
            "ru": "Не удалось проверить обновления; попробуйте позже.",
            "uk": "Не вдалося перевірити оновлення; спробуйте пізніше."],
        "Version %@ is downloaded and verified.": [
            "ru": "Версия %@ скачана и проверена.",
            "uk": "Версію %@ завантажено й перевірено."],
        "Restart now to install it?": [
            "ru": "Перезапустить программу сейчас, чтобы установить её?",
            "uk": "Перезапустити програму зараз, щоб встановити її?"],
        "Restart now": ["ru": "Перезапустить", "uk": "Перезапустити"],
        "Later": ["ru": "Позже", "uk": "Пізніше"],
        "Move the app to the Applications folder to install updates automatically.": [
            "ru": "Переместите программу в папку «Программы», чтобы обновления ставились автоматически.",
            "uk": "Перемістіть програму до теки «Програми», щоб оновлення встановлювалися автоматично."],
        "The update could not be installed. Download it from the release page.": [
            "ru": "Не удалось установить обновление. Скачайте его со страницы релиза.",
            "uk": "Не вдалося встановити оновлення. Завантажте його зі сторінки релізу."]
    ]

    static func normalize(_ code: String?) -> String {
        if code == "ru" { return "ru" }
        if code == "uk" { return "uk" }
        return "en"
    }

    static var language: String {
        normalize(UserDefaults.standard.string(forKey: "UILanguage"))
    }

    static func choose(_ code: String) {
        UserDefaults.standard.set(normalize(code), forKey: "UILanguage")
    }

    static func text(_ english: String) -> String {
        translations[english]?[language] ?? english
    }

    static func format(_ english: String, _ values: CVarArg...) -> String {
        String(format: text(english), locale: Locale(identifier: language),
               arguments: values)
    }
}
