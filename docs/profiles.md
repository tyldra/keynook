# Profiles and .env files

How a project's profiles reach tools that read `.env` files, and how to write real files. The [README](../README.md#profiles-dev-qa-prod) introduces profiles.

## Profiles as .env files

Most tools already pick a profile by the file they read: `next dev` and `vite` read `.env.development`, `next build` and `next start` read `.env.production`, `vite --mode qa` reads `.env.qa`. Turn this on once, and Keynook keeps those files in the project, answered from the profiles, with nothing written to disk (macOS and Linux):

```sh
cd ~/code/shop
keynook env-file on     # .env, .env.dev, .env.qa, .env.prod, and .env.development and .env.production
```

The project's scripts stay as they were, with no `keynook` in them:

```json
"scripts": {
  "dev":   "next dev",
  "build": "next build",
  "qa":    "node --env-file-if-exists=.env.qa server.js"
}
```

`npm run dev` gets dev's values, `npm run build` prod's and `npm run qa` qa's, and different terminals can run different profiles at once. Each profile is a file `.env.<profile>`; dev and prod also answer as `.env.development` and `.env.production`, the names frameworks read. `.env` holds the keys the project reads that no profile fills. A new profile gets its file at once, and `keynook env-file off` removes them all.

Programs read the files as they would any `.env` file, without a prompt.

## Reading the files from any tool

A tool that reads .env files itself needs nothing. Anything else reads one with a flag or a line, and these forms also carry on when the file isn't there:

| Tool | Reads `.env.qa` with |
| --- | --- |
| Next.js, Vite, Remix, Nuxt, Astro | nothing: they read `.env.development`, `.env.production` and `--mode qa` themselves |
| Node (22.9 or later) | `node --env-file-if-exists=.env.qa app.js` |
| Bun | `bun --env-file=.env.qa app.ts` |
| Deno | `deno run --env-file=.env.qa main.ts` |
| Docker Compose | `env_file: [{ path: .env.qa, required: false }]` |
| Python, Ruby, Go, PHP | the dotenv library: `load_dotenv(".env.qa")`, `Dotenv.load(".env.qa")`, `godotenv.Load(".env.qa")` |

A program that reads only its environment, such as `psql` or `curl` typed by hand, takes its keys from `keynook run -- <command>` instead.

## Teammates without Keynook

Nothing Keynook does goes into the repository: the files are pipes on your machine, each listed in your own `.git/info/exclude`, never in `.gitignore` or a commit. A teammate without Keynook keeps their own `.env.qa`, or none, and runs the same `npm run qa`. So:

- Keep `keynook` out of shared scripts and config; use the forms above, which work with your served file, their real file or no file.
- List the names a project reads in a committed `.env.example` with no values. Keynook reads it, and it tells a teammate what to fill.

## What the files can't do

What a program prints from them isn't masked, since nothing stands between it and your terminal. For a command whose output others will see, run it as `keynook run --profile qa -- <command>`, which shows each value as `<NAME>`. A real file of the same name is left alone: move its values with `keynook scan` first.

If the project already has a `.env` with the real values, `keynook scan` moves them into your secret store instead of `keynook add`. For a tool that reads `.env` itself, such as Docker Compose, `keynook env-file -- docker compose up` serves it without writing it to disk only while the command runs, when the project's files aren't always on (macOS and Linux).

## Exporting to files

When a server, a teammate or a tool needs a real file, `keynook export` writes one. Each file is readable only by you, kept out of git when it lands in a repository, and never replaces a file Keynook serves or one already there (`--force` replaces it):

```sh
keynook export --profile dev                  # .env.dev, as keynook env-file would serve it
keynook export --profile dev --profile qa     # two profiles
keynook export --all-profiles                 # every profile of the project here
keynook export --profile dev --project shop --project api   # two projects, a folder each
keynook export OPENAI_API_KEY GH_TOKEN        # some of your own keys, in keys.env
keynook export --all --to ~/keys.env          # every key of yours, into one file
```

Files go to a new folder in Downloads unless `--to` names a folder, or for one file the file itself. The command prints the files and the names in each, never a value. Delete the files when you're done.
