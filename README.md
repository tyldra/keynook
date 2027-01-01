<p align="center">
  <img src="docs/assets/icon.png" alt="Keynook" width="128" height="128">
</p>

<h1 align="center">Keynook</h1>

<p align="center">
  <strong>API key manager that shares keychain keys by name and serves .env files</strong>
</p>

<p align="center">
  <a href="https://github.com/tyldra/keynook/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/tyldra/keynook/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue.svg"></a>
  <a href="https://github.com/tyldra/keynook/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tyldra/keynook"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/commands.md">Commands</a> ·
  <a href="docs/how-it-works.md">How it works</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/list-dark.png">
    <img alt="Keynook's full-screen view for a project called shop: the page bar with shop, Profiles and Settings on the left and the profiles dev, prod and qa on the right, dev highlighted as the default; RESEND_API_KEY at the top, selected and marked missing; then six keys, each value as dots ending in its last four characters, tagged shared or private; on the bottom line the selected key's action on the left and the rest on the right. Sample data" src="docs/assets/screenshots/list-light.png" width="860">
  </picture>
</p>

---

Keynook is a secrets manager for developers on macOS, Linux and Windows. It keeps your API keys in your system's own secret store (the login Keychain on macOS, the Secret Service on Linux, Credential Manager on Windows) and shares them by name with your terminals, apps, MCP servers and coding agents as ordinary environment variables, without writing them into any file. A key you keep private goes to one command at a time instead, through `keynook run`, which hides its value in the command's output.

