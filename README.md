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
  <a href="#choose-where-each-key-goes">Scopes</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="SECURITY.md">Security</a>
</p>

---

Keynook keeps your API keys in the macOS login Keychain and gives them to the programs that need them: your shells, the apps you open, or only the one command you name. The values never sit in a dotfile, and Keynook doesn't print one unless you ask.

Run `keynook` on its own for a full-screen manager in your terminal, or use the commands below in scripts.

Install it with `brew install tyldra/tools/keynook`, then run `keynook`: the first run connects your terminals and apps and helps you bring your keys in.

```sh
keynook add OPENAI_API_KEY                  # asks for the value, typing hidden
keynook add STRIPE_SECRET --scope on-demand # only for commands that name it
keynook list
```

```text
ANTHROPIC_API_KEY  …x9Qa, 108 characters  shells and apps
OPENAI_API_KEY     …T3bk, 164 characters  shells and apps
STRIPE_SECRET      …0dLe, 107 characters  on demand
```

## Install

Keynook runs on macOS 15 or later, on Apple silicon and Intel.

```sh
brew install tyldra/tools/keynook
```

Then run `keynook`. The first time, it offers to connect your terminals (one marked line in `~/.zshrc` that loads Keynook's own shell file) and the apps you open after login, then to bring your keys in: from a startup file that sets them in plain text, a `.env`, `.json` or `.csv` file, or one at a time. `keynook setup` does the connecting without the full-screen view.

Would you rather Keynook left `~/.zshrc` alone? Untick Terminals (or run `keynook setup --no-terminals`). Terminal apps you open after login still get the keys that go everywhere, through the login item, like any other app. A changed key reaches them only after you quit and reopen the terminal app, and keys for shells only need the line.

To remove Keynook and everything it added or changed, your keys included, run `keynook uninstall` (or Settings › Uninstall Keynook… in the full-screen view) rather than `brew uninstall`. `keynook export keys.env` saves your keys first.

Each release is built by GitHub Actions from its tag, never on a laptop, and comes with a SHA-256 checksum and a build provenance attestation; the release notes show how to check both. The Homebrew formula pins the checksum, and installs shell completions for zsh, bash and fish.

To build it yourself instead, you need Xcode 27 (Swift 6.4) or later:

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/install.sh              # builds keynook and copies it to ~/.local/bin
```

Make sure `~/.local/bin` is on your `PATH` (or pass another folder to `install.sh`).

Then run `keynook` to set it up, or:

```sh
keynook setup     # connects new terminals and the apps you open after login
keynook doctor    # checks every step
```

### Bring your keys

Keys in a `.env`, `.json` or `.csv` file, or exported in `~/.zshrc`? Import them, then delete the values from the file:

```sh
keynook import .env
keynook import ~/.zshrc --only OPENAI_API_KEY --only GH_TOKEN
op read op://Private/api-keys/env | keynook import -   # or from a pipe
```

`keynook doctor` lists keys still written out in your shell startup files.

## The screen

`keynook` with no command opens a full-screen view of your keys in the terminal. It takes its colours from your terminal's theme, dark or light, and shows only the last four characters of a long value until you press tab. Tab shows every value in the list, tab again hides them, and the view always opens with them hidden.

```text
 ╭─ Keynook ───────────────────────────────────────────────────────────────────── 7 keys ─╮
 │ / Search keys                                                                          │
 ├────────────────────────────────────────────────────────────────────────────────────────┤
 │   NAME                         VALUE         GOES TO                                   │
 │   DEMO_OPENAI_API_KEY          ••••a0Vo      ● shells and apps                         │
 │ ▎ DEMO_ANTHROPIC_API_KEY       ••••x9Qa      ● shells and apps                         │
 │   DEMO_GEMINI_API_KEY          ••••0Lc4      ● shells and apps                         │
 │   DEMO_GITHUB_TOKEN            ••••T3bk      ○ shells only                             │
 │   DEMO_DATABASE_PASSWORD       ••••aple      ○ shells only                             │
 │   DEMO_STRIPE_SECRET_KEY       ••••0dLe      ○ on demand                               │
 │   DEMO_AWS_SECRET_ACCESS_KEY   ••••2Rq9      ○ on demand                               │
 │                                                                                        │
 │   Every new terminal, and every app you open from now on, gets it.                     │
 │                                                                                        │
 │   ⏎ copy   / search   tab show values   d delete   , settings   ? help   q quit        │
 ╰────────────────────────────────────────────────────────────────────────────────────────╯
```

The search box sits above the list: press `/` and type to filter. Move with the arrow keys (or `j` and `k`) and press enter to copy a value, or tab to show or hide every value. Adding, renaming, a new value, the scope choice, deleting and importing each open a dialog in the middle of the screen. In the add dialog, tab, enter and the down arrow move from the name to the value, to where the key goes and on to its buttons, the left and right arrows choose an option or a button, and enter on a button presses it: enter alone never adds a key from the options. `⌃S` adds from anywhere, and escape closes any dialog. Delete asks first, with "Keep it" selected. Values are typed or pasted hidden. The mouse works too: click a key to select it, double-click to copy, scroll to move, or click a button or one of the hints at the bottom of the box. `,` opens Settings: Terminals (the marked line in your shell startup file), Open at login (the login agent below), automatic updates and how long a copied value stays on the clipboard, each changed with the arrow keys as you go, and Uninstall Keynook… at the end. `x` exports your keys to a `.env`, `.json` or `.csv` file. `p` publishes to apps, `c` runs the same checks as `keynook doctor` and `?` lists every key. Escape never quits; `q` does. In a pipe or a script, plain `keynook` prints the list instead.

## Commands

| Command | What it does |
| --- | --- |
| `keynook add NAME` | Store a new key. Asks with your typing hidden; also takes a pipe (`pbpaste \| keynook add NAME`) or `--paste` |
| `keynook set NAME` | Replace a key's value |
| `keynook scope NAME [SCOPE]` | Show or change where a key goes: `everywhere`, `shells` or `on-demand` |
| `keynook rename OLD NEW` | Rename a key and keep its value |
| `keynook remove NAME` | Delete a key from the Keychain and from apps |
| `keynook import FILE` | Add keys from a `.env`, `.json` (`{"NAME": "value"}` or a list of name and value objects) or `.csv` (name,value rows) file, a shell startup file or `-` for standard input |
| `keynook export FILE` | Write your keys to a `.env`, `.json` or `.csv` file, created readable only by you. `--only NAME` for some, `--force` to replace a file |
| `keynook` | The full-screen manager; in a pipe or script, the list |
| `keynook list` | Each key, a hint to recognise its value, and where it goes. `--show` prints the full values instead; `--json` for scripts |
| `keynook get NAME` | Print one value for a script: `$(keynook get NAME)` |
| `keynook copy NAME` | Copy a value to the clipboard; it clears after 45 seconds, or the time chosen in Settings |
| `keynook run -- CMD` | Run one command with your keys, read fresh from the Keychain. `--only NAME` passes just that key |
| `keynook env` | Write the keys as shell exports, `--format dotenv` or `--format json` |
| `keynook publish` | Give apps you open next exactly the keys whose scope includes apps |
| `keynook doctor` | Check the registry, Keychain, apps, login agent, shell and plain-text copies, with a fix for each problem |
| `keynook update` | Install the newest Keynook: `brew upgrade` for a Homebrew install, a checked download otherwise. `--check` only says whether one is out. New versions install at each login unless you turn that off with `--auto off` or in Settings |
| `keynook news` | Messages from the maintainers that apply to this Mac, such as steps after a change. Keynook reads them from a signed file in this repository with its update check and shows a new one after a command, at most once a day |
| `keynook setup` | Connect new terminals (one marked line in `~/.zshrc` or `~/.bash_profile` that loads `~/.config/keynook/shell.zsh`) and install the login agent. `--no-terminals` or `--no-apps` for one |
| `keynook uninstall` | Remove everything Keynook added or changed, your keys included, then Keynook itself (with `brew uninstall` for a Homebrew install). Asks first; `--yes` doesn't |
| `keynook init zsh` | The shell code itself, for people who load it their own way |
| `keynook agent install` | The login agent that runs `keynook publish` at each login |

Key names are environment variable names: uppercase letters, digits and underscores. Keynook refuses names the system relies on, such as `PATH`, `HOME` and anything starting with `DYLD_`.

## Choose where each key goes

Every program that has a key in its environment can read it, and passes it on to every program it starts. Give each key the smallest scope that works:

| Scope | Shells | Apps | `keynook run --only NAME`, `get`, `copy` |
| --- | --- | --- | --- |
| `everywhere` (default) | yes | yes | yes |
| `shells` | yes | no | yes |
| `on-demand` | no | no | yes |

`keynook add NAME --scope shells` sets it for a new key, and `keynook scope NAME on-demand` changes it later. Narrowing a scope takes the key out of the login session and out of the shell you ran it in; apps that are already running keep the copy they started with until you restart them.

## How it works

- **Values** live in the login Keychain as generic passwords named `keynook.NAME`. Keynook reads and writes them through `/usr/bin/security`. Items are trusted by that program, so reading never prompts, even though a self-built `keynook` gets a new code signature on every build. Values reach `security` on stdin, not in its arguments.
- **Names** and scopes are listed in `~/.config/keynook/keys`, one per line, readable only by you. It holds no values.
- **Apps** get keys from the launchd session environment, which every app opened afterwards inherits. `keynook publish` fills it with the keys whose scope is `everywhere` and takes the others out, and the login agent runs that at each login. Apps already running keep the values they started with.
- **Shells** load Keynook's own shell file, `~/.config/keynook/shell.zsh` (or `shell.bash`), through one marked block that `keynook setup` adds to `~/.zshrc` (or `~/.bash_profile`):

  ```sh
  # >>> keynook >>>
  [ -r ~/.config/keynook/shell.zsh ] && source ~/.config/keynook/shell.zsh
  # <<< keynook <<<
  ```

  The shell file runs `keynook env` before the first command, and again after a `keynook` command that changes keys, because a separate program can't change the shell that started it. Keynook rewrites the file when a new version changes it, so `~/.zshrc` is written once. The block does nothing when the file is gone.
- **Updates.** Keynook asks GitHub for its newest release at most once an hour, in the background, and at each login through the login agent. When the login item is on, it installs a newer version at login, unless you turn automatic updates off in Settings or with `keynook update --auto off`. After a command you type in a terminal it says, once a day, when a newer version is out; never in a pipe, a script or shell startup. A copy installed by hand is replaced only after the download matches its published checksum, its code signature (`com.tyldra.keynook`) and its version. `KEYNOOK_NO_UPDATE_CHECK=1` turns all of it off; it never runs when `CI` is set.

## Everything Keynook adds

`keynook uninstall` removes all of it, then the program:

| What | Where |
| --- | --- |
| Your keys | Login Keychain items named `keynook.NAME`, and their values in the launchd session for apps |
| The key list, settings, update state, cached messages and shell files | `~/.config/keynook/` |
| The line that connects terminals | A `# >>> keynook >>>` block in `~/.zshrc` or `~/.bash_profile` |
| The login item | `~/Library/LaunchAgents/keynook.publish.plist`, and its log `~/Library/Logs/keynook.log` |
| The program | `brew uninstall keynook` for a Homebrew install, or the `keynook` file you installed |

Programs already running keep the keys they started with until you restart them.

## What Keynook protects, and what it doesn't

Keynook keeps keys out of dotfiles, shell history, scrollback and screenshots of your terminal:

- It prints a value only into a pipe or a file, or when you ask: `--reveal`, `keynook list --show`, or tab in the full-screen view, which hides them again on a second tab or when you quit.
- Values never appear in its errors.
- A copied value is marked so clipboard managers that honour [nspasteboard.org](http://nspasteboard.org) markers leave it out of their history, and is cleared after 45 seconds, or the time chosen in Settings.
- Keynook turns off core dumps for itself and creates files only you can read.
- `keynook export` is the exception that writes values out: in plain text, to a file only you can read. Delete it when you're done with it.

It doesn't hide keys from programs that get them. Any process in your login session can read the launchd environment, which is how apps get the keys, and a program you start from a shell inherits every key in that shell. `launchctl setenv` takes the value as an argument, so it is visible in the process list, to every account on the Mac, for the moment it runs. Keys with the `shells` or `on-demand` scope never go through it.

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
