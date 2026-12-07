# Remote config

Keynook reads `app.json` from the `feed` branch with every update check: in the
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
  `config.flag("name", false, &context)` from
  `updates::remote()`.
- **values:** `{"name": {"number": 30}}`, read with
  `config.value("name", 5.0, &context)`.

- **release:** the version, and each archive's SHA-256, that copies may
  install by themselves, and the only one `keynook update` installs over a
  copy from the install script or by hand. The release workflow's `feed` job
  writes and signs it once the maintainer approves the run; don't edit it by
  hand.

Items, flags and values can take `when`: `below` and `atLeast` (versions), `tapped` (a
Homebrew tap on the Mac), `installedFrom` (the tap Homebrew installed
Keynook from) and `homebrew` (true or false). Items also take `until`.
Target narrowly, so people who already did the thing never see it.

Nothing in the file runs. A new kind of block or action needs a release.

The file's `serial` goes up with every signature, and `app` is "keynook": Keynook
keeps the file with the highest number, so an older one served again changes
nothing. Going back to an earlier file takes a new signature; a revert alone
does nothing. `sign` raises `serial`. A file without either needs
`"serial": 0, "app": "keynook",` first; `sign-release.sh` adds them.

Edits go to the `feed` branch, which takes pushes but no force push or
deletion. After any edit, sign it and push both files:

```sh
git worktree add ../keynook-feed feed
swift scripts/remote-config.swift sign ../keynook-feed/app.json
git -C ../keynook-feed add app.json app.json.sig
git -C ../keynook-feed commit -m "feed: <what changed>"
git -C ../keynook-feed push origin feed
```

This folder on `main` is the copy versions up to 1.0.0 read. The release that
moves them to the `feed` branch is signed into it once by hand
(`./scripts/sign-release.sh <version>`); after that it stays as it is.

The test `the_repositorys_own_feed_verifies_and_a_changed_byte_does_not` fails
when this folder's two files don't match. The
private key lives in the maintainer's login Keychain (service
`tyldra.remote-config`) and in the `release` environment as `FEED_SIGNING_KEY`; keynook carries the public key in
`crates/keynook-core/src/remote_config.rs`.
