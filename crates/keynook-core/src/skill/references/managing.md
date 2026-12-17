# Managing keys, profiles and projects headless

Contents: look first, keys, profiles, projects, a new project, exports,
settings, keynook itself, backups, deleting, the person's own view.

Everything here works without a terminal, and none of it prints a value. Commands act on
the project of the current folder (the folder holding `.git`), so `cd` into a project
before working on it; `keynook profile --all --json` gives each project's folder.

## Look first

- `keynook status --json`: Keynook's `version`, the project, its folder, its
  `default_profile` and `profiles`, `shell`, `env_files`, and `needs`:
  each name it reads with `present`, `in_profile` and, when missing, `add_with`.
  `--profile qa` gives the needs for qa instead (`profile` names which one).
- `keynook list --json`: the person's own keys. `--profile qa` lists a profile's names.
- `keynook profile --json`: the project's profiles, the default one (`current`) and the names in each.
- `keynook profile --all --json`: every project that has profiles, with its folder.
- `keynook share --json`: the keys every terminal and app gets.
- `keynook settings --json`: `mask` (values hidden in `keynook run`'s output) and
  `clipboard_seconds`.

## Keys

- `keynook add NAME` stores a new key, shared with new terminals and apps;
  `--private` keeps it for `keynook run` only. The person types the value in a system
  dialog. Never ask for a value in chat, and never pipe one in yourself.
- `keynook set NAME` replaces a value the same way.
- `keynook rename OLD NEW` keeps the value; projects that used it follow.
- `keynook share NAME [NAME...]` gives keys to every new terminal and app;
  `keynook share --all` gives every key. `keynook unshare NAME [NAME...]` and
  `keynook unshare --all` stop it. Share only when the person asks, since any program,
  you included, can then read them.

## Profiles

- `keynook add NAME --profile qa` stores a value in the project's qa profile, which is
  made with its first key; `keynook set NAME --profile qa` replaces one.
- `keynook rename OLD NEW --profile qa` renames a value in that profile.
- `keynook profile qa` makes qa the project's default profile: what plain `keynook run`,
  `.env` and its shells get. Every profile stays usable by name, several at once.
- `keynook profile staging --new` makes an empty profile without making it the default.
- `keynook profile qa --rename staging` renames a profile; its values move with it.
- `dev`, `qa`, `prod` are the usual names; `development` and `production` mean `dev`
  and `prod`.
- A name one profile holds and another lacks shows as missing in the other, with
  `add_with` naming that profile.

## Projects

- `keynook need NAME` adds a name the project's files don't list; `--remove` takes it out.
- `keynook use NAME KEY` fills NAME from another key here; `keynook use NAME NAME` goes
  back.
- `keynook shell on` / `off` loads the project's keys in shells inside it.
- `keynook env-file on` / `off` serves its profiles as .env files (see running.md).
- `shell on` and `env-file on` let programs read the keys; run them only when the
  person asks.

## A new project

Keys go into Keynook, never into a file on disk. `keynook profile dev --new` (and qa,
prod as the person wants), then `keynook add NAME --profile dev` per key, or
`keynook add NAME` for one that's the same everywhere. The person types each value in a
dialog. List the names, without values, in a committed `.env.example`, or add them with
`keynook need NAME`. Check with `keynook status --json --profile dev`.

## Exports

Only when the person asks for files with values in them. `keynook export` writes .env
files, each readable only by the person, kept out of git, never replacing a served file or
one already there (`--force` replaces):

- Their own keys, in `keys.env`: `keynook export NAME [NAME...]`, or `--all`.
- Profiles of the project here, as `.env.<profile>`: `keynook export --profile dev`,
  repeat `--profile` for more, or `--all-profiles`. A profile's file holds what
  `.env.<profile>` would serve: its values, and the person's own keys for the rest.
- Other projects: `--project NAME` (or its folder), repeated for several; each gets its
  own folder. `keynook profile --all --json` lists them.
- Where: a new folder in Downloads unless `--to` names a folder, or for one file the file
  itself (`--to .env.dev`). `--json` lists the files and names written, never values.

Tell the person where the files are and that they hold values in plain text. Never read,
open, copy, move or commit them, and never export just to look at something.

## Settings

`keynook settings NAME VALUE` changes one: `mask on|off`, `clipboard SECONDS`. Change
settings only when the person asks.

## Keynook itself

- `keynook doctor` checks the secret store, plain-text keys, this skill, the
  .env file server and leftovers, and says what to do. Exit status 1 means it found
  something.
- `keynook update --check` says whether a newer version is out. `keynook update` installs
  it and `keynook update --auto on|off` sets updating by itself: only when the person asks.
- `keynook setup` writes this skill for the coding agents installed here.
- `keynook --version` (or `version` in `status --json`) is this copy's version.

## Backups

Only when the person asks for one.

- `keynook backup` saves every key, profile value, shared key and project setting in one
  encrypted file in their Downloads folder; `--to FILE` puts it elsewhere. A system dialog
  asks the person for the passphrase, twice; you never see it. Never ask for it in chat,
  and never read or open the file.
- `keynook restore FILE` puts a backup back; a dialog asks the person for its passphrase.
  Keys they already have keep their value and are listed.
- Exit status 1 with "Cancelled" means the person closed the dialog: don't retry.

## Deleting

Only when the person asks for exactly that, naming what to delete:
`keynook remove NAME --yes`, `keynook remove NAME --profile qa --yes`,
`keynook profile qa --remove --yes` (the profile and every value in it). A deleted value
can't be recovered.

## The person's own view

Plain `keynook` opens a full-screen view for the person: their keys, with `p` every
project's profiles and with `s` the settings, including a backup and the version they
have. Mention it when they want to look around themselves; don't open it.
