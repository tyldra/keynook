# How Keynook works

Where Keynook keeps things on each system, everything it adds to your computer, and what it protects. The [README](../README.md) covers installing and using it.

## Where things live

- **Values** live in your system's secret store, one item per key named `keynook.NAME`:
  - **macOS:** generic passwords in the login Keychain, read and written through `/usr/bin/security`. Values reach `security` on stdin, not in its arguments.
  - **Linux:** items in the Secret Service's default collection (your login keyring), labelled `Keynook: NAME`, reached over D-Bus.
  - **Windows:** generic credentials in Credential Manager, kept on this computer only.

  A project profile's values are items too, named `keynook.env.<project>.<profile>.NAME`, where `<project>` is a short hash of the project's identity; they never show among your own keys.

  The store is the only list of keys: Keynook keeps no file of names.
- **Projects.** A project is the folder that holds `.git` (a worktree's `.git` file counts). Its identity is its `origin` remote, normalised so `git@github.com:o/r.git` and `https://github.com/o/r` match, or its path when it has no remote. What you change for a project (`need`, `use`, its profiles, the default one, whether its shells load its keys) goes in `~/.config/keynook/projects/`, one file per project named by a hash of its identity, never in the project.
- **Approvals** are in `grants.json`: each project's identity and when its approval ends. Nothing else.
- **Settings** are in `settings.json`: whether to ask, how long an approval lasts, masking, and how long the clipboard keeps a value. An empty `welcomed` file records that the full-screen view has shown its welcome.
- **The agent skill** is a `keynook` folder (`SKILL.md` and the reference files it points to) in each agent's skills folder, or once in `~/.agents/skills/keynook/` with links for the agents that don't read that folder. `skills.json` records exactly what `keynook setup` wrote, so uninstall removes only that.

`~/.config/keynook` is `%APPDATA%\keynook` on Windows. Its files are readable only by you.

## Approval

Approval starts off: `keynook run` hands a project its keys without asking, and nothing below asks. Turn it on with `keynook settings approval on` or in Settings. (Someone who used 1.0, where it started on, and never changed a setting keeps it on after updating.) With it on, the first `keynook run` in a project, and the first after its approval ends, asks you:

| System | How |
| --- | --- |
| macOS | Touch ID, or your login password (LocalAuthentication) |
| Windows | Windows Hello: face, fingerprint or PIN |
| Linux | A desktop dialog (zenity or kdialog) |

The prompt names the project, the command and the number of keys. When no prompt can be shown and Keynook runs in a terminal, it asks there instead; with neither, the command doesn't run and `keynook run` exits with status 77. A project with no keys to hand out never asks.

A project's `prod` profile asks every time its keys go out, even with approval off, and keeps no approval. Backups: `keynook backup` and `restore` need standard input and output to be a terminal and ask for approval. The file is written readable only by you and never replaces another. Its passphrase goes through scrypt (work factor 2^18), and the contents are encrypted with ChaCha20-Poly1305, as age does.

With approval on, these go through the same prompt, so a program asking for keys can't do them for itself: approving a project for longer (`allow`), turning approval or masking off, approvals until revoked, `--no-mask`, loading a project's keys in its shells, sharing, and showing or copying a value in the full-screen view. With it off, none of them ask.

`get` and `copy` ask every time, even with approval off, and keep no approval: a value on the screen or in the clipboard is out of Keynook's hands, and a program can pretend to be a terminal. So does `uninstall` when no one is at a terminal.

## Updates

Keynook asks GitHub for its newest release at most once an hour, in the background after a command you type in a terminal. What happens next depends on how you installed it, which Keynook reads from the receipt left by whoever did:

| Installed with | A new version |
| --- | --- |
| Homebrew (`tyldra/tools`), or the install script | Installs by itself, and the next command says so. Turn it off with `keynook update --auto off` |
| An archive, by hand | Keynook tells you, and `keynook update` replaces it |
| Scoop, APT, DNF, APK | Keynook tells you when that manager should have it, and `keynook update` runs the manager |
| pacman, paru or yay | Keynook tells you; `sudo pacman -Syu` (or `paru`, `yay`) installs it |
| Nix, `cargo install`, someone else's package | Keynook tells you which tool to use, and never touches the file |

A copy from the install script or by hand installs only an archive whose SHA-256 is in `app.json` on the repository's `feed` branch, a file the release workflow signs after a maintainer approves the run and it has checked where the archive was built, and only when it runs as that version (and, on macOS, has Keynook's code signature). An automatic Homebrew update checks the formula against the same file. `KEYNOOK_NO_UPDATE_CHECK=1` turns all of it off; it never runs when `CI` is set.

