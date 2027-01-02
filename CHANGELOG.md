# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/),
and this project adheres to [Semantic Versioning](https://semver.org/).

<!--
Each version section is that release's notes on GitHub.
Section order: a one-sentence summary in bold (left out when the release
has one entry), Action needed (always; "None. This release needs no changes
from you." when empty), Security, Highlights (3 to 5, only for large
releases), then Added, Changed, Deprecated, Removed, Fixed. Leave out other
empty headings. Each
entry is what a user now sees, with its pull request link and then its
credits, which list people under Contributors on the release: "by @handle"
for an outside author, "reported by @handle in #N" for whoever opened the
issue it fixes, "with @handle" for anyone else who did real work in it (10
or more changed lines outside merge commits, or a Co-authored-by line), and
"based on #N by @handle" for an earlier pull request it says it is based
on, supersedes or replaces. Maintainers and bots get none.
scripts/credits.sh checks all four before a release; where it misjudges,
add <!-- credits: skip @handle --> to the entry. Entries for work before the
repository was public have no link.
On release, rename Unreleased to [x.y.z] - YYYY-MM-DD and add a link below.
-->

## [Unreleased]

## [2.3.1] - 2027-01-02

**The release page lists each download once, with all checksums in one file.**

### Action needed

- Keynook 0.9.1 and older, installed with the script or by hand, can no longer
  update itself: run the [install command](https://github.com/tyldra/keynook#install)
  once. Newer versions, and copies from a package manager, need nothing.

### Changed

- Each download is on the release once, with the version in its name, such as
  `keynook-2.3.1-macos.tar.gz`. The copies without it, such as
  `keynook-macos.tar.gz`, are gone, and links to them no longer work.
  ([#200](https://github.com/tyldra/keynook/pull/200))
- `SHA256SUMS` holds the checksum of every download, in place of a `.sha256`
  file beside each. ([#201](https://github.com/tyldra/keynook/pull/201))

## [2.3.0] - 2027-01-02

**Updating from the full-screen view now shows what the new version brings and how much is left to download.**

### Action needed

None. This release needs no changes from you.

### Added

- **The licenses of the software inside Keynook come with it.** Each archive has a `THIRD-PARTY-NOTICES` file beside `LICENSE`. Homebrew, DNF, APK and pacman install it too, and the `.deb` has the same text in `/usr/share/doc/keynook/copyright`. It names the crates inside the Rust standard library but doesn't hold their license texts yet. ([#179](https://github.com/tyldra/keynook/pull/179))
- **What's new, after an update.** The first time the full-screen view opens on a new version, a panel lists what it brings. ([#192](https://github.com/tyldra/keynook/pull/192))

### Changed

- **A newer version's panel lists what it brings**, and the view looks for one each time it opens. ([#192](https://github.com/tyldra/keynook/pull/192))
- **Updates show how much is downloaded.** A copy from the install script or by hand now updates inside the view, and esc stops the download. ([#192](https://github.com/tyldra/keynook/pull/192))
- **`keynook rename` and `keynook remove` can exit with 1 although the key changed.** They do when the key was shared and your terminals and apps couldn't be updated, and say what failed, as `keynook set` already did. Before, they said nothing and exited with 0. ([#184](https://github.com/tyldra/keynook/pull/184))
- **An empty `NO_COLOR` no longer turns colour off** in what commands print, as in the full-screen view. Set it to any value, such as `NO_COLOR=1`. ([#184](https://github.com/tyldra/keynook/pull/184))

### Fixed

- **`keynook run` hides a value that starts with another key's value.** When a command printed the longer value in pieces, Keynook could mask only the shorter one and let the rest through. ([#182](https://github.com/tyldra/keynook/pull/182))
- **Exports and backups leave the folder you choose as it was.** They used to make it readable only by you. The file itself is now private before it holds any value, and `keynook backup --to name.age` works without a folder in front. ([#182](https://github.com/tyldra/keynook/pull/182))
- **An export in a git worktree or submodule is kept out of git too.** If Keynook can't add it to the repository's exclude list, it stops with "Couldn't keep … out of git" and writes nothing. ([#182](https://github.com/tyldra/keynook/pull/182))
- **Your own lines stay when Keynook's block in a startup file has lost its last line.** Updating or removing that block deleted everything after it. Keynook now leaves the file alone and names the missing line; put it back or delete the block. ([#183](https://github.com/tyldra/keynook/pull/183))
- **`keynook scan` reads shell history as the shell does.** From `KEY="two words"` it stored only part of the value and then deleted the line. It now takes the whole value, skips one that only the shell can work out, such as `"$OTHER"`, and leaves a file alone when its lines moved while you answered. ([#183](https://github.com/tyldra/keynook/pull/183))
- **A 0.x project that couldn't be moved is tried again.** Keynook deleted its old files even when saving the project failed. ([#183](https://github.com/tyldra/keynook/pull/183))
- **`keynook uninstall` removes every copy of the agent skill that `keynook setup` made**, also after the skill moved to `~/.agents/skills` or setup stopped halfway. ([#183](https://github.com/tyldra/keynook/pull/183))
- **A locked keyring no longer takes your shared keys away.** When Keynook couldn't read them, changing one removed the block in your startup file and the login item, as if nothing was shared. Both now stay. The full-screen view also says when terminals and apps couldn't be updated. ([#184](https://github.com/tyldra/keynook/pull/184))
- **On macOS and Linux, a paste in the full-screen view never runs as commands.** One with a line break entered its first line and typed the rest as keys. A paste into a field now goes in whole, or not at all when it has more than one line. On Windows a paste still arrives as typed keys, so its later lines can run. ([#184](https://github.com/tyldra/keynook/pull/184))
- **Ctrl with a letter no longer acts as that letter in the full-screen view.** ([#184](https://github.com/tyldra/keynook/pull/184))
- **`keynook env-file` keeps serving after a read that finds the store locked.** That program gets an empty file and Keynook says why; the next read works once the store is open. ([#184](https://github.com/tyldra/keynook/pull/184))
- **`keynook list | head -1` no longer ends in a panic**, nor does any other command whose reader stops early. ([#184](https://github.com/tyldra/keynook/pull/184))
- **Messages that were wrong are right.** The New profile panel said prod asks every time, the welcome said only projects get keys, and counts read "1 keys". ([#184](https://github.com/tyldra/keynook/pull/184))
- **The `.env` server restarts once after an update.** It restarted with every command while a step of the clean-up after that update kept failing. ([#189](https://github.com/tyldra/keynook/pull/189))

## [2.2.0] - 2026-12-31

**Keynook now needs macOS 26 or later on a Mac.**

### Action needed

On macOS 15, keep [Keynook 2.1.0](https://github.com/tyldra/keynook/releases/tag/v2.1.0) and turn off updates with `keynook update --auto off`. Nothing changes on macOS 26 and later, Linux or Windows.

### Changed

- **On a Mac, Keynook needs macOS 26 or later.** The install script and Homebrew stop on an older system and say so. ([#175](https://github.com/tyldra/keynook/pull/175))

## [2.1.0] - 2026-12-27

**Keynook updates itself from its full-screen view, with one key or by itself.**

### Action needed

None. This release needs no changes from you.

### Added

- **The full-screen view updates Keynook with one key.** When a newer version is out, a panel says so and what it brings: `u` updates Keynook the way it was installed and opens it again, `l` asks again in a day, `s` skips that version and `n` opens its notes. The view also looks for new versions while it stays open. ([#169](https://github.com/tyldra/keynook/pull/169))
- **Update automatically, in the view's settings.** It is on unless you turn it off, the same switch as `keynook update --auto`. A copy that your package manager updates says so there instead. ([#169](https://github.com/tyldra/keynook/pull/169))

## [2.0.2] - 2026-12-27

**A maintenance release: the libraries Keynook is built from are up to date.**

### Action needed

None. This release needs no changes from you.

### Changed

- **Keynook is built with newer versions of its libraries**, among them the one that gets random numbers from your system when Keynook encrypts. Nothing works differently. ([#154](https://github.com/tyldra/keynook/pull/154), [#164](https://github.com/tyldra/keynook/pull/164))

## [2.0.1] - 2026-12-17

**The agent skill keeps coding agents away from commands that show part of a key, and Keynook describes itself the same way everywhere.**

### Action needed

None. This release needs no changes from you.

### Changed

- **The agent skill keeps coding agents from `keynook list` and runs `keynook scan --list` first.** Plain `keynook list` at a terminal prints each value's length and last four characters, so the skill tells agents to use `list --json`, which holds names only. For keys in plain text it has them list where they are with `scan --list` and run `scan --yes`, which edits startup files and shell history, only when you ask. Updates bring it. ([#151](https://github.com/tyldra/keynook/pull/151))
- **The agent skill lists what its managing reference covers.** The reference for managing keys, profiles and projects without a terminal now opens with a list of its sections. Updates bring it. ([#143](https://github.com/tyldra/keynook/pull/143))
- **One description of Keynook everywhere.** `keynook --help`, the Homebrew formula, the Scoop manifest and the Linux packages now say Keynook shares keys by name with your terminals, apps, MCP servers and coding agents; they said it handed keys to one command at a time. ([#145](https://github.com/tyldra/keynook/pull/145))

## [2.0.0] - 2026-12-10

**Profiles give each project its own dev, qa and prod values, served as .env files with nothing written to disk, and the full-screen view is redesigned around them.**

### Action needed

- **Keynook no longer asks before handing out keys.** Approval, Touch ID, Windows Hello and the password prompt are gone, with `keynook allow`, `keynook revoke` and the `approval`, `grant` and `file-approval` settings; prod's keys go out like any profile's. Scripts that ran `keynook allow` or checked for exit status 77 should drop that. `keynook status --json` no longer has `approval` and `granted_until`, and `keynook profile --json` no longer has `protected`. ([#130](https://github.com/tyldra/keynook/pull/130))

### Security

- **Values stay away from coding agents.** `keynook get`, `copy` and `run --no-mask` work only for a person at a terminal, and `keynook env-file -- <command>` masks values in the command's output as `keynook run` does. The agent skill tells agents never to show a value, in whole or in part, even when asked in the chat. ([#130](https://github.com/tyldra/keynook/pull/130))

### Added

- **Profiles are back, now per project: dev, qa, prod.** Profiles, what Vercel or Doppler call environments, work differently from 0.x: instead of `NAME_DEV` and `NAME_PROD` keys, a project holds its own values for each profile under the same names, as `.env.development`, `.env.qa` and `.env.production` would, without the files: `keynook add DATABASE_URL --profile qa`, `keynook profile qa` to choose one, and `keynook run --profile prod -- npm start` for one command, so package.json scripts can name theirs. A name a profile doesn't hold comes from your own key. `keynook scan` moves `.env.qa` and the like into their profile, and the full-screen view shows the default one. `p` switches the view to a Profiles page: every project with its profiles and the values in each, where you make a profile the default, add, change, copy, rename and delete its values, and make, rename or delete profiles. Everything the Profiles page does also works without it, for scripts and coding agents: `keynook rename OLD NEW --profile qa`, `keynook profile qa --rename staging`, `keynook profile --all` for every project's profiles, and `keynook get` and `copy` with `--profile`. ([#130](https://github.com/tyldra/keynook/pull/130))
- **A project's keys in its own shells.** `keynook shell on` gives a terminal the project's keys when it enters the project's folder and takes them away when it leaves, so its own commands need no `keynook` in front. Other folders cost nothing. ([#130](https://github.com/tyldra/keynook/pull/130))
- **Encrypted backups.** `keynook backup` saves every key, profile value and project setting in one file locked with a passphrase you choose, in age's format, and `keynook restore` puts them back, on this or another computer. `keynook uninstall` saves one to your Downloads folder before it deletes anything. ([#130](https://github.com/tyldra/keynook/pull/130))
- **Settings in the full-screen view** now load this project's keys in its shells, check for a newer version, make a backup and uninstall Keynook. ([#130](https://github.com/tyldra/keynook/pull/130))
- **`keynook env-file` runs your command too.** `keynook env-file -- docker compose up` serves the project's `.env` from a pipe while the command runs and removes it when the command ends, so one terminal is enough and no pipe is left behind. It exits with the command's own status. ([#130](https://github.com/tyldra/keynook/pull/130))
- **Profiles as .env files, with no command in front.** `keynook env-file on` keeps the project's `.env` and a `.env.<profile>` file for each profile (dev and prod also as `.env.development` and `.env.production`), answered from Keynook with nothing written to disk. Tools pick the profile by the file they already read, so `npm run dev` with `next dev` gets dev, `next build` gets prod and `node --env-file=.env.qa` gets qa, with package.json scripts left as they were and several profiles running at once. Programs read them like any .env file. Nothing goes into the repository, so teammates without Keynook keep their own files and the same scripts; the README lists the flags (such as `node --env-file-if-exists`) that read a file from any tool and carry on without one. A small background service answers the files and sleeps in between; `keynook env-file off` removes them, and `keynook doctor` says when they aren't being served. macOS and Linux. ([#130](https://github.com/tyldra/keynook/pull/130))
- **More for scripts and coding agents.** `keynook status --json` lists the .env files Keynook serves (`env_files`) and, for each missing key, the command that adds it where it belongs (`add_with`), and `keynook settings --json` gives every setting. `keynook status --profile qa` shows what another profile gives, and `status --json` says which version is installed and which profile is the default. `keynook backup` and `restore` work for coding agents too: a system dialog asks you for the passphrase, which the agent never sees. A bare `keynook env-file`, which serves until stopped, now says so when no one is at a terminal. The agent skill now covers profiles as .env files, both ways to write package.json scripts, starting a new project's keys in Keynook rather than in a file, exports, updates and `doctor`, and tells agents to give you the command to see a value rather than show it. ([#130](https://github.com/tyldra/keynook/pull/130))
- **Export keys and profiles to .env files.** `keynook export --profile dev` writes `.env.dev` as `keynook env-file` would serve it; repeat `--profile`, or use `--all-profiles`, and add `--project NAME` for other projects, each in a folder of its own. `keynook export NAME...` or `--all` writes your own keys to `keys.env`. Files go to a new folder in Downloads, or `--to` a folder or file, readable only by you and kept out of git; nothing already there is replaced without `--force`, and no value is printed. ([#130](https://github.com/tyldra/keynook/pull/130))
- **Share or unshare several keys at once.** `keynook share A B` and `keynook unshare A B` take several names, and `--all` shares every key or unshares every shared one. ([#130](https://github.com/tyldra/keynook/pull/130))

### Changed

- **Faster.** The full-screen view opens in less than half the time, reading every key's hint at once; `keynook run` starts about 30 ms sooner; and `keynook profile` lists every profile with one look at the secret store instead of one per profile. ([#130](https://github.com/tyldra/keynook/pull/130))
- **A redesigned full-screen view.** Three pages share one layout across the whole window: your project's keys, with the ones it lacks on top and each key's value as dots ending in its last four characters, Profiles, and Settings, now a page of its own. The page bar names the project and its default profile, and the bottom line puts the selected row's keys on the left and the rest on the right; ← and → move between pages, and esc goes back instead of quitting. Profiles say `ready` or how many keys they lack, and `[` and `]` change the default, which is what plain `keynook run` and the project's shells get; every profile stays usable by name. Panels look like the pages: a title with where it applies, the field being typed in marked with the list's rail, and their keys under a rule. Rename starts empty, under the old name, and deleting and uninstalling are red. Settings shows the version you have, and Back up every key asks for the passphrase in a panel instead of closing the view. `?` lists every key. The search sits apart from the page bar and the list, with more room in a tall window, and counts what it finds as you type. ([#130](https://github.com/tyldra/keynook/pull/130))
- **The agent skill is a folder.** A short `SKILL.md` holds the rules agents always need, and points to reference files for running programs, managing keys and profiles without a terminal, and fixing problems, so agents read only what a task needs. It knows every new command. Updates bring it, and uninstall removes it, as before. ([#130](https://github.com/tyldra/keynook/pull/130))

- **New keys are shared.** `keynook add`, `keynook set` for a key you didn't have, and the New key panel now give the key to every new terminal and app as an environment variable, Add `--private`, or press `tab` in the panel, to keep a key for `keynook run` only. `keynook scan` shares keys it moves out of your shell's startup files and history, which every terminal had before; keys from a project's files stay private. ([#130](https://github.com/tyldra/keynook/pull/130))
- **New terminals no longer wait for shared keys.** Shared keys now live in your login session, put there at login and updated as soon as one changes, so a terminal opened afterwards already has them. The block in your shell's startup file starts no program when the terminal is up to date, where it used to start Keynook to read every shared key (30–40 ms with 7 keys); it asks Keynook only over SSH, or in a terminal app opened before a key changed. Keynook also reads several keys at once, so `keynook run` and the fallback are faster with many keys. ([#130](https://github.com/tyldra/keynook/pull/130))

### Fixed

- **Changing a shared key's value reaches new terminals and apps.** `keynook set` and editing in the full-screen view now update the login session, as sharing and unsharing already did. ([#130](https://github.com/tyldra/keynook/pull/130))
- **A profile missing a value another profile has now says so.** A name such as `REDIS_URL` that dev holds but staging doesn't is listed as missing in staging by `keynook run` and `keynook status`, with the command that adds it there (`keynook add REDIS_URL --profile staging`), instead of reaching the program unset without a word. ([#130](https://github.com/tyldra/keynook/pull/130))

## [1.2.0] - 2026-12-08

**Updates now keep your coding agents' skill current, and the skill knows more of Keynook.**

### Action needed

None. This release needs no changes from you.

### Changed

- **Updates keep your coding agents' skill current.** After each update, Keynook brings the agent skill it wrote, and its block in your shell's startup file, up to the new version, so agents learn new commands without `keynook setup`. `keynook doctor` says when the skill is from an older version. ([#128](https://github.com/tyldra/keynook/pull/128))
- **The coding-agent skill knows more of Keynook.** It tells agents to serve a tool's `.env` with `keynook env-file` instead of writing one, never to print a shared key, to list key names with `keynook list --json`, and to run `keynook doctor` when something doesn't work. ([#127](https://github.com/tyldra/keynook/pull/127))

## [1.1.1] - 2026-12-08

### Action needed

None. This release needs no changes from you.

### Fixed

- **A long value no longer runs off its row.** With values shown, a key too long for the row now shortens in the middle, keeping its start and its last few characters, so `◆ shared` and where the key comes from stay in view at any terminal width. ([#125](https://github.com/tyldra/keynook/pull/125))

## [1.1.0] - 2026-12-07

**Share a key with every program, and new installs start with approval off.**

### Action needed

None. This release needs no changes from you.

### Security

- Updates are now signed by the release workflow, only after a maintainer approves each release, and Keynook reads them from the repository's `feed` branch. ([#109](https://github.com/tyldra/keynook/pull/109))

### Added

- **A yes-or-no panel takes only `y` or esc.** Enter or any other key gives it a short shake instead of closing it. The bottom line puts what acts on the selected key on the left, `r rename` included, and the rest on the right; `s settings`, `? more` and `q quit` always stay, the least used hints making way first on a narrow terminal, and the card is wider to fit them all; every panel centres its keys, and tab in New key no longer resizes it. ([#117](https://github.com/tyldra/keynook/pull/117))
- **A centred card on wide terminals.** On a terminal 110 columns or wider, the full-screen view sits in a framed card in the middle, with rules under the header and above the hints, and the selected key has a soft bar across it. ([#116](https://github.com/tyldra/keynook/pull/116))
- **Approvals that last until you revoke them.** Choose "until revoked" for how long one approval lasts, in Settings or with `keynook settings grant never`, and each project asks only once; `keynook revoke` ends it. Turning it on asks you first. ([#113](https://github.com/tyldra/keynook/pull/113))
- **Share a key with every program.** `keynook share OPENAI_API_KEY` gives that key to every new terminal and app you open, after you approve, and `keynook unshare` takes it back; `w` does the same in the full-screen view, where shared keys show ◆ shared and the header counts them, and `tab` in the New key panel or `keynook add NAME --share` shares a key as you add it. The README says when sharing is wise and when it isn't. The first shared key adds a marked block to your shell's startup file and a login item, and unsharing the last one removes both, as does `keynook uninstall`. ([#112](https://github.com/tyldra/keynook/pull/112))
- **A welcome the first time the full-screen view opens.** It says in two lines what Keynook does and offers the first steps, adding a key and setting up your coding agents, in the same centred panel as adding a key or settings. It shows once, and again after `keynook uninstall` and a new install. ([#111](https://github.com/tyldra/keynook/pull/111))

### Changed

- **Approval starts off.** A new install doesn't ask with Touch ID, Windows Hello or your password before `keynook run` hands a project its keys, or before showing, copying or sharing a value. Turn it on with `keynook settings approval on` or in Settings. If you used 1.0 and never changed a setting, it stays on after you update. ([#115](https://github.com/tyldra/keynook/pull/115))
- **Getting started says what to do.** With no keys yet, the full-screen view says to press `a` or run `keynook scan`, also in a project that already lists the keys it needs, and `keynook setup` ends with the same next step. ([#110](https://github.com/tyldra/keynook/pull/110))

## [1.0.0] - 2026-12-06

**Keynook is rebuilt around projects and coding agents: it hands a project's keys to one command at a time, after you approve with Touch ID, Windows Hello or your password, and keeps nothing in the project.**

### Action needed

- **Start programs with `keynook run -- <command>`.** Terminals and apps no longer get your keys by themselves. The first command after the update removes what 0.x set up: the block in your shell's startup file, the login item, the keys it put in the login session and its old files. Your keys stay in your secret store. Open terminals keep the keys they loaded until you close them.
- **Projects need nothing from you.** Keynook now reads the names a project uses from its `.env.example` and similar files. A 0.x `.keynook` file still works, and the profile a project had becomes the same choices made with `keynook use`, so you can delete the file.
- **Run `keynook setup`** if you use coding agents, so they start programs through Keynook too.
- **Commands that are gone:** `env`, `import`, `export`, `scope`, `profile`, `profiles`, `project`, `deny`, `publish`, `init` and `agent`. Move plain-text keys in with `keynook scan`.

### Security

- **A project asks before it gets keys.** The first `keynook run` in a project asks with Touch ID, Windows Hello or your device password (a desktop dialog on Linux), and the approval lasts 15 minutes. Without approval the command doesn't run and exits with status 77. You can change the length, or turn the question off, in `keynook settings`. ([#103](https://github.com/tyldra/keynook/pull/103))
- **Values are masked in output.** A key's value that the command prints shows as `<NAME>`, so it stays out of logs and agent transcripts. ([#103](https://github.com/tyldra/keynook/pull/103))
- **A program can't approve itself.** Turning approval or masking off, approving for longer, and showing or copying a value all ask you through the same system prompt. ([#103](https://github.com/tyldra/keynook/pull/103))

### Added

- **Projects found by their git remote.** Clones and worktrees of one repository are one project. `keynook status` shows what it reads and which key fills each name; `--json` for scripts. `keynook need` adds or removes a name, and `keynook use NAME KEY` fills a name from another key. ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook setup` teaches coding agents to use Keynook.** It writes one skill for the agents you have (Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot CLI, OpenCode, Windsurf, Amp, Goose, Cline and Kiro), in `~/.agents/skills` when it exists, and never creates a folder for an agent you don't have. ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook allow` and `keynook revoke`** approve the project here for a while, or end it. ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook scan`** finds keys written in plain text in the project, your shell's startup files and its history, and moves them into your secret store. ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook env-file`** serves a project's `.env` from a named pipe, so tools that read `.env` themselves work without the values on disk (macOS and Linux). ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook add` without a terminal** opens a system dialog for the value, so an agent can ask you to add a key without seeing it. ([#103](https://github.com/tyldra/keynook/pull/103))
- **Updates clean up after older versions.** A new version removes what older ones made and no longer use, by itself and silently unless something fails; `keynook uninstall` removes the same. ([#103](https://github.com/tyldra/keynook/pull/103))

### Changed

- **A new, quieter full-screen view.** One list: the keys the project here needs, then all your keys. Values stay hidden until you approve; tab then shows them all, and the header says so. ([#103](https://github.com/tyldra/keynook/pull/103))
- **`get` and `copy` work only in a terminal, after approval.** ([#103](https://github.com/tyldra/keynook/pull/103))
- **`keynook list` prints names only.** ([#103](https://github.com/tyldra/keynook/pull/103))

### Removed

- Keys in shells and apps through the startup-file block, the shell files and the login item; key scopes; profiles; `.keynook` files as the way to name a project's keys; import and export. ([#103](https://github.com/tyldra/keynook/pull/103))

### Fixed

- The install script for macOS and Linux now reports a failure when it stops partway, instead of exiting as if it had installed Keynook. ([#99](https://github.com/tyldra/keynook/pull/99))

## [0.10.0] - 2026-12-02

**Keynook installs with one command or your package manager on every system, updates by itself to releases its maintainers signed, and updates and uninstalls the way it was installed.**

### Action needed

None. This release needs no changes from you.

### Security

- **Updates are signed.** A copy from the install script or by hand installs only an archive whose checksum is in `feed/app.json`, the file the maintainers sign with a key kept off GitHub, and an automatic Homebrew update checks the formula against it. An older signed file served again changes nothing, so it can't bring back a withdrawn release. Until now the checksum came from the same release page as the archive. ([#73](https://github.com/tyldra/keynook/pull/73), [#74](https://github.com/tyldra/keynook/pull/74))

### Added

- **Updates without waiting for a login.** A copy from Homebrew or the install script now installs a new version during the background check that follows a command, at most once an hour, and the next command says it updated. Turn it off with `keynook update --auto off`. ([#73](https://github.com/tyldra/keynook/pull/73))
- **One-command install.** `curl … | sh` on macOS and Linux, `irm … | iex` on Windows. Each release has its own install scripts, which check the download against that release's checksum and install for you alone, without `sudo`. ([#71](https://github.com/tyldra/keynook/pull/71))
- **APT, DNF, APK and pacman.** Debian, Ubuntu, Fedora, Alpine and Arch install Keynook from Tyldra's signed repositories and update it with the rest of the system. Each package has shell completions. ([#71](https://github.com/tyldra/keynook/pull/71))
- **Scoop.** On Windows, `scoop install keynook` from tyldra's bucket. ([#71](https://github.com/tyldra/keynook/pull/71))
- **Updates and uninstall go through the package manager that installed Keynook.** `keynook update` runs `scoop update`, or APT, DNF or APK (which ask for your password); on Arch it points you to `pacman -Syu`. `keynook uninstall` removes Keynook with the same manager, then the bucket, tap or repository and its key once nothing else installed needs them. ([#71](https://github.com/tyldra/keynook/pull/71))

### Changed

- **Only a copy from Homebrew or the install script updates by itself.** The install script leaves a receipt in Keynook's settings folder, and Keynook reads the receipts package managers keep. A copy from an archive is told about a new version and replaced only by `keynook update`. ([#73](https://github.com/tyldra/keynook/pull/73))
- **Homebrew, Scoop and Linux packages hear of a release when they can install it:** once the tap or bucket has it, or a day after it came out. ([#73](https://github.com/tyldra/keynook/pull/73))
- **Copies from Nix, `cargo install`, winget or someone else's package are left to that tool.** `keynook update` and `keynook uninstall` name it instead of replacing or deleting its file. ([#73](https://github.com/tyldra/keynook/pull/73))

### Fixed

- **`keynook update` says it updated only when it did.** When Homebrew, APT, DNF or APK doesn't have the release yet, it says so. ([#73](https://github.com/tyldra/keynook/pull/73))
- **No `keynook.old` after an update on Windows.** The next start deletes it. ([#73](https://github.com/tyldra/keynook/pull/73))
- **Uninstall on Windows leaves nothing behind.** A copy installed by hand left `keynook.old` in its folder for good; uninstall now deletes it once Keynook has ended, with the folder and its `Path` entry when nothing else is in it. ([#71](https://github.com/tyldra/keynook/pull/71))
- **The screen names the right keys.** Help on Windows lists `p` for profiles, and Settings no longer says `p` gives apps your keys. ([#76](https://github.com/tyldra/keynook/pull/76))

## [0.9.1] - 2026-11-30

### Fixed

- **Settings line up.** Each setting's explanation sits under it, at the same indent for every row, and the spacing within rows is the same everywhere. ([#58](https://github.com/tyldra/keynook/pull/58))

## [0.9.0] - 2026-11-30

**Profiles are yours now: make, rename and delete them, and choose which keys are in each, from the command line or a Profiles page.**

### Added

- **Profiles you make.** `keynook profiles new`, `rename` and `delete` change your profiles, beyond dev and prod; deleting one keeps its keys. ([#55](https://github.com/tyldra/keynook/pull/55))
- **A Profiles page.** `p` in the full-screen view shows each profile, its keys and which one is on, and switches, makes, renames and deletes profiles and puts keys in or takes them out. ([#55](https://github.com/tyldra/keynook/pull/55))

### Changed

- **A key is in a profile only when you put it there.** A name like `API_KEY_21ST_DEV` no longer fills `API_KEY_21ST` under dev by its ending; `keynook add NAME --profile dev` or `keynook profiles put` puts a key in. Keys that already filled a name this way stay in their profile. ([#55](https://github.com/tyldra/keynook/pull/55))
- **Publishing moved to the ctrl k list**, so `p` opens profiles. ([#55](https://github.com/tyldra/keynook/pull/55))
- **Key names follow your keyboard:** control and option on a Mac, ctrl and alt on Linux and Windows. ([#55](https://github.com/tyldra/keynook/pull/55))
- **One panel for the keys.** The second panel beside the keys in a wide window is gone; the keys take the whole width, with a line under them saying what the selected one does. ([#54](https://github.com/tyldra/keynook/pull/54))
- **Control keys are spelled out.** The hints name them in words instead of `⌃K` and `⌃S`. ([#54](https://github.com/tyldra/keynook/pull/54))

### Fixed

- **No more lines through a dialog under the mouse.** Pointing at the chosen option, or a focused button, no longer underlines it. ([#54](https://github.com/tyldra/keynook/pull/54))

## [0.8.0] - 2026-11-29

**Keynook for Linux and Windows, rewritten in Rust.**

### Added

- **Keynook for Linux and Windows.** Each release has archives for Linux (x86_64 and aarch64, one static binary for any distribution) and Windows (x86_64 and Arm), beside the macOS one, and `keynook update` installs from them. On Linux, keys go in the Secret Service (GNOME Keyring or KWallet), and `brew install tyldra/tools/keynook` works with Homebrew on Linux. On Windows they go in Credential Manager; apps there don't get keys, since Windows keeps its session environment in the registry in plain text. ([#50](https://github.com/tyldra/keynook/pull/50))

### Changed

- **Keynook is now written in Rust.** Every command and the full-screen view work as before on macOS, still from one universal binary for Apple silicon and Intel. ([#47](https://github.com/tyldra/keynook/pull/47))

## [0.7.0] - 2026-11-29

**A new look for the full-screen view: a header that names the profile, profile keys under their name, the selected key beside the list, and switching profiles or finding any command without leaving it.**

### Added

- **A header that names the profile.** The full-screen view opens with the profile on (◆ dev), where it was chosen (this terminal, this folder, everywhere) and the project you're in. While prod is on, the whole header turns red. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Profile keys under their name.** `NAME_DEV` and `NAME_PROD` sit under `NAME` in the list, with ◆ on the one in use here; the left and right arrows fold them. ([#44](https://github.com/tyldra/keynook/pull/44))
- **The selected key beside the list.** In a window 96 columns or wider, a second panel shows the key's value ending and length, where it goes, its profiles and which one fills it, and the project that reads it. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Switch the profile from the screen.** `P`, or a click on the profile in the header, picks a profile for this folder or everywhere and lists the names that change first. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Every command in one place.** `⌃K` finds any action, and any key to copy, by typing part of its name. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Add a key for a profile.** The add dialog's Profile choice saves `NAME_DEV` or `NAME_PROD`. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Import suggests files.** It lists the `.env`, `.json` and `.csv` files in the folder, and tab completes the first. ([#44](https://github.com/tyldra/keynook/pull/44))

### Changed

- **A new look for the full-screen view.** A header line, the keys and the selected key in framed panels, and the key hints along the bottom under a line of their own. Dialogs sit on a raised surface over the dimmed screen and cast a shadow; fields are flat lines with a bar beside the focused one, choices are tinted blocks, and buttons are filled. Notices show in the bottom corner. ([#44](https://github.com/tyldra/keynook/pull/44))
- **Settings take the panels' place,** in sections, with the focused setting explained beside it. ([#44](https://github.com/tyldra/keynook/pull/44))
- **With no keys, the list offers the ways in,** the keys found in a startup file first, instead of a separate dialog. ([#44](https://github.com/tyldra/keynook/pull/44))

### Fixed

- **The help screen's columns no longer run into each other** in a window around 100 columns wide. ([#44](https://github.com/tyldra/keynook/pull/44))

## [0.6.0] - 2026-11-29

**Switch the plain names between dev and prod values for one terminal or everywhere, apps included, and a full-screen view that answers the mouse, with an actions menu and an accent colour.**

### Added

- **Dev and prod side by side.** `keynook profile prod --here` switches only the terminal you type it in, so two terminals in one project can run different profiles; `keynook profile --here --reset` hands it back to the folder's. `keynook project` says whether the profile comes from the terminal or the folder. ([#42](https://github.com/tyldra/keynook/pull/42))
- **A profile everywhere, apps included.** `keynook profile prod --global`, or Profile everywhere in Settings, fills each name from its `_PROD` key in every terminal and in the apps you open from the Dock or Finder, until you switch back with `--global --reset`. A project or a terminal that chose its own profile keeps it. ([#42](https://github.com/tyldra/keynook/pull/42))
- **Every open terminal keeps up.** A change to keys or profiles in one terminal, in the full-screen view or in Settings reaches every other open terminal at its next command. ([#42](https://github.com/tyldra/keynook/pull/42))
- **The full-screen view answers the mouse as it moves.** The key, button, option or hint under the pointer lights up, and terminals that let a program set the pointer show a hand over what can be clicked and a text cursor over the search box. The scroll wheel moves through the choices in Settings and other dialogs. ([#41](https://github.com/tyldra/keynook/pull/41))
- **An actions menu for each key.** Press space, or right-click a key, for copy, show values, a new value, where it goes, rename and delete, each listed with the key that does it. ([#41](https://github.com/tyldra/keynook/pull/41))
- **An accent colour in Settings:** your terminal's own, blue, violet or pink. Each choice shows its colour, the selection and highlights take its tint, and it is made readable on your terminal's background, dark or light. ([#41](https://github.com/tyldra/keynook/pull/41))

### Changed

- **Settings fits a 24-line window,** one line a setting with its choices beside it and an explanation under the focused one. ([#42](https://github.com/tyldra/keynook/pull/42))

## [0.5.0] - 2026-11-29

**Projects and dev/prod profiles, a README section on what Keynook is for, and Check for updates in Settings with a dialog when a new version is out.**

### Added

- **Projects and profiles.** A `.keynook` file at a project's root lists the names its programs read, never their values, so you commit it. After `keynook allow`, terminals load those names when you `cd` into the folder and drop them when you leave, and `keynook run` passes them too. Profiles such as dev and prod fill each name from `NAME_DEV` or `NAME_PROD` when you have one, else from `NAME`, so code reads the same name everywhere; `keynook profile prod` switches, `keynook add NAME --profile prod` stores `NAME_PROD` for commands only, and `keynook project` shows which key fills each name. Keynook asks again whenever the file changes, so a cloned repository can't ask for your keys by itself. ([#38](https://github.com/tyldra/keynook/pull/38))
- **The README says what Keynook is for,** with MCP servers, command-line tools, editors, projects and AI agents as examples. ([#38](https://github.com/tyldra/keynook/pull/38))
- **Check for updates in Settings, and a dialog when a new version is out.** Settings gains a Check for updates button that asks GitHub at once, and the full-screen view opens on an Update available dialog the first time it sees each new version. Update now installs it, with `brew upgrade` for a Homebrew install, and opens Keynook again; Later leaves it to the status line, Settings and `keynook update`. ([#39](https://github.com/tyldra/keynook/pull/39))

## [0.4.2] - 2026-11-29

**Tab shows and hides every value in the full-screen view, and `keynook list --show` drops its scrollback line.**

### Added

- **Tab shows every value in the full-screen view,** and tab again hides them. They are read from the Keychain when you press it and are never saved, so `keynook` always opens with them hidden. ([#36](https://github.com/tyldra/keynook/pull/36))

### Changed

- **`keynook list --show` no longer adds a line about the terminal's scrollback** after the values. ([#36](https://github.com/tyldra/keynook/pull/36))

## [0.4.1] - 2026-11-29

**Automatic updates are on by default, and setup explains what terminals get without the `~/.zshrc` line.**

### Changed

- **Automatic updates are on by default.** With the login item on, Keynook installs a new version at login. Earlier versions saved "off" for everyone who never chose, so they turn on once; turn them off again in Settings or with `keynook update --auto off`, and that choice is kept. ([#34](https://github.com/tyldra/keynook/pull/34))
- **Setup and Settings say what terminals still get without the `~/.zshrc` line.** With Terminals off and Open at login on, terminal apps you open after login still get the keys that go everywhere; the text now says so, and that a changed key needs the terminal app reopened and keys for shells only need the line. ([#34](https://github.com/tyldra/keynook/pull/34))

## [0.4.0] - 2026-11-28

**`keynook log` and the access log are gone, and the copy message follows the clipboard time from Settings.**

### Removed

- **`keynook log` and the access log.** It could only see the moments Keynook handed a key out, never the programs that read a key from a shell or app afterwards, so it suggested more than it knew. Keynook deletes its old `~/.config/keynook/access.log` the next time it runs. ([#32](https://github.com/tyldra/keynook/pull/32))

### Fixed

- **After a copy in the full-screen view, the message names the clipboard time chosen in Settings** instead of always 45 seconds. ([#32](https://github.com/tyldra/keynook/pull/32))

## [0.3.4] - 2026-11-28

**The key hints sit inside the bottom of the list, and Settings is listed from the start.**

### Changed

- **The key hints sit inside the bottom of the list's box,** a blank line below the status line, instead of under its border. Settings (`,`) is listed there even before you add a key, and a narrow window drops rename's hint before settings'. ([#28](https://github.com/tyldra/keynook/pull/28))

## [0.3.3] - 2026-11-28

**Keynook sets itself up the first time it opens, uninstalls everything it added, and imports and exports .env, .json and .csv files.**

### Added

- **A starter the first time `keynook` opens.** It offers to connect your terminals and the apps you open after login in one step, then to bring your keys in: from a shell startup file that sets them in plain text, from a `.env`, `.json` or `.csv` file, or one at a time. `keynook setup` connects without the full-screen view, and Settings gains a Terminals switch. Terminals load Keynook's own `~/.config/keynook/shell.zsh` through one marked line in `~/.zshrc`, and Keynook refreshes that file itself after an upgrade. ([#25](https://github.com/tyldra/keynook/pull/25))
- **`keynook uninstall`, and Uninstall Keynook… in Settings,** remove everything Keynook added or changed: your keys in the Keychain and the values given to apps, the line in your shell startup file and Keynook's shell file, the login item, its settings and log, and the program, with `brew uninstall` for a Homebrew install. It asks first, with Keep Keynook selected, and offers to export your keys before they go. ([#25](https://github.com/tyldra/keynook/pull/25))
- **Import and export in `.env`, `.json` and `.csv`.** `keynook export FILE` and `x` in the full-screen view write your keys in the format the extension names, to a file readable only by you; `keynook import` and `i` read all three, as well as shell startup files. ([#25](https://github.com/tyldra/keynook/pull/25))

- **Settings in the full-screen view.** Press `,` to turn Open at login (the login agent that gives your keys to apps at each login) and automatic updates on or off, and to choose how long a copied value stays on the clipboard. It also shows whether your shell is set up and whether a newer version is out. `keynook copy` uses the same clipboard timer unless `--clear-after` says otherwise. ([#24](https://github.com/tyldra/keynook/pull/24))

### Changed

- **The add dialog's buttons take focus.** Enter on where the key goes moves to Add key instead of adding it, the arrows move between Cancel and Add key, and the focused one is highlighted. `⌃S` still adds from anywhere. ([#24](https://github.com/tyldra/keynook/pull/24))

## [0.3.2] - 2026-11-28

### Fixed

- **Homebrew can build Keynook 0.3.2,** which 0.3.1 broke: keynook named the folder where Homebrew keeps its taps, and Homebrew refuses to package a program that names its own install location. Keynook now finds that folder from where it is installed. ([#22](https://github.com/tyldra/keynook/pull/22))

## [0.3.1] - 2026-11-28

**Keynook can show messages from the maintainers without a new release.**

### Added

- **Keynook can show messages from the maintainers without a new release,** such as steps to follow after a change. It reads a signed file from this repository with its update check, ignores one whose signature doesn't match, and shows a message after a command you type in a terminal, at most once a day, and in the full-screen view's status line. `keynook news` shows every message that applies now. ([#20](https://github.com/tyldra/keynook/pull/20))

## [0.3.0] - 2026-11-28

**Keynook tells you when a new version is out and can install it, and release notes credit everyone who did the work.**

### Added

- **Keynook tells you when a new version is out, and can install it.** It checks GitHub at most once an hour, in the background, and says so once a day after a command you type, or when the screen opens. `keynook update` installs it, with `brew upgrade` for a Homebrew install or a download checked against its checksum, signature and version otherwise, and `keynook update --auto on` lets the login agent install new versions at each login. `KEYNOOK_NO_UPDATE_CHECK=1` turns checking off. ([#18](https://github.com/tyldra/keynook/pull/18))

### Changed

- **Release notes credit everyone behind a change.** Whoever wrote a change, reported the issue it fixes or co-wrote it is named in the notes and listed under Contributors on the release, and a release can't go out while one of them is missing. Only real work earns a credit: a merge of the main branch or a one-line touch-up doesn't. ([#16](https://github.com/tyldra/keynook/pull/16), [#17](https://github.com/tyldra/keynook/pull/17))

## [0.2.0] - 2026-11-28

**Keynook installs as a Homebrew formula with shell completions, `keynook list --show` prints full values, and the screen says where a key goes in plainer words.**

### Added

- `keynook list --show` prints every key's full value instead of a hint, for when you need to read them. The values stay in the terminal's scrollback, which Keynook reminds you about, and `keynook log` records each time. ([#13](https://github.com/tyldra/keynook/pull/13))

### Changed

- **Homebrew installs Keynook as a formula, with shell completions.** Install it with `brew install tyldra/tools/keynook`; zsh, bash and fish now complete Keynook's commands and key names. If you installed the 0.1.0 cask, switch with `brew uninstall --cask keynook && brew install tyldra/tools/keynook`. Your keys stay where they are. ([#12](https://github.com/tyldra/keynook/pull/12))
- **The screen says where a key goes in plainer words:** "every new terminal, and every app you open from now on, like your editor", "new terminals only", and for an on-demand key the exact `keynook run --only` command. Long explanations wrap instead of being cut off. ([#14](https://github.com/tyldra/keynook/pull/14))

## [0.1.0] - 2026-11-28

**The first release: API keys in the login Keychain, handed to your shells, apps and commands, with a full-screen manager and a log of who asked for each key.**

### Added

- `keynook`, a command-line tool that keeps API keys in the login Keychain and lists, adds, changes, renames and removes them without printing their values.
- Keys reach every new shell through `eval "$(keynook init zsh)"` (or bash), and apps opened after login through `keynook agent install`.
- Each key has a scope: `everywhere` (the default), `shells`, which keeps it out of apps, or `on-demand`, which gives it only to commands that name it. `keynook scope` changes it.
- `keynook run -- <command>` starts one command with your keys, and `keynook env` writes them as shell exports, a .env file or JSON.
- `keynook copy` puts a value on the clipboard, marked so clipboard managers skip it, and clears it after 45 seconds.
- `keynook import` adds keys from a `.env` file, a shell startup file or standard input, and skips values only a shell could work out.
- `keynook doctor` checks the registry, the Keychain, apps, the login agent and the shell, names the command that fixes each problem, and finds keys still written out in plain text in your shell startup files.
- `keynook` on its own opens a full-screen manager in the terminal: browse, find, add, edit, rescope, rename, delete, copy, import and publish keys, and run the checks, without a value ever appearing on screen. Search sits above the list, changes open as dialogs over it, and the mouse selects, copies and scrolls. Its quiet tones and selection come from your terminal's own colours, dark or light ([#6](https://github.com/tyldra/keynook/pull/6)).
- `keynook log` shows when Keynook gave out each key and which programs asked for it, such as `zsh ← login ← Terminal`, without ever recording a value ([#7](https://github.com/tyldra/keynook/pull/7), [#8](https://github.com/tyldra/keynook/pull/8), [#9](https://github.com/tyldra/keynook/pull/9)).
- Install with Homebrew: `brew install --cask tyldra/tools/keynook`. Each release is built by GitHub Actions from its tag, for Apple silicon and Intel, with a SHA-256 checksum and a build provenance attestation.

[Unreleased]: https://github.com/tyldra/keynook/compare/v2.3.1...HEAD
[2.3.1]: https://github.com/tyldra/keynook/compare/v2.3.0...v2.3.1
[2.3.0]: https://github.com/tyldra/keynook/compare/v2.2.0...v2.3.0
[2.2.0]: https://github.com/tyldra/keynook/compare/v2.1.0...v2.2.0
[2.1.0]: https://github.com/tyldra/keynook/compare/v2.0.2...v2.1.0
[2.0.2]: https://github.com/tyldra/keynook/compare/v2.0.1...v2.0.2
[2.0.1]: https://github.com/tyldra/keynook/compare/v2.0.0...v2.0.1
[2.0.0]: https://github.com/tyldra/keynook/compare/v1.2.0...v2.0.0
[1.2.0]: https://github.com/tyldra/keynook/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/tyldra/keynook/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/tyldra/keynook/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/tyldra/keynook/compare/v0.10.0...v1.0.0
[0.10.0]: https://github.com/tyldra/keynook/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/tyldra/keynook/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/tyldra/keynook/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/tyldra/keynook/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/tyldra/keynook/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/tyldra/keynook/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/tyldra/keynook/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/tyldra/keynook/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/tyldra/keynook/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/tyldra/keynook/compare/v0.3.4...v0.4.0
[0.3.4]: https://github.com/tyldra/keynook/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/tyldra/keynook/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/tyldra/keynook/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/tyldra/keynook/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/tyldra/keynook/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/tyldra/keynook/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/tyldra/keynook/releases/tag/v0.1.0
