# Spacewise Signing

> Versión en español: [signing.es.md](signing.es.md). Both versions say the same thing.

This page explains how Spacewise binaries are signed, how to verify a download, and what happens while there is no
paid signature.

## Current status

- **Update packages (minisign): yes.** Every package the updater downloads is signed with a private key that only the
  project holds. The public key is in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). The app rejects any
  package that does not match that key.
- **Authenticode signature (the certificate Windows checks): not for now.** The project starts with the free option.
  Published versions have no production Authenticode signature, and their release notes say so. Windows SmartScreen
  may show a warning when you run the installer. That is expected without a paid signature.
- The request for a free signature for open-source projects (SignPath Foundation) is an option still to be considered.

This decision can change. If the project decides to pay for a certificate (Azure Artifact Signing), the configuration
is already prepared, as described below.

## How the installer is signed

The script `scripts/signing/sign.ps1` is called by Tauri (`signCommand` in `src-tauri/tauri.conf.json`) for each binary
that gets packaged. It reads everything from environment variables, so **there are no credentials in the repository**.

The variable `SPACEWISE_SIGN_MODE` decides what it does:

| Mode | What it does | When it is used |
|---|---|---|
| `none` (default) | Does not sign; the file stays without an Authenticode signature | Published versions today |
| `test` | Signs with a test certificate from the user's store (`SPACEWISE_TEST_CERT_THUMBPRINT`) | Only on your own machine, for testing. Never in CI or in a release |
| `azure` | Signs with Azure Artifact Signing (`SPACEWISE_AZURE_DLIB` and `SPACEWISE_AZURE_METADATA`, with the usual Azure authentication) | Only if the paid service is chosen |

The portable zip is built by `scripts/release/package-portable.ps1`: `tauri build` only signs a copy of `Spacewise.exe`, so the script signs both `.exe` files with the same `sign.ps1`, and `scripts/release/check-signatures.ps1` fails the release if their signature differs from the installer's.

The test certificate is created with `scripts/signing/new-test-cert.ps1`. Nobody else trusts a binary signed with it:
it only checks that the signing works.

## How to verify a download

Each release publishes:

- the installer (`Spacewise_<version>_x64-setup.exe`);
- the portable zip (`Spacewise-<version>-portable-x64.zip`);
- a `SHA256SUMS` file with the hash of each published file.

The installer and the portable zip each come with their minisign signature (`.sig`). `SHA256SUMS` itself is not
signed.

To check the hash of your download, in PowerShell:

```powershell
Get-FileHash -Algorithm SHA256 "C:\Users\user\Downloads\Spacewise_<version>_x64-setup.exe"
```

Compare the result with the matching line in `SHA256SUMS`. If they do not match, do not run the file and report it as
described in [SECURITY.md](../SECURITY.md).

To see whether the installer has an Authenticode signature, open the file's properties and check the **Digital
Signatures** tab. While the mode is `none`, that tab will not exist.

If Windows shows a SmartScreen warning when you open the installer (with text like "Windows protected your PC"), click
**More info** and then **Run anyway**. The release notes for each version are on the releases page of the project's
GitHub repository, and they say that the installer has no production Authenticode signature.

## For project maintainers

- The minisign private key is stored as an encrypted secret in the GitHub repository, never in the code or in a log.
- GitHub Actions actions are pinned by SHA, and each job gets the minimum permissions it needs (see
  `.github/workflows/`).
- When switching from the free signature to the paid one, review this page, the release notes and the mode of
  `sign.ps1`.