A new version cleans up after older ones by itself. Keynook keeps the version that last did this in `version`; when the program is newer, it removes what older versions made and no longer use (the list is `RETIRED` in `crates/keynook-core/src/legacy.rs`), then records its own version. It says nothing unless a step failed, and a failed step runs again next time.

## Everything Keynook adds

`keynook uninstall` first saves an encrypted backup (see the README) unless given `--no-backup`, which asks for approval. Without a terminal, as when a coding agent runs it, it asks the system's approval prompt every time, even with approval off, and without a terminal for the backup's passphrase it stops; a preview copy, which deletes only its own keys, doesn't ask. Then it removes all of it, and the program:

| What | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Your keys and profile values | Login Keychain items named `keynook.NAME` and `keynook.env.…` | Secret Service items for `keynook.NAME` and `keynook.env.…` | Credential Manager entries named `keynook.NAME` and `keynook.env.…` |
| Projects, approvals, settings, update state, the install script's receipt and cached messages | `~/.config/keynook/` | `~/.config/keynook/` | `%APPDATA%\keynook\` |
| The agent skill | A `keynook` folder with `SKILL.md` and `references/` in the skills folder of each agent you have, or in `~/.agents/skills/keynook/` with links | The same | The same, with copies instead of links |
| While a key is shared, or a project's shells load its keys | A `# >>> keynook shared keys >>>` block in `~/.zshrc` (or `~/.bash_profile`, or `~/.config/fish/conf.d/keynook.fish`), `~/Library/LaunchAgents/keynook.shared.plist`, and the shared keys and `KEYNOOK_SESSION` in the login session | The block in `~/.zshrc`, `~/.bashrc` or `~/.config/fish/conf.d/keynook.fish`, `~/.config/autostart/keynook-shared.desktop`, and the shared keys and `KEYNOOK_SESSION` in the systemd user session | The block in your PowerShell profile |
| While a project's profiles are .env files (`keynook env-file on`) | `~/Library/LaunchAgents/keynook.env-files.plist`, and named pipes at the project's `.env` and `.env.<profile>` files, each with a line in its `.git/info/exclude` | `~/.config/systemd/user/keynook-env-files.service` and the same pipes | Nothing: Windows has no named pipes in the file system |
| The program | `brew uninstall keynook` for a Homebrew install, or the `keynook` file you installed | `brew`, `apt-get`, `dnf`, `apk` or `pacman` for those installs, or the `keynook` file you installed | `scoop uninstall` for a Scoop install, once `keynook` has ended; or the `keynook.exe` you installed, with its folder and its `Path` entry when nothing else is in it |
| Where the package manager got it | The `tyldra/tools` tap, when nothing else installed comes from it | The tap, or Tyldra's repository (its entry, signing key and downloaded lists), when no other Tyldra package is installed | The Scoop bucket, when nothing else installed comes from it |

