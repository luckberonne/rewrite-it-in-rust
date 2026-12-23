# Contributing

Thanks for joining the Strike Force. 🦀 Small, focused PRs are easiest to review.

## Good first contributions

- **Crate mappings** — add or fix an `[[entry]]` in `data/crate-map.toml`:

  ```toml
  [[entry]]
  from = "python"            # python | npm | go | maven | nuget | ruby | php | c | concept
  names = ["requests", "httpx"]
  crates = ["reqwest", "ureq"]   # best default first; [] means "not needed in Rust"
  note = "reqwest for async/full-featured clients, ureq for simple blocking calls"
  ```

  Then regenerate the table the skill reads (CI fails if you forget):

  ```bash
  cargo run -- crates --all --format markdown > skills/rust-crate-equivalents/references/crate-map.md
  ```

  CI also rejects crates that [RustSec](https://rustsec.org) lists as unmaintained.

- **Behaviour traps** — something that silently changed when you ported real code. Add it to the
  language skill with a minimal example of the difference.
- **Language routes** — a better bridge or tool for a language in `other-languages-to-rust`.
- **Examples** — a small, real before/after port with a parity corpus under `examples/`.

## Writing skills

- Follow the [Agent Skills spec](https://agentskills.io): `name` equals the folder name, a
  `description` that says what the skill does **and when to use it**, body under 500 lines,
  supporting files one level deep (`references/`).
- Be precise: verify commands, flags and APIs against current docs. Prefer "scaffold with the tool's
  generator" over version-specific snippets that rot.
- Skills stay serious. The jokes live in the README and the CLI.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked   # includes tests/repo.rs: skills, commands, agents, manifests, generated table
claude plugin validate .    # optional, needs the claude CLI
(cd examples/wordfreq && cargo test --locked)   # the example's parity test (needs python3)
```

The CLI must keep `#![forbid(unsafe_code)]` and must not use the network.

## Releasing (maintainers)

1. In a pull request, put the new version wherever `git grep -nF` finds the old one (not in the
   history of `CHANGELOG.md`), run `cargo check` to update `Cargo.lock`, and give the `Unreleased`
   section of the changelog its number. **Build binaries** runs on that pull request: it builds the
   files of the release without releasing them. If the output of `scan` or `diff` changed, redo
   `assets/demo.gif` with `scripts/demo/record.sh` (needs docker; the script is the tape and its pins) and
   look at its frames.
2. Merge it and wait until CI and **Build binaries** pass on `main`.
3. Tag that commit: `git tag vX.Y.Z && git push origin vX.Y.Z`. **Release** builds the files again and
   creates the GitHub release with all of them, then **Publish to npm and the MCP Registry** starts.
   **Publish to crates.io** starts with the tag and waits up to an hour for the GitHub release, so
   nothing is published if a build or the signing fails. When they finish, download an archive and check
   it with the `gh attestation verify` command of docs/install.md.
4. If a job fails because of the network, re-run the failed jobs, those of **Publish to crates.io** too.
   If the code or a workflow needs a change, release the next version: crates.io and npm never accept the
   same number twice.
5. If only the signing keeps failing, the files that run built can go out without it. Say so in the
   release notes: `gh attestation verify` will find nothing for them.

   ```bash
   gh run download <id of the Release run> -n release-files -D dist
   gh release create vX.Y.Z dist/* --title vX.Y.Z --generate-notes --verify-tag --latest
   gh workflow run publish-npm.yml -f tag=vX.Y.Z   # it only follows a Release that passes
   ```

The workflows pin actions to commits, and Dependabot proposes the updates once a month. Merge them
like any other pull request, but not between steps 2 and 3.

## Commit messages

One short line in the imperative mood, e.g. `Add PHP Composer mappings for Laravel packages`.
