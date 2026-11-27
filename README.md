<h1 align="center">Keynook</h1>

<p align="center">
  <strong>API key manager for the Mac terminal, backed by the login Keychain</strong>
</p>

<p align="center">
  <a href="https://github.com/tyldra/keynook/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/tyldra/keynook/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue.svg"></a>
  <img alt="macOS 15 or later" src="https://img.shields.io/badge/macOS-15%2B-black.svg?logo=apple">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="SECURITY.md">Security</a>
</p>

---

Keynook keeps your API keys in the macOS login Keychain and gives them to the programs that need them: every shell, every app you open, and single commands. The values never sit in a dotfile, and Keynook doesn't print one unless you ask.

> [!IMPORTANT]
> Keynook has no release yet. Build and install it from source as shown below; everything in this README works today.

```sh
keynook add OPENAI_API_KEY        # asks for the value, typing hidden
keynook list
```

```text
ANTHROPIC_API_KEY  …x9Qa, 108 characters  in apps
GH_TOKEN           …4fKe, 40 characters   in apps
OPENAI_API_KEY     …T3bk, 164 characters  in apps
```

## Install

You need macOS 15 or later and Xcode 27 (Swift 6.4) or later.

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/install.sh              # builds keynook and copies it to ~/.local/bin
```

Make sure `~/.local/bin` is on your `PATH` (or pass another folder to `install.sh`), then connect Keynook to your shell and to apps:

```sh
echo 'eval "$(keynook init zsh)"' >> ~/.zshrc   # bash: keynook init bash in ~/.bashrc
keynook agent install                           # publishes your keys at each login
keynook doctor                                  # checks every step
```

## Commands

| Command | What it does |
| --- | --- |
| `keynook add NAME` | Store a new key. Asks with your typing hidden; also takes a pipe (`pbpaste \| keynook add NAME`) or `--paste` |
| `keynook set NAME` | Replace a key's value |
| `keynook rename OLD NEW` | Rename a key and keep its value |
| `keynook remove NAME` | Delete a key from the Keychain and from apps |
| `keynook list` | Each key, a hint to recognise its value, and whether apps get the current value. `--json` for scripts |
| `keynook get NAME` | Print one value for a script: `$(keynook get NAME)` |
| `keynook copy NAME` | Copy a value to the clipboard; it clears after 45 seconds |
| `keynook run -- CMD` | Run one command with your keys, read fresh from the Keychain |
| `keynook env` | Write the keys as shell exports, `--format dotenv` or `--format json` |
| `keynook publish` | Give every key to the login session, so apps you open next get them |
| `keynook doctor` | Check the registry, Keychain, apps, login agent and shell, with a fix for each problem |
| `keynook init zsh` | The shell code for `~/.zshrc` |
| `keynook agent install` | The login agent that runs `keynook publish` at each login |

Key names are environment variable names: uppercase letters, digits and underscores. Keynook refuses names the system relies on, such as `PATH`, `HOME` and anything starting with `DYLD_`.

## How it works

- **Values** live in the login Keychain as generic passwords named `keynook.NAME`. Keynook reads and writes them through `/usr/bin/security`. Items are trusted by that program, so reading never prompts, even though a self-built `keynook` gets a new code signature on every build. Values reach `security` on stdin, not in its arguments.
- **Names** are listed in `~/.config/keynook/keys`, one per line. It holds no values.
- **Apps** get keys from the launchd session environment, which every app opened afterwards inherits. `keynook publish` fills it, and the login agent runs that at each login. Apps already running keep the values they started with.
- **Shells** run `keynook env` before the first command, and again after a `keynook` command that changes keys. A shell function does this, because a separate program can't change the shell that started it.

## What Keynook protects, and what it doesn't

Keynook keeps keys out of dotfiles, shell history, scrollback and screenshots of your terminal. It doesn't hide them from programs you run. Any process in your session can read the launchd environment, which is the point: that is how apps get the keys. `launchctl setenv` takes the value as an argument, so it is visible to `ps` for the moment it runs. If you need a key kept from other programs, give it only to the command that needs it with `keynook run --only NAME -- CMD` and leave it out of the session.

## Development

```sh
./scripts/check.sh                              # format, lint, build, tests, scripts and workflows
KEYNOOK_KEYCHAIN_TESTS=1 ./scripts/check.sh     # also the test that uses the real login Keychain
```

`KEYNOOK_CONFIG_DIR` and `KEYNOOK_SERVICE_PREFIX` point Keynook at another registry and another set of Keychain items, which keeps experiments away from your real keys. [CONTRIBUTING.md](CONTRIBUTING.md) has the full workflow.

## Contributing

Contributions are welcome: open an issue first, then a pull request that names it. Read [CONTRIBUTING.md](CONTRIBUTING.md) and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Security

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md), including anything that could expose a key. Do not open public issues for security problems.

## License

Licensed under Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Yogesh Prasad.
