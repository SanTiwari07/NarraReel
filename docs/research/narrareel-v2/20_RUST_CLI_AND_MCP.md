# 20 · Rust CLI and MCP decision

## What a binary could own

A signed Windows x64 executable can provide useful pre-Python diagnostics and installer recovery. Prototype a single Clap binary with two modes, command client and stdio MCP. Parse with Clap, serialize generated contract types through Serde, use Tokio for concurrent I/O and deadlines and [RMCP](https://github.com/modelcontextprotocol/rust-sdk) for MCP. Use [the same CLI syntax](09_CLI_NPX_DISTRIBUTION.md) and [four tools](08_MCP_INTEGRATION.md). Expose --version and doctor before loading Python. Do not require Cargo on end-user machines.

|Command family|If promoted, Rust owns|Existing service or worker owns|
|---|---|---|
|init, doctor|OS, architecture, disk, driver discovery, locked bootstrap and diagnosis of broken Python|Actual Torch device, OP smoke, model and codec readiness|
|models list / install|Display manifest, approved download, resume and verify, cache lifecycle if made sole installer|Resolve model capabilities, load verified local paths|
|voice create / list|Human consent UX for create, file selection and safe transport only|Reference checks, grant, private assets, profile versioning and deletion|
|speak, jobs, serve|Discover or start authenticated service, forward typed input, progress, exit codes and Ctrl+C|One scheduler, idempotency, settings, warm model, timing and export|
|mcp|Protocol framing, scoped tools and errors|Durable job and artifact state|

A bootstrap utility may validate installer artifacts independently. If model management moves, **retire the old writer** and have all clients request it through the shared service. No split-brain configuration. Prefer a pilot that delegates everything except diagnostics first.

## MCP SDK options as checked on 2026-12-15

[Official tier list](https://modelcontextprotocol.io/docs/sdk) places Rust, Python and TypeScript in Tier 1. This indicates protocol support, not an agent-specific end-to-end certification. All clients must pass the same compatibility fixtures. Startup and idle memory are unmeasured.

|Stack|Protocol, reliability and concurrency|Packaging and expected overhead|Decision|
|---|---|---|---|
|[RMCP 3.14.0](https://crates.io/api/v1/crates/rmcp/3.14.0), Apache-2.0|Official 2026 and older modes, Tokio request tasks, explicit cancellation. Bound startup and test blocked stdin shutdown.|One compiled bridge, potentially low cold/idle cost. Per-target updates and Rust engineering.|Preferred if Rust CLI wins|
|[Python mcp 2.3.0](https://pypi.org/project/mcp/2.3.0/), MIT|[Version negotiation](https://py.sdk.modelcontextprotocol.io/protocol-versions/), async service calls, typed schema reuse. Never block the event loop on inference.|One light extra, isolate from Torch. Measure interpreter imports.|First implementation|
|[TS @modelcontextprotocol/server 2.5.0](https://ts.sdk.modelcontextprotocol.io/v2/), Apache-2.0|Official v2, async requests and cancellation propagation. Avoid legacy monolithic v1 SDK for new spec.|Node runtime and dependency graph. Excellent JS integration, additional schema binding.|Only for demonstrated JS ownership|
|[Standalone FastMCP 4.2.9](https://pypi.org/project/fastmcp/4.2.9/), Apache-2.0|[Framework](https://gofastmcp.com/getting-started/welcome) with higher-level patterns. Verify protocol, cancellation and extensions for the selected release. Separate from official Python SDK.|Convenient middleware, another abstraction and dependency set.|Four tools do not warrant it yet|

Each maps typed domain errors to the same result, validates outputSchema and emits progress only when supported. Worker queue handles long jobs. Cancel tool stops the job independent of RPC cancellation. Limit simultaneous polls, reserve control capacity during synthesis and redact stderr. Avoid dependency on Tasks support or resource subscriptions. [Agent matrix](10_AGENT_SKILLS.md) covers stdio and optional HTTP.

## Binary distribution design

Build release binaries on trusted native CI. Start with x86_64-pc-windows-msvc. Sign and publish per-platform compressed archives with manifest, checksums, provenance, SBOM, update instructions and N−1 rollback. Add Linux GNU and Apple Silicon only when tested. Cargo install is for source builders. Consider WinGet or Scoop after stable artifact URLs and signed updates. No installer should need a compiler.

A future npm package can select the matching binary using exact-version [optionalDependencies, os and cpu](https://docs.npmjs.com/cli/v11/configuring-npm/package-json/). Illustrative manifest, invented scope and version for design only.

~~~json
{"name":"narrareel","version":"2.0.0-example.1","bin":{"narrareel":"bin/launch.cjs"},
 "optionalDependencies":{"@example/narrareel-win32-x64":"2.0.0-example.1"}}
~~~

Platform package limits os to win32 and cpu to x64. Use an executable JS shim with Node shebang, known package allowlist, resolve under its package root, check binary version and signed digest, spawn with argument array and inherited streams, no shell. Preserve Unicode and exit codes, test signals and exact stdio bytes. Reject skipped optional dependencies with a signed direct-install alternative. If using a download instead, perform it at explicit init with stated URLs and sizes, verify against an independently trusted key and install atomically. No scripts on npm install, no floating releases, no weights.

**Promotion test.** Compare Python and Rust cold status, tools/list, private memory with three clients, interruption, bad worker and clean Windows setup. Require an agreed material improvement without added quality or reliability failures. Retain the Python bridge if differences only affect a synthetic version command. See [measured baseline](21_PERFORMANCE_OPTIMIZATION.md).
