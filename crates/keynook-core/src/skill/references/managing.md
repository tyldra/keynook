# Managing keys, profiles and projects headless

Everything here works without a terminal, and none of it prints a value. Commands act on
the project of the current folder (the folder holding `.git`), so `cd` into a project
before working on its profiles.

## Look first

- `keynook status --json`: the names the project reads, which are missing, its current
  profile, approval.
- `keynook list --json`: the person's own keys. `--profile qa` lists a profile's names.
- `keynook profile --json`: the project's profiles, the current one and the names in each.
- `keynook profile --all --json`: every project that has profiles, with its folder.
- `keynook share --json`: the keys every terminal and app gets.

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
- `keynook profile qa` makes qa the project's current profile.
- `keynook profile staging --new` makes an empty profile without switching to it.
- `keynook profile qa --rename staging` renames a profile; its values move with it.
- `dev`, `qa`, `prod` are the usual names; `development` and `production` mean `dev`
  and `prod`. `prod` and `live` ask the person every time their keys go out.

## Projects

- `keynook need NAME` adds a name the project's files don't list; `--remove` takes it out.
- `keynook use NAME KEY` fills NAME from another key here; `keynook use NAME NAME` goes
  back.
- `keynook shell on` / `off` loads the project's keys in shells inside it. It asks the
  person; suggest it only when asked, since programs started there can read them.

## Settings

`keynook settings` shows them; `keynook settings NAME VALUE` changes one: `approval on|off`,
`grant 1h|never`, `mask on|off`, `clipboard SECONDS`. Anything that widens access asks the
person first. Change settings only when the person asks.

## Deleting

Only when the person asks for exactly that, naming what to delete:
`keynook remove NAME --yes`, `keynook remove NAME --profile qa --yes`,
`keynook profile qa --remove --yes` (the profile and every value in it). A deleted value
can't be recovered.

## The person's own view

Plain `keynook` opens a full-screen view for the person: their keys, and with `p` every
project's profiles. Mention it when they want to look around themselves; don't open it.
