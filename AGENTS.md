# AGENTS.md

Instructions for AI coding agents working in Keynook. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file is the agent-facing summary.
The user's instructions in the conversation override this file.

## Project

A command-line tool that keeps API keys in the system's secret store (the
login Keychain on macOS, the Secret Service on Linux, Credential Manager on
Windows) and hands them to shells, apps and single commands.

Stack: Rust, edition 2024, a Cargo workspace of three crates: `keynook-core`,
`keynook-tui` (crossterm) and the `keynook` binary (clap). The toolchain is
pinned in `rust-toolchain.toml`. Releases ship for macOS 15 or later,
Linux and Windows (each x86_64 and Arm).

Profile: public, collaboration on, a CLI for macOS, Linux and Windows. Release
channels: install.sh and install.ps1 on each release, Homebrew, Scoop, Tyldra's
APT, DNF, APK and pacman repositories, and the plain archives.

## Skills

Before working in an area below, load its skill from `~/.agents/skills/`.
Everyday skills (Git, GitHub, CI and releases, writing, this file) come from
your own setup, not this table. Human contributors do not need them.

| Work | Skill |
| --- | --- |
| Any non-trivial code change: design, implementation, debugging | `engineering-judgment` |
| Rust code, tests, Cargo | `rust-development` |
| The full-screen manager (`crates/keynook-tui/`): layout, dialogs, colour, keys, mouse, on-screen wording | `design` plus `rust-development` |
| Reviewing a diff, branch or pull request | `code-review` plus `rust-development` |

## Commands

| Purpose | Command |
| --- | --- |
| Build | `cargo build` |
| Test | `cargo test --workspace` (one file: `cargo test -p keynook-tui --test screen`) |
| Test against this system's real secret store (throwaway prefix) | `KEYNOOK_STORE_TESTS=1 cargo test -p keynook-core --test store`; on Linux, prefix `scripts/with-test-keyring.sh` so it uses a throwaway keyring |
| Lint the other systems' code | `./scripts/check.sh platforms` |
| Fix formatting | `cargo fmt --all` |
| Everything CI runs | `./scripts/check.sh` (`--list` shows the stages; one stage: `./scripts/check.sh lint`) |
| What CI will run for your branch | `./scripts/ci-scope.sh areas origin/main` |
| Check that a version's changelog entries credit everyone who did real work: authors, reporters, co-authors, earlier pull requests | `./scripts/credits.sh <version>` |
| Build the release archive locally | `./scripts/package.sh "$(mktemp -d)"` |
| Build the Linux packages from a Linux archive, then install, update and uninstall each in its distributions' containers (needs nfpm and Docker; run on Linux) | `./scripts/linux-packages.sh <archive> <dir>`, again with another folder and `99.0.0`, then `./scripts/package-test.sh <package> <newer package>` |
| Test install.sh with a macOS or Linux archive, in a temporary home folder | `./scripts/e2e-install-script.sh <archive>` |
| Print the Homebrew formula or Scoop manifest, or write the install scripts, for a release | `./scripts/formula.sh`, `./scripts/scoop-manifest.sh`, `./scripts/install-scripts.sh` |
| Test a release archive end to end, every command against the real store under a throwaway prefix | `./scripts/e2e-test.sh <archive>`; on Linux inside `scripts/with-test-keyring.sh`. Its setup-and-uninstall part runs only with `CI=true KEYNOOK_E2E_REAL=1`: never set those on a real machine |
| Run the tool against scratch data | `KEYNOOK_CONFIG_DIR="$(mktemp -d)" KEYNOOK_SERVICE_PREFIX=keynook-dev cargo run -q -p keynook -- <command>` |

`./scripts/check.sh` skips a stage whose tool is missing locally and names it
in the summary. CI runs `--all`, where a skip fails. A path that no list in
`scripts/ci-scope.sh` names makes CI run everything; when you add one, put it
in a list and add a case to `scripts/ci-scope.test.sh`.

CI and releases build with the Rust in `rust-toolchain.toml` and the Xcode
(for `lipo` and `codesign`) named in `.github/actions/select-xcode/action.yml`.
Change either only there.

Run `./scripts/check.sh` once before saying the work is done.

## Never run

- `keynook` commands against the user's real keys (no `KEYNOOK_CONFIG_DIR` and
  `KEYNOOK_SERVICE_PREFIX` set), `keynook setup`, `keynook uninstall`,
  `keynook agent install` or `uninstall`, `keynook import`, `keynook update`
  on an installed copy, or `./scripts/install.sh` into `~/.local/bin`, unless
  the user asks: they change the user's `~/.zshrc`, login item, keys or
  program. A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview and safe. To try an
  update, copy a build into a temporary folder with a temporary
  `KEYNOOK_CONFIG_DIR` and update that copy.
- Anything that prints a key's value to the conversation: `get --reveal`,
  `env --reveal`, `security find-generic-password -w`, `launchctl getenv` on a
  real key, or `launchctl print` on a service, whose output includes the
  session environment.
- A push straight to `main`: it is protected and rejects it. Commits, pushes
  of work branches, pull requests, merges and issues follow the user's git
  policy; where there is none, ask first. Add no AI attribution or notes.
