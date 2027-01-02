# AGENTS.md

Keynook: a cross-platform API key manager. It keeps API keys in the system's
secret store (the login Keychain on macOS, the Secret Service on Linux,
Credential Manager on Windows) and shares them by name, as ordinary environment
variables, with terminals, apps, MCP servers and coding agents, instead of .env
files. A private key goes to one command at a time through `keynook run`.
This file is for coding agents changing it; to use it, read
[README.md](README.md). Your user's instructions override this file.

Profile: public, collaboration on, a CLI for macOS, Linux and Windows. Release
channels: install.sh and install.ps1 on each release, Homebrew, Scoop, Tyldra's
APT, DNF, APK and pacman repositories, and the plain archives.

Stack: Rust, edition 2024, a Cargo workspace of three crates: `keynook-core`,
`keynook-tui` (crossterm) and the `keynook` binary (clap). The toolchain is
pinned in `rust-toolchain.toml`. Releases ship for macOS 26 or later, Linux and
Windows (each x86_64 and Arm).

## Commands

- `cargo build`: build.
- `cargo test --workspace`: test. One file: `cargo test -p keynook-tui --test screen`.
- `KEYNOOK_STORE_TESTS=1 cargo test -p keynook-core --test store`: test against
  this system's real secret store, under a throwaway prefix. On Linux, prefix
  `scripts/with-test-keyring.sh` so it uses a throwaway keyring.
- `./scripts/check.sh platforms`: lint the other systems' code.
- `cargo fmt --all`: fix formatting.
- `./scripts/ci-scope.sh areas origin/main`: what CI will run for your branch.
- `./scripts/check.sh`: everything CI runs, once before reporting done
  (`--list` shows the stages; one stage: `./scripts/check.sh lint`). A stage whose
  tool is missing is skipped and named; CI runs `--all`, where a skip fails.
- `KEYNOOK_CONFIG_DIR="$(mktemp -d)" KEYNOOK_SERVICE_PREFIX=keynook-dev cargo run -q -p keynook -- <command>`:
  run the tool against scratch data.

A path that no list in `scripts/ci-scope.sh` names makes CI run everything; when
you add one, put it in a list and add a case to `scripts/ci-scope.test.sh`. CI
and releases build with the Rust in `rust-toolchain.toml` and the Xcode (for
`lipo` and `codesign`) named in `.github/actions/select-xcode/action.yml`: change
either only there.

Release scripts, only when the user asks (each documents its usage at the top):
`package.sh` builds this system's archive and `e2e-test.sh <archive>` runs every
command against the real store under a throwaway prefix; `e2e-install-script.sh`
tests install.sh in a temporary home; `linux-packages.sh`, `package-test.sh` and
`test-packages.sh`, which runs it for every package at once, need nfpm and
Docker and run on Linux (`.github/workflows/ci.yml` shows the
sequence); `formula.sh`, `scoop-manifest.sh` and `install-scripts.sh` print
what a release publishes; `third-party-notices.sh <target>` prints the licenses
of what keynook contains, and fails on one its `ACCEPTED` list lacks;
`credits.sh <version>` checks that a version's changelog credits everyone who
did real work. Signing and the `feed` approval: `feed/README.md`.

## Rules

- Never run `keynook` against the user's real keys (no `KEYNOOK_CONFIG_DIR` and
  `KEYNOOK_SERVICE_PREFIX` set), `keynook setup` with the real `HOME`,
  `keynook uninstall`, `keynook update` on an installed copy, or
  `./scripts/install.sh` into `~/.local/bin`, unless the user asks: they change
  the user's keys, agent skills or program, and the first real command of a new
  version removes a 0.x setup. A copy with its own `KEYNOOK_SERVICE_PREFIX` is a
  preview and safe. To try an update, copy a build into a temporary folder with
  a temporary `KEYNOOK_CONFIG_DIR` and update that copy.
- Never print a key's value to the conversation: `get`, `run --no-mask` on a
  real key, `security find-generic-password -w`, `launchctl getenv` on a real
  key, or `launchctl print` on a service, whose output includes the session
  environment.
- Never run `scripts/e2e-test.sh` with `CI=true KEYNOOK_E2E_REAL=1` or
  `scripts/e2e-installers.ps1` outside a CI runner: they remove and uninstall
  real setups.
- Do not edit the files CONTRIBUTING lists under "Files only maintainers
  change" unless you work as the maintainer: the `protected-files` check fails
  them.

