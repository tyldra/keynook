# When something doesn't work

- A program fails for a missing key: `keynook status --json` names what's missing. Add it
  with `keynook add NAME` (or `--profile NAME` for a profile); the person types the value.
  If the project reads it under another name, `keynook use NAME KEY`.
- Keys in plain text (a `.env` with values, `.env.qa`, an `export` in a startup file):
  tell the person; `keynook scan` moves them in, each `.env.<name>` into that profile, and
  leaves the rest of the file.
- Exit status 77: not approved. See [running.md](running.md).
- Anything else: `keynook doctor` checks the secret store, approval, plain-text keys, this
  skill and leftovers, and says what to do.

## Only the person, at their own terminal

`keynook get`, `keynook copy` (also with `--profile`), `keynook run --no-mask`,
`keynook backup`, `keynook restore` and the full-screen view work only for a person at a
terminal; don't try them. Never open, decrypt or read a backup file, and never ask for its
passphrase.

`keynook uninstall` only when the person asks for exactly that. It first saves an
encrypted backup, which needs the person at their own terminal; never add `--no-backup`
unless the person said to delete the keys without one.
