# When something doesn't work

- A program fails for a missing key: `keynook status --json` names it, and its `add_with`
  is the command that adds it where it belongs (your own keys, or `--profile NAME` when
  another profile holds it). The person types the value. If the project reads it under
  another name, `keynook use NAME KEY`.
- A tool finds no .env file, or waits forever reading one: `keynook doctor` says whether
  the .env file server runs. The person starts it again with `keynook env-file on` in that
  project. A real file where a served one should be is left alone: its values belong in
  the store (`keynook scan`), then the file can go.
- A dev server restarts over and over after `env-file on`: its file watcher reacts to the
  served files. Tell the person; Vite takes `server.watch.ignored: ['**/.env*']`.
- Keys in plain text (a `.env` with values, `.env.qa`, an `export` in a startup file or
  shell history): `keynook scan --list` from the project's folder names each one with its file and line, never a
  value. Tell the person. `keynook scan` moves them in, each `.env.<name>` into that
  profile, and deletes their lines from those files. Run `keynook scan --yes` only when the
  person asks: it changes their startup files and history, and shares what it takes from
  them.
- Anything else: `keynook doctor`, which says what to do.

## Only the person, at their own terminal

`keynook get`, `keynook copy` (also with `--profile`), `keynook run --no-mask` and the
full-screen view work only for a person at a terminal, since each shows or hands out a
value; don't try them. When the person wants to see a value, give them the command to run
themselves, such as `keynook get NAME` or `keynook get NAME --profile qa`. Backups are
yours to start when asked ([managing.md](managing.md)).

`keynook uninstall` only when the person asks for exactly that. It first saves an
encrypted backup, which needs the person at their own terminal; never add `--no-backup`
unless the person said to delete the keys without one.
