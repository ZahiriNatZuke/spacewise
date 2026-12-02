# Security policy

> Versión en español: [SECURITY.es.md](SECURITY.es.md). Both versions say the same thing.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

Report it privately through **GitHub Security Advisories** on this repository: open the **Security** tab and choose
**Report a vulnerability**. This creates a private thread with the maintainers, where we can discuss the problem,
work on a fix, and coordinate the disclosure.

Include, if you can:

- the Spacewise version (or commit) and Windows version;
- the steps to reproduce, with the smallest input that triggers the problem;
- what you expected and what happened;
- the impact you think it has (for example, deleting files outside the allowed scope, running an unexpected
  program, or sending data over the network).

Do not include real personal data, tokens or private paths in the report. Use placeholders such as
`%USERPROFILE%`.

## Response times

These are the targets we aim for. They are not a guarantee for volunteer work, but we will tell you if we cannot
meet them.

| Step                                                                   | Target                                                                                                        |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Acknowledgment of your report                                          | 7 days                                                                                                        |
| First assessment (confirmed, not confirmed, or needs more information) | 14 days                                                                                                       |
| Fix or mitigation plan for a confirmed problem                         | 30 days for high or critical severity                                                                         |
| Public disclosure                                                      | Coordinated with you; by default, 90 days after the report or when the fix is released, whichever comes first |

## Supported versions

Only the **latest published release** receives security fixes. Older releases are not patched; update to the
latest release instead.

Until the first release is published, there are no supported versions and the code is under development.

## Scope

In scope:

- the Spacewise application (interface, engine, and the command-line tool `spacewise-cli`);
- the installer, the portable zip, and the update check;
- the code in this repository and its build and release workflows.

Out of scope:

- the tools that Spacewise runs (npm, pnpm, yarn, pip, uv, NuGet, Cargo, and others) and their own bugs, unless
  Spacewise makes them run in an unsafe way;
- problems that need an attacker who already controls the user's account, unless Spacewise makes that worse;
- denial of service that only affects your own session;
- missing signing certificates or SmartScreen warnings on releases published before a production signing
  certificate is configured (the release notes say so).

The threat model is in [docs/security/threat-model.md](docs/security/threat-model.md). It lists what we already
protect against and the risks we accept.

## Safe harbor

If you act in good faith, follow this policy, and avoid privacy violations, data destruction, and service
disruption, we will not start legal action against you for your research.
