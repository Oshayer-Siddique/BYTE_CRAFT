# Code signing

## Status

ByteCraft has applied, or is applying, to [SignPath Foundation](https://signpath.org/) for free code signing of open-source projects. Until the application is approved, Windows releases are unsigned and Windows SmartScreen shows a **"Windows protected your PC"** warning. Click **More info**, then **Run anyway**.

## Code signing policy

Once approved: free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Signed files:** the Windows installer `ByteCraft-windows-x64-setup.exe`, built from this repository by GitHub Actions from a release tag. Files are never signed from a developer's computer.
- **Committers and reviewers:** [members of this repository](https://github.com/Oshayer-Siddique/BYTE_CRAFT/graphs/contributors).
- **Approvers:** the repository owner, [Oshayer-Siddique](https://github.com/Oshayer-Siddique). Each release signing request is approved manually.
- **Third-party engines:** the installer does not contain QPDF, FFmpeg, Poppler or the WebP tools. It downloads them from their publishers and checks each against a fixed SHA-256 checksum. ByteCraft does not sign those files.

## Privacy

ByteCraft processes files on your computer and does not send your files or any usage information anywhere. The Windows installer connects to the Internet only to download the engines listed in the [installation guide](install.md#engine-sources), from their publishers' official release pages. ByteCraft itself makes no network connections unless you ask it to, for example by opening a link.

## Setting up signing (maintainer steps)

The release workflow already contains the signing steps. They stay switched off until the `SIGNPATH_API_TOKEN` secret exists, so releases keep working unsigned in the meantime.

1. Turn on two-factor authentication for the GitHub account that owns the repository. SignPath Foundation requires it.
2. Apply at [signpath.org/apply](https://signpath.org/apply) with the repository URL. The project must stay open source under an OSI license (ByteCraft uses [MIT](../LICENSE)) and link to this page from the README.
3. After approval, in the SignPath web app:
   - Connect the GitHub repository as a **trusted build system** (GitHub.com).
   - Create an **artifact configuration** for a ZIP that contains `ByteCraft-windows-x64-setup.exe` as a PE file. GitHub Actions uploads the installer as a ZIP artifact.
   - Use the **release signing policy** that SignPath Foundation provides, with manual approval.
   - Create a **CI user** and copy its API token.
4. In GitHub, open **Settings → Secrets and variables → Actions** for the repository and add:

   | Type | Name | Value |
   | --- | --- | --- |
   | Secret | `SIGNPATH_API_TOKEN` | The CI user's API token |
   | Variable | `SIGNPATH_ORGANIZATION_ID` | Your SignPath organization ID |
   | Variable | `SIGNPATH_PROJECT_SLUG` | The SignPath project slug |
   | Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | The signing policy slug, for example `release-signing` |

5. Push the next release tag. The Windows job uploads the unsigned installer, submits it to SignPath and waits up to an hour for approval. It then checks the Authenticode signature and publishes the signed installer in place of the unsigned one. If the signature isn't valid, the release fails and nothing is published.
