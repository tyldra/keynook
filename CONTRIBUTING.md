# Contributing to Keynook

Keynook works on real API keys, so start with a scratch copy that can't touch
your own, described below. For anything larger than a small fix, agree on the
approach in an [issue](https://github.com/tyldra/keynook/issues) before you
write code. Anything that could expose a key's value is a security problem:
report it privately, as [SECURITY.md](SECURITY.md) says. The
[Code of Conduct](CODE_OF_CONDUCT.md) applies throughout.

## Set up

You need [rustup](https://rustup.rs), which installs the Rust version that
`rust-toolchain.toml` names on the first build. Keynook builds on macOS 26 or
later, Linux and Windows.

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/check.sh
```

### Keep your own keys out of it

Keynook works on your real secret store (the login Keychain, the Secret
Service or Credential Manager) and `~/.config/keynook`. While developing,
point a build at a scratch folder and a separate set of store items:

```sh
export KEYNOOK_CONFIG_DIR="$(mktemp -d)"
export KEYNOOK_SERVICE_PREFIX=keynook-dev
cargo run -q -p keynook -- add EXAMPLE_KEY
```

Use made-up names and values, and remove them when you are done. With its own
prefix, `uninstall` leaves the installed program alone. `keynook setup` writes
into your real agents' skill folders, so run it with `HOME` set to a scratch
folder.

## Make a change

Branch from `main` and keep to one purpose. Add a test that fails without your
change: the rules live in `crates/keynook-core` and are tested with an
in-memory store, and the full-screen view's tests are in
`crates/keynook-tui/tests/screen.rs`.

If users will notice the change, update the docs and add a small file to
[`changelog.d/`](changelog.d/README.md). Write what they now see ("`keynook list`
shows keys in the order you added them"), and end it with `by @your-handle`, so
the release credits you. Leave `CHANGELOG.md` alone. CI asks for the file on every `feat`, `fix` and `perf`; if users won't notice, put `No changelog:` and the
reason on a line of the description instead.

Then run `./scripts/check.sh`, which CI runs too. `--list` shows its stages, and
a stage's name runs only that one. It skips a stage whose tool you don't have
and says so. After a change in `crates/keynook-core/src/platform/`, also run the
test against your system's real secret store, which uses a throwaway prefix:

```sh
KEYNOOK_STORE_TESTS=1 ./scripts/check.sh test
```

On Linux, put `scripts/with-test-keyring.sh` before `./scripts/check.sh` there
to use a throwaway keyring instead of yours.

## Open a pull request

Pull requests are squash merged, so the title becomes the commit subject. It
follows [Conventional Commits](https://www.conventionalcommits.org/), in at most
64 characters, and names one change by its effect: `fix(shell): keep keys after
rename`, not `fix: update shell code`. The types are `feat`, `fix`, `docs`,
`style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore` and `revert`. A
breaking change has `!` before the colon, and its description says how to move.

Link the issue with `Closes #<number>`, or `Refs #<number>` for part of it. If
you continue someone else's pull request, say `Based on #<number>`. The release
credits people from these links.

The required checks must pass before a merge. Answer review comments with new
commits. If you hear nothing for a week, ask on the pull request. Dependabot's
minor and patch updates merge by themselves once the checks pass; a maintainer
handles its major ones.

You are responsible for every line you submit, whatever tools wrote it: read it,
test it and be able to explain it. Coding agents follow [AGENTS.md](AGENTS.md).
Contributions are licensed under [Apache-2.0](LICENSE), like the project: submit
only work you have the right to license that way.

## Files only maintainers change

The `protected-files` check fails a pull request that touches one of these,
unless it comes from someone in [`.github/MAINTAINERS`](.github/MAINTAINERS).
Open an issue describing the change instead.

- Everything in `.github/`, the license and the policy files, this one included.
- Instructions and settings for coding agents, such as `AGENTS.md`.
- The scripts that decide what CI checks.
- The install scripts, and what builds, signs and describes a release:
  `packaging/`, `feed/` and the release scripts.

The exact list is in
[`pull-requests.yml`](.github/workflows/pull-requests.yml).
