# Running programs with keys

- `keynook run -- <command>` from the project's folder (or a folder inside it) fills the
  names the project reads, from `.env.example`, `.env` and the like, masks any value the
  program prints as `<NAME>`, and exits with the program's status. `-k NAME` passes one
  more of the person's keys by name.
- Projects can have profiles (dev, qa, prod...), each with its own values under the same
  names. When the person says environment, stage or env, they mean a profile.
  `keynook run --profile qa -- <command>` uses one for one command; otherwise the project's
  current profile is used (`keynook status --json` names it). A name a profile doesn't hold
  comes from the person's own key of that name.
- For package.json scripts, suggest putting it there once:
  `"dev": "keynook run --profile dev -- next dev"`,
  `"start": "keynook run --profile prod -- next start"`.
- A tool that reads `.env` itself (Docker Compose, some frameworks): never write the file.
  Run `keynook env-file -- <command>` (add `--profile NAME` for a profile): `.env` is a
  pipe there only while the command runs, and the command's output is masked. Not on
  Windows.
- With `keynook env-file on` (the person's choice), the project's `.env` and
  `.env.<profile>` files (`.env.dev`, `.env.qa`, `.env.prod`, `.env.development`,
  `.env.production`) are pipes Keynook answers. Run the project's commands as they are
  (`npm run dev`, `node --env-file=.env.qa server.js`): the tool reads the file that picks
  its profile. Never read those files yourself, never write real ones in their place, and
  don't turn it on or off unless the person asks. `keynook status` says whether it's on.
- Exit status 77 means not approved. The person approves with Touch ID, Windows Hello or
  the device password when the prompt shows; `prod` and `live` ask every time, even with
  approval off. If no prompt can show, ask them to run `keynook allow --for 1h` in their
  terminal. Don't retry in a loop.
- With `keynook shell on` (the person's choice), shells inside the project already have its
  keys, so its own commands run without `keynook run` in front.
