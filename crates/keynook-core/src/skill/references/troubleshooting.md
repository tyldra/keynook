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
- Keys in plain text (a `.env` with values, `.env.qa`, an `export` in a startup file):
  tell the person; `keynook scan` moves them in, each `.env.<name>` into that profile, and
  leaves the rest of the file.
- Exit status 77: not approved. See [running.md](running.md).
- Anything else: `keynook doctor` checks the secret store, approval, plain-text keys, this
  skill, the .env file server and leftovers, and says what to do.

## Only the person, at their own terminal

`keynook get`, `keynook copy` (also with `--profile`), `keynook run --no-mask` and the
full-screen view work only for a person at a terminal, since each shows or hands out a
value; don't try them. `get` and `copy` also ask the person with the system prompt every
time. Backups are yours to start when asked (see
[managing.md](managing.md)), but never open, decrypt or read a backup file, and never ask
for its passphrase.

`keynook uninstall` only when the person asks for exactly that. Run by you, it asks the
person with the system prompt first, every time. It first saves an
encrypted backup, which needs the person at their own terminal; never add `--no-backup`
unless the person said to delete the keys without one.
