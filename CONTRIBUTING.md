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

You need macOS 15 or later and Xcode 27 (Swift 6.4) or later.

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/check.sh
```

Swift Package Manager fetches the one dependency, swift-argument-parser, on
the first build.

### Keep your own keys out of it

Keynook works on your real login Keychain, your launchd session and
`~/.config/keynook`. While developing, point a build at a scratch registry
and a separate set of Keychain items:

```sh
export KEYNOOK_CONFIG_DIR="$(mktemp -d)"
export KEYNOOK_SERVICE_PREFIX=keynook-dev
swift run keynook add EXAMPLE_KEY
```

Use made-up names and values. `publish`, `add`, `set` and `rename` still
change your session environment (`launchctl setenv`), so pick names that
cannot clash with real variables and remove them when you are done.

A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: `setup`, the
Terminals and Open at login switches and `uninstall` leave your shell startup
file, login item and installed program alone, and say so. Never run
`keynook agent install` from a development build: the login agent would run
a binary the next build replaces.

`./scripts/dev-install.sh` builds the debug version and installs it as
`keynook-dev`, with demo keys of its own; `./scripts/dev-install.sh uninstall`
removes it.

## Make a change

1. Fork the repository and create a branch from `main`.
2. Keep the change focused on one purpose. Split unrelated work into separate
   pull requests.
3. Add or update tests that prove the change. The rules live in
   `Sources/KeynookCore` and are tested in `Tests/KeynookCoreTests` with an
   in-memory store and session, so most tests never touch the Keychain.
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
   | Format | `swift format lint --strict --recursive Package.swift Sources Tests` |
   | Lint | `swift build --build-tests` with warnings as errors and soft-deprecated API reported |
   | Build | `swift build -c release` |
   | Test | `swift test` |
   | Shell | `shellcheck` on every tracked `*.sh` file, then `scripts/ci-scope.test.sh` |
   | Workflows | `actionlint` and `zizmor` |
   | Formula | `brew style` and `brew audit` on the Homebrew formula, as the tap's CI runs them |

   Fix formatting with
   `swift format format --in-place --recursive Package.swift Sources Tests`.
   The test that uses the real login Keychain runs only with
   `KEYNOOK_KEYCHAIN_TESTS=1 ./scripts/check.sh test`; run it when you change
   `SecretStore.swift`.

   CI runs only what your change needs (`scripts/ci-scope.sh` decides): a
   docs-only pull request finishes in seconds and starts no macOS runner.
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
- Lowercase after the colon, no period, under 64 characters.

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
- `AGENTS.md`.
- `scripts/check.sh` and `scripts/ci-scope.*`, which decide what CI checks.
- `scripts/install.sh`, which people run to build and install Keynook, and
  the release scripts: `scripts/package.sh`, `formula.sh`, `check-formula.sh`,
  `version.sh`, `release-notes.sh` and `credits.sh`.

## Pull requests

- Open an issue first, so the change is agreed before you write it, and name
  it in the description: `Closes #<number>`. The `linked-issue` check fails
  without one, unless the pull request changes Markdown files only, such as a
  typo fix. Pull requests from the maintainers in
  [`.github/MAINTAINERS`](.github/MAINTAINERS) and from Dependabot need none.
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

## AI-assisted contributions

AI tools are welcome. You remain responsible for every line you submit: read
it, test it, and be able to explain it. Agents should follow
[AGENTS.md](AGENTS.md).
