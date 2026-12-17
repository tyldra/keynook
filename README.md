<p align="center">
  <img src="docs/assets/icon.png" alt="Keynook" width="128" height="128">
</p>

<h1 align="center">Keynook</h1>

<p align="center">
  <strong>API key manager that keeps your keys in your system's keychain and shares them by name with your terminals, apps, MCP servers and AI coding agents</strong>
</p>

<p align="center">
  <a href="https://github.com/tyldra/keynook/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/tyldra/keynook/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue.svg"></a>
  <a href="https://github.com/tyldra/keynook/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tyldra/keynook"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#commands">Commands</a> ·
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

Keynook is a secrets manager for developers on macOS, Linux and Windows. It keeps your API keys in your system's own secret store (the login Keychain on macOS, the Secret Service on Linux, Credential Manager on Windows) and gives them to your terminals and apps as ordinary environment variables, without writing them into any file. A key you keep private goes to one command at a time instead, through `keynook run`, which hides its value in the command's output.

It replaces the API keys you'd otherwise paste into `.env` files or shell startup files. Coding agents such as Claude Code, Codex and Cursor use the same commands, and Keynook never prints a value to them.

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

Keynook runs on macOS 15 or later (Apple silicon and Intel), on Linux (x86_64 and aarch64) and on Windows (x86_64 and Arm).

**macOS and Linux:**

```sh
curl -fsSL https://github.com/tyldra/keynook/releases/latest/download/install.sh | sh
```

