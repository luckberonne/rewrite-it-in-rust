#!/usr/bin/env python3
"""Write src/python_word.rs: the characters Python's `\\w` accepts. Needs Python 3.15 (Unicode 17)."""
import pathlib
import re
import sys
import unicodedata

OUT = pathlib.Path(__file__).parent / "src" / "python_word.rs"
PER_LINE = 4


def ranges() -> list[tuple[int, int]]:
    word = re.compile(r"\w")
    found: list[tuple[int, int]] = []
    for i in range(sys.maxunicode + 1):
        if word.match(chr(i)):
            if found and found[-1][1] == i - 1:
                found[-1] = (found[-1][0], i)
            else:
                found.append((i, i))
    return found


def main() -> None:
    if unicodedata.unidata_version != "17.0.0":
        sys.exit(f"needs Unicode 17.0.0 (Python 3.15), this Python has {unicodedata.unidata_version}")
    pairs = [f"('\\u{{{a:x}}}', '\\u{{{b:x}}}')," for a, b in ranges()]
    lines = ["    " + " ".join(pairs[i : i + PER_LINE]) for i in range(0, len(pairs), PER_LINE)]
    OUT.write_text(
        "//! Written by gen_word_table.py from Python 3.15's `re` (Unicode 17). Do not edit by hand.\n\n"
        "/// The ranges of characters `\\w` accepts, in order.\n"
        "#[rustfmt::skip]\n"
        f"pub const WORD: [(char, char); {len(pairs)}] = [\n" + "\n".join(lines) + "\n];\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
