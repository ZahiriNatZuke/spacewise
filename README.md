# Spacewise

Spacewise is a disk analyzer and cleaner for Windows. It shows what is using your disk space, finds caches and
leftovers that can be recovered safely, and removes them with clear confirmations. It is free and open source under
the MIT license.

> Versión en español: [README.es.md](README.es.md)

Built with Tauri 2, Rust and React.

## What it does

- **Scans fixed disks** (C: first) and shows where the space goes, with a size bar per folder.
- **Shows removable and USB drives** so you can see what they hold. Spacewise never cleans them.
- **Finds recoverable space** with a rule list. Each candidate has a size, an explanation, and a risk level.
- **Sends deletions to the Recycle Bin by default**, so you can restore them.
- **Deletes permanently only in a few cases**, and only after two confirmations (see the guide).
- **Protects sensitive folders**: protected areas are measured and shown with a padlock, but never offer actions.
- **Sends no telemetry.** The only network request is the update check, which you can turn off.
- **Works without administrator rights.** Some system areas need admin rights; those are shown as information.
- **Comes as an installer or as a portable zip** that keeps its data next to the program.

## Documentation

- [User guide (English)](docs/guide.en.md)
- [Security policy](SECURITY.md) and [how to report a vulnerability](SECURITY.md#reporting-a-vulnerability)
- [Privacy](docs/privacy.en.md) (what data is stored and what leaves your machine)
- [Signing and checking downloads](docs/signing.en.md)
- [Threat model](docs/security/threat-model.md)
- [Rules format](docs/rules/README.md)

## Installation

The installer installs the app per user, in the fixed folder `%LOCALAPPDATA%\Programs\Spacewise`, without
administrator rights. There is no page to choose another folder.

<!-- TODO(T36): the detailed installation steps, the portable zip and signature checks are completed with the first release (T35) -->

The portable zip and the first release steps will be added when the first version is published. How to check your
download is in [the signing guide](docs/signing.en.md).

## Status

Spacewise is under development. The first public release is part of the MVP. The interface is not final yet, so
the guide describes behavior from the specification.

## Contributing and security

Security problems: report them privately, as described in [SECURITY.md](SECURITY.md). Please do not open a public
issue for them.

## License

MIT. See [LICENSE](LICENSE).