**Windows**, in PowerShell or the command prompt:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/tyldra/keynook/releases/latest/download/install.ps1 | iex"
```

Or with curl, in the command prompt:

```bat
curl -fsSLo "%TEMP%\keynook-install.ps1" https://github.com/tyldra/keynook/releases/latest/download/install.ps1 && powershell -ExecutionPolicy Bypass -File "%TEMP%\keynook-install.ps1"
```

Each checks the download against its checksum and installs for you alone, without `sudo` or an administrator: in `~/.local/bin`, or in `%LOCALAPPDATA%\Programs\keynook`, which the Windows script adds to your `Path`. Set `KEYNOOK_INSTALL_DIR` for another folder, and `KEYNOOK_NO_MODIFY_PATH` to leave `Path` alone.

Then `keynook doctor` checks that Keynook can reach your secret store.

<details>
<summary>Homebrew, Scoop, APT, DNF, APK, pacman and downloads</summary>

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

**By hand:** each [release](https://github.com/tyldra/keynook/releases/latest) has an archive with the program for each system: one for every Mac, a static binary for any Linux distribution (x86_64 or aarch64), and one for Windows (x86_64 or Arm). Put `keynook` in a folder on your `PATH`.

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

### Profiles as .env files

Most tools already pick a profile by the file they read: `next dev` and `vite` read `.env.development`, `next build` and `next start` read `.env.production`, `vite --mode qa` reads `.env.qa`. Turn this on once, and Keynook keeps those files in the project, answered from the profiles, with nothing written to disk (macOS and Linux):

```sh
cd ~/code/shop
keynook env-file on     # .env, .env.dev, .env.qa, .env.prod, and .env.development and .env.production
```

The project's scripts stay as they were, with no `keynook` in them:

```json
"scripts": {
  "dev":   "next dev",
  "build": "next build",
  "qa":    "node --env-file-if-exists=.env.qa server.js"
}
```

`npm run dev` gets dev's values, `npm run build` prod's and `npm run qa` qa's, and different terminals can run different profiles at once. Each profile is a file `.env.<profile>`; dev and prod also answer as `.env.development` and `.env.production`, the names frameworks read. `.env` holds the keys the project reads that no profile fills. A new profile gets its file at once, and `keynook env-file off` removes them all.

Programs read the files as they would any `.env` file, without a prompt.

### Reading the files from any tool

A tool that reads .env files itself needs nothing. Anything else reads one with a flag or a line, and these forms also carry on when the file isn't there:

| Tool | Reads `.env.qa` with |
| --- | --- |
| Next.js, Vite, Remix, Nuxt, Astro | nothing: they read `.env.development`, `.env.production` and `--mode qa` themselves |
| Node (22.9 or later) | `node --env-file-if-exists=.env.qa app.js` |
| Bun | `bun --env-file=.env.qa app.ts` |
| Deno | `deno run --env-file=.env.qa main.ts` |
| Docker Compose | `env_file: [{ path: .env.qa, required: false }]` |
| Python, Ruby, Go, PHP | the dotenv library: `load_dotenv(".env.qa")`, `Dotenv.load(".env.qa")`, `godotenv.Load(".env.qa")` |

A program that reads only its environment, such as `psql` or `curl` typed by hand, takes its keys from `keynook run -- <command>` instead.

### Teammates without Keynook

Nothing Keynook does goes into the repository: the files are pipes on your machine, each listed in your own `.git/info/exclude`, never in `.gitignore` or a commit. A teammate without Keynook keeps their own `.env.qa`, or none, and runs the same `npm run qa`. So:

- Keep `keynook` out of shared scripts and config; use the forms above, which work with your served file, their real file or no file.
- List the names a project reads in a committed `.env.example` with no values. Keynook reads it, and it tells a teammate what to fill.

### What the files can't do

What a program prints from them isn't masked, since nothing stands between it and your terminal. For a command whose output others will see, run it as `keynook run --profile qa -- <command>`, which shows each value as `<NAME>`. A real file of the same name is left alone: move its values with `keynook scan` first.

If the project already has a `.env` with the real values, `keynook scan` moves them into your secret store instead of `keynook add`. For a tool that reads `.env` itself, such as Docker Compose, `keynook env-file -- docker compose up` serves it without writing it to disk only while the command runs, when the project's files aren't always on (macOS and Linux).

### Exporting to files

When a server, a teammate or a tool needs a real file, `keynook export` writes one. Each file is readable only by you, kept out of git when it lands in a repository, and never replaces a file Keynook serves or one already there (`--force` replaces it):

```sh
keynook export --profile dev                  # .env.dev, as keynook env-file would serve it
keynook export --profile dev --profile qa     # two profiles
keynook export --all-profiles                 # every profile of the project here
keynook export --profile dev --project shop --project api   # two projects, a folder each
keynook export OPENAI_API_KEY GH_TOKEN        # some of your own keys, in keys.env
keynook export --all --to ~/keys.env          # every key of yours, into one file
```

Files go to a new folder in Downloads unless `--to` names a folder, or for one file the file itself. The command prints the files and the names in each, never a value. Delete the files when you're done.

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

Shared keys live in your login session: a login item puts them there at each login, and Keynook updates the session as soon as you share, change, rename or delete one, so terminals and apps opened afterwards already have them. Sharing the first key also adds a marked `# >>> keynook shared keys >>>` block to your shell's startup file. When the terminal already has the current keys, the block starts no program; over SSH, or in a terminal app opened before a key changed, it asks Keynook for them. Unsharing the last key removes the block and the login item, and so does `keynook uninstall`.

### A project's keys in its own shells

To run a project's commands with no `keynook` in front, let its shells load its keys:

```sh
cd ~/code/shop
keynook shell on
```

A terminal that enters `~/code/shop` (or a folder in it) gets the project's keys, from its default profile, and loses them when it leaves; a shared key it covered goes back to its shared value. Other folders cost nothing: the shell block matches the folder with the shell's own commands and runs Keynook only on entering, leaving, or after a key or the profile changed. Only shells see these keys, not apps opened from the Dock, and any program started there, coding agents included, can read them. `keynook shell off` stops it. zsh, bash and fish; not PowerShell yet.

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

