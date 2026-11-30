# Security policy

## Reporting a vulnerability

Please report security issues privately to the repository maintainers, not in a
public issue. If the repository has GitHub private vulnerability reporting
enabled, use **Security → Report a vulnerability**. Otherwise contact the
maintainer listed in the repository profile.

Include:

- affected version (`roulette-gif --version`);
- OS and architecture;
- a minimal reproducer or command;
- impact (path traversal, command injection, denial of service, etc.).

Do not include Discord bot tokens, webhook URLs or user data. If a token was
exposed, reset it in the Discord Developer Portal immediately.

## Supported versions

The latest release receives security fixes. Prebuilt binaries are unsigned;
verify the published SHA-256 checksum before running them. If your policy
requires signed artifacts, build from source and sign internally.

## Scope

The engine reads a number, writes files and prints JSON. It does not make network
requests. The example bots are separate programs: review their token handling,
JSON balance file, process invocation and file cleanup before deploying.

Never pass untrusted strings through a shell. Use argument arrays and
`--allowed-dir` when outputs can be influenced by users.
