"""Texts shown to the user in English, Russian and Ukrainian.

The language is taken from the desktop settings (the ``LANGUAGE``,
``LC_ALL``, ``LC_MESSAGES`` or ``LANG`` environment variables, in this
order). Unknown languages fall back to English.

To add a language, copy the ``"en"`` block of ``TEXTS``, translate the
values (keep the ``{names}`` in braces) and add it under the language
code, e.g. ``"de"``.
"""

import os

TEXTS = {
    "en": {
        "asleep": "asleep, last {percent}%",
        "unknown": "unknown",
        "not connected": "not connected",
        "no device": "No device found",
        "updated": "Updated {time}",
        "refresh": "Refresh now",
        "sync clock": "Sync dock clock now",
        "quit": "Quit",
        "check updates": "Check for updates",
        "auto updates": "Automatically check for updates",
        "latest version": "You have the latest version",
        "update failed": "Update check failed; try again later",
        "update ready": "Version {tag} is downloaded and verified.\n"
                        "Restart now to install it?",
        "update available": "Version {tag} is available on the release page",
        "update install failed": "The update could not be installed. "
                                 "Download it from the release page.",
        "battery low": "{label}: battery low ({percent}%)",
        "connection lost": "{label}: connection lost",
        "fully charged": "{label}: fully charged (100%)",
        "open app": "Open application",
        "tab battery": "Battery",
        "tab dock": "Dock screen",
        "tab mouse": "Mouse",
        "time left": "about {hours} h left",
        "chart title": "Charge over the last 7 days",
        "no history": "No history yet",
        "setting dock charge": "Show low charge on the dock screen",
        "setting icon": "Tray icon",
        "icon number": "Number",
        "icon battery": "Battery",
        "dock text": "Text",
        "dock color": "Color...",
        "dock seconds": "Show for, seconds (0 = keep)",
        "dock show text": "Show text",
        "dock picture": "Show picture...",
        "dock stats": "Show computer load",
        "dock stats repeat": "Update every minute",
        "dock pomodoro": "Pomodoro timer, minutes",
        "start": "Start",
        "stop": "Stop",
        "dock clock": "Back to date and time",
        "dock hint": (
            "Letters A-Z, digits and . : - + / % ! °. The dock shows a "
            "picture only while the mouse is active over 2.4 GHz."
        ),
        "sent": "Sent",
        "send failed": "Dock not found or did not answer",
        "working": "Working...",
        "mouse read": "Read mouse information",
        "mouse note": (
            "Reading changes nothing; the buttons below write to the"
            " mouse."
        ),
        "mouse rate": "Polling rate, Hz",
        "mouse dpi": "DPI stages (comma separated)",
        "mouse stage": "Stage in use",
        "mouse apply rate": "Apply polling rate",
        "mouse apply dpi": "Apply DPI",
        "mouse reset": "Factory reset...",
        "mouse confirm": "Write this setting to the mouse?",
        "mouse reset confirm": "Restore all factory settings of the mouse?",
        "mouse done": "Done: the mouse kept the new value",
        "mouse failed": "Not confirmed: mouse asleep, away or did not keep it",
    },
    "ru": {
        "asleep": "спит, последний заряд {percent}%",
        "unknown": "нет данных",
        "not connected": "не подключена",
        "no device": "Устройства не найдены",
        "updated": "Обновлено в {time}",
        "refresh": "Обновить",
        "sync clock": "Синхронизировать часы дока",
        "quit": "Выход",
        "check updates": "Проверить обновления",
        "auto updates": "Автоматически проверять обновления",
        "latest version": "У вас последняя версия",
        "update failed": "Не удалось проверить обновления; попробуйте позже",
        "update ready": "Версия {tag} скачана и проверена.\n"
                        "Перезапустить сейчас, чтобы установить её?",
        "update available": "Версия {tag} доступна на странице релиза",
        "update install failed": "Не удалось установить обновление. "
                                 "Скачайте его со страницы релиза.",
        "battery low": "{label}: низкий заряд ({percent}%)",
        "connection lost": "{label}: связь потеряна",
        "fully charged": "{label}: полностью заряжена (100%)",
        "open app": "Открыть приложение",
        "tab battery": "Батарея",
        "tab dock": "Экран дока",
        "tab mouse": "Мышь",
        "time left": "осталось около {hours} ч",
        "chart title": "Заряд за последние 7 дней",
        "no history": "Истории пока нет",
        "setting dock charge": "Показывать низкий заряд на экране дока",
        "setting icon": "Значок в трее",
        "icon number": "Число",
        "icon battery": "Батарейка",
        "dock text": "Текст",
        "dock color": "Цвет...",
        "dock seconds": "Показывать, секунд (0 = оставить)",
        "dock show text": "Показать текст",
        "dock picture": "Показать картинку...",
        "dock stats": "Показать нагрузку компьютера",
        "dock stats repeat": "Обновлять каждую минуту",
        "dock pomodoro": "Таймер помодоро, минут",
        "start": "Старт",
        "stop": "Стоп",
        "dock clock": "Вернуть дату и время",
        "dock hint": (
            "Латинские буквы, цифры и . : - + / % ! °. Картинку док "
            "показывает, только пока мышь активна по 2.4 ГГц."
        ),
        "sent": "Отправлено",
        "send failed": "Док не найден или не ответил",
        "working": "Выполняется...",
        "mouse read": "Прочитать данные мыши",
        "mouse note": (
            "Чтение ничего не меняет; кнопки ниже записывают в мышь."
        ),
        "mouse rate": "Частота опроса, Гц",
        "mouse dpi": "Ступени DPI (через запятую)",
        "mouse stage": "Текущая ступень",
        "mouse apply rate": "Применить частоту",
        "mouse apply dpi": "Применить DPI",
        "mouse reset": "Сброс к заводским...",
        "mouse confirm": "Записать эту настройку в мышь?",
        "mouse reset confirm": "Вернуть все заводские настройки мыши?",
        "mouse done": "Готово: мышь сохранила новое значение",
        "mouse failed": "Не подтверждено: мышь спит, далеко или не сохранила",
    },
    "uk": {
        "asleep": "спить, останній заряд {percent}%",
        "unknown": "немає даних",
        "not connected": "не підключена",
        "no device": "Пристрої не знайдено",
        "updated": "Оновлено о {time}",
        "refresh": "Оновити",
        "sync clock": "Синхронізувати годинник дока",
        "quit": "Вихід",
        "check updates": "Перевірити оновлення",
        "auto updates": "Автоматично перевіряти оновлення",
        "latest version": "У вас остання версія",
        "update failed": "Не вдалося перевірити оновлення; спробуйте пізніше",
        "update ready": "Версію {tag} завантажено й перевірено.\n"
                        "Перезапустити зараз, щоб встановити її?",
        "update available": "Версія {tag} доступна на сторінці релізу",
        "update install failed": "Не вдалося встановити оновлення. "
                                 "Завантажте його зі сторінки релізу.",
        "battery low": "{label}: низький заряд ({percent}%)",
        "connection lost": "{label}: зв'язок втрачено",
        "fully charged": "{label}: повністю заряджена (100%)",
        "open app": "Відкрити застосунок",
        "tab battery": "Батарея",
        "tab dock": "Екран дока",
        "tab mouse": "Миша",
        "time left": "залишилось близько {hours} год",
        "chart title": "Заряд за останні 7 днів",
        "no history": "Історії поки немає",
        "setting dock charge": "Показувати низький заряд на екрані дока",
        "setting icon": "Значок у треї",
        "icon number": "Число",
        "icon battery": "Батарейка",
        "dock text": "Текст",
        "dock color": "Колір...",
        "dock seconds": "Показувати, секунд (0 = залишити)",
        "dock show text": "Показати текст",
        "dock picture": "Показати картинку...",
        "dock stats": "Показати навантаження комп'ютера",
        "dock stats repeat": "Оновлювати щохвилини",
        "dock pomodoro": "Таймер помодоро, хвилин",
        "start": "Старт",
        "stop": "Стоп",
        "dock clock": "Повернути дату й час",
        "dock hint": (
            "Латинські літери, цифри та . : - + / % ! °. Картинку док "
            "показує, лише поки миша активна по 2.4 ГГц."
        ),
        "sent": "Надіслано",
        "send failed": "Док не знайдено або він не відповів",
        "working": "Виконується...",
        "mouse read": "Прочитати дані миші",
        "mouse note": (
            "Читання нічого не змінює; кнопки нижче записують у "
            "мишу."
        ),
        "mouse rate": "Частота опитування, Гц",
        "mouse dpi": "Ступені DPI (через кому)",
        "mouse stage": "Поточна ступінь",
        "mouse apply rate": "Застосувати частоту",
        "mouse apply dpi": "Застосувати DPI",
        "mouse reset": "Скидання до заводських...",
        "mouse confirm": "Записати це налаштування в мишу?",
        "mouse reset confirm": "Повернути всі заводські налаштування миші?",
        "mouse done": "Готово: миша зберегла нове значення",
        "mouse failed": "Не підтверджено: миша спить, далеко або не зберегла",
    },
}


def detect_language(environ: dict | None = None) -> str:
    """Return a language code from ``TEXTS`` based on the environment."""
    environ = os.environ if environ is None else environ
    for name in ("LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"):
        # Values look like "ru_RU.UTF-8" or "uk:en"; keep the first code.
        code = environ.get(name, "").split(":")[0][:2].lower()
        if code:
            return code if code in TEXTS else "en"
    return "en"


_language = detect_language()


def set_language(code: str) -> None:
    """Switch the language (unknown codes mean English)."""
    global _language
    _language = code if code in TEXTS else "en"


def tr(key: str, **values: object) -> str:
    """Return the text for ``key`` in the current language.

    A key without a translation returns the key itself, so a free-form
    message (for example a device error) is shown as it is.
    """
    text = TEXTS[_language].get(key, TEXTS["en"].get(key, key))
    return text.format(**values)