## Where things live

- `crates/keynook-core/`: the rules. `keynook.rs` (`Keynook`) owns keys, plans
  and the values a project gets; `project.rs` finds a project and its
  `ProjectBook` entry; `needs.rs`, `env_files.rs` and `export.rs` handle .env
  files; `legacy.rs` holds `RETIRED`, what older versions made; `skills.rs`
  installs the agent skill (its text is in `src/skill/`); `remote_config.rs`
  reads the `feed`. `src/platform/` holds each system's secret store, and
  `store.rs` the trait and the in-memory store tests use.
- `crates/keynook-tui/`: the full-screen view plain `keynook` opens; its tests are
  in `tests/screen.rs`.
- `crates/keynook/`: the command-line interface: argument parsing and terminal
  input and output. `lifecycle.rs` is setup, doctor, update, clean-up after
  older versions and uninstall; `envfile.rs` and `serve.rs` are the `.env`
  pipes and the server that keeps them; `ui.rs` wires the full-screen view.
- `feed/`: `app.json` and its signature for versions up to 1.0.0; newer
  versions read the `feed` branch. Pushing there publishes, so only when the
  user asks (`feed/README.md`).

## Conventions

- Rules belong in `Keynook` and the other `keynook-core` types; commands only
  parse, call and print. Code for one system goes in `platform/macos.rs`,
  `linux.rs` or `windows.rs` behind `SecretStore`; keep the three behaving
  alike.
- A key's value is a `SecretValue`, which prints as `<secret>`. Read `exposed`
  only where the value must leave the process; never put it in an error, a log
  or test output.
- Values reach `/usr/bin/security` on stdin, never in its arguments.
- Nothing is written into a project except the pipes `env-file` serves: while
  it runs, or with `keynook env-file on` until it's turned off, and files
  `keynook export` writes where the person points it. What a person changes for
  a project lives in its `ProjectBook` entry.
- Nothing asks with Touch ID, Windows Hello or a password. Values never reach a
  program's output without a person: `get`, `copy`, `run --no-mask` and the
  full-screen view need a terminal on standard input and output, and commands
  that work headless (`export` included) print names, never values.
- The full-screen view draws values only while tab shows them (every value at
  once, with the header saying so), and always opens with them hidden;
  `tests/screen.rs` checks both. It is one quiet list: a header line, the keys
  the project needs, all keys, and the hints on the last line. Never let colour
  alone carry state: pair every status with a symbol (● ○) or words, and take
  colours from the terminal's own palette through `Tone`.
- Anything Keynook adds outside `~/.config/keynook` is removed by
  `lifecycle::uninstall` and listed under "Everything Keynook adds" in
  `docs/how-it-works.md`. Add all three together. When a version stops using
  something an older one made, add it to `legacy::RETIRED` with that version,
  so updates and uninstall remove it.
- A copy with its own `KEYNOOK_SERVICE_PREFIX` is a preview: it changes only its
  own keys and folder. Guard any change outside them with
  `KeynookEnvironment::is_preview`.
- Every `unsafe` expression has a `// SAFETY:` comment saying why it is safe.
- Conventional commits: `type(scope?): description`. Changes reach `main` only by
  pull request, squash merged with the PR title as the commit subject.
- Keep changes focused. New behavior has a test that fails without it.
- Pin GitHub Actions to full commit SHAs with the tag in a trailing comment.
- Add a `CHANGELOG.md` entry under `Unreleased` for user-visible changes: what a
  user now sees, not how the code changed, ending with the pull request link.
  On release, that version opens with one
  bold sentence that sums it up, then Action needed.
  `scripts/changelog-check.sh` checks both in every pull request.
- README download links name the version. Move them to the new one right after a
  release is out, not in the release pull request: the files do not exist
  before. The same script refuses older links.

## Skills

The global skill router applies. Also here:
- Rust code, tests and Cargo: `rust`.
- Before changing the full-screen view in `crates/keynook-tui/`: also load
  `design`.
- Before touching secret stores, `.env` serving or `feed` signing: also load
  `security`.
- Before editing the agent skill text in `crates/keynook-core/src/skill/`:
  load `skills-and-plugins`.

Follow [CONTRIBUTING.md](CONTRIBUTING.md). Open a pull request or an issue only
when your user asks. Releases and publishing are the maintainer's; the
maintainer's agents follow their own global policy for the rest.
