# Building and testing NoteWiz

Run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` from the repository root. Tests use disposable vaults and simulated cloud storage.

## Desktop screenshots and interaction checks

Run the following commands in a graphical desktop session. The screenshot script needs Python 3 and a debug build.

```sh
cargo test --locked ui::
cargo build --locked
python scripts/screenshots.py dist/screenshots
```

The script opens the native app with a temporary Markdown vault and a signed-out preview. It captures the workspace, all six settings pages, both cloud providers, command palette, new note dialog, graph and reading view. Compare the **Desktop** (1280 × 820) and **Compact** (760 × 500) folders. Check the breadcrumb alignment, tab overflow, setup steps and scrolling. Keep real notes, local paths and sign-in details out of shared captures.

The UI tests send key and pointer events and check the resulting state. They use local fixtures and leave real cloud connections untouched. Screenshots require a manual visual review.

## Local Windows packaging

Use sibling checkouts of DesignWiz and BuildWiz at the revisions specified in Cargo.toml and the build workflow. Install Rust, Git, PowerShell 7, Python 3.11+ and ExeWiz. Run from NoteWiz.

```powershell
python -B scripts/review.py ../DesignWiz ../BuildWiz
```

The script uses the local DesignWiz checkout for Cargo. It checks formatting, tests and Clippy, builds for the installed Windows x64 Rust host, collects BuildWiz notices and packages the app with the standard Windows script. The script may fetch the pinned Inno Setup compiler. The local EWZ targets Windows x64 only. The ZIP smoke test uses a disposable vault. Pass --check-only to skip building packages.

## Version 0.2.0 review

| Change | How to check it |
| --- | --- |
| 1. Browser sign-in | Accounts & sync accepts an imported Google Desktop client or GitHub App client ID. Distributor registrations and live account testing remain outstanding. |
| 2. Encryption | Save the generated recovery key separately, then unlock the vault on another device. Old provider revisions can retain readable copies. |
| 3. GitHub permissions | Install the GitHub App on a single private repository or supply a fine-grained token scoped to that repository. CLI access can be broader. |
| 4. Incremental transfers | Only changed notes and new images transfer. The encrypted manifest has a 4 MiB limit. Images are additive and retain old data. |
| 5. Automatic sync | Enable it after the first successful transfer. The running app shows pending edits, retries and the last successful sync. |
| 6. Conflict review | Ctrl+P opens Review sync conflicts. Compare versions, edit a merge or leave both. |
| 7. Recovery | Ctrl+P opens Recover notes & history. Restore a revision or a trashed document under a new name. |
| 8. Link updates | Rename a note and review affected links. Changes preserve aliases and anchors. An interrupted multi-file rename may need recovery from local history. |
| 9. Images | Attach a file or paste an image with Ctrl+Shift+V. Review it in reading view. Limits are 3 MiB per image and 20 MiB per vault. |
| 10. Large vaults | Run `cargo test --locked --release benchmark_10k -- --ignored --nocapture` for 10,000 synthetic notes. This measures parsing, indexing, link resolution, tag search and a single edit in memory. |

## Cloud removal regression check

Use only the in-memory provider in the test suite. Sync three synthetic files, move a two-note subfolder out of the scan, and retry with automatic, saved-key and recovery-key modes. Each path must stop before any cloud writes. Compare the cloud manifest, block counts and local baseline. Restore the subfolder, then verify the next scan keeps all notes. Repeat with an empty scan and with a mixed Trash and unexplained loss. Check the file list and disabled confirmation on the 420-point Accounts page. Alter the file set or cloud revision between review and approval and expect a new review. A note restored during transfer must stop publication.

Trash a synced note, restore it under its original name and sync again with no content changes. Then move its parent folder out of view. Confirm the next sync pauses for review and leaves the remote revision unchanged. Give the Trash directory and sync history identical timestamps to simulate a coarse file system. Expect the same pause. A deliberate deletion with a newer Trash entry should still sync automatically.

## BuildWiz formats

The workflow uses all six default targets. Windows x64 and ARM64 produce setup executables and ZIPs. Linux x64 and ARM64 produce DEB, RPM, AppImage, zsync and tar.gz. macOS produces Intel and Apple silicon archives and universal DMG and PKG installers. The release step also produces the universal EWZ, install.ps1, install.sh and SHA256SUMS.

See [CLOUD.md](../CLOUD.md) before trying real accounts. Browser sign-in needs a registered provider client.
