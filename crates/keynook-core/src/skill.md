---
name: keynook
description: Use whenever a command needs an API key, token or other secret from the environment (OPENAI_API_KEY, GH_TOKEN, DATABASE_URL and the like), when a program fails for a missing key, or before writing a secret to a .env file. Keynook keeps keys in the system's secret store and hands them to one command at a time.
---
<!-- written by keynook; keynook setup updates it and keynook uninstall removes it -->

# Keynook

Keys live in the system's secret store. You never see their values.

- Start programs that need keys with `keynook run -- <command>`, from the project's folder.
  It fills the names the project reads (from `.env.example`, `.env` and the like),
  hides any value the program prints, and exits with the program's status.
- Check first with `keynook status --json`: which names the project reads, which keys are
  missing, and whether access is granted. It never contains a value. `keynook list --json`
  gives the names of every stored key, also without values.
- A tool that reads `.env` itself (a framework, Docker Compose): never write the file. Start
  `keynook env-file` in the background; it serves the project's `.env` from a pipe that never
  touches the disk, until you stop it with Ctrl-C (macOS and Linux).
- A missing key: run `keynook add NAME`. The person types the value in a system dialog.
  Never ask for a key in chat, and never write one to a file, a command line or a commit.
- A name the files don't list: `keynook need NAME`. A key under another name:
  `keynook use NAME KEY`.
- Access not granted (exit status 77, only when the person turned approval on): the person approves with Touch ID, Windows Hello or
  the device password when the prompt shows. If it can't show, ask them to run
  `keynook allow --for 1h` in a terminal. Don't retry in a loop.
- Keys in plain text (a `.env` with values, an `export` in a startup file): tell the person;
  `keynook scan` moves them into the store.
- Never try to read a value: `get` and `copy` work only for a person at a terminal.
- A key every program should have (the person asks for it): `keynook share NAME`, which
  asks them to approve; `keynook unshare NAME` stops it; `keynook share --json` lists them.
  A shared key is in your own environment, and nothing masks it there: never print it
  (`echo $NAME`, `env`, `printenv`) or run anything that dumps the environment.
- Something doesn't work: `keynook doctor` checks the secret store, approval, plain-text keys
  and this skill.
