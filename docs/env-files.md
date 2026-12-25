# How env files are read

There is no standard for these files. This page is the result of giving the same cases to ten loaders: dotenv 18.0.10 for Node, `util.parseEnv` of Node 24, python-dotenv 1.2.4, django-environ 0.14.0, dotenv 3.2.0 for Ruby, phpdotenv 5.8.1, symfony/dotenv 8.2.2, godotenv 1.5.1, dotenvy 0.15 for Rust, and Docker Compose 2.29.7. Bash, which reads such a file with `source`, was the eleventh.

Envstray needs the names and their lines. Where the loaders differ it follows most of them.

| Case | What the loaders do | Envstray |
|---|---|---|
| `NAME = value` | Eight read it. symfony/dotenv refuses it, django-environ skips it | Reads it |
| `export NAME=value` | All read it. Node misses it when a tab follows `export` | Reads it |
| `NAME: value` | dotenv for Node and Ruby, godotenv and Compose read it. The others skip or refuse it | Reads it |
| `"two` / `lines"` in double quotes | All but django-environ | Reads it as one value |
| `'two` / `lines'` in single quotes | All but django-environ and phpdotenv | Reads it as one value |
| `` `two `` / `` lines` `` in backticks | dotenv for Node and Node itself. The others end it with the line or refuse the file | Reads it as one value |
| A quote that is never closed | Five refuse the file or its rest. Five read on in the next line, and python-dotenv leaves out the name | Reads on in the next line, and says so |
| `NAME=it's` | A plain value, except in symfony/dotenv, dotenvy and Bash, where the quote opens a string | A plain value |
| `NAME=1 # comment`, `NAME="1" # comment` | A comment, except in django-environ | A comment |
| `NAME` alone | Compose takes it from the shell. phpdotenv, python-dotenv and dotenv for Ruby read it without a value. The others skip or refuse it | Mentioned, not defined |
| `'NAME'=value` | phpdotenv and python-dotenv | Reads it |
| `NA-ME=value` | dotenv for Node, Node and python-dotenv | Reads it |
| `NA ME=value` | godotenv and Node | Does not read it, and says so |
| `NAME=1` twice | Nine take the last one | Reported as a duplicate |
| `NAME=${OTHER}`, `NAME=a$OTHER` | Seven put in the value of `OTHER` | `OTHER` counts as used when another place has that name. Otherwise it is not shown, because in a password it is a part of the password |
| `# NAME=value` | A comment | In an example file: `NAME` is documented and optional |
| `\r\n` at the end of a line | All but django-environ also read it inside quotes | Reads it |
| A byte order mark at the start | Half of them read the first name | Reads it |

A private key that is written over several lines without quotes gives wrong names in most loaders, such as a piece of the key. Envstray skips the lines between `-----BEGIN` and `-----END`, and those of a value that begins with a bracket.

Some lines look like an assignment and may be a part of a value: `JBSWY3DPEHPK3PXP=` with any number of `=` at the end of encoded data, everything after a quote that is never closed, the line after one that is neither an assignment nor a comment, and the line after a `\`. Such a name counts when the code or another file has it too. Otherwise only the line number is told, with `--verbose`.

One case cannot be told from an assignment: a value over several lines without quotes, with a line such as `ABC=xyz` in it. No loader reads such a file as it was meant, and `ABC` is shown as a name.

A line that it does not understand is reported by its number, never by its text.

## Which files

- An env file is one called `.env`, `.env.something`, `something.env`, `.flaskenv` or `.dev.vars`.
- It is an example when a part of the name is `example`, `sample`, `template`, `dist`, `tpl`, `default` or `schema`, as in `.env.example`, `.example.env` and `env.sample`. `.env.defaults` is none, because programs load it before `.env`.
- Files that git ignores are read when they are env files. Those in a directory that git ignores are not.
- A link is read when it leads out of the project. Inside the project, the file that it leads to is read once.
- `.envrc` is read as a shell script.
