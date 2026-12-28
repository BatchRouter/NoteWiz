# NoteWiz cloud sync

Your Markdown files live in a local folder. Optional sync connects directly to Google Drive or GitHub. NoteWiz charges no fee and runs no note server. Your account's storage, traffic limits and permissions apply.

## Connect your devices

1. Choose one personal account for this vault. Each provider account has one cloud vault. On Google Drive, use the same OAuth project on every device. Connect the first device using one of the methods below.
2. Select **Sync now** and confirm the local folder. For a new vault, generate a recovery key and save it in a password manager or another secure location outside the vault. Choose **Unlock and sync** and wait for success before connecting another device.
3. On a second device, open an empty local folder and sign in to the same account. Enter the original recovery key and choose **Unlock and sync**. Generating a new key cannot unlock an existing vault.
4. For later transfers, choose **Sync using saved key**. You can enable automatic sync after the first successful transfer. A running app checks for changes while the folder is open. Note edits and deletions can propagate both ways. Keep a separate backup.

**Losing the recovery key can permanently prevent access to the encrypted copy.** Signing into the provider alone cannot recover it. The system credential store protects the local login and key. On Linux, unlock a running Secret Service provider.

## GitHub with a fine-grained token

This option works without registering an application. It needs one dedicated repository in your own personal account.

1. [Create a repository](https://github.com/new) named `notewiz-vault`. Set visibility to **Private** and initialize it with a README. Keep it private and avoid collaborators.
2. [Create a fine-grained token](https://github.com/settings/personal-access-tokens/new) for your personal account. Under **Only select repositories**, select only `notewiz-vault`. Set **Contents** to **Read and write**. GitHub includes read access to metadata. Choose an expiration date.
3. In NoteWiz select **GitHub → Connect with a restricted token**, paste the token and click **Connect token**. When it expires, create a replacement and reconnect.

NoteWiz checks repository ownership, visibility and fork status before sync. The token field accepts fine-grained tokens. GitHub controls which additional repositories and permissions the owner grants. Review your selection when issuing the token. [GitHub token permissions](https://docs.github.com/en/rest/repos/contents#create-or-update-file-contents)

## Google Drive browser sign-in

If your build already includes a desktop client, choose **Sign in with Google Drive**. Otherwise register a client once and use its details on each device.

1. Create a [Google Cloud project](https://console.cloud.google.com/), enable Google Drive API and configure the OAuth consent screen. Add the scope `https://www.googleapis.com/auth/drive.appdata`. In Testing mode add each test account to the project's audience. Testing refresh tokens can expire after seven days.
2. Create a **Desktop app** client in [Google Auth Platform](https://console.cloud.google.com/auth/clients). In NoteWiz open **Google Drive → Browser sign-in setup**, import the downloaded desktop client JSON or paste the client ID and desktop client secret, and choose **Save on this device**.
3. Choose **Sign in with Google Drive** and authorize the app in your browser. NoteWiz uses a temporary loopback port and PKCE. The hidden app data folder is tied to this account and OAuth project. Changing projects can make the original cloud vault inaccessible.

[Google desktop authorization](https://developers.google.com/identity/protocols/oauth2/native-app) · [Drive application data](https://developers.google.com/workspace/drive/api/guides/appdata)

## GitHub browser sign-in

Create the same dedicated private repository described above. Install the distributor's GitHub App on **only** `notewiz-vault`. For a personal registration, [create a GitHub App](https://github.com/settings/apps/new), enable device flow and grant repository **Contents** read and write. Disable webhooks when no webhook receiver is used. Install it on just the vault repository. Use its client ID under **GitHub → Browser sign-in setup → Save on this device**.

Select **Sign in with GitHub** and enter the displayed code at [GitHub's device page](https://github.com/login/device). NoteWiz sends the client ID without requesting the classic `repo` scope. The installation limits the repositories that the app can access. When the user token expires, sign in again. [GitHub App device authorization](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app#using-the-device-flow-to-generate-a-user-access-token)

### Existing GitHub CLI users

The advanced **GitHub CLI** option explicitly imports a copy of the active CLI token into the system credential store. Its permissions may cover additional repositories. Check the intended account with `gh auth status --hostname github.com`. This option can create a private `notewiz-vault` repository on first upload when permissions allow. The restricted token and browser options require the repository to exist first.

## Storage, privacy and recovery

Sync encrypts the manifest and individual data blocks on the device with XChaCha20-Poly1305. The recovery key is 32 random bytes displayed as standard padded Base64. The provider can see sizes, activity, object identifiers and account information. Local Markdown files and images remain readable on disk. A legacy plaintext snapshot requires explicit migration using a recovery key. Upgrade all devices first. Git history, Drive revisions and provider backups may still retain older plaintext.

Only files that changed need new uploads. Changing one note transfers that note again. Managed images are retained across devices even after removing a reference. The manifest can hold up to 4 MiB of JSON and each encoded block can hold up to 800 KiB. Large initial transfers may hit provider rate limits. Retry after the quota resets. Failed or concurrent transfers may leave unreferenced encrypted blocks. The app preserves these blocks, so cloud storage use can grow after edits and deletions.

Google Drive stores the manifest in `notewiz-v1.json` in the hidden application data folder. Conditional writes check the Drive file ID and entity tag. If two devices simultaneously create the first manifest, Drive can store duplicate filenames. NoteWiz stops when multiple matching manifests appear. GitHub stores `notes.json` and encrypted files under `blocks/` on the default branch. Each new block adds a commit. Updates check the repository ID, branch and prior file SHA. If sync reports a conflict, retry once both devices have finished writing.

Signing out deletes the local provider login. Your provider registration, saved recovery key, local files and cloud vault remain. Revoke provider access through [Google connections](https://myaccount.google.com/connections), [GitHub applications](https://github.com/settings/applications) or [GitHub tokens](https://github.com/settings/personal-access-tokens). Revoking an imported GitHub CLI credential can affect other tools using that token.

## Distribution and managed configuration

Distributors can register the Google Desktop and GitHub App clients once and set build-time defaults. Users can save registrations in NoteWiz with no configuration file. The lookup order is runtime environment, saved registration, optional legacy `oauth.json`, then build defaults.

The supported environment names are `NOTEWIZ_GITHUB_CLIENT_ID`, `NOTEWIZ_GOOGLE_CLIENT_ID` and `NOTEWIZ_GOOGLE_CLIENT_SECRET`. File keys are `github_client_id`, `google_client_id` and `google_client_secret` in a JSON object at `NoteWiz/oauth.json` under the user's roaming configuration directory. Keep account tokens and recovery keys out of this file. Desktop client values embedded at build time can be recovered from a binary. Use credentials intended for installed apps. Public distribution requires configuring the project's production audience and completing any applicable provider checks.
