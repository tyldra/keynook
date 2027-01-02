# Security policy

Keynook handles API keys, so a bug that exposes a key's value is a security
problem: to the terminal, a log, a crash report, another user, or a file
outside your system's secret store (the login Keychain, the Secret Service or
Credential Manager). So is a way for another user on the computer to read or
change your keys, or to run code through Keynook.

A key reaching a program it shouldn't is a security problem too: a private key
in the login session or in a new terminal's environment, or a key a project
doesn't read in its shells, its served `.env` files or `keynook run` (unless
named with `-k`).

Out of scope, because it is how Keynook works and
[docs/how-it-works.md](docs/how-it-works.md) says so: any
process in your own login session can read the shared keys Keynook publishes to
the session, a program inherits the keys of the shell that starts it, any
program in a project can read the `.env` files Keynook serves for it, and
`launchctl setenv` (macOS) and `systemctl --user set-environment` (Linux)
show a value in the process list for the moment they run. Any program running
as you can also read a key from the store: on macOS the Keychain items trust
`/usr/bin/security`, so `security find-generic-password` reads one without a
prompt, and on Linux and Windows the Secret Service, while unlocked, and
Credential Manager answer any program of yours.
A file `keynook export` writes holds values in plain text, readable only by
you, because that is its purpose.

In scope as well: `keynook` showing a message, flag or value from
`app.json` on the `feed` branch that isn't signed with the key it carries, a
copy from the install script or by hand installing an archive that file doesn't
list, an automatic Homebrew update from a formula that doesn't match it, and any change
Keynook makes outside its own folder (`~/.config/keynook`, or
`%APPDATA%\keynook` on Windows) other than what
[Everything Keynook adds](docs/how-it-works.md#everything-keynook-adds) lists,
or one that `keynook uninstall` leaves behind.

## Supported versions

Security fixes go into the newest release only. Update with
`brew upgrade keynook` or `keynook update`.

Releases are built by the release workflow from a `v*` tag, which only
maintainers can push and nobody can move or delete afterwards, with a SHA-256
checksum and a build provenance attestation. A release archive that
`gh attestation verify <archive> --repo tyldra/keynook` doesn't accept didn't
come from this repository; report it.

The release workflow then signs the release's checksums for updates into
`app.json` on the `feed` branch, only after a maintainer approves the run and
after checking those attestations (`scripts/sign-release.sh`). The private key
is stored only in the `feed` environment, which only `v*` tags reach and
which waits for that approval, and in the maintainer's Keychain, so a pull
request, a release page or another workflow can't give a copy a new program. Each signed file has a higher
number than the last, and a copy keeps the highest it has seen, so an older file
served again can't bring back a release that was withdrawn.

## Reporting a vulnerability

Do not report security vulnerabilities through public issues or pull
requests, and never include a real key in a report.

Report privately through
[GitHub private vulnerability reporting](https://github.com/tyldra/keynook/security/advisories/new).
If you cannot use GitHub, email yogeshprasad098@gmail.com.

Include as much of the following as you can:

- The commit or version you built (`keynook --version`).
- Your operating system and its version, and your shell.
- The type of issue and its impact.
- Step-by-step reproduction with made-up key names and values.
- Any known workaround.

## What to expect

- Acknowledgement within 7 days.
- An initial assessment, including severity, within 14 days.
- Progress updates until resolution.
- A fix, a GitHub Security Advisory and, where applicable, a CVE. You are
  credited in the advisory unless you ask not to be.

This is a volunteer-maintained project; these are targets, not guarantees.

## Disclosure policy

The project follows coordinated disclosure. Please give maintainers a
reasonable time to release a fix, normally up to 90 days, before public
disclosure. Maintainers will agree a disclosure date with you.

## Verifying releases

Each release lists the SHA-256 checksum of every file in `SHA256SUMS`, and each
archive and package has a build provenance attestation. Verify a download in the
folder that holds both (up to 2.3.0, each file has its own `.sha256` instead):

```sh
sha256sum --check --ignore-missing SHA256SUMS   # macOS: shasum -a 256, same options
gh attestation verify keynook-<version>-<system>.tar.gz --repo tyldra/keynook
```
