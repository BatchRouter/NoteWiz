# NoteWiz

A free, offline Markdown notebook built in Rust with DesignWiz. Run notewiz.exe on Windows. The first launch creates a Welcome note and a linked example in the NoteWiz folder under your home directory. To work with an existing folder, click the folder icon above search or pass its path as the first argument. The folder picker remembers your choice. A command-line path is temporary.

Open Settings to follow the ShellWiz theme instead of NoteWiz purple. This switch applies only to NoteWiz.

## Write and explore

| Shortcut | Action |
| --- | --- |
| Ctrl+N | Create a note. Use a title like Projects/Garden to make folders. |
| Ctrl+O | Search titles, text and #tags |
| Ctrl+E | Switch between Markdown editing and reading |
| Ctrl+G | Explore links in the graph |
| Ctrl+D | Open today's note |
| Ctrl+P | Search commands |
| Ctrl+S | Save immediately |
| Ctrl+R | Reload from disk |
| Ctrl+W | Close a tab |

Type [[Garden]] or [[Projects/Garden|my garden]] to connect notes. Follow the link in reading view. Use the right sidebar to find notes that link back to this one, jump to headings or filter by tag. Use the three dots above the editor to rename, move or trash a note. Review the affected links before renaming. NoteWiz updates links that point to the moved note. Use Ctrl+P to attach or paste an image. Managed PNG, JPEG, GIF and WebP files live in Attachments. Each can be up to 3 MiB, with up to 20 MiB in total.

## Recovery

Changes save after a short pause. NoteWiz checks the saved text before overwriting. If another program changed it, save a copy or reload. Avoid editing the same file at the same time in multiple programs.

Press Ctrl+P and choose **Recover notes & history**. Preview a revision or a trashed note and restore it with a new name. The files are also available in the hidden .notewiz folder. History keeps the last 30 revisions per note in history, and trash holds removed files. To recover one, copy its Markdown file into the vault under a fresh name and press Ctrl+R. History and trash stay local. Keep a separate backup.

## Optional sync

Open the cloud icon. Read [CLOUD.md](CLOUD.md) before connecting. UTF-8 Markdown files and managed images sync. Hidden folders, history and trash stay on the device. Use a dedicated local folder. Linked directories and cloud placeholders can prevent sync. Avoid running multiple sync programs on the same vault.

Pick one provider for the vault. Sign in, choose **Sync now**, and generate a recovery key on the first device. Store the key outside the vault before continuing. On a second device start with an empty folder and enter that same key. Keep a separate backup. The cloud copy is encrypted and local Markdown files remain readable. Upgrading cannot remove unencrypted copies previously retained by your provider.

You can sync manually or enable automatic sync after the first successful transfer. Automatic sync runs while the vault is open and retries failures. Use Ctrl+P and **Review sync conflicts** to compare versions and edit a merge. Concurrent edits preserve the local version at the original path and add a cloud copy under Conflicts. An edit wins over a simultaneous deletion. Changes propagate on each device's next sync. Losing the local .notewiz metadata resets merge history.

## Build

Use a recent stable Rust toolchain and the native build tools for your platform. Run `cargo test --locked` and `cargo build --release --locked`. The application is licensed under Apache-2.0.

NoteWiz uses [DesignWiz](https://github.com/BatchRouter/DesignWiz) for the product mark, window, controls and palette. [CoreWiz](https://github.com/BatchRouter/CoreWiz) locates configuration and replaces settings and sync history atomically. [BuildWiz](https://github.com/BatchRouter/BuildWiz) handles packaging for six targets. See the [build and test guide](docs/REVIEW.md).

## Downloads

[Try the browser demo](https://batchrouter.github.io/NoteWiz/) or choose a [release](https://github.com/BatchRouter/NoteWiz/releases/latest).

| System | Installer | Without installing |
| --- | --- | --- |
| Every system, with [ExeWiz](https://github.com/BatchRouter/ExeWiz) | [NoteWiz-Setup.ewz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/NoteWiz-Setup.ewz) |  |
| Windows x64 | [Setup](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-x64-setup.exe) | [ZIP](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-x64.zip) |
| Windows ARM64 | [Setup](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-arm64-setup.exe) | [ZIP](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-windows-arm64.zip) |
| macOS 11 or later | [Disk image](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-universal.dmg), [Package](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-universal.pkg) | [Apple silicon](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-apple-silicon.tar.gz), [Intel](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-macos-intel.tar.gz) |
| Linux x64 | [DEB](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.deb), [RPM](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.rpm) | [AppImage](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.AppImage), [tar.gz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-x64.tar.gz) |
| Linux ARM64 | [DEB](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.deb), [RPM](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.rpm) | [AppImage](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.AppImage), [tar.gz](https://github.com/BatchRouter/NoteWiz/releases/latest/download/notewiz-linux-arm64.tar.gz) |

Also in the release: [install.sh](https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.sh), [install.ps1](https://github.com/BatchRouter/NoteWiz/releases/latest/download/install.ps1), [SHA256SUMS](https://github.com/BatchRouter/NoteWiz/releases/latest/download/SHA256SUMS).
