### Fixed

- **`keynook run` hides a value that starts with another key's value.** When a command printed the longer value in pieces, Keynook could mask only the shorter one and let the rest through. ([#182](https://github.com/tyldra/keynook/pull/182))
- **Exports and backups leave the folder you choose as it was.** They used to make it readable only by you. The file itself is now private before it holds any value, and `keynook backup --to name.age` works without a folder in front. ([#182](https://github.com/tyldra/keynook/pull/182))
- **An export in a git worktree or submodule is kept out of git too.** If Keynook can't add it to the repository's exclude list, it stops with "Couldn't keep … out of git" and writes nothing. ([#182](https://github.com/tyldra/keynook/pull/182))
