# What is recognized

Every example on this page is run by the tests, in a file of its own. In each of them the variable is called `KEY`, or `APP_KEY` when a prefix is involved.

A use counts as one of two kinds:

- **Needed**: the code takes the value as it is, or stops without it. `check` reports it when nothing defines it.
- **With a fallback**: the code has a default or tests whether the variable is there. `check` counts it, and reports it with `--optional`. One test in a file covers every use of that variable in the same file.

## When a finding is certain

Only what is certain makes `check` exit with 1. A missing variable is certain when an env file that everybody has, such as `.env.example`, is above the code and does not have it, and the program stops without it:

- Reading it fails: `os.environ["KEY"]`, `ENV.fetch("KEY")`, `env::var("KEY").unwrap()`, `env("KEY")` of django-environ, `config("KEY")` of decouple, `getOrThrow("KEY")`, a field without a default in a class of pydantic or in a schema that the environment is checked against.
- The code stops: `if (!process.env.KEY) throw ...`, `raise "no key" unless ENV["KEY"]`, also inside a function of the project that is called with the name.
- The code stops where a fallback would be: `ENV["KEY"] || raise("no key")`, `ENV["KEY"] or abort("no key")`, `getenv("KEY") ?: throw ...`, `$_ENV["KEY"] ?? throw ...`, `os.getenv("KEY") or sys.exit("no key")`, `process.env.KEY ?? process.exit(1)`, `env::var("KEY").unwrap_or_else(|_| panic!("no key"))`, `let Ok(key) = env::var("KEY") else { panic!("no key") }`. In JavaScript also `process.env.KEY ?? fail("no key")`, when `fail` is in the same file and has the type `never`, or throws without a condition and never returns.
- A Compose file has `${KEY:?message}`. This one needs no example file, and only an env file, an example file or a script can give it: what a container, a workflow or a chart sets does not reach Compose.

A project without any such env file never said which variables belong in it. Many libraries are like that: whoever uses them, or a platform, sets what they read. There, nothing is missing for certain, and `check` says how many variables that is about. `envstray example` makes the list.

A finding is shown and does not fail when one of these holds:

- A Compose file sets the variable. Whoever starts the program with it has the variable, so the example may leave it out on purpose. The variable is still listed as not in the example.
- A shell script hands it on with `export`. An assignment that is only for the script or for one command, as in `KEY=1 node a.js`, changes nothing, and neither does what one step of a workflow gets.
- The code takes the value as it is: `connect(process.env.KEY)`. Whether it can do without is decided further on.
- The place is in a branch, in a `try`, or behind `||` and the like, so it does not always run.
- Other code of the program tests whether the variable is there, or was given a value for the field.
- The error says that a feature is disabled, unavailable or forbidden.
- A function in Go returns an error. Its caller decides whether to stop, unlike with `log.Fatal` and `panic`.
- The name says that the variable is a choice, such as `SKIP_TESTS` and `CONFIRM`.
- The function has left before in another mode: `if (mode !== "s3") return`, or a `return` that depends on another variable.
- More than ten variables of one file would be certain through the same kind of thing, a library, a class or a function of the project. A program that runs does not miss that many, so more likely it was not understood.
- Only a script, a task or a workflow uses it. Who runs it gives the variable. This is shown with `--verbose` and does not fail with `--strict` either.

A duplicate is certain when the two values differ, in a file that everybody has. That nothing uses a variable is never certain.

## What counts as a use

Comments and the text inside strings never count as a use. Code in tests and examples (`tests/`, `e2e/`, `examples/`, `docs/`, `*.test.ts`, `*_test.go`, `#[cfg(test)]` and the like) shows that a variable is used, but does not make it needed.

## JavaScript and TypeScript

Files ending in `.js`, `.jsx`, `.ts`, `.tsx`, `.mjs`, `.cjs`, `.mts`, `.cts`, `.vue`, `.svelte`, `.astro` and `.prisma`, and scripts that start with `#!` and run in Node, Bun or Deno.

