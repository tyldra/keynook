### Changed

- **`keynook rename` and `keynook remove` can exit with 1 although the key changed.** They do when the key was shared and your terminals and apps couldn't be updated, and say what failed, as `keynook set` already did. Before, they said nothing and exited with 0. ([#184](https://github.com/tyldra/keynook/pull/184))
- **An empty `NO_COLOR` no longer turns colour off** in what commands print, as in the full-screen view. Set it to any value, such as `NO_COLOR=1`. ([#184](https://github.com/tyldra/keynook/pull/184))

### Fixed

- **A locked keyring no longer takes your shared keys away.** When Keynook couldn't read them, changing one removed the block in your startup file and the login item, as if nothing was shared. Both now stay. The full-screen view also says when terminals and apps couldn't be updated. ([#184](https://github.com/tyldra/keynook/pull/184))
- **On macOS and Linux, a paste in the full-screen view never runs as commands.** One with a line break entered its first line and typed the rest as keys. A paste into a field now goes in whole, or not at all when it has more than one line. On Windows a paste still arrives as typed keys, so its later lines can run. ([#184](https://github.com/tyldra/keynook/pull/184))
- **Ctrl with a letter no longer acts as that letter in the full-screen view.** ([#184](https://github.com/tyldra/keynook/pull/184))
- **`keynook env-file` keeps serving after a read that finds the store locked.** That program gets an empty file and Keynook says why; the next read works once the store is open. ([#184](https://github.com/tyldra/keynook/pull/184))
- **`keynook list | head -1` no longer ends in a panic**, nor does any other command whose reader stops early. ([#184](https://github.com/tyldra/keynook/pull/184))
- **Messages that were wrong are right.** The New profile panel said prod asks every time, the welcome said only projects get keys, and counts read "1 keys". ([#184](https://github.com/tyldra/keynook/pull/184))
