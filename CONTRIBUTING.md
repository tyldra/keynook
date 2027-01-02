# Contributing to Keynook

Keynook works on real API keys: a wrong change can show one or lose one. Start
with the scratch copy below, which can't touch yours. Anything that could expose
a key's value is a security problem, so report it privately as
[SECURITY.md](SECURITY.md) says.

## Bug reports help most

Use the [bug form](https://github.com/tyldra/keynook/issues/new/choose) and
include the commands you ran, with made-up key names and values. One problem per
issue. If it is already reported, add what you saw there instead.

## Pull requests

Send one for a bug you hit. Open an issue and wait for a yes before a new
feature, a new dependency, or changing how something already behaves.

A pull request can follow every rule here and still be closed.

## Write it yourself

Use whatever tools you like. You answer for every line: read it, run it and be
able to explain it. Write the issue, the description and your replies yourself,
and keep them short; translation help is fine. These are closed without a long
explanation: a problem you never hit or reproduced, code you can't explain, and
anything an unattended agent opened.

## Set up

You need [rustup](https://rustup.rs), which installs the right Rust on the first
build, on macOS 26 or later, Linux or Windows.

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/check.sh
```

`./scripts/check.sh` runs what CI runs; `--list` shows the stages.

### Keep your own keys out of it

Point a build at a scratch folder and its own set of store items, and use
made-up names and values:

```sh
export KEYNOOK_CONFIG_DIR="$(mktemp -d)"
export KEYNOOK_SERVICE_PREFIX=keynook-dev
cargo run -q -p keynook -- add EXAMPLE_KEY
```

Remove them when you are done. `keynook setup` writes into your real agents'
skill folders, so run it with `HOME` set to a scratch folder.

## The change

- Branch from `main`, one purpose.
- Add a test that fails without the change, or say why there is none. The rules
  are in `crates/keynook-core
  `, tested with an in-memory store; the full-screen view's tests are in `crates/keynook-tui/tests/screen.rs`.
- After a change in `crates/keynook-core/src/platform/
  `, also run `KEYNOOK_STORE_TESTS=1 ./scripts/check.sh test
  `, which uses your system's store under a throwaway prefix. On Linux, put `scripts/with-test-keyring.sh
  ` before `./scripts/check.sh` for a throwaway keyring.
- If users will notice, update the docs and add a line to `CHANGELOG.md
  ` under Unreleased: what they now see ("`keynook list
  ` shows keys in the order you added them"), ending in the pull request link and `by @your-handle
  `. CI asks for it on every `feat`, `fix` and `perf`; if users won't notice, write
  `No changelog: <reason>` in the description.
- Title it `type(scope): summary`, such as `fix(shell): keep keys after rename`:
  one change by its effect, lowercase, at most 64 characters. It becomes the
  commit. The types are `feat`, `fix`, `docs`, `style`, `refactor`, `perf
  `, `test`, `build`, `ci`, `chore` and `revert`; `!` marks a breaking change
  ([Conventional Commits](https://www.conventionalcommits.org/)).
- Link the issue with `Closes #<number>`, `Refs` for part of it, or `Based on`
  when you continue someone's pull request. The release credits people from
  these links.

## Files only maintainers change

The `protected-files` check fails a pull request from anyone not in
[`.github/MAINTAINERS`](.github/MAINTAINERS) that touches `.github/`, the
license and policy files, agent instructions, the install scripts, or what
checks, builds and releases Keynook. Open an issue instead. The exact list is in
[`pull-requests.yml`](.github/workflows/pull-requests.yml).

## Conduct and license

The [Code of Conduct](CODE_OF_CONDUCT.md) applies. Contributions are under
[Apache-2.0](LICENSE); send only work you have the right to license that way.
