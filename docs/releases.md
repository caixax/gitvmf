# Releases and updates

## What a release contains

Every release of gitvmf is published on the GitHub releases page of the project, as tag `v<version>`, with these files:

| File | What it is |
| ---- | ---------- |
| `gitvmf.exe` | The command line tool for Windows (x64). |
| `gitvmf-linux-x64` | The command line tool for Linux (x64). |
| `gitvmf-gui-portable.zip` | The desktop application for Windows with the command line tool, to unzip anywhere. |
| `gitvmf-gui-setup.exe` | Installer of the same, for the current user only, into `%LOCALAPPDATA%\Programs\gitvmf`, with a Start menu entry and an uninstaller. No administrator rights are needed. |
| `manifest.json` | The version and, for every file, its address, size and SHA-256. |
| `manifest.json.sig` | Ed25519 signature of `manifest.json`, in hex. |

## Updates

Before a command, the command line tool checks for a new version and, when there is one, asks "Update now?". Answering yes (or just Enter) downloads the new version, checks it and replaces the program, then runs the same command again with the new version. Answering no goes on with the current version.

- The check happens at most every 12 hours and waits a few seconds at most; when the computer is offline, the next attempt is 12 hours later, so commands stay fast.
- It only happens for commands a person runs in a terminal: never for the commands git runs (`gitvmf filter ...`), never in scripts or without a terminal, never in development builds.
- It can be turned off with `updates.check = false` in `user.toml` (`gitvmf config user set updates.check false`) or the `GITVMF_NO_UPDATE_CHECK` environment variable.
- `gitvmf update` installs the latest version at any time; `gitvmf update --check` only tells.

The desktop application will check when it starts.

### How updates are verified

The manifest is only trusted when its signature matches the public key built into gitvmf (`PUBLIC_KEY` in `crates/gitvmf-core/src/update.rs`), and a download only when its size and SHA-256 match the manifest. Anything else is refused and the program stays as it is. Downloads use the `curl` program that comes with Windows 10 and later and with Linux, so system proxy and certificate settings apply.

The program is replaced in place: the running file is renamed to `<name>.old` (Windows allows renaming a running program), the new one takes its name, and the old file is removed on the next start. If the folder is not writable (for example under `Program Files`), the update stops with a message to download the new version by hand.

### `manifest.json`

```json
{
  "format": 1,
  "version": "0.2.0",
  "published": "2026-12-20T10:00:00Z",
  "notes": "https://github.com/caixax/gitvmf/releases/tag/v0.2.0",
  "files": [
    {"name": "gitvmf.exe", "kind": "cli", "platform": "windows-x64", "url": "https://github.com/caixax/gitvmf/releases/download/v0.2.0/gitvmf.exe", "sha256": "d3bb...", "size": 5522944}
  ]
}
```

| Field | Meaning |
| ----- | ------- |
| `format` | Format version, currently 1. A gitvmf that finds a newer format asks for a manual download. |
| `version` | The released version (`major.minor.patch`). |
| `published` | When it was published (UTC, RFC 3339). |
| `notes` | Address of the release notes. |
| `files[].name` | File name. |
| `files[].kind` | `cli`, `gui-portable` or `gui-setup`. |
| `files[].platform` | `windows-x64` or `linux-x64`. |
| `files[].url` | Download address. |
| `files[].sha256` | SHA-256 in lowercase hex. |
| `files[].size` | Size in bytes. |

The newest manifest is read from `https://github.com/caixax/gitvmf/releases/latest/download/manifest.json`; `updates.url` in `user.toml` or the `GITVMF_UPDATE_URL` environment variable point elsewhere (the signature is still required).

## Publishing a release

Releases are only made when the maintainer starts the Release workflow by hand; pushes never publish anything.

1. Set the new version in `[workspace.package]` of `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, commit and push.
2. On GitHub, open Actions, choose Release, press "Run workflow", type the same version, leave "Include the desktop application" ticked unless the release is for the command line tool only, and optionally give a label such as `beta`, shown in the title ("gitvmf 0.2.0 (beta)") and as a note at the top of the release notes. Labeled releases are still normal releases, which installed copies update to. The same from a terminal: `gh workflow run release.yml -f version=0.2.0 -f label=beta`.
3. The workflow checks that the version matches `Cargo.toml` and is not released yet, runs the tests on Windows and Linux, builds and packages the files, writes and signs `manifest.json`, and publishes everything as release `v<version>`, with notes that list the downloads (`scripts/release-notes.md`) followed by the changes since the previous release.

### The signing key

The workflow signs with the Ed25519 private key stored in the repository secret `GITVMF_SIGNING_KEY` (Settings, Secrets and variables, Actions), in PEM form (the text starting with `-----BEGIN PRIVATE KEY-----`). It refuses to sign with a key that does not match `PUBLIC_KEY` in the code.

Keep a safe copy of the private key outside the repository and never commit it. If it is lost or leaked, create a new pair (`openssl genpkey -algorithm ed25519 -out key.pem`; the public key in hex is `openssl pkey -in key.pem -pubout -outform DER | tail -c 32 | od -An -tx1 -v | tr -d ' \n'`), put the new public key in the code and the new private key in the secret. Installed copies keep trusting the old key, so they cannot update automatically to a release signed with the new one: their users must download that release by hand once.

To try the packaging locally: `bash scripts/release-manifest.sh <version> <folder> <download address> <notes address>` writes a manifest for the files in a folder, `bash scripts/sign-manifest.sh <folder>/manifest.json <key.pem>` signs it, and `makensis -DVERSION=<version> -DSOURCE=<folder with the programs> packaging/windows/installer.nsi` builds the installer.
