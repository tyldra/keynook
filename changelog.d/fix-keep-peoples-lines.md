### Fixed

- **Your own lines stay when Keynook's block in a startup file has lost its last line.** Updating or removing that block deleted everything after it. Keynook now leaves the file alone and names the missing line; put it back or delete the block. ([#183](https://github.com/tyldra/keynook/pull/183))
- **`keynook scan` reads shell history as the shell does.** From `KEY="two words"` it stored only part of the value and then deleted the line. It now takes the whole value, skips one that only the shell can work out, such as `"$OTHER"`, and leaves a file alone when its lines moved while you answered. ([#183](https://github.com/tyldra/keynook/pull/183))
- **A 0.x project that couldn't be moved is tried again.** Keynook deleted its old files even when saving the project failed. ([#183](https://github.com/tyldra/keynook/pull/183))
- **`keynook uninstall` removes every copy of the agent skill that `keynook setup` made**, also after the skill moved to `~/.agents/skills` or setup stopped halfway. ([#183](https://github.com/tyldra/keynook/pull/183))
