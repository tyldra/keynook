# Running programs with keys

Look first: `keynook status --json` from the project's folder names its profile
(`profile`), its profiles (`profiles`), the .env files Keynook serves (`env_files`) and each
name it reads, with `add_with` on a missing one.

## keynook run

- `keynook run -- <command>` from the project's folder (or a folder inside it) fills the
  names the project reads, from `.env.example`, `.env` and the like, masks any value the
  program prints as `<NAME>`, and exits with the program's status.
- `-k NAME` passes one more of the person's keys by name.
- It works for any program, whatever it reads, on every system.

## Profiles

- A project can have profiles (dev, qa, prod...), each with its own values under the same
  names. When the person says environment, stage or env, they mean a profile. A name a
  profile doesn't hold comes from the person's own key of that name.
- `keynook run --profile qa -- <command>` uses one for one command; without it the
  project's current profile is used.
- `prod` and `live` ask the person every time their keys go out, even with approval off.

## Profiles as .env files

- With `keynook env-file on`, the project's `.env` and a `.env.<profile>` file for each
  profile are always there, answered by Keynook with nothing on disk: `.env.dev`,
  `.env.qa`, `.env.prod`, and for dev and prod also `.env.development` and
  `.env.production`. `.env` holds the keys the project reads that no profile fills.
- Tools pick the profile by the file they already read, so run commands as they are:
  `next dev` and `vite` read `.env.development` (dev), `next build` and `next start` read
  `.env.production` (prod), `vite --mode qa` and `node --env-file=.env.qa server.js` read
  `.env.qa`. Several profiles can run at once in different terminals.
- Never read those files yourself (`cat`, an editor, code), and never write a real file in
  their place. What a program prints from them isn't masked.
- Turning it on or off (`keynook env-file on` / `off`) is the person's choice: suggest it
  when they want scripts left unchanged, and run it only when they ask. macOS and Linux.

## package.json scripts

Two ways; ask which the person wants:

- Files served (`keynook env-file on`): leave the scripts as they are, such as
  `"dev": "next dev"`, `"build": "next build"`, `"qa": "node --env-file=.env.qa server.js"`.
- Or put Keynook in the scripts, which also masks output:
  `"dev": "keynook run --profile dev -- next dev"`,
  `"start": "keynook run --profile prod -- next start"`.

## A tool that reads .env, files not served

Never write the file. Run `keynook env-file -- <command>`: `.env` is a pipe there only
while the command runs, and the command's output is masked. Add `--profile NAME` for a
profile, and a path for another file name:
`keynook env-file --profile qa .env.qa -- node --env-file=.env.qa server.js`.
Not on Windows; use `keynook run` there.

## Approval

- Exit status 77 means not approved. The person approves with Touch ID, Windows Hello or
  the device password when the prompt shows. Don't retry in a loop.
- If no prompt can show, ask them to run `keynook allow --for 1h` in their own terminal.
- `keynook status --json` shows `approval` and `granted_until`.

## Shells

With `keynook shell on` (the person's choice), shells inside the project already have its
keys, from its current profile, so its own commands run without `keynook run` in front.
