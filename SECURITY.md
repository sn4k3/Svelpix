# Security policy

## Supported versions

Security fixes go to the `main` branch and to the latest release.

| Version | Supported |
| --- | --- |
| 0.1.x (latest) | Yes |
| `main` | Yes |

## Reporting a vulnerability

**Do not open a public issue for security problems.**

> **Launch blocker:** a private reporting route has not been configured yet.
> The owner must enable GitHub private vulnerability reporting (repository
> *Settings → Security → Private vulnerability reporting*) or publish a
> dedicated contact before the repository is made public. This is tracked in
> [docs/ROADMAP.md](docs/ROADMAP.md). Until then, there is no channel to list
> here, and none is invented.

Once a route exists, please include:

- the affected version (`svelpix --version`) and platform;
- the interface involved (desktop app, CLI, MCP server);
- the steps to reproduce, and the impact you observed;
- a test file **only if you created it yourself** or may share it. Never send
  private photographs. A synthetic or minimized file is preferred.

## Scope

In scope:

- Memory-safety or crash bugs caused by crafted image files (parser, decoder,
  container rewriting).
- Anything that modifies, deletes or overwrites a user's original file, or
  writes outside the chosen output folder (path traversal, symlink or junction
  escapes, collision handling).
- MCP server authorization bypasses: reading or writing outside `--allow-read`
  / `--allow-write` grants, or leaking file contents.
- Loss of HDR gain maps, motion video or metadata in a file that Svelpix reports
  as optimized successfully.
- The updater (`svelpix-update`): installing a package that does not match
  the SHA-256 published with the release, downloading from anywhere but the
  release's own assets, or running the install steps on attacker-controlled
  paths. Packages are not code-signed yet, so the checksum and HTTPS to
  GitHub are the only checks: whoever can publish a release can also publish
  its checksum.
- Supply-chain problems in the dependency closure.

Out of scope: denial of service caused by deliberately huge inputs that stay
within the documented resource limits, and issues that need an already
compromised machine.

## Reproducing safely

Run untrusted samples against copies in a throwaway folder, use
`svelpix inspect` (read-only) or `svelpix optimize --dry-run` first, and never test
against your only copy of a photo library.

## Disclosure

We aim to acknowledge a report within 7 days, agree on a fix and a timeline
with the reporter, and publish an advisory with credit (if wanted) once a fix
is available. These targets will be confirmed when maintainers are designated.
