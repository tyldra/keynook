# Running programs with keys

Look first: `keynook status --json` from the project's folder names its default profile
(`default_profile`), its profiles (`profiles`), the .env files Keynook serves (`env_files`)
and each name it reads, with `add_with` on a missing one. `keynook status --json --profile qa`
shows what qa would give.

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
  project's default profile is used. Every profile can run at the same time, each in its
  own command; the default only fills in when none is named.
- `prod` and `live` ask the person every time their keys go out, even with approval off.

## Profiles as .env files

- With `keynook env-file on`, the project's `.env` and a `.env.<profile>` file for each
  profile are always there, answered by Keynook with nothing on disk: `.env.dev`,
  `.env.qa`, `.env.prod`, and for dev and prod also `.env.development` and
  `.env.production`. `.env` holds the keys the project reads that no profile fills.
- Tools pick the profile by the file they already read, so run commands as they are:
  `next dev` and `vite` read `.env.development` (dev), `next build` and `next start` read
  `.env.production` (prod), `vite --mode qa` reads `.env.qa`. Several profiles can run at
  once in different terminals.
- Reading them asks nobody, except prod, which asks the person every time (and every
  profile, on first read, when they turned `file-approval` on). A command that seems to
  hang on start may be waiting for that prompt: tell the person. A file holding only a
  `# Keynook` comment wasn't approved.
- Never read those files yourself (`cat`, an editor, code), and never write a real file in
  their place. What a program prints from them isn't masked.
- Turning it on or off (`keynook env-file on` / `off`) is the person's choice: suggest it
  when they want scripts left unchanged, and run it only when they ask. macOS and Linux.

## Reading a profile's file from any tool

When a tool doesn't read .env files itself, give it the file with a form that carries on
when the file is missing, so the script works for teammates without Keynook too:

- Node 22.9 or later: `node --env-file-if-exists=.env.qa app.js` (not `--env-file`, which
  fails without the file)
- Bun: `bun --env-file=.env.qa app.ts`; Deno: `deno run --env-file=.env.qa main.ts`
- Docker Compose: `env_file: [{ path: .env.qa, required: false }]`
- Python, Ruby, Go, PHP: the dotenv library, such as `load_dotenv(".env.qa")`
- A program that reads only its environment (`psql`, `curl`): `keynook run -- <command>`

## package.json scripts and teammates

- Leave scripts free of `keynook`: teammates may not have it. With the files served, write
  them as above: `"dev": "next dev"`, `"qa": "node --env-file-if-exists=.env.qa server.js"`.
- Never add Keynook's files to `.gitignore` or a commit; Keynook keeps them out of git
  itself, in the person's own `.git/info/exclude`.
- Keep the names the project reads in a committed `.env.example`, with no values.
- `keynook run --profile qa -- <command>` belongs in the person's own terminal, or in a
  script only when they ask and everyone who runs it has Keynook.

## A tool that reads .env, files not served

Never write the file. Run `keynook env-file -- <command>`: `.env` is a pipe there only
while the command runs, and the command's output is masked. Always give the command:
`keynook env-file` without one serves until stopped and never returns. Add `--profile NAME` for a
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
keys, from its default profile, so its own commands run without `keynook run` in front.
