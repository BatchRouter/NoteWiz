<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">NoteWiz</h1>
<p align="center">Write Markdown notes offline and follow the links between them.</p>

## Install

**Windows x64 or ARM64 · PowerShell**

```powershell
irm https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.ps1 | iex
```

Open **NoteWiz** from the Start menu and check that the Welcome note opens. The installer puts `notewiz.exe` in `%LOCALAPPDATA%\Programs\NoteWiz` for your account.

**macOS 11 or later · Apple silicon or Intel, and Linux x64 or ARM64 · Terminal**

```sh
curl -fsSL https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.sh | sh
```

On macOS, open `~/Applications/NoteWiz.app`. On Linux, run `~/.local/bin/notewiz` in a graphical session. On first launch, check that you can open the Welcome note.

Both scripts check the download against the release’s [SHA256SUMS](https://github.com/BatchRouter/NoteWiz/releases/latest/download/SHA256SUMS). Use the links below to read the scripts before running them.

**[Download the universal NoteWiz installer (.ewz)](https://github.com/BatchRouter/NoteWiz/releases/latest/download/NoteWiz-Setup.ewz)** to install without a terminal. Open it with [ExeWiz](https://batchrouter.github.io/ExeWiz/) and choose **Install**.

<a id="downloads"></a>

<details>
<summary>All platform downloads and installer options</summary>

| System | Installer | Without installing |
| --- | --- | --- |
| Every system, with [ExeWiz](https://github.com/BatchRouter/ExeWiz) | [NoteWiz-Setup.ewz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/NoteWiz-Setup.ewz) |  |
| Windows x64 | [Setup](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-x64-setup.exe) | [ZIP](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-x64.zip) |
| Windows ARM64 | [Setup](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-arm64-setup.exe) | [ZIP](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-arm64.zip) |
| macOS 11 or later | [Disk image](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-universal.dmg), [Package](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-universal.pkg) | [Apple silicon](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-apple-silicon.tar.gz), [Intel](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-intel.tar.gz) |
| Linux x64 | [DEB](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.deb), [RPM](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.rpm) | [AppImage](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.AppImage), [tar.gz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.tar.gz) |
| Linux ARM64 | [DEB](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.deb), [RPM](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.rpm) | [AppImage](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.AppImage), [tar.gz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.tar.gz) |

Also in the release: [install.sh](https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.sh), [install.ps1](https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.ps1), [SHA256SUMS](https://github.com/BatchRouter/NoteWiz/releases/latest/download/SHA256SUMS).

For a portable copy, extract the archive and run `notewiz.exe` on Windows or `./notewiz` on Linux. For AppImage updates, use the [x64](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.AppImage.zsync) or [ARM64](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.AppImage.zsync) update metadata.

</details>

[Website and demo](https://batchrouter.github.io/NoteWiz/) · [Manual](https://batchrouter.github.io/DocWiz/notewiz/) · [Latest release](https://github.com/BatchRouter/NoteWiz/releases/latest) · [Feature guide](docs/features.md) · [Sync setup](CLOUD.md) · [Report an issue](https://github.com/BatchRouter/NoteWiz/issues)

[![Build and release](https://github.com/BatchRouter/NoteWiz/actions/workflows/build.yml/badge.svg)](https://github.com/BatchRouter/NoteWiz/actions/workflows/build.yml) [![Website](https://github.com/BatchRouter/NoteWiz/actions/workflows/pages.yml/badge.svg)](https://github.com/BatchRouter/NoteWiz/actions/workflows/pages.yml)

![NoteWiz showing a Markdown note, folders, an outline and backlinks](site/assets/workspace.png)

## Quick start

1. Open NoteWiz. On first use it creates `NoteWiz` under your home folder. To use your own files, choose **Open another folder**. NoteWiz calls the folder a *vault*.
2. Press **Ctrl+N**, enter `Projects/Garden` and write a few lines about your garden. NoteWiz saves them in `Projects/Garden.md`.
3. Press **Ctrl+D** for today’s note. Type `Water the [[Projects/Garden]] seedlings. #garden`.
4. Press **Ctrl+E** for reading view and follow the link. Open **Note details** and look under **Backlinks** to find today’s note again.

On macOS, use **Command** in place of **Ctrl**. Press **Ctrl+P** to find a command or **Ctrl+,** to open Settings.

## Features

- **Write and read.** Work in tabs, attach an image or paste one from the clipboard. Switch between Markdown source and a formatted page.
- **Find connections.** Search the text of every note, filter by tag, follow backlinks or open the graph with **Ctrl+G**.
- **Recover a note.** Open **Settings → Vault → History & trash** to inspect an earlier version or recover a deleted note as a new file.
- **Sync by choice.** Use your own Google Drive or a private GitHub repository. The app encrypts notes and managed images before upload. Local files stay readable on disk.

In builds with DesignWiz 0.9 or later, the **Show settings borders** switch in ShellWiz controls outlines around the NoteWiz settings sidebar and groups.

Open **Settings → Editor** to change the text size, switch to a monospace font or adjust the autosave delay. The [feature guide](docs/features.md) covers the six settings pages and keyboard shortcuts.

![NoteWiz desktop settings with the workspace and reference pages in the sidebar](docs/screenshots/settings.png)

### Connect a second computer

Local writing is free and works without an account. For sync, follow the [account and recovery guide](CLOUD.md). Browser sign-in needs a registered client. GitHub also supports a fine-grained token for one private repository.

On the first computer, choose **Settings → Accounts & sync**. Save your recovery key outside the vault before uploading. On the second computer, use an empty folder, the same provider account and the original key. **Keep a separate backup.** Deletions sync both ways, and signing in cannot recover a lost key.

If files unexpectedly disappear, open **Settings → Accounts & sync** to [review cloud removals](CLOUD.md#review-cloud-removals). Check the folder and your backup before approving any removal.

![NoteWiz Accounts & sync page with Google Drive and GitHub options](docs/screenshots/sync.png)

## Research and benchmarks

How long does the index take to update after one edit in a vault of 10,000 notes? The [index benchmark](src/vault/links.rs) times parsing, indexing, resolving links, searching by tag and updating one note in memory. To run it on your own machine, use the [benchmark instructions](docs/features.md#measure-a-large-vault). See the [build and test guide](docs/REVIEW.md) for other checks and the limits of provider testing.

<a id="build"></a>

## Build from source

Use stable Rust with Cargo and Git. BuildWiz pins Rust 1.101.0 for the release builds. On Windows, use Visual Studio C++ Build Tools and the Windows SDK. On macOS, install the Xcode Command Line Tools. On Ubuntu, install the [Linux build dependencies](docs/features.md#linux-build-dependencies).

```sh
git clone https://github.com/BatchRouter/NoteWiz.git
cd NoteWiz
cargo build --release --locked
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

Run `target/release/notewiz.exe` on Windows or `./target/release/notewiz` on Linux and macOS. Pass an existing folder path as the first argument to open it for this session.

### Live development

Use a disposable account and a new, empty vault outside any synced folder. Leave sync off and keep real notes elsewhere. The first argument must be the absolute path of an existing folder. Save all work before editing. On Windows, a rebuild can close the old window without prompting.

Check out [CoreWiz](https://github.com/BatchRouter/CoreWiz) beside NoteWiz. From the CoreWiz folder, run [live mode](https://github.com/BatchRouter/CoreWiz/blob/dev/AI/instructions/live.md) with Python 3.10 or later in a POSIX shell.

```sh
vault=$(mktemp -d /tmp/notewiz.XXXXXXXX) &&
python3 scripts/live.py NoteWiz "$vault" --from .. --folder ../NoteWiz
```

In Windows PowerShell, create a fresh vault and pass its full path.

```powershell
$vault = New-Item -ItemType Directory -ErrorAction Stop -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
py -3 scripts/live.py NoteWiz "$($vault.FullName)" --from .. --folder ../NoteWiz
```

Save a source change and check the new window after the rebuild. Close the window to stop the watcher.

## The Wiz family

[BatchRouter](https://batchrouter.com) makes NoteWiz and the other [Wiz tools](https://batchrouter.github.io/StartWiz/). [DesignWiz](https://github.com/BatchRouter/DesignWiz) supplies the app mark, controls and themes. [CoreWiz](https://github.com/BatchRouter/CoreWiz) locates settings and writes configuration files. [BuildWiz](https://github.com/BatchRouter/BuildWiz) builds the desktop packages for all six targets.

## License

[Apache License 2.0](LICENSE) · [Copyright and attribution](NOTICE). Release packages include third-party license notices.
