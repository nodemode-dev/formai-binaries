import re
import unicodedata

WORD = re.compile(r"[^\W\d_]+(?:'[^\W\d_]+)?", re.UNICODE)

COMMON = {
    "en": "the and is are was to of in that it you for on with this have not be at what i hello hi thanks please yes good morning evening night",
    "es": "el la de que y en los las es un una por con no para se lo del al como pero estoy está hola gracias sí adiós buenos buenas días tardes noches",
    "fr": "le la les de des et est un une que qui pas pour dans ce il je vous nous sur au avec bonjour merci oui salut bonsoir bonne nuit",
    "de": "der die das und ist nicht ein eine ich du sie es zu mit den dem auf für ist wir hallo danke ja bitte guten morgen tag abend nacht tschüss",
    "it": "il lo la gli le di che e è un una per non con sono del della ho mi ti si ciao grazie buongiorno buonasera buona notte arrivederci",
    "pt": "o a os as de que e é um uma não para com do da em no na eu você está olá obrigado obrigada sim bom boa dia noite tchau",
    "nl": "de het een en is van ik je niet dat op te met zijn voor wat we er",
    "sv": "och att det är en som på av för med jag inte till har de du vi",
    "da": "og at det er en som på af for med jeg ikke til har de du vi den",
    "no": "og at det er en som på av for med jeg ikke til har de du vi ikkje",
    "fi": "ja on ei se että hän minä sinä mutta kun tämä oli ovat myös olen",
    "pl": "i w nie na się jest to że z do jak co ale tak jestem mnie",
    "cs": "a je se na to že v s jsem ale jak co do tak není být",
    "sk": "a je sa na to že v s som ale ako čo do tak nie byť",
    "hu": "a az és hogy nem van egy is de meg ez én te már csak",
    "ro": "și în este de la nu că un o cu pe care sunt eu ce",
    "hr": "i je u se na da ne to su za što kao ali sam",
    "sr": "i je u se na da ne to su za šta kao ali sam",
    "tr": "ve bir bu da de için ne ile çok ben sen var değil mi",
    "id": "dan yang di ini itu tidak dengan untuk saya kamu ada ke dari",
    "ms": "dan yang di ini itu tidak dengan untuk saya awak ada ke dari",
    "tl": "ang ng sa na at mga ay hindi ko ako ka siya ito",
    "sw": "na ya wa ni kwa za la katika hii kama si mimi wewe",
    "vi": "và là của có không một tôi bạn này được cho những với",
    "ca": "el la de que i en els les és un una per amb no però",
    "ga": "agus an na is ar le go a ag ní tá mé tú sé sí",
    "cy": "a y yr ac i o yn mae ar ei ond fy dy chi",
}
WORDS = {lang: set(text.split()) for lang, text in COMMON.items()}
MARKS = {
    "es": "ñ¿¡", "pt": "ãõç", "fr": "çœàèùêâî", "de": "ßäöü", "pl": "łąęśźżń", "cs": "ěřůč", "sk": "ľĺŕô",
    "hu": "őű", "ro": "ăâîșț", "tr": "ğışçö", "sv": "åäö", "da": "æøå", "no": "æøå", "fi": "äö", "vi": "ơưđạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ",
    "ca": "ŀç", "hr": "đčćšž", "cy": "ŵŷ",
}
SCRIPTS = (
    ("ko", ("HANGUL",)),
    ("ja", ("HIRAGANA", "KATAKANA")),
    ("zh", ("CJK UNIFIED",)),
    ("el", ("GREEK",)),
    ("he", ("HEBREW",)),
    ("th", ("THAI",)),
    ("bn", ("BENGALI",)),
    ("hi", ("DEVANAGARI",)),
)
CYRILLIC = {"uk": "іїєґ", "bg": "ъщ", "sr": "ђјљњћџ", "ru": "ыэё"}
ARABIC = {"fa": "پچژگی", "ur": "ٹڈڑںےھ"}


def _script_counts(text: str) -> dict[str, int]:
    out: dict[str, int] = {}
    for ch in text:
        if not ch.isalpha():
            continue
        name = unicodedata.name(ch, "")
        word = name.split(" ")[0]
        key = "CJK UNIFIED" if name.startswith("CJK UNIFIED") else word
        out[key] = out.get(key, 0) + 1
    return out


def detect(text: str) -> dict:
    sample = text[:4000]
    counts = _script_counts(sample)
    total = sum(counts.values())
    if not total:
        return {"language": "", "confidence": 0.0, "candidates": []}
    for lang, names in SCRIPTS:
        hits = sum(counts.get(n, 0) for n in names)
        if lang == "zh" and (counts.get("HIRAGANA", 0) or counts.get("KATAKANA", 0)):
            continue
        if hits / total > 0.3:
            return {"language": lang, "confidence": round(min(1.0, hits / total + 0.2), 2), "candidates": [lang]}
    lower = sample.lower()
    if counts.get("CYRILLIC", 0) / total > 0.5:
        for lang, letters in CYRILLIC.items():
            if any(c in lower for c in letters):
                return {"language": lang, "confidence": 0.8, "candidates": [lang, "ru"]}
        return {"language": "ru", "confidence": 0.7, "candidates": ["ru", "bg", "uk"]}
    if counts.get("ARABIC", 0) / total > 0.5:
        for lang, letters in ARABIC.items():
            if any(c in lower for c in letters):
                return {"language": lang, "confidence": 0.75, "candidates": [lang, "ar"]}
        return {"language": "ar", "confidence": 0.75, "candidates": ["ar", "fa", "ur"]}
    words = WORD.findall(lower)
    if not words:
        return {"language": "", "confidence": 0.0, "candidates": []}
    scores: dict[str, float] = {}
    for lang, common in WORDS.items():
        score = sum(1 for w in words if w in common) / len(words)
        score += 0.15 * sum(1 for c in MARKS.get(lang, "") if c in lower)
        scores[lang] = score
    ranked = sorted(scores.items(), key=lambda kv: kv[1], reverse=True)
    best, top = ranked[0]
    second = ranked[1][1] if len(ranked) > 1 else 0.0
    if top <= 0:
        return {"language": "en", "confidence": 0.1, "candidates": ["en"]}
    confidence = max(0.1, min(0.99, top - second * 0.5 + (0.3 if len(words) > 6 else 0)))
    return {"language": best, "confidence": round(confidence, 2), "candidates": [k for k, v in ranked[:3] if v > 0]}