Needed:

```ts
connect(process.env.KEY);

connect(process.env["KEY"]);

connect(process.env.KEY!);

connect(process.env.KEY as string);

connect((process.env as any).KEY);

connect(process?.env?.KEY);

connect(import.meta.env.KEY);

connect(Bun.env.KEY);

connect(Deno.env.get("KEY"));

const { KEY } = process.env;

const { KEY: key } = process.env;

const { KEY, ...rest } = import.meta.env;

const env = process.env;
connect(env.KEY);

import { env } from "node:process";
connect(env.KEY);

import { env as secrets } from "$env/dynamic/private";
connect(secrets.KEY);

import { KEY } from "$env/static/private";

function start(env: NodeJS.ProcessEnv) { connect(env.KEY); }

const name = "KEY";
connect(process.env[name]);

if (!process.env.KEY) throw new Error("no key");

const key = process.env.KEY;
if (!key) { throw new Error("no key"); }

function setting(name: string) { return process.env[name]; }
connect(setting("KEY"));

const env = cleanEnv(process.env, { KEY: str() });

const env = z.object({ KEY: z.string() }).parse(process.env);

const env = createEnv({ server: { KEY: z.string() }, runtimeEnv: process.env });

this.config.get("KEY");

configService.getOrThrow<string>("KEY");

datasource db { url = env("KEY") }
```

With a fallback:

```ts
connect(process.env.KEY ?? "none");

connect(process.env.KEY || "none");

connect((process.env.KEY as string) || "none");

const port = Number(process.env.KEY) || 3000;

if (process.env.KEY) connect(process.env.KEY);

const isOn = process.env.KEY === "1";

const isOn = !!process.env.KEY;

const url = process.env.KEY ? "a" : "b";

function start(key = process.env.KEY) { if (key === undefined) return; if (key === "a") throw new Error(); }

function start(key: string | undefined = process.env.KEY) { return key?.trim(); }

switch (process.env.KEY) { default: connect(); }

const isOn = parseBoolean(process.env.KEY);

const limit = positive(process.env.KEY, DEFAULT_LIMIT);

const limit = parseLimit(process.env.KEY, 15);

const env = cleanEnv(process.env, { ...(isCloud && { KEY: str() }) });

const port = Number.parseInt(process.env.KEY, 10) || 3000;

const flag = (value) => z.string().default(value);
const env = z.object({ KEY: flag("1") }).parse(process.env);

const env = z.object({ KEY: flag(true).describe("a flag") }).parse(process.env);

const { KEY = "none" } = process.env;

const { KEY: _, ...rest } = process.env;

const { KEY } = process.env;
if (KEY) connect(KEY);

const key = process.env.KEY;
if (key) connect(key);

const has = "KEY" in process.env;

const env = z.object({ KEY: z.string().default("none") }).parse(process.env);

const env = z.object({ KEY: z.string().optional() }).parse(process.env);

function setting(name: string, fallback?: string) { return process.env[name] ?? fallback; }
connect(setting("KEY", "none"));

configService.get("KEY", "none");

program.addOption(new Option("--key <key>").env("KEY"));

class Settings { @IsString() ONE: string; TWO: string; KEY: string = "none"; }
new Settings(process.env);
```

Set by the code:

```ts
process.env.KEY = "1";

process.env.KEY ??= "1";

spawn("run", { env: { ...process.env, KEY: "1" } });
```

In `.html` files `%VITE_KEY%`, `%REACT_APP_KEY%` and `%PUBLIC_KEY%` count as a use.

An object with at least three keys that are all in capitals, inside `z.object`, `Joi.object` or a similar call, is taken for a schema of the environment, also when it is checked in another file. So is a class with at least three fields in capitals when its name has `Env`, `Config` or `Settings` in it or its fields have checks such as `@IsString()`. A name that a schema makes optional is optional for all of the JavaScript.

