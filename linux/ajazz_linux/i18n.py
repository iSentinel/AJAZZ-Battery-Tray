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
        "battery low": "{label}: battery low ({percent}%)",
        "connection lost": "{label}: connection lost",
        "fully charged": "{label}: fully charged (100%)",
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
        "battery low": "{label}: низкий заряд ({percent}%)",
        "connection lost": "{label}: связь потеряна",
        "fully charged": "{label}: полностью заряжена (100%)",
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
        "battery low": "{label}: низький заряд ({percent}%)",
        "connection lost": "{label}: зв'язок втрачено",
        "fully charged": "{label}: повністю заряджена (100%)",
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
