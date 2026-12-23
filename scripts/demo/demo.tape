# The demo GIF. `scripts/demo/record.sh` runs this in a container (no network, pinned inputs).
Output "/out/demo.gif"

Set Shell bash
Set FontFamily "JetBrains Mono"
Set FontSize 24
Set Width 1000
Set Height 1100
Set Padding 28
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms
Set WindowBar Colorful
Set LoopOffset 0%

Hide
Type "export PS1='$ ' COLUMNS=66; clear" Enter
Show

# 1. Is it worth it? jq, a C project.
Type "cargo riir scan jq --top 3" Sleep 600ms Enter
Sleep 9s
Hide
Type "clear" Enter
Show

# 2. Is the port the same? A quick Rust port of a Python script.
Type "cd wordfreq" Enter
Type "# a Python script, ported to Rust by someone in a hurry:" Enter
Sleep 800ms
Type "cargo riir diff --new './target/release/wordfreq-naive {}' --show 2" Sleep 600ms Enter
Sleep 10s
Hide
Type "clear; cd .." Enter
Show

# 3. And when there is nothing to do.
Type "cargo riir scan RIIR" Sleep 600ms Enter
Sleep 5s
