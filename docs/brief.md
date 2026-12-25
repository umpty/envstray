# Brief

| Field | Value |
|---|---|
| Size | tool |
| Blueprint | [cli.md](https://github.com/umpty/handbook/blob/main/blueprints/cli.md) |
| Stack | rust |
| Owner | ssl |

## Problem

A program reads its settings from environment variables, and nothing connects the code that reads them with the files that define them. A new variable is missing from `.env.example`, so the next person finds out when the program crashes. An old one stays in every file for years because nobody dares to remove it. A renamed one is half renamed. The compiler does not see any of it.

## Users

Developers and people who run servers, with a project in one or more languages, an example file, Docker Compose and a CI. They know what an env file is. They run this by hand before a release or on each push.

## Prior art

Each tool that was used ran in a container on the 16 repositories of the last round in [accuracy.md](accuracy.md), with the path of the example file given to it. The first three also ran on those of the first round.

| Tool | Used or read | Gets right | Gets wrong | We take |
|---|---|---|---|---|
| envsonar 0.4.3 | Used | The closest one. 14 languages, leaves out variables with a fallback on the same line, knows Compose and images, shows no values | Does not follow a test in another line, so 61 of its 81 findings on four repositories are wrong by the rule of [accuracy.md](accuracy.md). Ends with an error on 9 of the 16 repositories, because they have no example file at the root. One example file per run, no CI workflows. Needs Node | Leaving out what has a fallback, saying how many |
| EnvDoctor 1.0.0 | Used | Finds uses in many languages without any setup | Reports every use without an entry, with a fallback or not: 206 findings on lago-api, 476 on windmill, most about one missing private `.env`. Exits with 0 on them | Nothing |
| dotenv-diff 3.6.2 | Used | Knows the rules of JavaScript frameworks, such as names for the browser | Reads JavaScript and TypeScript only: it saw no use at all in lago-api, which is in Ruby. Its JSON holds lines of source, also those that look like a secret | A list of what a framework provides |
| dotenv-linter 4.0.0 | Used | Very fast. Order, spelling and duplicates of env files, `diff` between two of them | Reads no code, so it cannot know what is used | Duplicates. The rest is a non goal here |
| sync-dotenv, envsleuth | Read | Write the example from a private env file, or list uses | One language, or no comparison with Compose and CI | |

## What makes this one worth using

1. **It fails a build only for what is certain.** It understands whether the code needs a variable or has a fallback for it, follows helper functions, constants, schemas and settings classes through the project, and says nothing about a variable that the platform provides or that a library reads by itself. How often it is wrong is counted in [accuracy.md](accuracy.md), on repositories it had not seen.
2. **It sees the whole project.** Code in eight languages, every env file, Compose and CI workflows, and each part of a monorepo held against its own example file. One command, no configuration.
3. **It does not show a secret.** The parser of env files hands on names and lines, and never a value. What could be a part of a value, such as the end of a password with a `$` in it, is not shown unless code, a definition or an env file has that name. In a shell script such a part cannot be told from a variable, and the README says so. A random test puts a marker into values in every such form and looks for it in all output.

## Stack

Rust: it ships as one binary to people without a toolchain, starts instantly in a hook, and reads all code of a project on all cores ([stack.md](https://github.com/umpty/handbook/blob/main/stack.md), step 3). Go would do as well for files but its parsers for other languages need C. Node was ruled out because most of the projects are not in JavaScript.

The code is not parsed into trees. A small lexer per language gives words, texts and brackets, and the readers look at those. Tree-sitter was ruled out: it brings one generated parser in C per language, and what matters here, what a value is used for, is not in its tree either.

## Scope

- `envstray check` reports undefined, undocumented, unused and duplicate variables with file and line, as text or JSON, with an exit code.
- `envstray example` adds the missing names to the nearest example file or makes one, without values, with a dry run.
- `envstray list` shows every variable with its places.
- The forms in [forms.md](forms.md) and [env-files.md](env-files.md).

## Non goals

- Checking values: types, formats, secrets in git.
- Whether a private `.env` has everything that the example asks for, and the style of env files. `dotenv-linter diff` and `dotenv-linter check` do that well.
- Loading env files or running a program with them.
- Java, C#, Elixir and others. Their files are only searched for names.
- A configuration file. Options are enough so far.

## Updates

One command installs and updates it on Linux, macOS and Windows, with the umpty installer or Homebrew. Nothing is stored between runs, so there is nothing to migrate.

## Budgets

On the reference machine, an Apple M4 Max with an internal disk. `cargo bench` runs the measurements.

| Budget | Target | Measured by |
|---|---|---|
| Start, 99th percentile of 200 runs of `--version` | under 50 ms | `benches/budgets.rs` |
| `check` of 20,000 files of 1 to 16 KiB in six languages, warm cache, median of 5 | under 2 s | `benches/budgets.rs` |
| Resident memory of that `check` | under 200 MiB | `benches/budgets.rs` |

Measured: on macOS with nothing else running a start takes 3 ms, the `check` 1.82 s (median of 5) and 61 MiB. In a Linux container with 4 cores the `check` takes 0.65 to 0.68 s and a start less than 1 ms. While other programs kept all cores of the Mac busy, the `check` took up to 4.0 s.

## Entry points

| Input | Defended against |
|---|---|
| Arguments | Parsed into types before anything is read. A pattern for names matches in linear time |
| Directory entries | Links to a directory are not followed, and a link to a file only when it is an env file. Devices, pipes and sockets are never opened. What git ignores is left out, except for env files |
| File names | Any bytes. Control characters are escaped in text for people and in the comments of the example file, so a name cannot add a line to it |
| Code, workflows and Compose files | Read as data, never run. Code and env files over 32 MiB make the run incomplete, with a message and exit code 3. Other files over 4 MiB and files that are not text are left out, and `--verbose` says so. Every scan takes time in proportion to the size, also for a million open brackets or quotes. YAML is read as events without building a tree, so aliases cannot grow |
| Env files | Only names and lines leave the parser. A line that is not understood is reported by its number. Lines that may be a part of a value are shown only when another file has the name |
| The example file that `example` adds to | Not written through a link, not into an open quote. It is locked, read again and written once at its end, so that a run that is stopped leaves all of the lines or none, two runs at once add each name once, and what another program added meanwhile stays |

Out of scope: a project that somebody made to hide a use from the tool. It is a help for the people who write the code, not a guard against them.

## Choices

- **A fallback anywhere in a file covers the file.** Code that tests a variable in one line and uses it in the next is the most common pattern of all. The price is a use without a test further down that is not reported.
- **"Unused" asks for more than no use.** The name must not occur in any code or configuration outside comments, because a wrong "unused" makes somebody delete a line that production needs. In Compose files and workflows it is only said about names that look like those of the project itself.
- **Missing from what.** A variable can only be missing for certain where the project has a list that should have it. On repositories without an env file that everybody has, most of what looked certain was set by a platform, a parent process or whoever uses the library.
- **Only what is certain fails a build.** A check that fails for what is right is switched off after a week. Most uses do not tell whether the program can do without the variable, so they are shown and do not fail, unless `--strict` asks for it. That nothing uses a variable never fails: no search can be sure of it.
- **Undefined is decided by what is in the project.** A variable that is set on a server only is reported, and that is meant: somebody has to know about it. The example file is the place to say so.
- **Private env files are read, and count for nothing.** What only one machine has is missing on the others, so the result is the same with and without the file. It is named behind the finding.
- **A missing example file is no finding.** Without one, nothing is reported as undocumented.

## Deviations

- **No streaming.** A file is read whole, because a use can depend on the end of the file. The limit per file keeps the memory in bounds.

## Done

- `check` finds what is planted in a project of every language and says nothing about the same project when it is clean.
- Every example in [forms.md](forms.md) is run as a test.
- On repositories that it has not seen, fewer than one in ten certain findings of the first run is wrong, counted by hand and published. Not shown yet: in the last round both of 2 were right, and that is too few.
- No output of any command contains a value of the test projects, shown by tests with secrets in every kind of file.
- `example` followed by `check` leaves nothing undefined or undocumented except what only scripts use.
- The budgets are met.
- Every option, exit code and JSON field is documented and tested.
