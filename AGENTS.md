# AGENTS.md

Instructions for AI coding agents working in Keynook. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file is the agent-facing summary.
The user's instructions in the conversation override this file.

## Project

A command-line tool that keeps API keys in the system's secret store (the
login Keychain on macOS, the Secret Service on Linux, Credential Manager on
Windows) and hands them to one command at a time,
for their projects and their coding agents.

Stack: Rust, edition 2024, a Cargo workspace of three crates: `keynook-core`,
`keynook-tui` (crossterm) and the `keynook` binary (clap). The toolchain is
pinned in `rust-toolchain.toml`. Releases ship for macOS 15 or later,
Linux and Windows (each x86_64 and Arm).

Profile: public, collaboration on, a CLI for macOS, Linux and Windows. Release
channels: install.sh and install.ps1 on each release, Homebrew, Scoop, Tyldra's
APT, DNF, APK and pacman repositories, and the plain archives.

## Skills

Before working in an area below, load the matching skill if your setup has it.
Everyday skills (Git, GitHub, CI and releases, writing, this file) come from
your own setup, not this table. Human contributors do not need them.

| Work | Skill |
| --- | --- |
| Any non-trivial code change: design, implementation, debugging | `engineering-judgment` |
| Rust code, tests, Cargo | `rust-development` |
| The full-screen view (`crates/keynook-tui/`): layout, colour, keys, on-screen wording | `design` plus `rust-development` |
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
| Test a release archive end to end, every command against the real store under a throwaway prefix | `./scripts/e2e-test.sh <archive>`; on Linux inside `scripts/with-test-keyring.sh`. Its real-home part (0.x clean-up and uninstall) runs only with `CI=true KEYNOOK_E2E_REAL=1`: never set those on a real machine |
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
  `KEYNOOK_SERVICE_PREFIX` set), `keynook setup` with the real `HOME`,
  `keynook uninstall`, `keynook update` on an installed copy, or
  `./scripts/install.sh` into `~/.local/bin`, unless the user asks: they
  change the user's keys, agent skills or program, and the first real command
  of a new version removes a 0.x setup. A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview and safe. To try an
  update, copy a build into a temporary folder with a temporary
  `KEYNOOK_CONFIG_DIR` and update that copy.
- Anything that prints a key's value to the conversation: `get`, `run --no-mask`
  on a real key, `security find-generic-password -w`, `launchctl getenv` on a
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
| `crates/keynook-core/` | The rules: `Keynook` (`keynook.rs`, one owner for keys, plans and the values a project gets), `project` (finding a project and its `ProjectBook` entry), `needs` (names from a project's files), `settings`, `export` (keys and profiles written out as .env files), `mask`, `scan`, `skills` (the agent skill, `skill/`: `SKILL.md` and its `references/`), `legacy` (`RETIRED`: what older versions made) and `upgrade`, `remote_config`, `env_files` (profiles as .env files: their names, the server's list and its service). `src/platform/` holds each system's secret store; `store.rs` the trait and the in-memory store tests use |
| `crates/keynook-tui/` | The full-screen view plain `keynook` opens: state and keys (`screen.rs`), lines to draw (`view.rs`), the terminal (`terminal.rs`); tests in `tests/screen.rs` |
| `crates/keynook/` | The command-line interface: argument parsing, terminal input and output. `run.rs` runs commands with keys, `projects.rs` the project commands, `lifecycle.rs` setup, doctor, update, the clean-up after older versions and uninstall; `envfile.rs` the `.env` pipes and `serve.rs` the server that keeps them; `ui.rs` wires the full-screen view |
| `scripts/` | `check.sh`, `ci-scope.sh`, `lint-platforms.sh`, `with-test-keyring.sh`, `install.sh`, and the release scripts: `package.sh` (this system's release archive), `e2e-test.sh` (uses an archive end to end), `formula.sh` and `check-formula.sh` (Homebrew formula), `version.sh`, `release-notes.sh`, `credits.sh` (checks a version's changelog credits), `remote-config.swift` (signs `app.json` after an edit: `swift scripts/remote-config.swift sign <feed checkout>/app.json`, key in the maintainer's login Keychain), `sign-release.sh` (signs a published release for updates; the release workflow's `feed` job runs it once the maintainer approves the run's `feed` environment, and a request to release a version covers that approval; the first release after 1.0.0 is also signed once into `feed/app.json` on `main`, see `feed/README.md`) |
| `feed/` | `app.json` and its signature for versions up to 1.0.0; newer ones read the `feed` branch, where messages, flags, values and the release copies may install live. Pushing there publishes, so only when the user asks. See `feed/README.md` |
| `.github/` | Workflows, issue forms and the pull request template |

## Conventions

- Rules belong in `Keynook` and the other `keynook-core` types; commands only
  parse, call and print. Code for one system goes in `platform/macos.rs`,
  `linux.rs` or `windows.rs` behind `SecretStore`; keep the three behaving
  alike.
- A key's value is a `SecretValue`, which prints as `<secret>`. Read
  `exposed` only where the value must leave the process; never put it in an
  error, a log or test output.
- Values reach `/usr/bin/security` on stdin, never in its arguments.
- Nothing is written into a project except the pipes `env-file` serves: while it
  runs, or with `keynook env-file on` until it's turned off, and files
  `keynook export` writes where the person points it. What a person changes for
  a project lives in its `ProjectBook` entry.
- Nothing asks with Touch ID, Windows Hello or a password. Values never reach a
  program's output without a person: `get`, `copy`, `run --no-mask` and the
  full-screen view need a terminal on standard input and output, and commands
  that work headless (`export` included) print names, never values.
- The full-screen view draws values only while tab shows them (every value at
  once, with the header saying so), and always opens with them hidden; `tests/screen.rs` checks both.
  It is one quiet list: a header line, the keys the project needs, all keys,
  and the hints on the last line. Never let colour alone carry state: pair
  every status with a symbol (● ○) or words, and take colours from the
  terminal's own palette through `Tone`.
- Anything Keynook adds outside `~/.config/keynook` is removed by
  `lifecycle::uninstall` and listed under "Everything Keynook adds" in
  `docs/how-it-works.md`. Add all three together. When a version stops using
  something an older one made, add it to `legacy::RETIRED` with that version,
  so updates and uninstall remove it.
- A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: it changes only
  its own keys and folder. Guard any change outside them with
  `KeynookEnvironment::is_preview`.
- Every `unsafe` expression has a `// SAFETY:` comment saying why it is safe.
- Conventional commits: `type(scope?): description`. Pull requests are squash
  merged with the PR title as the commit subject.
- Changes reach `main` only by pull request. Merging and cleanup follow the
  git policy; never block on CI. A squash merge passes
  `--subject "<title> (#<number>)"` and `--body`.
- A pull request names the issue it resolves, if there is one (`Closes #<n>`).
  Open no issue just for a pull request.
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
