# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/),
and this project adheres to [Semantic Versioning](https://semver.org/).

<!--
Section order: a one-sentence summary in bold (left out when the release
has one entry), Security, Highlights (3 to 5, only for large releases), then
Added, Changed, Deprecated, Removed, Fixed. Leave out empty headings. Each
entry is what a user now sees, with its pull request link. Credit outside
contributors with "by @handle"; they then appear in the release's
Contributors list. Entries for work before the repository was public have
no link.
On release, rename Unreleased to [x.y.z] - YYYY-MM-DD and add a link below.
-->

## [Unreleased]

### Added

- `keynook`, a command-line tool that keeps API keys in the login Keychain and lists, adds, changes, renames and removes them without printing their values.
- Keys reach every new shell through `eval "$(keynook init zsh)"` (or bash), and apps opened after login through `keynook agent install`.
- `keynook run -- <command>` starts one command with your keys, and `keynook env` writes them as shell exports, a .env file or JSON.
- `keynook copy` puts a value on the clipboard, marked so clipboard managers skip it, and clears it after 45 seconds.
- `keynook doctor` checks the registry, the Keychain, apps, the login agent and the shell, and names the command that fixes each problem.

[Unreleased]: https://github.com/tyldra/keynook/commits/main
