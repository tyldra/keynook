# AGENTS.md

Instructions for AI coding agents working in Keynook. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file is the agent-facing summary.
The user's instructions in the conversation override this file.

## Project

A command-line tool that keeps API keys in the macOS login Keychain and hands
them to shells, apps and single commands.

Stack: Swift 6 language mode, Swift Package Manager, swift-argument-parser,
Swift Testing. The upcoming Swift 7 features and strict memory safety are on
for every target (`Package.swift`). macOS 15 or later, built with Xcode 27.

## Skill routing

Before the first action of any task, find the rows below that match the work
and load those skills first, from the global `~/.agents/skills/` installation.
Do not start reading code, editing or running commands until they are loaded.
When several rows match, load each; when the work changes mid-task, load the
newly matching skills before continuing. Human contributors do not need them.

| Work | Skill |
| --- | --- |
| Any non-trivial code change: design, implementation, debugging | `engineering-judgment` |
| Swift code, tests, SwiftPM and Xcode tooling | `swift-development` |
| The full-screen manager (`Sources/KeynookTUI/`): layout, dialogs, colour, keys, mouse, on-screen wording | `design` plus `swift-development` |
| Reviewing a diff, branch or pull request | `code-review` plus `swift-development` |
| CI and release workflows, `.github/actions/`, `scripts/check.sh`, `scripts/ci-scope.sh`, the release and packaging scripts | `ci-and-releases` |
| README, CONTRIBUTING, SECURITY, GitHub settings | `open-source-repo` |
| Any Git command | `git` |
| GitHub work: issues, pull requests, Actions, releases | `github` |
| This file | `agents-md` |
| Commit messages, PR text, docs | `unslop` |

## Commands

| Purpose | Command |
| --- | --- |
| Build | `swift build` |
| Test | `swift test` (one suite: `swift test --filter VaultTests`) |
| Real-Keychain test | `KEYNOOK_KEYCHAIN_TESTS=1 swift test --filter KeychainIntegrationTests` |
| Format check | `swift format lint --strict --recursive Package.swift Sources Tests` |
| Fix formatting | `swift format format --in-place --recursive Package.swift Sources Tests` |
| Everything CI runs | `./scripts/check.sh` (`--list` shows the stages; one stage: `./scripts/check.sh lint`) |
| What CI will run for your branch | `./scripts/ci-scope.sh areas origin/main` |
| Check that a version's changelog entries credit everyone who did real work: authors, reporters, co-authors, earlier pull requests | `./scripts/credits.sh <version>` |
| Build the release archive locally | `./scripts/package.sh "$(mktemp -d)"` |
| Run the tool against scratch data | `KEYNOOK_CONFIG_DIR="$(mktemp -d)" KEYNOOK_SERVICE_PREFIX=keynook-dev swift run keynook <command>` |

`./scripts/check.sh` skips a stage whose tool is missing locally and names it
in the summary. CI runs `--all`, where a skip fails. A path that no list in
`scripts/ci-scope.sh` names makes CI run everything; when you add one, put it
in a list and add a case to `scripts/ci-scope.test.sh`.

CI and releases build with the Xcode named in
`.github/actions/select-xcode/action.yml`. Keep it on the version you build
with locally, and change it only there.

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
- `git push --force` to `main`, or any push to a remote, unless the user asks.
- A push straight to `main`: it is protected and rejects it.
- Any command that changes GitHub state (`gh repo edit`, `gh label`,
  `gh release create`, `gh secret`, `gh api -X POST|PUT|PATCH|DELETE`),
  unless the user asks.
- Commands that create tags or publish anything, including running the
  Release workflow by hand.
- Edits to the files CONTRIBUTING lists under "Files only maintainers change",
  unless you work as the maintainer: the `protected-files` check fails them.

## Where things live