- Without an explicit request for that action: tags, releases and publishing
  (running the Release workflow by hand included), force pushes, history
  rewrites, deletions, and GitHub settings, rulesets, labels, environments and
  secrets (`gh repo edit`, `gh label`, `gh secret`, `gh api -X`).
- `scripts/e2e-installers.ps1` outside a CI runner.
- Edits to the files CONTRIBUTING lists under "Files only maintainers change",
  unless you work as the maintainer: the `protected-files` check fails them.

## Where things live

| Path | Contents |
| --- | --- |
| `crates/keynook-core/` | The rules: `Vault` (one owner for add, set, scope, rename, remove, import, publish), registry, doctor, the `.env` reader, `key_file` (.env, .json and .csv), `shell` (integration scripts and the marked block), `preferences`, `remote_config`. `src/platform/` holds each system's secret store, session environment and login item; `memory.rs` the in-memory store and session tests use |
| `crates/keynook-tui/` | The full-screen manager plain `keynook` opens: screen state (`screen.rs`), drawing (`drawing.rs`), boxes and dialogs (`panel.rs`), text fields, raw terminal mode; tests in `tests/screen.rs` |
| `crates/keynook/` | The command-line interface: argument parsing, terminal input and output. `lifecycle.rs` holds setup, export and uninstall; `ui.rs` wires the full-screen manager |
| `scripts/` | `check.sh`, `ci-scope.sh`, `lint-platforms.sh`, `with-test-keyring.sh`, `install.sh`, and the release scripts: `package.sh` (this system's release archive), `e2e-test.sh` (uses an archive end to end), `formula.sh` and `check-formula.sh` (Homebrew formula), `version.sh`, `release-notes.sh`, `credits.sh` (checks a version's changelog credits), `remote-config.swift` (signs `feed/app.json`: `swift scripts/remote-config.swift sign feed/app.json`, key in the maintainer's login Keychain), `sign-release.sh` (signs a published release for updates) |
| `feed/` | `app.json` and its signature: messages, flags, values and the release copies may install, read without a release. See `feed/README.md` |
| `.github/` | Workflows, issue forms and the pull request template |

## Conventions

- Rules belong in `Vault` and the other `keynook-core` types; commands only
  parse, call and print. Code for one system goes in `platform/macos.rs`,
  `linux.rs` or `windows.rs` behind the traits in `vault.rs` and
  `platform/mod.rs`; keep the three behaving alike.
- A key's value is a `SecretValue`, which prints as `<secret>`. Read
  `exposed` only where the value must leave the process; never put it in an
  error, a log or test output.
- Values reach `/usr/bin/security` on stdin, never in its arguments.
- The full-screen manager draws values only while tab has them shown, and
  always opens with them hidden; `tests/screen.rs` checks both. A header line
  names the profile; the keys panel (search at its top, a sentence about the
  selected key at its bottom) sits under it, with the hints on the last line. Settings
  replace the panels; anything that asks for input or confirmation opens as a
  centred `Panel` dialog (`Style::RAISED`, with a shadow) over the dimmed screen
  and closes with escape. Never let colour alone carry state: the
  selection (`Style::SELECTED`) is a bar with an accent marker, drawn in reverse
  video when the terminal doesn't report its colours, and every status pairs
  a symbol with words. Take quiet tones from the `Style` roles (`QUIET`,
  `LINE`, `FAINT`), which `Palette` mixes from the terminal's colours;
  never hard-code a colour.
- A key is in a profile only when `ProfileBook` (`profile_book.rs`, saved as
  `profiles.json`) says so. Never infer membership from a `_DEV`-style ending:
  the person puts keys in with `add --profile`, `profiles put` or the Profiles
  page, and `ProfileBook::starting` reads endings once, for existing users.
- A key goes only where its scope (`KeyScope`) allows. A command that passes
  keys on without `--only` uses `Vault::shell_names`; only `everywhere` keys
  reach the login session.
- Anything Keynook adds outside `~/.config/keynook` (a file, a line in a
  startup file, a login item, a Keychain item) is removed by
  `lifecycle::uninstall` and listed under "Everything Keynook adds" in `docs/how-it-works.md`.
  Add all three together.
- A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: it changes only
  its own keys and folder. Guard any change to the startup file, login item or
  program with `lifecycle::require_real`.
- Every `unsafe` expression has a `// SAFETY:` comment saying why it is safe.
- Conventional commits: `type(scope?): description`. Pull requests are squash
  merged with the PR title as the commit subject.
- Changes reach `main` only by pull request. Merging and cleanup follow the
  git policy; never block on CI. A squash merge passes
  `--subject "<title> (#<number>)"` and `--body`.
- A pull request from outside names the issue it resolves (`Closes #<n>`);
  `linked-issue` fails without one. The maintainers in `.github/MAINTAINERS`,
  Dependabot, its working pull request for a major update and Markdown-only
  changes need none, so open no issue just to satisfy it. When working for an
  outsider, open the issue first.
- Keep changes focused; do not reformat or refactor unrelated code.
- Pin GitHub Actions to full commit SHAs with the tag in a trailing comment.
- Add a `CHANGELOG.md` entry under `Unreleased` for user-visible changes: what a
  user now sees, not how the code changed, ending with the pull request link.

## Proving a change

A change is done when:

1. `./scripts/check.sh` passes locally.
2. New behavior has a test that fails without the change.
3. The pull request says what changed, why, and what was tested and not tested
   beyond CI.
