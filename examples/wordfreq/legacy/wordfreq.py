#!/usr/bin/env python3
"""The legacy program: print the 10 most frequent words of a UTF-8 text file."""
import re
import sys
from collections import Counter


def main() -> None:
    with open(sys.argv[1], encoding="utf-8") as f:
        words = re.findall(r"\w+", f.read().lower())
    counts = Counter(words)
    for word, count in sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:10]:
        print(f"{count:>7} {word}")
    print(f"total: {len(words)} words, {len(counts)} unique")


if __name__ == "__main__":
    main()
