# Keep the contract from getting weaker in a pull request

A green `diff` means little if the same pull request widened a `replace`, raised a tolerance or deleted the failing input.
`cargo riir guard` compares `riir.toml` and `riir-known.toml` with the version the branch started from:

```bash
cargo riir guard --base origin/main        # a git ref: the base is where this branch left it
cargo riir guard --base-file old.toml      # or a copy of the contract (its riir-known.toml is read from beside it)
```

Each loosening is one line, and the exit status is 1: wider, new or changed `replace`; higher or new `float_tolerance` or
`timeout`/`timeout_factor`, fewer `runs`; new `accept`, `[diff.files] ignore`, `ignore` or `unordered` entries; a `compare`
entry that stops comparing byte for byte; `stderr` or `compare_stderr` lowered; `ignore_crlf`, `ignore_trailing_whitespace`
or `ignore_permissions` turned on; `clean_env` turned off; a removed `[[diff.case]]`, input, compared file or `old_sources`, an option removed from `[diff.fuzz] args`, a removed `[diff.fuzz] generator`;
fewer files in an input folder, or files that are still there with other content ("changed, review it"); the same for the files the cases use: a `fixture`,
a case's `stdin` and `input`, and what the words of `args`, `before` and `steps` name among the files of the base (with `cwd = "fresh"`, after `{root}/`);
a file added to a `fixture` that the base's `.gitignore` does not ignore. A word that names a folder leaves out the `.rs` files under
its `src`, `tests`, `benches` and `examples`; a longer list of known failures (or one that now fails another way, or is `[intermittent]`);
a changed `old` command or `old_recorded` (the path, or what the file says). More checks, higher strictness and a shorter list
pass. A change it cannot judge (`new`, `[diff.env]`, a case's `args`, replace order) prints "changed, review it" and fails too.
Every key of the contract is classified in the code, so a new key does not compile until the guard knows what it means.

Exit status 2 is "could not compare", never a pass: no such ref, a shallow clone, a base without a contract, a file that
does not parse (including a key this version does not know). With `--base-file` the files in the inputs are not counted; use a
ref for that. Read the one-line reasons: when a loosening is right, say so in the pull request, and merge it deliberately.

For GitHub Actions, check out the whole history, or the base is not there:

```yaml
on: pull_request
jobs:
  guard:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: luckberonne/rewrite-it-in-rust@v0.10.0   # puts cargo-riir on the PATH
      - run: |
          base="origin/${{ github.base_ref }}"
          if git cat-file -e "$base:riir.toml" 2>/dev/null; then
            cargo riir guard --base "$base"
          else
            echo "$base has no riir.toml: this pull request adds the contract, so a person reviews it"
          fi
```

The pull request that adds `riir.toml` has no base to compare with, so `guard` exits 2 for it. The `if` skips the
guard only when the base lacks the file; once the contract is on the base branch, every later pull request is checked, and
one that deletes or breaks the file fails instead of passing. Do not turn the job off: have a person read that first contract.
