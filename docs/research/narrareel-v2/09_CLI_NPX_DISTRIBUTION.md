# 09 · Install without a checkout

**Name check, 2026-12-15.** Direct GETs to [PyPI](https://pypi.org/pypi/narrareel/json), [npm](https://registry.npmjs.org/narrareel) and [crates.io](https://crates.io/api/v1/crates/narrareel) returned HTTP 404. These are point-in-time registry observations, not reservations or proof a registry will grant the name. Repeat before release, verify publisher identity, confusing names and scopes. Do not run an unverified npx command against this name. No package was claimed.

## What works in this checkout

[Hatch entry point](../../../pyproject.toml) already maps narrareel to Typer. Current syntax uses a positional script and output **directory**. The first two commands are diagnostics. The third is an example for authorized use after weights and environment checks. Default voice without a flag is online.

~~~powershell
venv\Scripts\python.exe -m narrareel doctor --json
venv\Scripts\python.exe -m narrareel voices --engine chatterbox --json
venv\Scripts\python.exe -m narrareel speak .\script.txt --voice chatterbox:PROFILE --energy 0.333333 --timing estimated -o .\take01 --json
~~~

The last command approximates upstream Original sampling but still applies filters. Current status can miss downloads. Do not issue it as an automatic install test.

## Proposed release interface

~~~text
narrareel init --plan --json
narrareel doctor --json
narrareel models list --json
narrareel models install recommended --plan
narrareel voice create --name owner --reference "D:\Private Audio\take.wav"
narrareel voice list --json
narrareel speak --voice owner --file script.txt --style conversation --out-dir take02 --json
narrareel speak --voice owner --text "Introducing my latest project." --output-file narration.wav --json
narrareel jobs get JOB --json
narrareel jobs cancel JOB --json
narrareel mcp
narrareel serve
~~~

Keep clone, prepare, voices, positional files, stdin, engine:id and -o/--output directory behavior. Use --output-file exclusively for one exported copy, reject conflicting destination switches and avoid overwrites. Exactly one input. Prefer stdin or file for private scripts. JSON mode emits one result or typed error on stdout and progress on stderr. Define exits 0 success, 2 usage, 3 missing prerequisite, 4 authorization, 5 capacity, 6 runtime, 130 interruption for new commands. Preserve old exit contracts where scripts depend on them. Provide --wait and --no-wait and resumable IDs. Fail closed for ambiguous voice aliases.

## Install sequence after approval

1. Distribute the light Python client via a tested wheel. [uv tool install](https://docs.astral.sh/uv/guides/tools/) with an exact release for persistent commands. [uvx](https://docs.astral.sh/uv/concepts/tools/) is suitable for a pinned transient diagnostic. Neither should own a throwaway multi-GB worker. If uv is absent offer a signed installer or documented pipx/venv path. Never silently install system software.
2. Init selects per-user data, vault, model and export roots outside Git. Diagnose OS, ABI, GPU capability, compiled architectures, free disk, download limits, FFmpeg, ffprobe, libass and provider availability. Resolve recommended to an immutable tested manifest for hardware and language. Show exact packages and bytes, terms, network destinations, estimated temp space and whether any CPU fallback is proposed. ~2.52 GB for the smaller Qwen snapshot **plus** runtime. Explicit approval before transfer.
3. Create a persistent isolated worker environment by backend, Python ABI and lock digest. Use platform-specific locked requirements with hashes, explicit trusted wheel sources for matching Torch dependencies, offline mirror option and resumable verified Hub files. Avoid combining unrestricted package indexes. Do not upgrade a working worker in place. Verify artifacts and CUDA arithmetic, then load and test a consent-free fixture. Publish a ready pointer atomically. No downloads in speak, status or MCP.
4. Start one per-user service on demand. Discover by protected state file and authenticated protocol check. Handle Windows Unicode, long paths, spaces and Ctrl+C with argv arrays and process groups. Support idle unload and explicit stop. Treat WSL as a separate installation boundary.

## npm feasibility and release engineering

A tiny separate [npm bin](https://docs.npmjs.com/cli/v11/configuring-npm/package-json/) shim can resolve the trusted installed client and pass argv and exit codes through without a shell. [npx](https://docs.npmjs.com/cli/v11/commands/npm-exec/) may fetch code before it runs. After ownership and publication use exact versions, e.g. `npx narrareel@<approved-version> doctor`. Avoid latest at agent startup. Keep React's private package separate. If a Rust binary wins use [platform packages](20_RUST_CLI_AND_MCP.md). Otherwise prefer the Python client and add npm only for demonstrated Node adoption. No postinstall model fetch.

SemVer for public CLI/SDK, independent manifest revision and versioned job schema. CI verifies wheel and sdist contents, npm pack allowlist, Windows clean install as ordinary user, offline replay and downgrade. Exercise Ubuntu separately before support claims. [Existing tag workflow](../../../.github/workflows/release.yml) already publishes. Add review gates before using it. Publish signed binaries and checksums through GitHub Releases, [PyPI trusted publishing](https://docs.pypi.org/trusted-publishers/) and [npm trusted publishing](https://docs.npmjs.com/trusted-publishers/) with narrow OIDC permissions. Pin build actions and record SBOM/provenance. Test stable and prerelease channels separately. Drain jobs, switch pointers after self-test, retain N−1 with compatible state. Never run irreversible migrations automatically.