| Path | Contents |
| --- | --- |
| `Sources/KeynookCore/` | The rules and adapters: `Vault` (one owner for add, set, scope, rename, remove, import, publish), the Keychain store, registry, launchd session, login agent, doctor, the `.env` reader, `KeyFile` (.env, .json and .csv), shell integration, `ShellSetup` (the marked block and Keynook's shell file), `Preferences`, `RemoteConfig` |
| `Sources/KeynookTUI/` | The full-screen manager plain `keynook` opens: key and mouse decoding, screen state and drawing (`KeynookScreen`), boxes and dialogs (`Panel`), text fields (`TextInput`), raw terminal mode |
| `Sources/keynook/` | The command-line interface: argument parsing, terminal input and output. `LifecycleCommands.swift` holds setup, export and uninstall |
| `Tests/KeynookCoreTests/` | Swift Testing suites; `Fakes.swift` holds the in-memory store and session |
| `scripts/` | `check.sh`, `ci-scope.sh`, `install.sh`, and the release scripts: `package.sh` (universal archive), `formula.sh` and `check-formula.sh` (Homebrew formula), `version.sh`, `release-notes.sh`, `credits.sh` (checks a version's changelog credits), `remote-config.swift` (signs `feed/app.json`: `swift scripts/remote-config.swift sign feed/app.json`, key in the maintainer's login Keychain) |
| `feed/` | `app.json` and its signature: messages, flags and values keynook reads without a release. See `feed/README.md` |
| `.github/` | Workflows, issue forms and the pull request template |

## Conventions

- Rules belong in `Vault` and the other `KeynookCore` types; commands only parse,
  call and print.
- A key's value is a `SecretValue`, which prints as `<secret>`. Read
  `exposed` only where the value must leave the process; never put it in an
  error, a log or test output.
- Values reach `/usr/bin/security` on stdin, never in its arguments.
- The full-screen manager draws values only while tab has them shown, and
  always opens with them hidden; `ScreenTests` checks both. A header line
  names the profile; the keys panel (search at its top) and, from 96 columns,
  the detail panel sit under it, with the hints on the last line. Settings
  replace the panels; anything that asks for input or confirmation opens as a
  centred `Panel` dialog (`.raised`, with a shadow) over the dimmed screen
  and closes with escape. Never let colour alone carry state: the
  selection (`.selected`) is a bar with an accent marker, drawn in reverse
  video when the terminal doesn't report its colours, and every status pairs
  a symbol with words. Take quiet tones from the `Style` roles (`.quiet`,
  `.line`, `.faint`), which `Palette` mixes from the terminal's colours;
  never hard-code a colour.
- A key goes only where its scope (`KeyScope`) allows. A command that passes
  keys on without `--only` uses `Vault.shellNames()`; only `everywhere` keys
  reach the login session.
- Anything Keynook adds outside `~/.config/keynook` (a file, a line in a
  startup file, a login item, a Keychain item) is removed by
  `Lifecycle.uninstall` and listed in the README's "Everything Keynook adds".
  Add all three together.
- A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: it changes only
  its own keys and folder. Guard any change to the startup file, login item or
  program with `Lifecycle.requireReal`.
- Every `unsafe` expression has a `// SAFETY:` comment saying why it is safe.
- Conventional commits: `type(scope?): description`. Pull requests are squash
  merged with the PR title as the commit subject.
- Changes reach `main` only by pull request: branch, push the branch, open a
  PR, wait for `ci`, squash merge, delete the branch, then
  `git switch main && git pull --ff-only`.
- A pull request closes an issue: find or open it first and put
  `Closes #<n>` in the body. The `linked-issue` check fails without one, except
  for Markdown-only changes and pull requests from the maintainers in
  `.github/MAINTAINERS` or Dependabot.
- Keep changes focused; do not reformat or refactor unrelated code.
- Pin GitHub Actions to full commit SHAs with the tag in a trailing comment.
- Add a `CHANGELOG.md` entry under `Unreleased` for user-visible changes: what a
  user now sees, not how the code changed, ending with the pull request link.

## Proving a change

A change is done when:

1. `./scripts/check.sh` passes locally.
2. New behavior has a test that fails without the change.
3. The PR description states what changed, why, and the exact commands used to
   verify it.