Sharing a key (`keynook share NAME`) adds the block and the login item; unsharing the last shared key removes them. The shared keys live in the login session: the login item puts them there at each login, and Keynook updates the session at once when you share, change, rename or delete a shared key. Each update also sets `KEYNOOK_SESSION` to a new token and saves it in `session` in Keynook's folder. The block compares the two with the shell's own commands, and asks `keynook` for the shared keys only when they differ: over SSH, in a terminal app opened before the login item ran, or after a key changed. No value is written to any file. On Windows, which has no login session Keynook uses, the block asks `keynook` each time PowerShell starts. Apps already open keep what they had.

While a project's shells load its keys (`keynook shell on`), the block also defines a function the shell runs before each prompt, and `shells` in Keynook's folder lists those projects' folders with a stamp. The function matches the current folder against that list with the shell's own commands and asks `keynook` only on entering or leaving one, or after a key or the profile changed (the stamp). Turning the last one off removes the block when no key is shared either.

`keynook env-file` also makes a named pipe at a project's `.env` while it runs, and a `/.env` line in that project's `.git/info/exclude`; the pipe goes when it stops, or when the command it runs (`keynook env-file -- <command>`) ends.

`keynook env-file on` keeps such pipes for good: at the project's `.env`, at `.env.<profile>` for each profile, and at `.env.development` and `.env.production` for dev and prod. `env-files` in Keynook's folder lists those projects and their profiles, and a background server (`keynook __serve`, which the LaunchAgent or systemd service keeps running) answers each read after approval. With `file_approval` on in the settings (off by default) it asks even with approval off, one question at a time, so a tool reading two files at once sees one prompt; after a no, the project's files hold only a comment for ten seconds before it asks again. Each pipe waits in its own thread, so an idle server costs nothing. An answer is reused for two seconds, so a tool that reads its files several times as it starts costs one lookup and at most one approval. The server rereads the list when a project or profile changes, puts back a pipe that was removed, leaves a real file alone, and removes its pipes when it stops. A crashed server is back within a second and answers whatever was waiting to read. `keynook env-file off` removes the project's pipes, and the service once no project uses it; an update restarts it, so it runs the new version.

Uninstall also removes what 0.x added, if an update hasn't already: the `# >>> keynook >>>` block in your shell's startup file, the login item (`~/Library/LaunchAgents/keynook.publish.plist` and `~/Library/Logs/keynook.log` on macOS, `~/.config/autostart/keynook-publish.desktop` on Linux, the `Keynook\Publish` task on Windows), keys in the login session, and its files in Keynook's folder.

Your projects' files stay as they are.

## What Keynook protects, and what it doesn't

Keynook keeps keys out of your projects, dotfiles, shell history, logs and agent transcripts:

- Projects need no file of their own, so a key can't be committed through Keynook. `keynook scan` moves keys already in plain text into the store.
- A program gets keys only through `keynook run` (or `env-file`, whose files any program can read while the project is approved), only the ones its project needs, and, with approval on, only while the project is approved. The exception is a shared key, which every key is unless added with `--private` or unshared: every new terminal and app gets it, coding agents included, and nothing masks it.
- What that program prints is masked: a value of eight characters or more shows as `<NAME>`.
- Values never appear in Keynook's own output or errors, and `status --json` and `list --json` hold names only.
- A copied value is marked to stay out of clipboard history: by the [nspasteboard.org](http://nspasteboard.org) markers on macOS, which clipboard managers that honour them skip, the password-manager hint on Linux, and on Windows out of clipboard history and cloud sync. It is cleared after 45 seconds, or the time chosen in settings.
- Keynook creates files only you can read, and on macOS and Linux turns off core dumps for itself.

It doesn't hide keys from programs that get them, or from programs running as you. A program started with `keynook run` can read, send or write its keys anywhere, and masking only covers what it prints. Approval decides when Keynook hands keys out; it isn't a wall around them. Any program running as you can read the secret store directly: on macOS through `/usr/bin/security`, which Keychain items written by it trust, and on Linux and Windows while your keyring is unlocked. It could also edit Keynook's settings file. Keynook is for keeping keys out of places they leak from by accident, and for asking before handing them to a project, not for defending against code that sets out to steal them.
