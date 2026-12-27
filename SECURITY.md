# Security policy

## Supported versions

Security fixes go into the latest release (`2.2.0`) and the `main` branch.

## Reporting a vulnerability

Please do not open a public issue for security problems. Report them privately through
[GitHub security advisories](https://github.com/SanTiwari07/NarraReel/security/advisories/new).
Include the steps to reproduce it, the output of `narrareel doctor`, and what an attacker could do with it.

We will reply as soon as we can. Once a fix is released, we credit you in the release notes unless you prefer
not to be named.

## Security model

- **Loopback by default & constant-time token auth:** Both the native Rust Axum server and the Python FastAPI fallback bind to `127.0.0.1` by default. They refuse to bind to any non-loopback address until `NARRAREEL_TOKEN` is set, and compare tokens in constant time over SHA-256. Keep that secret private.
- **Filesystem containment:** Job downloads, background uploads, font uploads, and voice profiles validate paths against their designated data directories (`is_subpath`) and reject path traversal. Over HTTP, `emotion_ref` only accepts `"auto"` or registered emotion names from `Emotion-References/manifest.json` — never arbitrary server file paths.
- **Shell-free browser opening:** `narrareel serve --open` opens URLs using OS-native APIs (`ShellExecuteW` on Windows, direct `open` / `xdg-open` exec on macOS and Linux) with percent-encoded query tokens rather than invoking a shell.
- **Local stdio MCP server:** `narrareel mcp` communicates exclusively over local stdin/stdout with the invoking user's permissions. Keep local scripts, voice recordings, consent records, and tokens out of shared repositories and remote prompts.
- **Voice cloning safeguards:** Voice enrollment requires explicit consent confirmation stored in `profile.json`, never clones from URLs, and keeps Resemble AI's Perth watermark enabled for Chatterbox.
