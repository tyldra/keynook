# Commands and keys

Every command, the keys of the full-screen view, and backups. The [README](../README.md) shows the common ones in use.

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

## Full-screen view keys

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
| `s` | The Settings page: masking, the clipboard, loading this project's keys in its shells, automatic updates, checking for a newer version, a backup, and uninstalling. Enter changes or runs the selected one |
| esc | Clear the search, hide values, or go back to your keys |
| `?` | Every key it takes |
| `q` | Quit |

In a pipe or a script, plain `keynook` prints the names instead.

## Backups

`keynook backup` saves your keys, every project's profile values, which keys are shared and what you set for each project in one file, encrypted with a passphrase you choose, and only you can read the file. `keynook restore <file>` puts them back on this or another computer; a key you already have keeps its current value, and Keynook lists it. Run by a coding agent, a system dialog asks you for the passphrase, so the agent can start a backup or a restore when you ask but never learns the passphrase.

The file is in [age](https://age-encryption.org)'s passphrase format, so `age -d` opens it without Keynook too; inside is JSON. Keep the passphrase somewhere safe: without it, nobody can open the file.
