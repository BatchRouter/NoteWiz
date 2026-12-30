# NoteWiz cloud sync

Your Markdown files live in a local folder. Optional sync connects directly to Google Drive or GitHub. NoteWiz charges no fee and runs no note server. Your account's storage, traffic limits and permissions apply.

## Start in Accounts & sync

Open **Settings → Accounts & sync**. Choose **Google Drive** or **GitHub**. You can connect an account before uploading anything. Choose the same account and provider on every device. Each account has one cloud vault per provider. Google Drive also uses the same Google Cloud project on every device.

- **Google Drive** stores your encrypted notes in a hidden application folder. A Google desktop client enables browser sign-in. [Connect Google Drive](#google-drive-browser-sign-in)
- **GitHub** stores them in a dedicated private repository. A fine-grained token works without registering an application. You can also use a GitHub App or the active GitHub CLI account. [Connect GitHub](#github-with-a-fine-grained-token)

## Set up the first device

1. After connecting the account, choose **Set up sync**. Check **This folder** before proceeding. The first transfer merges your local notes and managed images with the account's cloud vault.
2. For a new vault, select **New vault → Generate recovery key**. Use **Copy key** to save it in a password manager or another secure place outside the vault. Tick **I saved this key outside the vault.** If the account already holds an encrypted vault, select **Use existing key** and paste the original recovery key instead.
3. Choose **Unlock and sync**. Wait for a successful transfer before connecting another device. **Continue writing** closes settings while the transfer runs.
4. After the first successful transfer, use **Sync now → Sync with saved key**. Turn on **Automatic sync** to check for changes while the vault is open. Edits and deletions can propagate both ways. Keep a separate backup.

If you choose **Use existing key** and NoteWiz cannot find the vault, check the account and provider. This option never creates a new vault. **New vault** cannot replace an existing encrypted copy. Starting a transfer with another provider turns off automatic sync for the previous one, even if the transfer fails.

**Save the recovery key before leaving setup.** A lost key can permanently prevent access to the encrypted copy. Signing in to the provider alone cannot recover it. The system credential store protects the local login and key. On Linux, unlock a running Secret Service provider.

## Open the vault on another device

Open an empty local folder and connect the same provider account using the instructions below. Choose **Set up sync → Use existing key**. Paste all 44 characters of the original key, including the final `=`, then choose **Unlock and sync**. Each connected folder tracks its own sync history. Use a separate local folder when changing accounts.

## GitHub with a fine-grained token

This option works without registering an application. It needs one dedicated repository in your own personal account.

1. [Create a repository](https://github.com/new) named `notewiz-vault`. Set visibility to **Private** and initialize it with a README. Keep it private and avoid collaborators.
2. [Create a fine-grained token](https://github.com/settings/personal-access-tokens/new) for your personal account. Under **Only select repositories**, select only `notewiz-vault`. Set **Contents** to **Read and write**. GitHub includes read access to metadata. Choose an expiration date.
3. Under **Accounts & sync → GitHub → Token**, paste the value beginning with `github_pat_` into **Fine-grained token**. Click **Connect GitHub**. When the token expires, create a replacement and reconnect.

NoteWiz checks repository ownership, visibility and fork status before sync. The token field accepts fine-grained tokens. GitHub controls which additional repositories and permissions the owner grants. Review your selection when issuing the token. [GitHub token permissions](https://docs.github.com/en/rest/repos/contents#create-or-update-file-contents)

## Google Drive browser sign-in

If you see **Sign in with browser**, select it and authorize NoteWiz. Otherwise, follow these steps to register a desktop client.

1. In **Accounts & sync → Google Drive**, select **Enable Drive API**. Create or select your Google Cloud project and enable the Drive API. Configure the OAuth consent screen for `https://www.googleapis.com/auth/drive.appdata`. In Testing mode add your Google account to the project's test users. Testing refresh tokens can expire after seven days.
2. Select **Create desktop client**. Choose **Desktop app** and download the client JSON. Use the same project on each device. [Google Auth Platform](https://console.cloud.google.com/auth/clients)
3. Choose **Import client JSON…** in NoteWiz and select the downloaded file. Alternatively, choose **Enter manually** and fill in **Client ID** and **Desktop client secret**. Review the details and choose **Save on this device**.
4. Choose **Sign in with browser** and authorize the app. **Edit setup** lets you change the desktop registration. NoteWiz uses a temporary loopback port and PKCE. The hidden app data folder is tied to your Google account and OAuth project. Changing projects can make the original cloud vault inaccessible.

[Google desktop authorization](https://developers.google.com/identity/protocols/oauth2/native-app) · [Drive application data](https://developers.google.com/workspace/drive/api/guides/appdata)

## GitHub browser sign-in

1. Create a dedicated private `notewiz-vault` repository with a README in your personal account. Install the distributor's GitHub App only on this repository. For a personal registration, [create a GitHub App](https://github.com/settings/apps/new), enable device flow and grant repository **Contents** read and write. Disable webhooks when no webhook receiver is used. Install it only on the vault repository.
2. Select **Accounts & sync → GitHub → Browser**. If prompted to set up a GitHub App, use **Open GitHub App settings** to find the client ID. Paste the client ID and click **Save on this device**.
3. Choose **Sign in with browser**. Enter the displayed code at [GitHub's device page](https://github.com/login/device). NoteWiz sends the client ID without requesting the classic `repo` scope. The installation limits the repositories that the app can access. NoteWiz renews expiring GitHub App sessions when GitHub supplies a refresh token. If you connected before 0.2.2, sign in again once to enable renewal. If you revoke access, you will need to reconnect. [GitHub App device authorization](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app#using-the-device-flow-to-generate-a-user-access-token)

### Existing GitHub CLI users

Open **Accounts & sync → GitHub → CLI** and choose **Connect GitHub CLI** to import a copy of the active CLI token into the system credential store. Its permissions may cover additional repositories. Check the intended account with `gh auth status --hostname github.com`. This option can create a private `notewiz-vault` repository on first upload when permissions allow. The restricted token and browser options require the repository to exist first.

## Storage, privacy and recovery

Sync encrypts the manifest and individual data blocks on the device with XChaCha20-Poly1305. The recovery key is 32 random bytes displayed as standard padded Base64. The provider can see sizes, activity, object identifiers and account information. Local Markdown files and images remain readable on disk. A legacy plaintext snapshot requires explicit migration using a recovery key. Upgrade all devices first. Git history, Drive revisions and provider backups may still retain older plaintext.

### Review cloud removals

NoteWiz checks each proposed cloud note deletion, including when part of a folder disappears and other notes are still present. A recent matching deletion in NoteWiz Trash normally syncs as usual. If any proposed removal lacks that evidence, the transfer pauses before publishing changes. Automatic sync, **Sync with saved key** and **Unlock and sync** all use this check.

1. Open **Settings → Accounts & sync**. **Review cloud removals** shows the provider, local folder and every cloud note the merge would delete, including intentional Trash entries in the same transfer.
2. Check that the drive and every subfolder are available. Choose **Keep cloud notes** to cancel and turn off automatic sync. Reconnect or restore missing files, then sync again. To recover the cloud copy, open a fresh empty folder and choose **Use existing key**. Keep the original folder for comparison.
3. For deliberate removals, check your backup and the full list, tick the confirmation and choose **Delete listed cloud notes and sync**. Other devices can lose those notes on their next transfer. NoteWiz checks the account, vault, cloud version and local notes again. A changed plan requires a fresh review.

A successful sync also records that a restored note is present, even when its text has not changed. If that note later disappears with a disconnected folder, the earlier Trash entry no longer approves its removal. If the file system reports identical times for Trash and the last sync, NoteWiz asks you to review the removal.

The review is held in memory. Closing the page, retrying or reopening NoteWiz never approves a removal. Confirming a list affects one transfer. Managed images stay in the cloud. Keep a separate backup.


Only files that changed need new uploads. Changing one note transfers that note again. Managed images are retained across devices even after removing a reference. The manifest can hold up to 4 MiB of JSON and each encoded block can hold up to 800 KiB. Large initial transfers may hit provider rate limits. Retry after the quota resets. Failed or concurrent transfers may leave unreferenced encrypted blocks. The app preserves these blocks, so cloud storage use can grow after edits and deletions.

Google Drive stores the manifest in `notewiz-v1.json` in the hidden application data folder. Conditional writes check the Drive file ID and entity tag. If two devices simultaneously create the first manifest, Drive can store duplicate filenames. NoteWiz stops when multiple matching manifests appear. GitHub stores `notes.json` and encrypted files under `blocks/` on the default branch. Each new block adds a commit. Updates check the repository ID, branch and prior file SHA. If sync reports a conflict, retry once both devices have finished writing.

**Sign out** removes the local provider login. Your provider registration, saved recovery key, local files and cloud vault remain. Revoke provider access through [Google connections](https://myaccount.google.com/connections), [GitHub applications](https://github.com/settings/applications) or [GitHub tokens](https://github.com/settings/personal-access-tokens). Revoking an imported GitHub CLI credential can affect other tools using that token.

## Distribution and managed configuration

Distributors can register the Google Desktop and GitHub App clients once and set build-time defaults. Users can save registrations in NoteWiz with no configuration file. The lookup order is runtime environment, saved registration, optional legacy `oauth.json`, then build defaults.

The supported environment names are `NOTEWIZ_GITHUB_CLIENT_ID`, `NOTEWIZ_GOOGLE_CLIENT_ID` and `NOTEWIZ_GOOGLE_CLIENT_SECRET`. File keys are `github_client_id`, `google_client_id` and `google_client_secret` in a JSON object at `NoteWiz/oauth.json` under the user's roaming configuration directory. Keep account tokens and recovery keys out of this file. Desktop client values embedded at build time can be recovered from a binary. Use credentials intended for installed apps. Public distribution requires configuring the project's production audience and completing any applicable provider checks.
