#!/usr/bin/env python3
"""Generate a deterministic parity corpus in tests/parity/ (run once; the files are committed)."""
import pathlib
import random

OUT = pathlib.Path(__file__).parent / "tests" / "parity"
WORDS = {
    "en": "the quick brown fox jumps over the lazy dog borrow checker memory safety rewrite".split(),
    "es": "el rápido zorro marrón salta sobre perro perezoso año niño corazón canción acción".split(),
    "de": "straße größe über müde schön fußball Äpfel Öl übermäßig".split(),
    "fr": "café crème déjà vu garçon élève naïve cœur".split(),
    "el": "Καλημέρα κόσμε ΟΔΟΣ σοφία λόγος".split(),
    "ru": "Привет мир Ржавчина память безопасность".split(),
    "ja": "日本語 漢字 カタカナ ひらがな 錆".split(),
    "misc": "snake_case __init__ x86_64 v2 2026 ½ ² 3rd COVID-19 e-mail don't".split(),
}
SEPARATORS = [" ", " ", " ", ", ", ". ", "\n", "\r\n", "\t", " — ", "!? ", " 🦀 ", "...", " (", ") "]


def text(rng: random.Random, langs: list[str], n: int) -> str:
    pool = [w for lang in langs for w in WORDS[lang]]
    parts = []
    for _ in range(n):
        w = rng.choice(pool)
        if rng.random() < 0.2:
            w = w.upper()
        elif rng.random() < 0.2:
            w = w.capitalize()
        parts.append(w + rng.choice(SEPARATORS))
    return "".join(parts)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    rng = random.Random(42)
    cases = {
        "empty.txt": "",
        "whitespace.txt": "  \n\t \r\n ",
        "only-emoji.txt": "🦀🦀 🚀 ✨",
        "single-word.txt": "Ferris",
        "underscores.txt": "__ _a_ a_b ___",
        "tie-break.txt": "b a c b a c",
        # Where `\w` and Rust's `is_alphanumeric` part: combining marks and some symbols.
        "marks.txt": "a\u0610 a a\u07ad cafe\u0301 ЖА\u0612жа \u1072é हिन्दी भाषा ไม่ a\u0345b",
        "symbols.txt": "a\U0001f180 aa\U0001f180a Ⓐⓐ x\U0001f170y \U0001f180",
        "sigma-marks.txt": "ΟΔΟΣ\u0610 ΟΔΟΣ\U0001f180 Σ\u0345 aΣ\u0301a",
    }
    combos = [["en"], ["es"], ["de"], ["fr"], ["el"], ["ru"], ["ja"], ["misc"], ["en", "es"], ["en", "misc"],
              ["es", "fr", "de"], ["el", "ru", "ja"], list(WORDS)]
    for i in range(36):
        langs = combos[i % len(combos)]
        cases[f"gen-{i:02d}-{'-'.join(langs) if len(langs) < 4 else 'all'}.txt"] = text(rng, langs, rng.randint(5, 4000))
    for name, body in cases.items():
        (OUT / name).write_bytes(body.encode("utf-8"))
    print(f"wrote {len(cases)} files to {OUT}")


if __name__ == "__main__":
    main()
