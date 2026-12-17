# Shared keys and project shells

How shared keys reach your terminals and apps, and how a project's keys load in its own shells. The [README](../README.md#keys-for-every-program) says which keys to share.

Shared keys live in your login session: a login item puts them there at each login, and Keynook updates the session as soon as you share, change, rename or delete one, so terminals and apps opened afterwards already have them. Sharing the first key also adds a marked `# >>> keynook shared keys >>>` block to your shell's startup file. When the terminal already has the current keys, the block starts no program; over SSH, or in a terminal app opened before a key changed, it asks Keynook for them. Unsharing the last key removes the block and the login item, and so does `keynook uninstall`.

## A project's keys in its own shells

To run a project's commands with no `keynook` in front, let its shells load its keys:

```sh
cd ~/code/shop
keynook shell on
```

A terminal that enters `~/code/shop` (or a folder in it) gets the project's keys, from its default profile, and loses them when it leaves; a shared key it covered goes back to its shared value. Other folders cost nothing: the shell block matches the folder with the shell's own commands and runs Keynook only on entering, leaving, or after a key or the profile changed. Only shells see these keys, not apps opened from the Dock, and any program started there, coding agents included, can read them. `keynook shell off` stops it. zsh, bash and fish; not PowerShell yet.
