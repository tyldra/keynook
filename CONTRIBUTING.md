# Contributing to Keynook

This guide explains how to propose a change and what makes it easy to accept.

## Before you start

- Read the [Code of Conduct](CODE_OF_CONDUCT.md). It applies everywhere the
  project operates.
- Search [existing issues](https://github.com/tyldra/keynook/issues) first.
- Every pull request starts from an issue. Find one or open one; for anything
  larger than a small fix, agree on the approach there before writing code.
- Report security problems privately through [SECURITY.md](SECURITY.md), never
  in a public issue. Anything that could expose a key's value counts.
- Issues labelled `good first issue` and `help wanted` are ready for outside
  contributors.

## Set up

You need [rustup](https://rustup.rs). It installs the Rust version that
`rust-toolchain.toml` names on the first build. Keynook builds and is released
for macOS 15 or later, Linux and Windows, each on x86_64 and Arm.

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/check.sh
```

Cargo fetches the dependencies that `Cargo.lock` pins on the first build.

### Keep your own keys out of it

Keynook works on your real secret store (the login Keychain, the Secret
Service or Credential Manager), your session environment and
`~/.config/keynook`. While developing, point a build at a scratch registry
and a separate set of store items:

```sh
export KEYNOOK_CONFIG_DIR="$(mktemp -d)"
export KEYNOOK_SERVICE_PREFIX=keynook-dev
cargo run -q -p keynook -- add EXAMPLE_KEY
```

Use made-up names and values. `publish`, `add`, `set` and `rename` still
change your session environment (`launchctl setenv` on macOS,
`systemctl --user set-environment` on Linux), so pick names that cannot clash
with real variables and remove them when you are done.

A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: `setup`, the
Terminals and Open at login switches and `uninstall` leave your shell startup
file, login item and installed program alone, and say so. Never run
`keynook agent install` from a development build: the login agent would run
a binary the next build replaces.

## Make a change

1. Fork the repository and create a branch from `main`.
2. Keep the change focused on one purpose. Split unrelated work into separate
   pull requests.
3. Add or update tests that prove the change. The rules live in
   `crates/keynook-core` and are tested with an in-memory store and session
   (`src/memory.rs`), so most tests never touch the Keychain. The full-screen
   manager's tests are in `crates/keynook-tui/tests/screen.rs`.
4. Update documentation, and add a line to `CHANGELOG.md` under `Unreleased`
   when behavior visible to users changes. Write what a user now sees, not how
   the code changed: "`keynook list` shows keys in the order you added them",
   not "sort the registry". End it with your pull request link and
   `by @your-handle`, so the release credits you in its Contributors list.
5. Run the full local check, which is the same entry point CI runs:

   ```sh
   ./scripts/check.sh
   ```

   `./scripts/check.sh --list` shows the stages and `./scripts/check.sh test`
   runs one. A stage whose tool is missing is skipped and named; CI runs
   `--all`, where a skip fails.

   | Stage | Command |
   | --- | --- |
   | Format | `cargo fmt --all --check` |
   | Lint | `cargo clippy --workspace --all-targets` with warnings as errors |
   | Platforms | The same lint for the other two systems' targets (`scripts/lint-platforms.sh`) |
   | Build | `cargo build --release` |
   | Test | `cargo test --workspace` |
   | Shell | `shellcheck` on every tracked `*.sh` file, then `scripts/ci-scope.test.sh` |
   | Workflows | `actionlint` and `zizmor` |
   | Formula | `brew style` and `brew audit` on the Homebrew formula, as the tap's CI runs them |

   Fix formatting with `cargo fmt --all`.
   The test that uses your system's real secret store, under a throwaway
   prefix, runs only with `KEYNOOK_STORE_TESTS=1 ./scripts/check.sh test`; run
   it when you change `crates/keynook-core/src/platform/`. On Linux, wrap it
   in `scripts/with-test-keyring.sh` to use a throwaway GNOME Keyring instead
   of your own.

   `./scripts/e2e-test.sh "$(./scripts/package.sh "$(mktemp -d)")"` builds the
   release archive for your system and uses it end to end: every command, the
   shell integrations, projects and the full-screen view, against the real store
   under a throwaway prefix. CI and the release run it on macOS, Linux and
   Windows, and there also run setup and uninstall on the throwaway runner.

   CI runs only what your change needs (`scripts/ci-scope.sh` decides): a
   docs-only pull request finishes in seconds, and the macOS and Windows jobs
   start only for code that runs on those systems. Linux lints that code for
   every pull request.
   `./scripts/ci-scope.sh areas origin/main` shows what it will run.

## Commit messages and pull request titles

This project uses [Conventional Commits](https://www.conventionalcommits.org/).
Pull requests are squash merged: the pull request title becomes the commit
subject, and the maintainer who merges writes a short body when one is needed.
Your description stays on the pull request. Write the title as:

```text
type(optional-scope): short imperative summary
```

- One change, named by its effect: `fix(shell): keep keys after rename`,
  not `fix: update shell code`. A title with two actions ("fix X and add
  Y") describes two changes; split them.
- Lowercase after the colon, no period, at most 64 characters.

Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`,
`build`, `ci`, `chore`, `revert`. Mark breaking changes with `!` after the type
or scope and explain the migration in the body.

## Labels and trust

Issues and pull requests carry an `area:` label for the part of Keynook they
touch, such as `area: keychain` or `area: shell`; pull requests get theirs from
the files they change. Anyone may open a pull request. People the maintainer
trusts, after a merged pull request or a confirmed bug report with a fix, are
listed in [`.github/VOUCHED.td`](.github/VOUCHED.td), and their pull requests
are marked `contributor: vouched`. Issues and pull requests from people
denounced there close automatically.

## Files only maintainers change

Only the maintainers in [`.github/MAINTAINERS`](.github/MAINTAINERS) change
these. A pull request from anyone else that touches one fails the
`protected-files` check and cannot merge, whatever its review says. Open an
issue describing the change instead.

- `.github/`: workflows, issue forms, the pull request template and Dependabot.
- `LICENSE`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md` and other
  policy files.
- `AGENTS.md` and other agent instruction or settings files (`CLAUDE.md`,
  `GEMINI.md`, `.claude/`, `.agents/`, `.cursor/`, `.mcp.json`).
- `scripts/check.sh` and `scripts/ci-scope.*`, which decide what CI checks.
- `packaging/`, which holds the install scripts people run,
  `scripts/install.sh`, which builds and installs Keynook from source, and
  the release scripts: `scripts/package.sh`, `linux-packages.sh`, `nfpm.sh`,
  `install-scripts.sh`, `formula.sh`, `scoop-manifest.sh`,
  `check-formula.sh`, `version.sh`, `release-notes.sh`, `credits.sh`,
  `sign-release.sh` and `remote-config.swift`.
- `feed/`, which says what the apps show and which release they install.

## Pull requests

- Open an issue first, so the change is agreed before you write it, and name
  it in the description: `Closes #<number>`. The `linked-issue` check fails
  without one, unless the pull request changes Markdown files only, such as a
  typo fix. Pull requests from the maintainers in
  [`.github/MAINTAINERS`](.github/MAINTAINERS) and from Dependabot need none.
- Dependabot's pull requests merge by themselves once the checks pass, except a
  major update: for one of those, `dependabot-auto-merge` opens a draft pull
  request on `deps/major/…` from the same commit, where the changes the update
  needs are made. Dependabot's own pull request closes when that one merges.
- Link the issue your change fixes, maintainers included: `Fixes #<number>`,
  or `Refs #<number>` when it fixes part of it. If it continues someone
  else's pull request, say `Based on #<number>` (or `Supersedes` or
  `Replaces`). The release uses these links to credit whoever reported the
  problem or started the work.
- Fill in the pull request template: a short summary in your own words,
  where you want a careful look, and what you tested and did not test.
- Never paste a real key value into code, tests, output or the description.
- Keep pull requests small; they are reviewed faster and more thoroughly.
- All required checks must pass before merge.
- A maintainer will review, usually within a few working days. If there is no
  response after a week, a polite ping on the pull request is welcome.
- Respond to review comments with new commits; the history is squashed on merge.

## Licensing

Contributions are licensed under the project license, Apache-2.0 (see
[LICENSE](LICENSE)), without additional terms. Submit only work you have the
right to license that way.

## Your responsibility

Whatever tools you use, you are responsible for every line you submit: read it,
test it, and be able to explain it. Unreviewed generated changes are closed.
Coding agents follow [AGENTS.md](AGENTS.md).