| Press | To |
| --- | --- |
| `↑` `↓`, or `j` `k` | Move |
| `←` `→` | The next or previous page |
| enter, or `c` | Copy the selected value; the clipboard clears itself. On a missing key, add its value |
| tab | Show or hide every value |
| `a`, `e`, `r`, `d` | Add a key, give it a new value, rename it, delete it (asks first). In New key, tab switches between shared and private; a profile's values are added on the Profiles page |
| `w` | Share the selected key with every terminal and app, or stop sharing it |
| `p` | Switch to the Profiles page: each project, its profiles and the values in each. Each profile says ready or how many keys it lacks. Enter makes a profile the default or copies a value; `a` adds a value to the selected profile (tab picks another of the project's profiles), `e` changes one, `r` renames a value or a profile, `d` deletes a value or a whole profile (asks first), `n` makes a profile. `p` or esc goes back to your keys |
| `[` `]` | Make the previous or next profile the project's default: what plain `keynook run` and its shells get. Every profile stays usable by name |
| `/` | Search |
| `s` | The Settings page: masking, the clipboard, loading this project's keys in its shells, checking for a newer version, a backup, and uninstalling. Enter changes or runs the selected one |
| esc | Clear the search, hide values, or go back to your keys |
| `?` | Every key it takes |
| `q` | Quit |

In a pipe or a script, plain `keynook` prints the names instead.

## How it works

- **A project is a folder with a `.git`.** Its identity is its `origin` remote, so clones and worktrees of one repository share their settings. A folder without a remote is known by its path.
- **The names come from the project's files:** `.env.example` (and `.sample`, `.template`, `.dist`), `.env`, `.env.local`, `.env.development`, `.env.test` and a 0.x `.keynook` file. Only the names are read. A name that looks like a setting, such as `PORT`, is left alone.
- **You adjust it from outside the project.** `keynook need NAME` adds a name, `keynook need NAME --remove` takes one out, and `keynook use STRIPE_SECRET_KEY STRIPE_SECRET_KEY_TEST` fills a name from a key named another way. These live in `~/.config/keynook/projects/`, never in the repository.
- **Nothing asks.** `keynook run` hands a project its keys without a Touch ID or password prompt.
- **Output is masked.** A value of eight characters or more that the command prints shows as `<NAME>`, so keys don't end up in logs or an agent's transcript. `--no-mask` shows them, for a person at a terminal only.

[How Keynook works](docs/how-it-works.md) has the details for each system, everything Keynook adds (which `keynook uninstall` removes) and what it protects against and what it doesn't.

## Commands

| Command | What it does |
| --- | --- |
| `keynook run -- CMD` | Run a command with the keys the project here needs. `--profile NAME` uses a profile; `-k NAME` adds a key; `--no-mask` shows values in the output (a person at a terminal only) |
| `keynook status` | What the project here reads and which key fills each name. `--profile NAME` for another profile; `--json` for scripts and agents, with Keynook's version; it never holds a value |
| `keynook profile [NAME]` | List the project's profiles, or make one the default. `--new` makes an empty one, `--rename NEW` renames one with its values, `--remove` deletes one and its values; `--all` lists every project's; `--json` for scripts |
| `keynook shell on\|off` | Load the project's keys in shells while they're inside it |
| `keynook env-file -- <command>` | Run a command with the project's `.env` served from a named pipe, so tools that read `.env` themselves work without the values on disk; the pipe goes when the command ends. Without a command, serves until Ctrl-C (macOS and Linux) |
| `keynook add NAME` | Store a new key and share it with every new terminal and app; `--private` keeps it for `keynook run`. Asks with typing hidden, reads a pipe, or opens a system dialog when there's no terminal; `--paste` takes the clipboard |
| `keynook set NAME` | Replace a key's value |
| `keynook rename OLD NEW` | Rename a key, keeping its value and every project that uses it. `--profile NAME` renames one in a profile |
| `keynook remove NAME` | Delete a key. Asks first; `--yes` doesn't |
| `keynook list` | Your keys. In a terminal each has a hint, its last four characters and length; in a pipe, names only. `--json` for scripts |
| `keynook copy NAME` | Copy a value to the clipboard, which clears after 45 seconds; `--profile NAME` copies a profile's. Only in a terminal |
| `keynook get NAME` | Print a value; `--profile NAME` prints a profile's. Only in a terminal |
| `keynook share NAME...` | Give keys to every new terminal and app; `--all` for every key. Alone, lists the shared keys; `--json` for scripts |
| `keynook unshare NAME...` | Stop giving keys to every terminal and app; `--all` for every shared key |
| `keynook export` | Write keys out as .env files: `NAME...` or `--all` of yours into `keys.env`, `--profile NAME` (repeatable) or `--all-profiles` as `.env.<profile>`, `--project NAME` for other projects. Into a new folder in Downloads, or `--to` a folder or file; never prints a value |
| `keynook need NAME` | Add a name the project here reads; `--remove` takes it out |
| `keynook use NAME KEY` | Fill a name in the project here from another key |
| `keynook scan` | Find keys written in plain text in the project and your shell's files and history, and move them into the store |
| `keynook settings` | Show or change masking and the clipboard |
| `keynook setup` | Teach the coding agents you have to use Keynook |
| `keynook doctor` | Check the store, plain-text keys, the agent skill and leftovers from older versions |
| `keynook update` | Install the newest version the way this copy was installed. `--check` only says whether one is out; `--auto off` stops automatic updates |
| `keynook news` | Messages from the maintainers that apply to this computer |
| `keynook backup` | Save every key, profile value and project setting in one file locked with a passphrase you choose |
| `keynook restore FILE` | Put back the keys from a backup, keeping any value you have now |
| `keynook uninstall` | Save a backup, then remove everything Keynook added, your keys included, then Keynook itself |

Key names are environment variable names: uppercase letters, digits and underscores. Keynook refuses names the system relies on, such as `PATH`, `HOME` and anything starting with `DYLD_`.

## FAQ

### How do I keep API keys out of .env files?

Add each key once with `keynook add NAME`, then start programs with `keynook run -- <command>`. For tools that read a `.env` file themselves, `keynook env-file on` serves `.env`, `.env.dev`, `.env.qa` and the rest from the secret store, so nothing with a value is written to disk or committed. See [Profiles as .env files](#profiles-as-env-files).

### How is it different from dotenv, direnv or a password manager's CLI?

dotenv and direnv read values from files in the project, where they sit on disk in plain text. Keynook keeps them in the secret store your system already has and reads only the names from the project. A password manager's CLI keeps values in its own vault and needs an account; Keynook needs no account, server or sign-in.

### Can my AI coding agent read my keys?

It can run programs with them, but Keynook won't show it a value: `get`, `copy` and `--no-mask` work only for a person at a terminal, and `run` masks values in a command's output. A shared key, a project's key in its own shell, or a `.env` file Keynook serves is readable by any program there, agents included. Keep a key private and use `keynook run` when that matters.

### Does it work on Linux and Windows?

Yes. Linux uses the Secret Service (GNOME Keyring or KWallet), and Windows uses Credential Manager. Serving `.env` files works on macOS and Linux, not Windows.

## Update and uninstall

`keynook update` installs the newest version the way this copy was installed. A copy from an install script also updates itself unless you run `keynook update --auto off`; one from a package manager updates with your other packages.

To remove Keynook and everything it added, your keys included, run `keynook uninstall` rather than your package manager's uninstall: it removes the program with the package manager that installed it. Before it deletes anything, it saves an encrypted backup of every key to your Downloads folder, named `Keynook KEYS (DO NOT TOUCH BACKUP) <date>.age`, after you choose its passphrase; `--no-backup` skips that. Your package manager's own uninstall removes only the program and leaves your keys in the store.

### Backups

`keynook backup` saves your keys, every project's profile values, which keys are shared and what you set for each project in one file, encrypted with a passphrase you choose, and only you can read the file. `keynook restore <file>` puts them back on this or another computer; a key you already have keeps its current value, and Keynook lists it. Run by a coding agent, a system dialog asks you for the passphrase, so the agent can start a backup or a restore when you ask but never learns the passphrase.

The file is in [age](https://age-encryption.org)'s passphrase format, so `age -d` opens it without Keynook too; inside is JSON. Keep the passphrase somewhere safe: without it, nobody can open the file.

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
