LANGUAGES: dict[str, tuple[str, str]] = {
    "en": ("English", "English"),
    "es": ("Spanish", "Español"),
    "fr": ("French", "Français"),
    "de": ("German", "Deutsch"),
    "it": ("Italian", "Italiano"),
    "pt": ("Portuguese", "Português"),
    "ja": ("Japanese", "日本語"),
    "zh": ("Chinese", "中文"),
    "ko": ("Korean", "한국어"),
    "ru": ("Russian", "Русский"),
    "uk": ("Ukrainian", "Українська"),
    "pl": ("Polish", "Polski"),
    "nl": ("Dutch", "Nederlands"),
    "sv": ("Swedish", "Svenska"),
    "da": ("Danish", "Dansk"),
    "no": ("Norwegian", "Norsk"),
    "fi": ("Finnish", "Suomi"),
    "el": ("Greek", "Ελληνικά"),
    "tr": ("Turkish", "Türkçe"),
    "ar": ("Arabic", "العربية"),
    "he": ("Hebrew", "עברית"),
    "hi": ("Hindi", "हिन्दी"),
    "bn": ("Bengali", "বাংলা"),
    "ur": ("Urdu", "اردو"),
    "fa": ("Persian", "فارسی"),
    "vi": ("Vietnamese", "Tiếng Việt"),
    "th": ("Thai", "ไทย"),
    "id": ("Indonesian", "Bahasa Indonesia"),
    "ms": ("Malay", "Bahasa Melayu"),
    "tl": ("Tagalog", "Tagalog"),
    "sw": ("Swahili", "Kiswahili"),
    "cs": ("Czech", "Čeština"),
    "sk": ("Slovak", "Slovenčina"),
    "hu": ("Hungarian", "Magyar"),
    "ro": ("Romanian", "Română"),
    "bg": ("Bulgarian", "Български"),
    "hr": ("Croatian", "Hrvatski"),
    "sr": ("Serbian", "Српски"),
    "ca": ("Catalan", "Català"),
    "ga": ("Irish", "Gaeilge"),
    "cy": ("Welsh", "Cymraeg"),
}
ALIASES = {"nb": "no", "nn": "no", "iw": "he", "in": "id", "fil": "tl"}
UNSPACED = frozenset({"zh", "ja", "th"})


def code(value: str) -> str:
    base = (value or "").strip().lower().replace("_", "-").split("-", 1)[0]
    return ALIASES.get(base, base)


def name(lang: str) -> str:
    return LANGUAGES.get(lang, (lang, lang))[0]


def entries() -> list[dict]:
    return [{"code": c, "name": n, "native": e} for c, (n, e) in LANGUAGES.items()]
