# How Keynook works

Where Keynook keeps things on each system, everything it adds to your computer, and what it protects. The [README](../README.md) covers installing and using it.

## Where things live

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
