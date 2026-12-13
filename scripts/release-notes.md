## Downloads

| File | What it is |
| ---- | ---------- |
| `gitvmf-gui-setup.exe` | Windows: the desktop application with the command line tool, installed for your user (no administrator rights) |
| `gitvmf-gui-portable.zip` | Windows: the same, to unzip anywhere |
| `gitvmf.exe` | Windows: the command line tool alone |
| `gitvmf-linux-x64` | Linux: the command line tool |

gitvmf needs [git](https://git-scm.com/downloads), and `git-lfs` for projects that store assets with Git LFS. The programs are not code signed yet, so Windows may warn before starting them: choose More info, then Run anyway.

`manifest.json` and `manifest.json.sig` are what gitvmf reads to update itself; the signature is checked against the key built into gitvmf. See [docs/releases.md](https://github.com/caixax/gitvmf/blob/main/docs/releases.md).
