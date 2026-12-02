<h1 align="center">Keynook</h1>

<p align="center">
  <strong>API key manager for the terminal, backed by your system's secret store</strong>
</p>

<p align="center">
  <a href="https://github.com/tyldra/keynook/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/tyldra/keynook/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue.svg"></a>
  <img alt="macOS 15 or later, Linux and Windows" src="https://img.shields.io/badge/runs%20on-macOS%2015%2B%20%7C%20Linux%20%7C%20Windows-black.svg">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#what-its-for">Uses</a> ·
  <a href="#choose-where-each-key-goes">Scopes</a> ·
  <a href="#projects-and-profiles">Projects</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/keys-dark.png">
    <img alt="Keynook's full-screen view: eleven keys with the last four characters of each value, where each goes (everywhere, shells or on demand), and Stripe and database keys with dev and prod values, the dev profile on" src="docs/assets/screenshots/keys-light.png" width="880">
  </picture>
</p>

---

Keynook keeps your API keys in your system's own secret store and gives them to the programs that need them: your shells, the apps you open, or only the one command you name. The store is the login Keychain on macOS, the Secret Service (GNOME Keyring or KWallet) on Linux and Credential Manager on Windows. The values never sit in a dotfile, and Keynook doesn't print one unless you ask.

Run `keynook` on its own for a full-screen manager in your terminal, or use the commands below in scripts.

