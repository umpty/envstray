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
envstray
```

## Development

```sh
make check
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
