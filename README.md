<img src=".github/logo.svg" width="72" height="72" alt="">

# envstray

Finds environment variables that code uses and nothing defines, that are defined and never used, or that the example file leaves out.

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
Required and missing from .env.example
  STRIPE_KEY    src/pay.py:4 (only in .env:2)

Defined twice with different values
  PORT          .env.example:3, .env.example:5

Read by the code, not in .env.example
  DATABASE_URI  src/db.ts:3 (similar: DATABASE_URL)

Defined, no use found
  OLD_FLAG      .env.example:2
```

It fails, with exit code 1, when code that cannot run without a variable is added and `.env.example` does not have it, and when a file gives a variable two different values. It lists every other variable that the code reads and the example lacks, and does not fail for those, because the code may be able to do without.

Is your example file complete? Then use `--strict`, which fails for every new variable without a fallback. If it is not, `envstray example` completes it, or makes one. Without an example file nothing says what the project needs, so a missing variable is only listed.

Two kinds are left out and counted: variables with a fallback in the code, which `--optional` shows, and those that only scripts and workflows use, which `--verbose` shows. Names that the system or a platform sets, such as `HOME`, and those that a Dockerfile, a chart or another configuration gives a value are left out too, and `--verbose` tells which. That nothing uses a variable never fails.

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

In a monorepo each part is held against the nearest example file above it.

### How well it works

Each version was run on public repositories that it had never seen, and its findings were looked up by hand. In the last round, on 48 repositories, 2 findings were certain and both were right. 350 were only listed, and of 55 of those, taken at random, 33 were wrong: mostly the program can do without the variable, or a library reads it by itself.

Two certain findings are too few to promise anything, and some rules have changed since. In the rounds before, with looser rules, between 18% and 95% of the certain ones were wrong. [docs/accuracy.md](docs/accuracy.md) has every round, the repositories, and what is wrong most often.

A repository of 12,000 files takes about 0.5 seconds on 4 cores.

It does not look at values or at the style of env files. [dotenv-linter](https://github.com/dotenv-linter/dotenv-linter) does that well.

## Development

```sh
make check
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
