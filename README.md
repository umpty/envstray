<img src=".github/logo.svg" width="72" height="72" alt="">

# envstray

Finds environment variables that code uses and nothing defines, that are defined and never used, or that the example file leaves out.

Not released yet.

## Install and update

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/umpty/install/main/install.sh | sh -s -- envstray
```

Windows:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/umpty/install/main/install.ps1))) -Name envstray
```

Run the same command again to update. With Homebrew: `brew install umpty/tap/envstray` and `brew upgrade`.

## Usage

```sh
envstray check
```

```
Required and missing
  STRIPE_KEY    src/pay.py:4 (only in .env:2)

Defined twice with different values
  PORT          .env.example:3, .env.example:5

Possibly missing
  DATABASE_URI  src/db.ts:3 (similar: DATABASE_URL)

Defined, no use found
  OLD_FLAG      .env.example:2
```

It exits with 1 when something is certain: the program stops without a variable that your `.env.example` does not have, or a file gives one two different values. The rest is shown and does not fail, because the code may be able to do without. `--strict` makes what is possibly missing fail too. That nothing uses a variable never fails.

A project without an example file never said what it needs, so there nothing is certainly missing. `envstray example` makes the file.

What only a private file such as `.env` defines counts as missing, so the result is the same on your machine and in a pipeline. No file leaves your machine.

Values in env files and Compose files are not printed, and neither is a part of one that looks like a name, such as the end of `pass$WORD`. Two limits: in a shell script or a step of a pipeline every `$NAME` counts as a variable, also inside a password that was written there, and in an env file a line `ABC=xyz` counts as an assignment, also inside a secret of several lines without quotes.

To add the missing names to the example file, without values, or to make one:

```sh
envstray example --dry-run
envstray example
```

More examples:

```sh
envstray check --strict --ignore 'LEGACY_*' apps/web
envstray check --json
envstray list --name 'STRIPE_*'
```

`envstray help check`, `help list` and `help example` describe every option, the JSON output and the exit codes. `envstray completions <shell>` prints a completion script and `envstray man` the manual page.

### What it reads

- Code in JavaScript, TypeScript, Python, Go, Rust, PHP, Ruby and shell, with the usual libraries and frameworks, and your own functions that read a variable by name. [docs/forms.md](docs/forms.md) shows every form that is recognized.
- Env files by any usual name, also when git ignores them: `.env`, `.env.local`, `.env.example`, `env.sample`, `secrets.env.template`. [docs/env-files.md](docs/env-files.md) shows how it reads what the loaders do not agree on.
- Docker Compose files and the workflows of GitHub, GitLab, Gitea and Forgejo.

A variable with a fallback in the code is not reported, unless you ask for it with `--optional`. In a monorepo each part is held against the nearest example file above it.

### How well it works

Each version was run on public repositories that it had never seen, and its findings were looked up by hand. In the last round, on 48 repositories, 2 findings were certain and both were right. 350 were possible, and of 55 of those, taken at random, 33 were wrong: mostly the program can do without the variable, or a library reads it by itself.

Two certain findings are too few to promise anything. In the rounds before, with looser rules, between 18% and 95% of the certain ones were wrong. [docs/accuracy.md](docs/accuracy.md) has every round, the repositories, and what is wrong most often.

A repository of 12,000 files takes about 0.5 seconds on 4 cores.

It does not look at values or at the style of env files. [dotenv-linter](https://github.com/dotenv-linter/dotenv-linter) does that well.

## Development

```sh
make check
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
