# Differential fuzzing

`cargo riir diff --fuzz 200` also runs 200 inputs made by mutating the corpus (bit flips, unicode
and invalid UTF-8, dropped/duplicated/swapped lines, CRLF, edge numbers, splices, repeats, the empty
input). They run once each and don't count toward the speed. A port fitted to the corpus, down to
one that replays memorized outputs, fails here. For each kind of failure (same exit codes, same error,
outputs that start to differ in the same way) an example is shrunk to the few bytes that matter and
saved in `.riir/findings/`: fix the port, then move it into the corpus and run again, since one bug can
hide another. A smaller input counts only if it fails the same way, and a program that changes its
answer is reported, not shrunk. Shrinking runs both commands more times, up to 500 per input and a
minute in all; the report says when a limit stopped it. `--no-shrink` saves every failing input as
it was generated instead. Accepted cases are not mutated, since most of
their mutants would repeat the accepted difference. The report prints the seed; `--seed N` replays
the same inputs. A pass covers the inputs that ran, not every input, so keep the corpus and the
mutants check too. It mutates corpus files and the `stdin` files of cases, not their `args`.
To reach the option parser list the options in `riir.toml`, `[diff.fuzz] args = [["-l"], ["--max", "{number}"]]`:
each generated input gets some of them in the order given, about one in ten with something wrong on purpose
(unknown option, missing value, odd value, repeated option). `{number}` and `{word}` take edge values, `{input_word}` takes a word of
the case's own input (changed in case, cut or with a character altered now and then; `{word}` when the input has none, counted
in the report) so an option that filters or searches finds something, every other word is literal. Every pair of listed
options runs together at least once when `--fuzz N` allows it, and the report says how many pairs did.
Values never go through the shell (also on Windows), so they arrive as written.
Failures are shrunk to the fewest options that still fail the same way, and saved with a
`.case.toml` next to the input: a `[[diff.case]]` that replays it, also for cases of your own that have
`args`. Options that write files or change state run on every generated case: list only what is safe to repeat
hundreds of times. A port that only differs in what an option does is invisible to `--fuzz` without this key.
Values can't be empty or have `"`, a line break or a final backslash, and `{word}` never makes a `%`.
`[diff.fuzz] generator = "python3 gen.py"` adds inputs from a program that prints one input for the seed in
`RIIR_SEED`: `--fuzz N` is then N in all, half from it and half mutated. A generator that repeats an input is
asked for more seeds, and the report says when it has fewer than asked. One that fails, hangs, prints nothing or has
almost nothing to give stops the run with the seed, since less would be covered than the report says.
When the program accepts a language (regular expressions, a query or template syntax, a markup), write a generator
from its grammar: nest its constructs at random, seeded by `RIIR_SEED`, and break some on purpose. Mutating the
corpus seldom builds a new, valid sentence, and `args` only combines the values somebody listed.
To find the options nobody runs, put `help = "--help"` in `[diff]` and run `cargo riir options`: see
[references/options.md](references/options.md).
