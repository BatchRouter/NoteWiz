[NoteWiz](../README.md) / Feature guide

# Using NoteWiz

A vault is a folder of plain Markdown files. You can read and edit these files with other tools and keep using NoteWiz offline. The desktop app saves to disk. The [browser demo](https://batchrouter.github.io/NoteWiz/) keeps your edits only until you reload the page.

## Open a vault

When you open NoteWiz for the first time, it creates `NoteWiz` under your home folder with `Welcome.md` and `Field notes/Ideas.md`. Choose **Settings → Vault → Open another folder** to switch to your own notes. NoteWiz remembers your choice.

You can also pass a folder to the executable. Create the folder first. This opens it for one session and keeps your usual startup folder.

**Windows · PowerShell**

```powershell
& "$env:LOCALAPPDATA\Programs\NoteWiz\notewiz.exe" "$env:USERPROFILE\NoteWiz"
```

**Linux · shell**

```sh
~/.local/bin/notewiz "$HOME/NoteWiz"
```

**macOS · Terminal**

```sh
open -n "$HOME/Applications/NoteWiz.app" --args "$HOME/NoteWiz"
```

## Write and connect notes

Press **Ctrl+N** to make a note. A slash in the title creates folders. For example, `Projects/Garden` creates `Projects/Garden.md`. The filename identifies the note. Changing a Markdown heading changes the text on the page.

Here is a daily note you can try after creating the Garden note.

```markdown
# Sunday in the garden

- [x] Sow basil
- [ ] Water the tomatoes

Compare the seedlings with [[Projects/Garden|my planting plan]].

#garden
```

Press **Ctrl+E** to read the formatted note. The link displays **my planting plan**. Follow it to open the Garden note. If the destination is missing, NoteWiz offers to create it. For a heading, use `[[Projects/Garden#Seedlings]]`. Use a path like `[[/Projects/Garden]]` to start at the vault root when several folders contain a note with the same name.

Open **Note details** to jump to a heading, follow an outgoing link, see which notes link back or select a tag. **Ctrl+O** searches note names and text. Enter `#gar` to find tags that start with `gar`, including `#garden`. **Ctrl+G** opens the graph. Hover over a dot to see its note path, then click to open the note.

### Rename or move a note

Choose **Rename or move** from the note menu. Enter the new path, such as `Archive/Garden`. Check the list of affected notes before choosing **Rename and update links**. The preview covers links that NoteWiz can resolve, including wiki links and local Markdown links to `.md` files. Check ambiguous names and links from outside the vault by hand.

### Include a picture

Choose **Attach image** from the command palette or press **Ctrl+Shift+V** to paste an image from the clipboard. NoteWiz writes the file to `Attachments/` and inserts a Markdown reference. Switch to reading view to see it.

- Use PNG, JPEG, GIF or WebP files up to 3 MiB each and 20 MiB in total per vault.
- Each side can be up to 8,192 pixels, with a maximum of 16 megapixels per image.
- Removing the Markdown reference leaves the managed file in storage. Sync includes managed images. Keep a separate copy of other files in the folder.

## Settings

Click the gear or press **Ctrl+,**. Select a page in the sidebar or search for a setting.

| Page | What you can change or check |
| --- | --- |
| Appearance | Choose the NoteWiz theme or follow ShellWiz colors. Show or hide word and character counts. |
| Editor | Choose the text size, switch to a monospace editing font, limit line length on wide screens and set the autosave delay. |
| Vault | See the current folder, open another folder, reload from disk or recover a note from history and trash. |
| Accounts & sync | Connect a provider, manage the recovery key and choose manual or automatic sync. |
| Shortcuts | Look up note and navigation commands for your operating system. |
| About | Check the installed version, see how NoteWiz handles local files and open the project links. |

## Keyboard shortcuts

Press **Ctrl+P** to open the command palette. Type part of a command, use the arrow keys to select it, then press **Enter**. Press **Esc** to close the palette.

In reading view, click a task checkbox to mark it done or reopen it. NoteWiz saves the change in the original Markdown list.

Use **Command** in place of **Ctrl** for these actions on macOS.

| Action | Shortcut |
| --- | --- |
| Create a note | Ctrl+N |
| Open today’s note in `Daily/YYYY-MM-DD.md` | Ctrl+D |
| Search your vault | Ctrl+O or Ctrl+F |
| Find a command | Ctrl+P |
| Switch between editing and reading | Ctrl+E |
| Open the graph | Ctrl+G |
| Paste an image | Ctrl+Shift+V |
| Save now | Ctrl+S |
| Reload from disk | Ctrl+R |
| Close the current tab | Ctrl+W |
| Toggle the file explorer | <kbd>Ctrl</kbd> + <kbd>\</kbd> |
| Open Settings | Ctrl+, |

## Recover earlier work

If another program edits a note on disk, NoteWiz checks for changes before it saves. If the versions differ, save a separate copy of your edits before reloading the vault.

1. Open **Settings → Vault → History & trash**.
2. Select **Version history** for a previous edit or **Trash** for a deleted note.
3. Search for the note, select a version and read its preview.
4. Give it a new name and choose **Restore copy**. Compare the restored file with your current note before replacing anything.

NoteWiz keeps up to 30 previous versions per note under `.notewiz/history`. Deleted notes move to `.notewiz/trash`. Both stay on this device. Back up the entire folder, including its hidden files.

## Sync a vault

Start with one provider account for your folder. Google Drive uses a hidden app folder. GitHub uses a private repository named `notewiz-vault`. The [account setup guide](../CLOUD.md) explains how to register a browser client or use a restricted GitHub token. The provider’s quotas and storage limits apply.

1. Open **Settings → Accounts & sync**, choose a provider and connect your account. Choose **Set up sync** and check the folder path before starting the first transfer.
2. For a new cloud vault, select **New vault** and choose **Generate recovery key**. Save it outside your notes and confirm that you have a copy. Then choose **Unlock and sync**.
3. On another computer, open an empty folder and connect the same provider account. Select **Use existing key** and enter the key you saved on the first computer. Choose **Unlock and sync**.
4. After the first transfer, use **Sync now** when switching devices or turn on **Automatic sync** while the vault is open.

If a folder or even one note goes missing outside NoteWiz, **Review cloud removals** can appear. Check every listed path and reconnect the drive. **Keep cloud notes** cancels the transfer and turns off automatic sync. Confirm deletion only for intentional removals after checking a separate backup. [Recovery and removal review](../CLOUD.md#review-cloud-removals).

Each provider account holds one cloud vault. Automatic sync checks once a minute while the vault is open and retries failed transfers. Use the same Google OAuth project on each device. The desktop app encrypts the cloud copy before uploading it. Local files stay readable, and older provider revisions may retain readable copies from earlier versions. Keep a separate backup and save your recovery key securely. NoteWiz cannot reset that key.

### Resolve a conflict

When two devices edit the same note, check the original and the cloud copy under `Conflicts/`. Open **Review sync conflicts** in the command palette. Compare both versions. Click **Edit a merge** to combine the text, review the result and choose **Save merged note**. You can also keep one version or leave both in place.

Sync transfers edits and deletions in both directions. On the next sync, the other device receives your resolution. If a cloud update fails, check the status in **Accounts & sync** before trying again. See the [sync guide](../CLOUD.md#storage-privacy-and-recovery) for storage limits and retained versions.

## Measure a large vault

How much work does an edit cause after a large folder has been indexed? Run this test in a source checkout with stable Rust.

```sh
cargo test --locked --release benchmark_10k -- --ignored --nocapture
```

The test creates 10,000 synthetic notes in memory and times parsing, indexing, resolving 10,000 links, searching a tag and updating the index after one edit. It checks that the tag query returns 1,000 matches and that an obsolete backlink disappears. Disk access, drawing the window and cloud transfers fall outside these timings. Compare runs using the same machine and toolchain. The [test source](../src/vault/links.rs) defines the workload.

## Linux build dependencies

On Ubuntu, install the native build dependencies used by BuildWiz.

```sh
sudo apt-get install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev
```

For cloud sign-in, start and unlock a Secret Service keyring in the desktop session. [Build and test instructions](REVIEW.md)
