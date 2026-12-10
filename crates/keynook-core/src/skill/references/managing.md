# Managing keys, profiles and projects headless

Everything here works without a terminal, and none of it prints a value. Commands act on
the project of the current folder (the folder holding `.git`), so `cd` into a project
before working on it; `keynook profile --all --json` gives each project's folder.

## Look first

- `keynook status --json`: Keynook's `version`, the project, its folder, `approval` and
  `granted_until`, its `default_profile` and `profiles`, `shell`, `env_files`, and `needs`:
  each name it reads with `present`, `in_profile` and, when missing, `add_with`.
  `--profile qa` gives the needs for qa instead (`profile` names which one).
- `keynook list --json`: the person's own keys. `--profile qa` lists a profile's names.
- `keynook profile --json`: the project's profiles, the default one (`current`) and the names in each.
- `keynook profile --all --json`: every project that has profiles, with its folder.
- `keynook share --json`: the keys every terminal and app gets.
- `keynook settings --json`: `approval`, `grant_minutes` (0: until revoked), `mask`,
  `clipboard_seconds`, `file_approval` (served .env files ask on first read; off by default).

## Keys

- `keynook add NAME` stores a new key, shared with new terminals and apps;
  `--private` keeps it for `keynook run` only. The person types the value in a system
  dialog. Never ask for a value in chat, and never pipe one in yourself.
- `keynook set NAME` replaces a value the same way.
- `keynook rename OLD NEW` keeps the value; projects that used it follow.
- `keynook share NAME` / `unshare NAME` give a key to every new terminal and app, or stop.
  They ask the person; suggest sharing only when asked, since any program can then read it.

## Profiles

- `keynook add NAME --profile qa` stores a value in the project's qa profile, which is
  made with its first key; `keynook set NAME --profile qa` replaces one.
- `keynook rename OLD NEW --profile qa` renames a value in that profile.
- `keynook profile qa` makes qa the project's default profile: what plain `keynook run`,
  `.env` and its shells get. Every profile stays usable by name, several at once.
- `keynook profile staging --new` makes an empty profile without making it the default.
- `keynook profile qa --rename staging` renames a profile; its values move with it.
- `dev`, `qa`, `prod` are the usual names; `development` and `production` mean `dev`
  and `prod`. `prod` and `live` ask the person every time their keys go out.
- A name one profile holds and another lacks shows as missing in the other, with
  `add_with` naming that profile.

## Projects

- `keynook need NAME` adds a name the project's files don't list; `--remove` takes it out.
- `keynook use NAME KEY` fills NAME from another key here; `keynook use NAME NAME` goes
  back.
- `keynook shell on` / `off` loads the project's keys in shells inside it.
- `keynook env-file on` / `off` serves its profiles as .env files (see running.md).
- `shell on` and `env-file on` let programs read the keys without asking each time; run
  them only when the person asks. They ask the person first when approval is on.

## Approval and settings

- `keynook allow --for 1h` approves the project here for a while; `keynook revoke` (or
  `--all`) ends approvals. Approving widens access: leave it to the person.
- `keynook settings NAME VALUE` changes one: `approval on|off`, `grant 1h|never`,
  `mask on|off`, `clipboard SECONDS`, `file-approval on|off`. Anything that widens access
  asks the person first. Change settings only when the person asks.

## Keynook itself

- `keynook doctor` checks the secret store, approval, plain-text keys, this skill, the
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