A file with a line of more than 5000 characters is taken for the output of a bundler. It counts as a mention of a name, not as a use.

## Python

Files ending in `.py` and `.pyi`, and scripts that start with `#!` and run in Python.

Needed:

```py
import os
connect(os.environ["KEY"])

import os
connect(os.environ.get("KEY"))

import os
connect(os.getenv("KEY"))

import os as system
connect(system.getenv("KEY"))

from os import environ
connect(environ["KEY"])

from os import getenv as read
connect(read("KEY"))

import os
env = os.environ
connect(env["KEY"])

import os
NAME = "KEY"
connect(os.environ[NAME])

import os
if not os.getenv("KEY"):
    raise RuntimeError("no key")

import os
def setting(name):
    return os.environ[name]
connect(setting("KEY"))

import environ
env = environ.Env()
connect(env("KEY"))

import environ
env = environ.Env()
connect(env.str("KEY"))

from decouple import config
connect(config("KEY", cast=int))

from pydantic_settings import BaseSettings
class Settings(BaseSettings):
    key: str

from pydantic_settings import BaseSettings, SettingsConfigDict
class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="APP_")
    key: str

from pydantic_settings import BaseSettings
class Settings(BaseSettings):
    secret: str = Field(validation_alias="KEY")
```

With a fallback:

```py
import os
connect(os.environ.get("KEY", "none"))

import os
connect(os.getenv("KEY") or "none")

import os
key = (
    os.getenv("KEY")
    or "none"
)

import os
if os.getenv("KEY"):
    connect(os.environ["KEY"])

import os
if "KEY" in os.environ:
    connect(os.environ["KEY"])

import os
if key := os.getenv("KEY"):
    connect(key)

import os
def start():
    if not (key := os.getenv("KEY")):
        return

import os
def find():
    path = os.environ.get("KEY")
    return Path(path) if path else None

import os
is_on = os.getenv("KEY") == "1"

import os
def setting(name, default="none"):
    return os.getenv(name, default)
connect(setting("KEY"))

env = Env()
connect(env.str("KEY", default="none"))

from decouple import config
connect(config("KEY", default="none"))

from pydantic_settings import BaseSettings
class Settings(BaseSettings):
    key: str = "none"

@click.option("--key", envvar="KEY")
def main(key): ...
```

Set by the code:

```py
import os
os.environ["KEY"] = "1"

import os
os.environ.setdefault("KEY", "1")

import os
os.environ.update({"KEY": "1"})

import subprocess
subprocess.run(["run"], env={"KEY": "1"})
```

A class counts as pydantic settings when it descends from `BaseSettings`, also through classes in other files.

## Go

Files ending in `.go`.

Needed:

```go
connect(os.Getenv("KEY"))

connect(syscall.Getenv("KEY"))

const name = "KEY"
connect(os.Getenv(name))

key := os.Getenv("KEY")
if key == "" { log.Fatal("no key") }

if key := os.Getenv("KEY"); key == "" { panic("no key") }

key, ok := os.LookupEnv("KEY")
if !ok { log.Fatal("no key") }

func setting(name string) string { return os.Getenv(name) }
connect(setting("KEY"))

type Config struct { Key string `env:"KEY,required"` }

type Config struct { Key string `envconfig:"KEY" required:"true"` }

path := os.ExpandEnv("$KEY/bin")
```

With a fallback:

```go
if os.Getenv("KEY") != "" { connect() }

key := os.Getenv("KEY")
if key == "" { key = "none" }

if key := os.Getenv("KEY"); key != "" { connect(key) }

key := cmp.Or(os.Getenv("KEY"), "none")

key := os.Getenv("KEY")
switch key { default: connect() }

key, ok := os.LookupEnv("KEY")

func setting(name, fallback string) string { return os.Getenv(name) + fallback }
connect(setting("KEY", "none"))

type Config struct { Key string `env:"KEY" envDefault:"none"` }

type Config struct { Key string `env:"KEY"` }

flag := cli.StringFlag{Name: "key", EnvVars: []string{"KEY"}}

flag := cli.StringFlag{Name: "key", Sources: cli.EnvVars("KEY")}

flag := cli.StringFlag{Name: "key", Sources: cli.NewValueSourceChain(cli.EnvVar("KEY"))}

viper.BindEnv("key", "KEY")
```

