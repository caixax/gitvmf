# Remotes: working together through a server

A remote is a copy of the project on a server: GitHub, a self-hosted Forgejo or Gitea, or any other git host. Everyone sends their saved versions there with `gitvmf push` and takes the others' with `gitvmf pull`, which merges maps object by object like `gitvmf merge` (see [merge.md](merge.md)). No git commands are needed.

## Setting up the project on a server

1. Create a new repository on the server and leave it **empty**: no README, no license, no `.gitignore`. A repository created with any of those has its own first version, and gitvmf refuses to mix it with the project.
2. Copy its address. HTTPS addresses look like `https://github.com/you/kz_cave.git`; SSH addresses like `git@github.com:you/kz_cave.git`.
3. In the project folder:

```
gitvmf remote add https://github.com/you/kz_cave.git
gitvmf push
```

The remote is called `origin` unless `--name` gives another name. Each branch remembers the remote it was pushed to, so later `gitvmf push` and `gitvmf pull` need no options. Tags of the pushed versions (from `gitvmf tag` and `gitvmf release`) are sent too.

## Joining a project

```
gitvmf clone https://github.com/you/kz_cave.git
```

copies the project into a new folder named after the address (or the folder given after it), sets it up for gitvmf and, in `lfs` asset mode, downloads the custom assets. Your own Hammer view and cameras are not shared, so the maps open with default editor settings the first time. In `local` asset mode the custom assets are not on the server: the clone says how many are missing, and `gitvmf assets check` lists them.

## Day to day

1. `gitvmf pull` before starting, to get the others' work.
2. Work in Hammer and `gitvmf save` as usual.
3. `gitvmf push` to share your versions.

When someone pushed in the meantime, push is refused with "run gitvmf pull, then push again". Pull merges their versions with yours; if the same object was changed differently on both sides, both versions stay in the map in the visgroups `gitvmf_conflict_ours` and `gitvmf_conflict_theirs`: keep one of each in Hammer and run `gitvmf save`, then push.

## Signing in

The first time a command talks to the server, it may ask you to sign in. Over HTTPS, Git for Windows comes with Git Credential Manager, which opens a sign-in window and remembers the result; without it, git asks for a user name and password in the terminal (on GitHub the password must be a personal access token). Over SSH, add your SSH public key to your account on the server. Sign-in prompts only appear when you run gitvmf yourself in a terminal; in other cases a missing sign-in fails with an explanation instead of waiting.

## Custom assets

What the server receives depends on the asset mode of the project (see [assets.md](assets.md)):

- `local`: only `gitvmf.lock` is pushed. Others see which assets the maps need, but get the files from you, for example with `gitvmf export`.
- `lfs`: assets are pushed with Git LFS and downloaded by `clone` and `pull`; `gitvmf assets pull` downloads them again if needed. The server must have Git LFS enabled.

GitHub stores LFS files within a quota that depends on the account plan; check it before pushing large textures and models. To keep the map history on one server and the assets on another, set `lfs_url` in `gitvmf.toml`:

```toml
[assets]
mode = "lfs"
lfs_url = "https://forgejo.example.com/you/kz_cave.git/info/lfs"
```

gitvmf writes it to `.lfsconfig`, which is saved with the project so everyone uses the same LFS server.

## Self-hosted Forgejo or Gitea

Forgejo and Gitea work like GitHub: create an empty repository and use its HTTPS or SSH address. For Git LFS, the server administrator must enable it (`LFS_START_SERVER = true` in the `[server]` section of `app.ini`). The LFS address of a repository is its address followed by `/info/lfs`, which is what `lfs_url` takes when the assets live on a Forgejo or Gitea server while the maps are elsewhere.

## Problems

| Message | What to do |
| ------- | ---------- |
| "has versions you do not have yet" | Run `gitvmf pull`, resolve conflicts if any, then push again. |
| "refused the sign-in" | Check that your account can write to the repository; sign in again or renew the access token; for SSH, check your key. |
| "cannot reach" | Check the internet connection and the address in `gitvmf remote`. |
| "has no project at that address" | Check the address, and that the repository exists and your account can see it. |
| "holds a different project history" | The repository was created with a README, license or `.gitignore`: create it again empty. |
| "this project has no remote yet" | Add one with `gitvmf remote add <address>`. |
