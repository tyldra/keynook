# Remote config

Keynook reads `app.json` from `main` with every update check: in the
background at most once an hour after a command, and at login through the
login agent. It keeps the last copy whose signature checked out, so its
messages show right after an update, even offline.

What it can change without a release:

- **items:** a `prompt` (printed after a command typed in a terminal, at most
  once a day, and shown in the full-screen view's status line) or a `banner`
  (status line only), with a title, body, optional commands and an https
  link. `later` shows it again a day later; `done` shows it once.
  `keynook news` prints every message that applies now.
- **flags:** `{"name": {"on": true}}`, read in code with
  `config.flag("name", default: false, context:)` from
  `Updates.remoteConfig()`.
- **values:** `{"name": {"number": 30}}`, read with
  `config.value("name", default: 5, context:)`.

Each one can take `when`: `below` and `atLeast` (versions), `tapped` (a
Homebrew tap on the Mac), `installedFrom` (the tap Homebrew installed
Keynook from) and `homebrew` (true or false). Items also take `until`.
Target narrowly, so people who already did the thing never see it.

Nothing in the file runs. A new kind of block or action needs a release.

After any edit, sign it and commit both files:

```sh
swift scripts/remote-config.swift sign feed/app.json
```

The test `repositoryFileIsSigned` fails when the two don't match. The
private key lives in the maintainer's login Keychain (service
`tyldra.remote-config`); keynook carries the public key in
`Sources/KeynookCore/RemoteConfig.swift`.