Set by the code:

```go
os.Setenv("KEY", "1")

variable := EnvVar{Name: "KEY", Value: "1"}
```

## Rust

Files ending in `.rs`.

Needed:

```rs
let key = std::env::var("KEY").unwrap();

let key = env::var("KEY")?;

let key = env::var("KEY").context("no key")?;

let key = env::var_os("KEY").expect("no key");

let key = dotenvy::var("KEY").unwrap();

use std::env::var;
let key = var("KEY").unwrap();

const NAME: &str = "KEY";
let key = env::var(NAME).unwrap();

let key = env!("KEY");

struct Args { #[arg(long, env = "KEY")] key: String }

struct Args { #[arg(long, env)] key: String }

fn setting(name: &str) -> String { env::var(name).unwrap() }
let key = setting("KEY");
```

With a fallback:

```rs
let key = env::var("KEY").unwrap_or_default();

let key = env::var("KEY").ok();

if let Ok(key) = env::var("KEY") { connect(key) }

let key = option_env!("KEY");

fn find() -> Option<String> { let key = env::var("KEY").ok()?; Some(key) }

fn find() -> Option<OsString> { Some(env::var_os("KEY")?) }

struct Args { #[arg(env = "KEY", default_value = "none")] key: String }

struct Args { #[arg(env = "KEY")] key: Option<String> }

fn setting(name: &str) -> Option<String> { env::var(name).ok() }
let key = setting("KEY");

let flag = Arg::new("key").env("KEY");
```

Set by the code:

```rs
unsafe { env::set_var("KEY", "1") }

println!("cargo:rustc-env=KEY={value}");
```

## PHP

Files ending in `.php`, `.phtml` and `.inc`, Blade templates, and scripts that start with `#!` and run in PHP. In the configuration of Symfony, `%env(KEY)%` and `%env(int:KEY)%`. In a Blade template, the code between `{{` and `}}`, `{!!` and `!!}`, `@php` and `@endphp`, and after `@if`, `@elseif` and `@unless`.

Needed:

```php
<?php connect(getenv('KEY'));

<?php connect($_ENV['KEY']);

<?php connect("{$_ENV['KEY']}");

<?php return ['key' => env('KEY')];

<?php connect(Env::get('KEY'));

<?php if (!getenv('KEY')) { throw new Exception('no key'); }

<?php function setting($name) { return getenv($name); }
connect(setting('KEY'));

<?php class Pay { function __construct(#[Autowire(env: 'KEY')] string $key) {} }
```

With a fallback:

```php
<?php connect(default_when_empty(getenv('KEY'), true));

<?php return ['key' => env('KEY', 'none')];

<?php connect(getenv('KEY') ?: 'none');

<?php connect($_ENV['KEY'] ?? 'none');

<?php if (isset($_ENV['KEY'])) { connect($_ENV['KEY']); }

<?php if ($key = getenv('KEY')) { connect($key); }

<?php if (getenv('OTHER')) { } elseif (getenv('KEY')) { connect(getenv('KEY')); }

<?php connect($_SERVER['KEY']);
```

Set by the code:

```php
<?php putenv('KEY=1');

<?php $_ENV['KEY'] = '1';
```

In a Laravel project the variables that the configuration of the framework and its own packages reads are known. They are used, and they are optional.

## Ruby

Files ending in `.rb`, `.rake`, `.ru`, `.gemspec`, `.jbuilder` and `.erb`, `Rakefile`, `Gemfile` and the like, scripts that start with `#!` and run in Ruby, and the code between `<%` and `%>` in any other text file.