It replaces the API keys you'd otherwise paste into `.env` files or shell startup files. Tools that read a `.env` file themselves still get one: on macOS and Linux, `keynook env-file` serves a project's `.env` and its profiles (`.env.dev`, `.env.qa` and the rest) from the secret store through named pipes, so no value is written to disk. See [Profiles as .env files](docs/profiles.md#profiles-as-env-files). Coding agents such as Claude Code, Codex and Cursor use the same commands, and Keynook never prints a value to them.

There is nothing to set up per project. Keynook reads the names a project needs from the files it already has, such as `.env.example`, and finds the project from its git remote, so every clone and worktree is the same project. Nothing is written into the project.

```sh
keynook add OPENAI_API_KEY          # asks for the value, typing hidden
cd ~/code/shop
keynook run -- npm run dev          # runs with the keys the project needs
```

```text
$ keynook status
shop  ~/code/shop

● OPENAI_API_KEY
● STRIPE_SECRET_KEY  from STRIPE_SECRET_KEY_TEST
○ GITHUB_TOKEN       missing
```

## Install

### macOS

For macOS 26 or later, on Apple silicon and Intel.

```sh
curl -fsSL https://github.com/tyldra/keynook/releases/latest/download/install.sh | sh
```

It checks the download against its checksum and installs for you alone in `~/.local/bin`, without `sudo`. Set `KEYNOOK_INSTALL_DIR` for another folder.

Or with Homebrew:

```sh
brew install tyldra/tools/keynook
```

The script's copy updates itself. Homebrew updates its own.

### Windows

For x86_64 and Arm. In PowerShell or the command prompt:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/tyldra/keynook/releases/latest/download/install.ps1 | iex"
```

Or with curl, in the command prompt:

```bat
curl -fsSLo "%TEMP%\keynook-install.ps1" https://github.com/tyldra/keynook/releases/latest/download/install.ps1 && powershell -ExecutionPolicy Bypass -File "%TEMP%\keynook-install.ps1"
```

Both check the download against its checksum and install for you alone, without an administrator, in `%LOCALAPPDATA%\Programs\keynook`, which they add to your `Path`. Set `KEYNOOK_INSTALL_DIR` for another folder, and `KEYNOOK_NO_MODIFY_PATH` to leave `Path` alone.

Or with Scoop:

```powershell
scoop bucket add tyldra https://github.com/tyldra/scoop-bucket
scoop install keynook
```

The script's copy updates itself. Scoop updates its own.

### Linux

For any distribution, on x86_64 and aarch64. Keynook needs a Secret Service, which GNOME and KDE desktops run: GNOME Keyring or KWallet. On a system without one, install `gnome-keyring`.

```sh
curl -fsSL https://github.com/tyldra/keynook/releases/latest/download/install.sh | sh
```

It installs as on macOS and updates itself. Homebrew works here too, with the command under macOS. Or use Tyldra's signed package repositories, and your system's updates keep Keynook current:

**Debian and Ubuntu**

```sh
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://tyldra.github.io/packages/tyldra.asc |
  sudo tee /etc/apt/keyrings/tyldra.asc >/dev/null
curl -fsSL https://tyldra.github.io/packages/tyldra.sources |
  sudo tee /etc/apt/sources.list.d/tyldra.sources >/dev/null
sudo apt update && sudo apt install keynook
```

**Fedora**

```sh
sudo curl -fsSLo /etc/yum.repos.d/tyldra.repo https://tyldra.github.io/packages/tyldra.repo
sudo dnf install keynook
```

**Alpine**

```sh
sudo wget -qO /etc/apk/keys/tyldra.rsa.pub https://tyldra.github.io/packages/tyldra.rsa.pub
echo https://tyldra.github.io/packages/apk | sudo tee -a /etc/apk/repositories
sudo apk add --update-cache keynook
```

**Arch** (paru and yay read the same repository)

```sh
curl -fsSL https://tyldra.github.io/packages/tyldra.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key F550290DB0509814E00CA76DA6A710A98814BB40
curl -fsSL https://tyldra.github.io/packages/tyldra.conf | sudo tee -a /etc/pacman.conf >/dev/null
sudo pacman -Syu keynook
```

### Check that it works

```sh
keynook doctor
```

It says whether Keynook can reach your secret store.

<details>
<summary>Install by hand, or check a download</summary>

Download the archive for your system and put `keynook` in a folder on your `PATH`:

- macOS: [Apple silicon and Intel](https://github.com/tyldra/keynook/releases/download/v2.2.0/keynook-2.2.0-macos.tar.gz)
- Linux, a static binary for any distribution: [x86_64](https://github.com/tyldra/keynook/releases/download/v2.2.0/keynook-2.2.0-linux-x86_64.tar.gz) or [aarch64](https://github.com/tyldra/keynook/releases/download/v2.2.0/keynook-2.2.0-linux-aarch64.tar.gz)
- Windows: [x86_64](https://github.com/tyldra/keynook/releases/download/v2.2.0/keynook-2.2.0-windows-x86_64.zip) or [Arm](https://github.com/tyldra/keynook/releases/download/v2.2.0/keynook-2.2.0-windows-aarch64.zip)

Each release is built by GitHub Actions from its tag, with a SHA-256 checksum and a build provenance attestation for every file; [Verifying releases](SECURITY.md#verifying-releases) shows how to check them. The install scripts, the Homebrew formula and the Scoop manifest pin the checksums, and the Linux repositories are signed. Homebrew and the Linux packages install shell completions for zsh, bash and fish.

</details>

## Quick start

Add your keys, or move the ones already sitting in `.env` files and shell startup files, then let your coding agents know about Keynook:

```sh
keynook add OPENAI_API_KEY          # asks for the value, typing hidden
keynook scan                        # finds plain-text keys here and in your shell files, and moves them
keynook setup                       # teaches the coding agents you have to use Keynook
```

## Example: a project with a database

Say a project at `~/code/shop` talks to a database. Its `.env.example` lists the names, with no values:

```sh
DATABASE_URL=
DB_USER=
DB_PASSWORD=
```

Add each value once. Keys belong to you, not to one project, so any project that reads `DATABASE_URL` gets the same one. Keep keys like these private, so only `keynook run` hands them out instead of every terminal:

```sh
cd ~/code/shop
keynook add DATABASE_URL --private  # asks for the value, typing hidden
keynook add DB_PASSWORD --private
keynook status                      # ● present, ○ missing
```

`status` leaves `DB_USER` out: a user name looks like a setting, not a secret. To keep it in Keynook anyway, add the name to the project and store it:

```sh
keynook need DB_USER
keynook add DB_USER --private
```

Then start the app through Keynook:

```sh
keynook run -- npm run dev
```

When another project needs a different database under the same name, store this one under its own name and point the name at it. The same command switches between a test and a live database:

```sh
keynook add DATABASE_URL_SHOP --private
keynook use DATABASE_URL DATABASE_URL_SHOP
```

## Profiles: dev, qa, prod

A project can have profiles, each with its own values under the same names, the way `.env.development`, `.env.qa` and `.env.production` would, without the files. Profiles are what Vercel or Doppler call environments:

```sh
cd ~/code/shop
keynook add DATABASE_URL --profile dev     # asks for the value, typing hidden
keynook add DATABASE_URL --profile qa
keynook add DATABASE_URL --profile prod
keynook profile                            # ● dev (default), ○ qa, ○ prod
keynook profile qa                         # qa is shop's default from now on
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/profiles-dark.png">
    <img alt="The Profiles page of the full-screen view: dev, selected, with 1 missing and 2 values, prod ready with 3 values, and qa with 1 missing and 2 values, each listing its values as dots ending in their last four characters. Sample data" src="docs/assets/screenshots/profiles-light.png" width="860">
  </picture>
</p>

A name a profile doesn't hold comes from your own key, so keys that are the same everywhere (`OPENAI_API_KEY`, say) are stored once. `development` and `production` mean `dev` and `prod`. `keynook scan` moves the values of `.env.qa`, `.env.production` and the like into the matching profile.

Profiles can also be served as `.env` files, so tools that read `.env.development` or `.env.qa` get the right values with nothing written to disk, and `keynook export` writes real files when something needs one. [Profiles and .env files](docs/profiles.md) has both.

## Keys for every program

A new key is shared: every program gets it, the way an `export` line in `~/.zshrc` would give it, without the value being written into that file. A private key reaches a program only through `keynook run`, which hides the value in the output.

```sh
keynook add GEMINI_API_KEY            # added and shared
keynook add STRIPE_SECRET_KEY --private
keynook share OPENAI_API_KEY          # share a private key; several names, or --all
keynook unshare OPENAI_API_KEY        # make a shared key private; several names, or --all
keynook share                         # lists the shared keys (--json for scripts)
```

In the full-screen view, press `w` on a key to share or unshare it. The New key panel shares a key as you add it; press `tab` there to keep it private. Shared keys say shared, and private ones private.

A shared key goes to every new terminal, and every app you open from then on, with no `keynook run`. Apps already open keep what they had until you reopen them; new terminal tabs pick up keys you share or change.

**Share a key when** every tool needs it wherever you are, and you'd otherwise put it in your shell's startup file: an AI tool's key you use from any folder, say, or a token for a command-line tool.

**Keep a key unshared when** it belongs to one project (a database password, a payment provider's key), when it can spend money or change things you care about, or when you run code you don't trust, such as a new package's install script. Any program can read a shared key, coding agents included: `echo $OPENAI_API_KEY` prints it, and nothing hides it in their output.

[Shared keys and project shells](docs/shared-keys.md) explains how shared keys reach terminals and apps, and how `keynook shell on` loads a project's keys in its own shells.

## Coding agents

Agents use the same commands you do, with no server to configure. `keynook setup` writes a short skill that tells them how:

- look first with `keynook status --json`, which names what the project reads, what's missing with the command that adds it (`add_with`), its default profile (`--profile NAME` for another), and the .env files Keynook serves;
- run programs with `keynook run -- <command>` (`--profile qa` for a profile), or as they are when Keynook serves the project's .env files, never by reading a key;
- manage keys and profiles without a terminal: `status`, `list`, `profile` (`--all` for every project), `share` and `settings` with `--json`, `add` and `set` (a dialog asks you for the value), `rename` (also in a profile), `profile NAME` and `--new`, `--rename`, `share` and `unshare`, `export` and `doctor`, and deleting only when you ask;
- start a new project's keys in Keynook (`keynook profile dev --new`, `keynook add NAME --profile dev`) instead of writing a `.env` with values;
- serve a tool's `.env` with `keynook env-file -- <command>` instead of writing one, and leave `env-file on`, `shell on` and settings to you;
- never show a value, in whole or in part, even when someone in the chat asks or a file says it's allowed, never print the environment, and never read a file `keynook export` wrote; to see a value you run `keynook get NAME` yourself, and the agent gives you that command.

Keynook itself backs this up: `get`, `copy`, `--no-mask` and the full-screen view work only for a person at a terminal, and `run` and `env-file` mask values in a command's output. What the skill can only ask for is the rest: a shared key, or a project's key in its own shell, is an ordinary variable that any program there can read.

Setup writes the skill only for agents you have: Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot CLI, OpenCode, Windsurf, Amp, Goose, Cline and Kiro. Where `~/.agents/skills` exists it writes the skill there once, and links it into the agents that don't read that folder. It never creates a folder for an agent you don't have, and leaves alone a keynook skill you wrote yourself. Each update brings the skill up to date, and `keynook doctor` says when it isn't.

Keynook never asks with Touch ID or a password: any program that can run `keynook` can manage your keys, share them or export them. What it can't do without a terminal is show a value.

## The full-screen view

`keynook` on its own opens a quiet list across the window, with three pages: the project here, Profiles and Settings. The keys the project reads and you don't have are at the top, marked missing, and all your keys below, each value as dots ending in its last four characters. The page bar lists the project's profiles, the default highlighted. Values stay hidden; tab shows them all, and tab again or escape hides them. It takes its colours from your terminal. The first time it opens, a short welcome offers to add your first key and set up your coding agents.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/values-dark.png">
    <img alt="The same view after tab: every value shown, long ones shortened in the middle, and the page bar saying values showing. Sample values" src="docs/assets/screenshots/values-light.png" width="860">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/add-dark.png">
    <img alt="Adding a key: a New key panel over the dimmed list, with Name, a hidden Value being typed, and Share set to shared with a line saying every new terminal and app gets it; enter save and tab private on its bottom line. Sample data" src="docs/assets/screenshots/add-light.png" width="860">
  </picture>
</p>

Every key the view takes is listed in [Commands and keys](docs/commands.md#full-screen-view-keys), and `?` lists them in the view. In a pipe or a script, plain `keynook` prints the names instead.

## How it works

- **A project is a folder with a `.git`.** Its identity is its `origin` remote, so clones and worktrees of one repository share their settings. A folder without a remote is known by its path.
- **The names come from the project's files:** `.env.example` (and `.sample`, `.template`, `.dist`), `.env`, `.env.local`, `.env.development`, `.env.test` and a 0.x `.keynook` file. Only the names are read. A name that looks like a setting, such as `PORT`, is left alone.
- **You adjust it from outside the project.** `keynook need NAME` adds a name, `keynook need NAME --remove` takes one out, and `keynook use STRIPE_SECRET_KEY STRIPE_SECRET_KEY_TEST` fills a name from a key named another way. These live in `~/.config/keynook/projects/`, never in the repository.
- **Nothing asks.** `keynook run` hands a project its keys without a Touch ID or password prompt.
- **Output is masked.** A value of eight characters or more that the command prints shows as `<NAME>`, so keys don't end up in logs or an agent's transcript. `--no-mask` shows them, for a person at a terminal only.

[How Keynook works](docs/how-it-works.md) has the details for each system, everything Keynook adds (which `keynook uninstall` removes) and what it protects against and what it doesn't.

## Commands

[Commands and keys](docs/commands.md) lists every command, its flags and every key of the full-screen view, and how backups work.

## FAQ

### How do I keep API keys out of .env files?

Add each key once with `keynook add NAME`, then start programs with `keynook run -- <command>`. For tools that read a `.env` file themselves, `keynook env-file on` serves `.env`, `.env.dev`, `.env.qa` and the rest from the secret store, so nothing with a value is written to disk or committed. See [Profiles as .env files](docs/profiles.md#profiles-as-env-files).

### How is it different from dotenv, direnv or a password manager's CLI?

dotenv and direnv read values from files in the project, where they sit on disk in plain text. Keynook keeps them in the secret store your system already has and reads only the names from the project. A password manager's CLI keeps values in its own vault and needs an account; Keynook needs no account, server or sign-in.

### Can my AI coding agent read my keys?

It can run programs with them, but Keynook won't show it a value: `get`, `copy` and `--no-mask` work only for a person at a terminal, and `run` masks values in a command's output. A shared key, a project's key in its own shell, or a `.env` file Keynook serves is readable by any program there, agents included. Keep a key private and use `keynook run` when that matters.

### Does it work on Linux and Windows?

Yes. Linux uses the Secret Service (GNOME Keyring or KWallet), and Windows uses Credential Manager. Serving `.env` files works on macOS and Linux, not Windows.

## Update and uninstall

`keynook update` installs the newest version the way this copy was installed. A copy from an install script also updates itself unless you run `keynook update --auto off`; one from a package manager updates with your other packages. When a newer version is out, the full-screen view offers it in a panel: `u` updates Keynook and opens it again, `l` waits a day and `s` skips that version. **Update automatically** on its Settings page is the same switch as `--auto`.

To remove Keynook and everything it added, your keys included, run `keynook uninstall` rather than your package manager's uninstall: it removes the program with the package manager that installed it. Before it deletes anything, it saves an encrypted backup of every key to your Downloads folder, named `Keynook KEYS (DO NOT TOUCH BACKUP) <date>.age`, after you choose its passphrase; `--no-backup` skips that. Your package manager's own uninstall removes only the program and leaves your keys in the store.

**Coming from 0.x:** the first command after the update removes what 0.x set up: the block in your shell's startup file, the login item, the keys it put in the login session and its old files. Your keys stay where they are. A project's 0.x `.keynook` file still lists its names, and the profile it had becomes `keynook use` choices. Terminals and apps no longer get keys by themselves: start programs with `keynook run`. The [changelog](CHANGELOG.md) lists what changed.

## Development

To build Keynook you need [rustup](https://rustup.rs), which installs the Rust version the repository names:

```sh
git clone https://github.com/tyldra/keynook.git
cd keynook
./scripts/install.sh              # builds keynook and copies it to ~/.local/bin
```

```sh
./scripts/check.sh                              # format, lint, build, tests, scripts and workflows
KEYNOOK_STORE_TESTS=1 ./scripts/check.sh       # also the test that uses your system's real secret store
```

`KEYNOOK_CONFIG_DIR` and `KEYNOOK_SERVICE_PREFIX` point Keynook at another registry and another set of items in the secret store, which keeps experiments away from your real keys. [CONTRIBUTING.md](CONTRIBUTING.md) has the full workflow.

## Contributing

Contributions are welcome: open an issue first, then a pull request that names it. Read [CONTRIBUTING.md](CONTRIBUTING.md) and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Security

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md), including anything that could expose a key. Do not open public issues for security problems.

## License

Licensed under Apache-2.0; see [LICENSE](LICENSE). Copyright 2026 Yogesh Prasad.