Install it with one command, or with Homebrew, Scoop, APT, DNF, APK or pacman ([below](#install)), then run `keynook`: the first run connects your terminals and apps and helps you bring your keys in.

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

Keynook runs on macOS 15 or later (Apple silicon and Intel), on Linux (x86_64 and aarch64) and on Windows (x86_64 and Arm).

**macOS and Linux:**

```sh
curl -fsSL https://github.com/tyldra/keynook/releases/latest/download/install.sh | sh
```

**Windows**, in PowerShell or the command prompt:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/tyldra/keynook/releases/latest/download/install.ps1 | iex"
```

Both check the download against its checksum and install for you alone, without `sudo` or an administrator: in `~/.local/bin`, or in `%LOCALAPPDATA%\Programs\keynook`, which the Windows script adds to your `Path`. Set `KEYNOOK_INSTALL_DIR` for another folder, and `KEYNOOK_NO_MODIFY_PATH` to leave `Path` alone.

### With a package manager

**Homebrew** (macOS and Linux):

```sh
brew install tyldra/tools/keynook
```

**Scoop** (Windows):

```powershell
scoop bucket add tyldra https://github.com/tyldra/scoop-bucket
scoop install keynook
```

The Linux packages come from Tyldra's signed repositories, so your system's updates keep Keynook current.

**Debian and Ubuntu:**

```sh
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://tyldra.github.io/packages/tyldra.asc | sudo tee /etc/apt/keyrings/tyldra.asc >/dev/null
curl -fsSL https://tyldra.github.io/packages/tyldra.sources | sudo tee /etc/apt/sources.list.d/tyldra.sources >/dev/null
sudo apt update && sudo apt install keynook
```

**Fedora:**

```sh
sudo curl -fsSLo /etc/yum.repos.d/tyldra.repo https://tyldra.github.io/packages/tyldra.repo
sudo dnf install keynook
```

**Alpine:**

```sh
sudo wget -qO /etc/apk/keys/tyldra.rsa.pub https://tyldra.github.io/packages/tyldra.rsa.pub
echo https://tyldra.github.io/packages/apk | sudo tee -a /etc/apk/repositories
sudo apk add --update-cache keynook
```

**Arch** (paru and yay read the same repository):

```sh
curl -fsSL https://tyldra.github.io/packages/tyldra.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key F550290DB0509814E00CA76DA6A710A98814BB40
curl -fsSL https://tyldra.github.io/packages/tyldra.conf | sudo tee -a /etc/pacman.conf >/dev/null
sudo pacman -Syu keynook
```

On Linux, Keynook needs a Secret Service, which GNOME and KDE desktops run: GNOME Keyring or KWallet. On a system without one, install `gnome-keyring`; `keynook doctor` says when it can't reach one.

### By hand

Each [release](https://github.com/tyldra/keynook/releases/latest) has an archive with the program for each system: one for every Mac, a static binary for any Linux distribution (x86_64 or aarch64), and one for Windows (x86_64 or Arm). Put `keynook` in a folder on your `PATH`.

### After installing

Run `keynook`. The first time, it offers to connect your terminals (one marked line in your shell's startup file, `~/.zshrc` for example, that loads Keynook's own shell file) and the apps you open after login; with no keys yet, the list offers to bring them in: from a startup file that sets them in plain text, a `.env`, `.json` or `.csv` file, or one at a time. `keynook setup` does the connecting without the full-screen view.

Would you rather Keynook left `~/.zshrc` alone? Untick Terminals (or run `keynook setup --no-terminals`). On macOS and Linux, terminal apps you open after login still get the keys that go everywhere, through the login item, like any other app. A changed key reaches them only after you quit and reopen the terminal app, and keys for shells only need the line.

To remove Keynook and everything it added or changed, your keys included, run `keynook uninstall` (or Settings › Uninstall Keynook… in the full-screen view) rather than your package manager's uninstall: it removes the program with the package manager that installed it, and that manager's bucket, tap or repository once nothing else installed needs it. `keynook export keys.env` saves your keys first.

Each release is built by GitHub Actions from its tag, never on a laptop, each archive on its own system, where it is also run before it is published. Each comes with a SHA-256 checksum and a build provenance attestation; the release notes show how to check both. The install scripts, the Homebrew formula and the Scoop manifest pin the checksums; the Linux repositories are signed. Homebrew and the Linux packages install shell completions for zsh, bash and fish.

To build it yourself instead, you need [rustup](https://rustup.rs), which installs the Rust version the repository names:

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

## Features

| Feature | What it does |
| --- | --- |
| **Your system's secret store** | Values live in the login Keychain, the Secret Service or Credential Manager, never in a dotfile. |
| **Every shell** | New zsh, bash and PowerShell terminals have your keys, and open ones pick up a change at their next command. |
| **Apps** | VS Code, Cursor and the other apps you open after login get the keys that go everywhere (macOS and Linux). |
| **Scopes** | Each key goes everywhere, to shells only, or only to commands that name it. |
| **One command** | `keynook run --only NAME -- CMD` passes one key, read fresh from the store. |
| **Projects** | A `.keynook` file lists the names a project reads; they load when you `cd` in, once you allow it. |
| **Profiles** | dev, prod or your own decide which value fills a name: for a command, a terminal, a folder or everywhere. |
| **Full-screen manager** | Add, search, copy, change and import keys in the terminal, with the keyboard or the mouse. |
| **Import and export** | From and to `.env`, `.json` and `.csv`, and from a shell startup file. |
| **Hidden values** | Only the last four characters of a long value show until you ask, and a copied value clears from the clipboard. |
| **Checks** | `keynook doctor` checks every step and finds keys still in plain text, with a fix for each problem. |
| **Signed updates** | Copies from Homebrew or the install script update themselves, only to releases the maintainers signed. Others update through the package manager that installed them. |
| **Clean removal** | `keynook uninstall` removes everything Keynook added, then the program. |

## What it's for

- **MCP servers without keys in their config.** An MCP config usually wants the key written into its `env`, in a file that ends up in dotfiles, backups or a repository. Start the server through Keynook instead, and the config holds only the name:

  ```json
  {
    "mcpServers": {
      "github": {
        "command": "/opt/homebrew/bin/keynook",
        "args": ["run", "--only", "GITHUB_TOKEN", "--", "npx", "-y", "@modelcontextprotocol/server-github"]
      }
    }
  }
  ```

  Give the full path to `keynook`, since apps don't search your shell's `PATH`. In Claude Code, a project's `.mcp.json` can also say `"env": {"GITHUB_TOKEN": "${GITHUB_TOKEN}"}`, which Claude Code fills from the terminal it started in.
- **CLIs and SDKs that look for a key in the environment.** `gh` reads `GH_TOKEN`, the OpenAI and Anthropic SDKs read `OPENAI_API_KEY` and `ANTHROPIC_API_KEY`, and the AWS, Stripe and Vercel CLIs read theirs. Every new terminal has them, with no login step and no value in `~/.zshrc`.
- **Editors and apps.** On macOS and Linux, keys that go everywhere reach VS Code, Cursor, Zed and the other apps you open after login, so extensions that read environment variables find them. The `shells` scope keeps a key out of apps. On Windows, apps don't get keys (see [On Linux and Windows](#on-linux-and-windows)); start one from a terminal, or through `keynook run`, to give it keys.
- **One safe place for keys, even if you use nothing else.** Move them out of plain-text `export` lines and `.env` files into your secret store. Copy one to a clipboard that clears itself, press tab in the full-screen view to read them, and export a backup to bring them to a new computer.
- **Projects with dev and prod values.** A project's `.keynook` file lists the names its programs read. Your code reads `STRIPE_SECRET_KEY` and `keynook profile prod` decides which value it gets. See [Projects and profiles](#projects-and-profiles).
- **AI coding agents and chats: share names, not values.** Tell an agent to use `OPENAI_API_KEY`, or to run a command with `keynook run --only OPENAI_API_KEY`, without pasting the key into the chat. An agent that runs commands in your shell can still read any key that shell has, or run `keynook get`. On-demand keys aren't in the shell, but Keynook doesn't stop an agent that sets out to read one.
- **Change a key in one place.** `keynook set NAME`, or `e` in the full-screen view, changes it for every new terminal and app, instead of every file that had a copy.

## The screen

`keynook` with no command opens a full-screen view of your keys in the terminal. It takes its colours from your terminal's theme, dark or light, and shows only the last four characters of a long value until you press tab. Tab shows every value in the list, tab again hides them, and the view always opens with them hidden.

<table>
  <tr>
    <td align="center" width="50%">
      <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/profiles-dark.png">
    <img alt="The Profiles page: dev, on everywhere, puts STRIPE_SECRET_KEY_DEV and DATABASE_URL_DEV in the names they fill; prod has the PROD keys; New profile" src="docs/assets/screenshots/profiles-light.png" width="420">
  </picture><br>
      <sub>Profiles (p): turn one on, put keys in, rename or delete</sub>
    </td>
    <td align="center" width="50%">
      <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/settings-dark.png">
    <img alt="Settings: terminals and the login item, the profile everywhere, how long the clipboard keeps a value, the accent colour, automatic updates, and Uninstall Keynook" src="docs/assets/screenshots/settings-light.png" width="420">
  </picture><br>
      <sub>Settings (,): where keys go, the clipboard, updates and uninstall</sub>
    </td>
  </tr>
</table>

The header names the profile on (◆ dev), where it was chosen and the project you're in; while prod is on, the whole header turns red. A key you put in a profile sits under the name it fills, with ◆ on the one in use here. A line under the keys says what the selected one does, and the keys that work now run along the bottom.

| Press | To |
| --- | --- |
| `↑` `↓`, or `j` `k` | Move |
| `/` | Search |
| enter, or double-click | Copy the selected key; the clipboard clears itself |
| tab | Show or hide every value |
| space, or right-click | List the selected key's actions |
| `a` | Add a key |
| `e`, `s`, `r`, `d` | Give the selected key a new value, choose where it goes, rename it, delete it (asks first) |
| `←` `→` | Fold or open a name's profile keys |
| `p` | Open Profiles |
| `i`, `x` | Import from, or export to, a `.env`, `.json` or `.csv` file |
| `c` | Run the same checks as `keynook doctor` |
| ctrl k | Find any command or key by typing part of its name |
| `U` | Open the update dialog, when a new version is out |
| `,` | Open Settings |
| `?` | List every key |
| `q` | Quit. Escape only goes back |

- **Adding a key** asks for its name, value, where it goes and its profile: none, or one of yours (prod saves `NAME_PROD` and puts it in prod). Values are typed or pasted hidden. Tab, enter and the down arrow move on, the left and right arrows choose, ctrl s adds from anywhere, and enter alone never adds a key from the options.
- **Profiles** lists each profile, the keys in it and which one is on. Enter switches to it for this folder or everywhere, listing the names that change first. `n` makes a profile, `r` renames one, `d` deletes one (its keys stay, as keys of their own), `a` puts a key in and `t` takes one out.
- **Settings** has Terminals (the marked line in your shell startup file), Open at login (the login item, Run at logon on Windows), the profile everywhere, how long a copied value stays on the clipboard, the accent colour (your terminal's own, blue, violet or pink, each made readable on your terminal's background) and automatic updates, then Check for updates and Uninstall Keynook….
- **A new version** opens a dialog once: Update now installs it and opens Keynook again.
- **The mouse** works too: click a key, a button, an option or a hint, scroll a list, or click the profile in the header to open Profiles.

In a pipe or a script, plain `keynook` prints the list instead.

## Commands

| Command | What it does |
| --- | --- |
| `keynook add NAME` | Store a new key. Asks with your typing hidden; also takes a pipe (`pbpaste \| keynook add NAME`) or `--paste`. `--scope` says where it goes; `--profile prod` stores it as `NAME_PROD`, in the prod profile |
| `keynook set NAME` | Replace a key's value, typed, piped or with `--paste`; `--profile prod` replaces the key that fills `NAME` in prod |
| `keynook scope NAME [SCOPE]` | Show or change where a key goes: `everywhere`, `shells` or `on-demand` |
| `keynook rename OLD NEW` | Rename a key and keep its value |
| `keynook remove NAME` | Delete a key from the secret store and from apps. Asks first; `--yes` doesn't |
| `keynook import FILE` | Add keys from a `.env`, `.json` (`{"NAME": "value"}` or a list of name and value objects) or `.csv` (name,value rows) file, a shell startup file or `-` for standard input. `--only NAME` for some, `--scope` for where they go, `--dry-run` to look first |
| `keynook export FILE` | Write your keys to a `.env`, `.json` or `.csv` file, created readable only by you. `--only NAME` for some, `--force` to replace a file |
| `keynook`, `keynook ui` | The full-screen manager; in a pipe or script, plain `keynook` prints the list |
| `keynook list` | Each key, a hint to recognise its value, and where it goes. `--show` prints the full values instead; `--json` for scripts |
| `keynook get NAME` | Print one value for a script: `$(keynook get NAME)`. `--reveal` prints it in the terminal |
| `keynook copy NAME` | Copy a value to the clipboard; it clears after 45 seconds, or the time chosen in Settings or with `--clear-after` |
| `keynook run -- CMD` | Run one command with your keys, read fresh from the secret store, plus the allowed project's names. `--only NAME` reads just that key, on top of what the command inherits from your shell; `--profile prod` fills each `NAME` from `NAME_PROD`; `--no-project` leaves the project's names out |
| `keynook env` | Write the keys as shell exports, or with `--format` as `powershell`, `dotenv` or `json`. `--only NAME` for some; `--profile prod` and `--project` add those names |
| `keynook project` | Show the project here, its profile and the key that fills each name. `project init NAME…` starts a `.keynook` and allows it; `--profile dev` adds a profile |
| `keynook allow`, `keynook deny` | Let the project here load its names in this folder, or stop it |
| `keynook profile [NAME]` | Show or switch the project's profile, like `dev` or `prod`; `--here` switches only this terminal, `--global` every terminal and app, and `--reset` undoes it |
| `keynook profiles` | List your profiles and the keys in each; `new`, `rename` and `delete` change them, `put KEY PROFILE` puts a key in one (`--fills NAME` for a key named another way) and `take KEY` takes it out |
| `keynook publish` | Give apps you open next exactly the keys whose scope includes apps |
| `keynook doctor` | Check the registry, the secret store, apps, the login item, the shell and plain-text copies, with a fix for each problem |
| `keynook update` | Install the newest Keynook with the package manager that installed it (Homebrew, Scoop, APT, DNF or APK; on Arch, `pacman -Syu` does), or a signed download for a copy from the install script or by hand. `--check` only says whether one is out. A copy from Homebrew or the install script installs new versions by itself unless you turn that off with `--auto off` or in Settings |
| `keynook news` | Messages from the maintainers that apply to this computer, such as steps after a change. Keynook reads them from a signed file in this repository with its update check and shows a new one after a command, at most once a day |
| `keynook setup` | Connect new terminals (one marked line in your shell's startup file that loads Keynook's shell file; see [How it works](#how-it-works)) and install the login item. `--no-terminals` or `--no-apps` for one |
| `keynook uninstall` | Remove everything Keynook added or changed, your keys included, then Keynook itself, with the package manager that installed it. Asks first; `--yes` doesn't |
| `keynook init zsh` | The shell code itself, for people who load it their own way: `zsh`, `bash` or `powershell` |
| `keynook agent` | `install`, `uninstall` or `status` of the login item that runs `keynook publish` at each login: a LaunchAgent on macOS, an autostart entry on Linux, a logon task on Windows |

Key names are environment variable names: uppercase letters, digits and underscores. Keynook refuses names the system relies on, such as `PATH`, `HOME` and anything starting with `DYLD_`.

## On Linux and Windows

Keynook works the same way on all three systems: the same commands, the same full-screen view, the same scopes, projects and profiles. What differs is where it keeps things (see [How it works](#how-it-works)), and two things apps get:

- **Linux** keeps keys in the Secret Service, so your login keyring has to be unlocked, as it is after a desktop login. Apps get keys through the systemd user environment; without a systemd user session, as in many containers and WSL, only terminals and `keynook run` do. `keynook doctor` says which applies.
- **Windows** keeps keys in Credential Manager and connects PowerShell. Apps don't get keys there, because the only environment Windows gives every new app is stored in the registry in plain text. A key that goes everywhere reaches every new PowerShell window and `keynook run`; an app you start from either gets it too. The login item, Run at logon in Settings, looks for a new version at each logon.

## Choose where each key goes

Every program that has a key in its environment can read it, and passes it on to every program it starts. Give each key the smallest scope that works:

| Scope | Shells | Apps | `keynook run --only NAME`, `get`, `copy` |
| --- | --- | --- | --- |
| `everywhere` (default) | yes | yes, except on Windows | yes |
| `shells` | yes | no | yes |
| `on-demand` | no | no | yes |

`keynook add NAME --scope shells` sets it for a new key, and `keynook scope NAME on-demand` changes it later. Narrowing a scope takes the key out of the login session and out of the shell you ran it in; apps that are already running keep the copy they started with until you restart them.

## Projects and profiles

A project lists the names its programs read in a `.keynook` file at its root. The file holds names only, so you commit it, and everyone with Keynook and keys of those names gets them.

```sh
cd ~/code/shop
keynook project init STRIPE_SECRET_KEY DATABASE_URL OPENAI_API_KEY --profile dev --profile prod
keynook add STRIPE_SECRET_KEY --profile dev     # stored as STRIPE_SECRET_KEY_DEV
keynook add STRIPE_SECRET_KEY --profile prod    # stored as STRIPE_SECRET_KEY_PROD
```

```ini
# .keynook
STRIPE_SECRET_KEY
DATABASE_URL
OPENAI_API_KEY

[dev]
[prod]
DATABASE_URL = NEON_PROD_URL
```

Your code reads `STRIPE_SECRET_KEY` whichever profile is on. With `prod` on, the key you put in prod for it, `STRIPE_SECRET_KEY_PROD`, fills it, and a name with no key in prod, like `OPENAI_API_KEY`, gets the plain key. A `NAME = KEY` line under a profile fills a name from a key named any other way. The first profile is the default; a file without profiles uses `dev`.

- **Terminals load the project when you `cd` in**, after you allow it once with `keynook allow`. Leaving the folder drops its names and keeps your other keys. Keynook asks again after the file changes, so a repository you clone can't ask for your keys by itself: read the file, then allow it. `keynook deny` stops it.
- **`keynook profile prod`** switches the profile for that folder, and terminals in it switch at their next command. `keynook profile` on its own shows each name and the key that fills it, with the command that adds a missing one.
- **Switch at the level you need.** The narrower choice wins, and every open terminal picks up a switch at its next command:

  | Command | Switches |
  | --- | --- |
  | `keynook run --profile prod -- …` | One command |
  | `keynook profile prod --here` | This terminal, so one terminal can run the app on dev while another runs it on prod |
  | `keynook profile prod` | Every terminal in this project's folder |
  | `keynook profile prod --global`, or Profile everywhere in Settings | Every terminal in every folder, and the apps you open from now on |

  `--reset` with `--here`, with nothing, or with `--global` undoes that level.
- **`keynook run`** passes the project's names too, so a `package.json` script such as `"dev": "keynook run -- next dev"` also works from an editor's task runner or any script, with no shell set up. `keynook run --profile prod -- …` picks a profile for one command, in a project or not.
- **Apps you open from the Dock, the Finder or your desktop's launcher** get keys from the login session, which is one for the whole computer (on macOS and Linux; Windows apps get none). They follow the profile on everywhere: with prod on, an app reads `STRIPE_SECRET_KEY` and gets the `STRIPE_SECRET_KEY_PROD` value. Quit and reopen an app after a switch, since a program reads its environment when it starts. A key kept to shells stays out of apps whatever its profile keys say, and apps never see a project's own names or profile. A program the project starts through `keynook run`, such as a `package.json` script, an editor task or a launch configuration, gets them, and so does anything you start from an editor's built-in terminal.
- **Your profiles are yours to shape.** You start with dev and prod. `keynook profiles new staging`, `rename` and `delete`, or the Profiles page (`p` in the full-screen view), change them. Deleting a profile keeps its keys, as keys of their own.
- **A key is in a profile only when you put it there.** `keynook add NAME --profile prod` stores `NAME_PROD`, puts it in prod and keeps it to commands that name it, so a production key never sits in every shell. `keynook profiles put KEY prod` puts a key you already have in, and `keynook profiles take KEY` takes it out. A name alone never decides: `API_KEY_21ST_DEV` stays a key of its own until you put it in dev. Keys that already filled a name through a `_DEV` or `_PROD` ending when you updated stay in that profile.

## How it works

- **Values** live in your system's secret store, one item per key named `keynook.NAME`:
  - **macOS:** generic passwords in the login Keychain, read and written through `/usr/bin/security`. Items are trusted by that program, so reading never prompts, even though a self-built `keynook` gets a new code signature on every build. Values reach `security` on stdin, not in its arguments.
  - **Linux:** items in the Secret Service's default collection (your login keyring), labelled `Keynook: NAME`, reached over D-Bus.
  - **Windows:** generic credentials in Credential Manager, kept on this computer only.
- **Profiles** and the keys in each are listed in `profiles.json` next to the keys list, written the first time a key or profile changes.
- **Names** and scopes are listed in `~/.config/keynook/keys` (`%APPDATA%\keynook\keys` on Windows), one per line, readable only by you. It holds no values.
- **Apps** get keys from the session environment, which every app opened afterwards inherits. `keynook publish` fills it with the keys whose scope is `everywhere` and takes the others out, and the login item runs that at each login. Apps already running keep the values they started with.
  - **macOS:** the launchd session (`launchctl setenv`).
  - **Linux:** the systemd user manager's environment (`systemctl --user set-environment`), which the desktop session and programs started through it inherit. Without a systemd user session, as in many containers and WSL, apps don't get keys; terminals and `keynook run` still do.
  - **Windows:** apps don't get keys. The only session environment Windows has is kept in the registry, in plain text, so Keynook leaves it alone. Start an app from a terminal, or with `keynook run`, to give it keys.
- **Shells** load Keynook's own shell file through one marked block that `keynook setup` adds to the shell's startup file:

  | Shell | Startup file | Shell file |
  | --- | --- | --- |
  | zsh | `~/.zshrc` | `~/.config/keynook/shell.zsh` |
  | bash | `~/.bash_profile` on macOS, `~/.bashrc` on Linux | `~/.config/keynook/shell.bash` |
  | PowerShell | `$PROFILE` | `%APPDATA%\keynook\shell.ps1` |

  ```sh
  # >>> keynook >>>
  [ -r ~/.config/keynook/shell.zsh ] && source ~/.config/keynook/shell.zsh
  # <<< keynook <<<
  ```

  The shell file runs `keynook env` before the first command, and again whenever keys or profiles change, in that terminal or any other (Keynook rewrites `changed` in its folder, which each terminal checks before a command), and when you enter or leave an allowed project. A separate program can't change the shell that started it, so this is how every terminal stays current. Keynook rewrites the file when a new version changes it, so the startup file is written once. The block does nothing when the file is gone.
- **Updates.** Keynook asks GitHub for its newest release at most once an hour, in the background after a command you type in a terminal, and at each login through the login item. What happens next depends on how you installed it, which Keynook reads from the receipt left by whoever did:

  | Installed with | A new version |
  | --- | --- |
  | Homebrew (`tyldra/tools`), or the install script | Installs by itself, and the next command says so. Turn it off in Settings or with `keynook update --auto off` |
  | An archive, by hand | Keynook tells you, and `keynook update` replaces it |
  | Scoop, APT, DNF, APK | Keynook tells you when that manager should have it, and `keynook update` runs the manager |
  | pacman, paru or yay | Keynook tells you; `sudo pacman -Syu` (or `paru`, `yay`) installs it |
  | Nix, `cargo install`, someone else's package | Keynook tells you which tool to use, and never touches the file |

  A copy from the install script or by hand installs only an archive whose SHA-256 is in `feed/app.json`, a file the maintainers sign on their own computer after checking where the archive was built, and only when it runs as that version (and, on macOS, has Keynook's code signature). An automatic Homebrew update checks the formula against the same file. Keynook says once a day when a newer version is out; never in a pipe, a script or shell startup. `KEYNOOK_NO_UPDATE_CHECK=1` turns all of it off; it never runs when `CI` is set.

## Everything Keynook adds

`keynook uninstall` removes all of it, then the program:

| What | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Your keys | Login Keychain items named `keynook.NAME`, and their values in the launchd session | Secret Service items for `keynook.NAME`, and their values in the systemd user environment | Credential Manager entries named `keynook.NAME` |
| The key list, settings, update state, the install script's receipt, cached messages, allowed projects and shell files | `~/.config/keynook/` | `~/.config/keynook/` | `%APPDATA%\keynook\` |
| The line that connects terminals | A `# >>> keynook >>>` block in `~/.zshrc` or `~/.bash_profile` | The same block in `~/.zshrc` or `~/.bashrc` | The same block in your PowerShell `$PROFILE` |
| The login item | `~/Library/LaunchAgents/keynook.publish.plist`, and its log `~/Library/Logs/keynook.log` | `~/.config/autostart/keynook-publish.desktop` | The Task Scheduler task `Keynook\Publish` |
| The program | `brew uninstall keynook` for a Homebrew install, or the `keynook` file you installed | `brew`, `apt-get`, `dnf`, `apk` or `pacman` for those installs, or the `keynook` file you installed | `scoop uninstall` for a Scoop install, once `keynook` has ended; or the `keynook.exe` you installed, with its folder and its `Path` entry when nothing else is in it |
| Where the package manager got it | The `tyldra/tools` tap, when nothing else installed comes from it | The tap, or Tyldra's repository (its entry, signing key and downloaded lists), when no other Tyldra package is installed | The Scoop bucket, when nothing else installed comes from it |

`.keynook` files in your projects stay: they hold names only, and belong to the project.

Programs already running keep the keys they started with until you restart them.

## What Keynook protects, and what it doesn't

Keynook keeps keys out of dotfiles, shell history, scrollback and screenshots of your terminal:

- It prints a value only into a pipe or a file, or when you ask: `--reveal`, `keynook list --show`, or tab in the full-screen view, which hides them again on a second tab or when you quit.
- Values never appear in its errors.
- A copied value is marked to stay out of clipboard history: by the [nspasteboard.org](http://nspasteboard.org) markers on macOS, which clipboard managers that honour them skip, the password-manager hint on Linux, and on Windows out of clipboard history and cloud sync. It is cleared after 45 seconds, or the time chosen in Settings.
- Keynook creates files only you can read, and on macOS and Linux turns off core dumps for itself.
- `keynook export` is the exception that writes values out: in plain text, to a file only you can read. Delete it when you're done with it.

It doesn't hide keys from programs that get them, or from programs running as you. Any process in your login session can read the session environment, which is how apps get the keys, and a program you start from a shell inherits every key in that shell. While your keyring is unlocked, any program running as you can ask the Secret Service or Credential Manager for a key too. `launchctl setenv` on macOS and `systemctl --user set-environment` on Linux take the value as an argument, so it is visible in the process list, to every account on the computer, for the moment it runs. Keys with the `shells` or `on-demand` scope never go through them.

## Development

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