Needed:

```rb
connect(ENV["KEY"])

connect(ENV.fetch("KEY"))

connect "#{ENV["KEY"]}/path"

raise "no key" unless ENV["KEY"]

NAME = "KEY"
connect(ENV[NAME])

def setting(name)
  ENV.fetch(name)
end
connect(setting("KEY"))
```

With a fallback:

```rb
connect(ENV["KEY"] || "none")

connect(ENV.fetch("KEY", "none"))

connect(ENV.fetch("KEY") { "none" })

connect(ENV["KEY"]) if ENV["KEY"]

connect(ENV["KEY"].presence)

connect if ENV.key?("KEY")

connect(key) if (key = ENV["KEY"]).present?

def find(place)
  place == :a ? one : other
  key = ENV["KEY"]
  return nil unless key.present?
end

is_on = %w[yes true].include?(ENV["KEY"])

ENV.values_at("KEY", "OTHER")
```

Set by the code:

```rb
ENV["KEY"] = "1"

ENV["KEY"] ||= "1"
```

## Shell

Files ending in `.sh`, `.bash`, `.zsh`, `.ksh` and `.bats`, `.envrc`, scripts that start with `#!` and run in a shell, and the steps of a workflow. Only names in capitals count. A variable that any script assigns is taken for set. In a script that sources another file or runs `eval`, every use has a fallback, because the value may come from there.

Needed:

```sh
connect "$KEY"

connect "${KEY}"

connect ${KEY:?no key}

connect "$(sign "$KEY")"

if [ -z "$KEY" ]; then
  echo "no key"
  exit 1
fi

cat <<EOF
key = $KEY
EOF
```

With a fallback:

```sh
connect "${KEY:-none}"

connect "${KEY-none}"

if [ -n "$KEY" ]; then connect "$KEY"; fi

. ./settings
connect "$KEY"
```

Set by the script:

```sh
KEY=1

export KEY=1

read -r KEY

for KEY in a b; do echo; done

: "${KEY:=1}"
```

## Docker Compose

Files called `compose*.yml`, `docker-compose*.yml` and the same with `.yaml`, and any other YAML file with `services` that have an `image` or a `build`. The keys below `environment` of a service are definitions, also those merged in with `<<`. `KEY: ${KEY}`, `KEY:` and `- KEY` only hand a variable on. Files below a directory called `templates`, `template` or `blueprints` are a collection for others, so nothing they use is reported.

`$KEY` with other text around it, as in `run --key a$KEY`, may be a part of a password in which the dollar sign should have been doubled. It counts when an env file, a definition or code has that name. Otherwise only its line is told.

Needed:

```yaml
services:
  app:
    image: app:${KEY}

services:
  app:
    command: run --key ${KEY}

services:
  app:
    command: $KEY

services:
  app:
    environment:
      - SECRET=${KEY:?no key}
```

With a fallback:

```yaml
services:
  app:
    image: app:${KEY:-latest}

services:
  app:
    environment:
      - KEY
```

Defined:

```yaml
services:
  app:
    environment:
      KEY: 1

services:
  app:
    environment:
      - KEY=1

x-shared: &shared
  KEY: 1
services:
  app:
    environment:
      <<: *shared
```

## CI workflows

Files in `.github/workflows`, `.gitea/workflows` and `.forgejo/workflows`, `action.yml`, `.gitlab-ci.yml` and the files in `.gitlab/ci`. The keys of every `env`, and of `variables` in GitLab, are definitions. What one step has in its `env` is not there for the other steps. Every `run` is read as a shell script. What a step writes to `$GITHUB_ENV` is set. In the `variables` of GitLab, what follows a `$` is only shown when another place has the name. In GitLab a variable can also be set on the server, so every use has a fallback there.

Needed:

```yml
jobs:
  test:
    steps:
      - run: connect "$KEY"
```

With a fallback:

```yml
jobs:
  test:
    steps:
      - run: echo "${KEY:-none}"

jobs:
  test:
    if: ${{ env.KEY }}
```

Defined:

```yml
env:
  KEY: 1

jobs:
  test:
    env:
      KEY: 1

jobs:
  test:
    steps:
      - run: connect
        env:
          KEY: 1

jobs:
  test:
    steps:
      - run: echo "KEY=1" >> "$GITHUB_ENV"
```

## What is not recognized

- A name that is put together when the code runs, as in `process.env["APP_" + name]`. The place is listed with `--verbose`, and every variable that begins with `APP_` counts as used. So does `SHOP_KEY` when the code has `prefix + "_KEY"` and, anywhere, `"SHOP"`.
- What another function does with an empty value, as in `connect(os.Getenv("KEY"))`. The use counts as needed, unless the name of the function or its other arguments show a default, as in `parsePort(value, 80)` and `limit(value, DEFAULT_LIMIT)`.
- A name that ends in `_FILE` never counts as needed when the code also uses the name without it: `KEY_FILE` is the other way to give `KEY`.
- A closure that reads any name, as in `let read = |name: &str| env::var(name)` in Rust.
- A name that mixes capitals and small letters, such as `MAX_SIZE_MiB`, when a library reads it and not the language itself.
- Names with small letters are listed but never reported as undefined: bundlers put their own into `process.env`.
- Other languages, such as Java, C# and Elixir. Their files are searched for the names of defined variables, so nothing that they use is reported as unused.

## When a variable counts as used

A defined variable is reported as unused only when its name occurs nowhere else outside comments, in any spelling: `MAX_SIZE`, `max_size`, `maxSize`, `max-size` and `max.size` are the same here. Code of any language counts, and so do configuration files and scripts, but not prose such as Markdown. These are left out as well:

- Names that well known programs read by themselves, such as `POSTGRES_PASSWORD`, `NODE_OPTIONS` and `AWS_REGION`.
- Names with two underscores in a row, such as `DATABASE__HOST`: libraries for settings put them together.
- Variables in an env file that Compose hands to an image that is not built in the project, and in a file such as `proxy.env` when nothing in the project uses any of them.
- Variables in a Compose file or a workflow, unless the service is built here or the step runs a command, and the code uses at least five others with the same first word. Everything else there may be meant for a program from elsewhere.

## When a variable counts as defined

An entry in an env file, in an example file, in a Compose file or in a workflow defines a variable. So does code or a script that sets it, and an assignment in another configuration file: `KEY=1`, `KEY: 1`, `ENV KEY 1`, `ARG KEY`, or `name: KEY` as in a Kubernetes manifest. A list of names and `KEY: ${KEY}` define nothing. What a script assigns is there for scripts and for Compose, and not for the program. The same goes for what one step of a workflow gets, unless there is an example file: then the variable is listed as not in the example.

Two kinds of definitions do not count, and are shown behind the finding:

- An env file that git ignores, such as `.env`. Nobody else has it, so the result is the same on every machine. An example file such as `.env.example` counts also when a rule such as `.env*` covers it. Without git, `.env` and the files with `local`, `test` or `ci` in their name are taken for private.
- In a monorepo, an env file of another program. A directory with a manifest such as `package.json` is a program when it has an env file or a Dockerfile, or is in `apps`, `services` or `servers`.

Variables that the system, the shell, git, a runner or a hosting platform sets, such as `HOME`, `CI`, `GITHUB_SHA` and `RENDER_GIT_COMMIT`, need no definition. The name of the platform alone is not enough: `RENDER_TOKEN` is one of yours. With `--verbose`, `check` tells which variables it left out for such a reason.

A variable is missing from the example file when it is in no example file above the code that uses it. An `.env.production` or a similar file that git does not ignore counts as an example file, but `.env`, `.env.local` and the files for tests do not.
