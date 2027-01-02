# Build status

Current work and verified completion belong in the [plan TODO hierarchy](../plans/TODO.md). Git checkpoints preserve completed implementation; this document describes capabilities and validation boundaries rather than a history of test runs.

## Current capabilities

| Area | Available implementation | Boundary |
| --- | --- | --- |
| Application | One `aw` CLI, fullscreen Agent and Workspace, line-oriented compatibility mode and browser UI; shared palette and explicit focus handling. | Native read-only Agent tabs pin exact authorized branches; scoped Files and Git containers retain independent human roots and exact review/index admission. Browser read-only Agent tabs use the same exact authorized branch reader. Memory-only browser Files/Git containers retain independent view state through exact launch-root and verified-worktree capabilities; docking remains planned. |
| Agent and providers | Shared Agent/tool loop, provider/model catalog, bounded tool concurrency, project resources/skills, MCP, process extensions, JSONL output and stdio RPC. | Local mocks validate protocol behavior; they do not certify current live vendors, prices or billing. |
| State and authority | Domain → Workspace → Session, immutable accepted history, exact branch/CAS and writer fences, durable effect receipts, SQLite and bounded JSONL stores. | Browsing does not grant execution. Unknown external effects are not automatically replayed; account, payer, custody and executor remain distinct. |
| [Session continuity](../plans/session-continuity/TODO.md) | SQLite v81, private prompt history, native and browser Queue controls, scoped retries and renewable chat budgets. | Fresh State only. Stock limits count starts. [Armed startup](CLI.md#try-one-due-retry-at-startup) covers one proven opening, not general unattended or post-Tool recovery. |
| Feature cuts | Default Full, JSONL Minimal and stateless CLI; separately tested Workspace and optional feature combinations. | Passing one cut does not establish another. Workspace package versions, schema and wire/ABI versions evolve independently. |
| Portable components | Core-only kernel and shared `no_std + alloc` embedded Agent; WASM, Linux libc-free host and C ABI examples. | These are bounded SDK/example targets, not a fully `no_std` CLI, native firmware or general board certification. |
| Packaging | Nix native and five-target release definitions, release manifest/checksums and platform installers. CI defines the product gate and native/portable Linux build/version checks. | Linux/macOS packages use Full; Windows packages use Minimal. Builds, native execution, signing and publication are distinct gates. |

The architecture and security contracts remain in the live [State](STATE.md), [Database architecture](DATABASE-ARCHITECTURE.md), [SDK](SDK.md), [CLI](CLI.md) and [retry/recovery](LLM-RETRY-RECOVERY.md) documents. Historical phase names do not authorize a new phase, schema change, tag move or parity claim.

## Nix source boundaries

Native and cross packages share the Cargo fileset in
[`nix/source.nix`](../../nix/source.nix): workspace sources, tests, fixtures and
[`crates/aw-store-sqlite/schema.sql`](../../crates/aw-store-sqlite/schema.sql) for fresh SQLite
v81 databases; committed `web/dist`; legacy assets still embedded by Rust; and
the JSX, CSS and `package.json` read by Rust tests. The fileset prunes caches even
when imported directly from a local tree. Cargo gets `.cargo/config.toml`, not
the rest of `.cargo/`.

Frontend rebuilds and Node tests run from the checkout with the npm lockfile,
not from the Cargo fileset. The release assembly helper also runs from the
checkout: `scripts/build-release-artifacts.sh` consumes `.#release-all` and
adds `install.sh` and `install.ps1` to the bundle.

## Local worktree build cache

Use plain Cargo, including in `nix develop`. Leave the primary checkout's warm
`target/` alone. In a linked worktree, set an absolute `CARGO_TARGET_DIR` to the
primary checkout's `.cache/build/<worktree-id>/` (never a relative path, which
resolves against the CWD) and do not share `CARGO_BUILD_BUILD_DIR` with another
checkout. Follow the [shared Rust rules](../../AGENTS.md#rust) for reflink
seeding and the [scratch rules](../../AGENTS.md#worktrees-and-scratch) for
cleanup. Keep kache where configured; do not assume it is active in every shell
or that a reflink produces a cache hit.

For probes that execute a built binary, take the path from Cargo's artifact
output or pass the actual path via the probe's override (for example
`AW_TEST_BINARY`). `cargo metadata --locked --no-deps --format-version 1` gives
`target_directory` for the selected checkout and environment.

Linux native terminal smoke (full CLI, Python 3.11+, loopback fixtures only):
`AW_TEST_BINARY=/absolute/path/to/aw python3 tests/native_tui_pty.py -v`.
It checks screen ownership across Agent/Workspace switches and resize
(including `NO_COLOR=1`), browsing a dirty Git subdirectory before setup,
draft recovery without a Session database, empty exit,
Connections against a loopback catalog, one reviewed first send with a
pinned file and a synthetic Ollama reply, committed source versus live
files, Touched → File → Activity → Conversation and back with an unsent
draft, Changed selection across restoration and re-entry, published
Graph status by originating turn, Process recheck through settlement,
a saved shell override on explicit terminal launch, and terminal
restoration on a signal in compat mode.

## Validate the current candidate

The plan TODO is the record; tick an item only after running its named command.
The only shared gate is the product build and test:

```sh
bash scripts/bootstrap.sh
cargo fmt --all -- --check
python3 tests/release_output.test.py
cargo test --workspace --locked
node --test tests/web_model.test.mjs tests/web_workspace.test.mjs \
  tests/web_context_flow.test.mjs tests/web_multiplayer.test.mjs \
  tests/web_agent_parity.test.mjs tests/web_rich_markdown.test.mjs
```

Keep other Cargo writers out of the same target directory through the end
of rustdoc. A second build can replace libraries while doctests use them.
On Linux, set `AW_GIT`, `AW_BASH` and `AW_NODE` to absolute executables.
Keep the development shell’s `prlimit` on the test runner’s `PATH` for
the partial-export test. It limits only the disposable child.
If personal Git settings require a signing agent, isolate the synthetic
repositories with `GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null`
**on the test command only**. Do not give fixtures the signing agent.
For the opt-in dotlink stdio checks, set `AW_DOTLINK_STDIO_TEST_BIN` to an
absolute executable path and run `cargo test -p aw-mcp --lib live_dotlink_stdio
-- --ignored`. This runs media and read-credit checks against a peer offering
`bread`, `batch`, and shared Jobs. For a peer that offers `bread` but not shared
Jobs (such as dotlink 0.17.9), select `live_dotlink_stdio_preserves_typed_bread_media`
instead. That result does not qualify shared Jobs.

Linux owner fixtures exercise real pathname sockets. Use a short, absolute,
writable `TMPDIR` with enough free space. The 100-byte limit includes the
private fixture directory and socket name; a symlink is not a shorter real
path. Do not relax the production socket checks for CI.

A source check is not a compile result. A cross-built executable is not a native
execution result, and a local run cannot establish missing Windows/macOS hosts,
permitted live-provider use, signing or publication. Record the exact command
and result on the plan TODO line and leave unexecuted work open.

The manual [Native release assets workflow](../../.github/workflows/native-release.yml)
builds each existing Nix `dist-*` target in a separate Linux job, then transfers
that run's asset/checksum/VERSION/source revision to its matching native runner.
Actions are pinned; sparse checkouts and explicit immutable build exports
exclude `.agents`. The
[native asset probe](../../tests/native_release_asset.py) refuses wrong hosts,
revisions, versions, hashes or image architectures. It serves only the
admitted bytes, checksum and VERSION on loopback for the stock installer.
It checks the installed bytes, no-op reinstall, checksum refusal, CLI metadata
and one synthetic Unicode stream with tools off, memory-only State and isolated
HOME/XDG/cwd. Minimal refuses Workspace without another request. Ordinary CI
also runs this probe on its Linux x86_64 musl output. Size and the elapsed
time of one `--version` subprocess are diagnostic, not a startup benchmark.

After the asset probe, the same runner builds **test targets only** for
`aw-platform-{unix,win}` and `aw-tools-fs-{unix,win}` from the same revision.
These are separate native source checks, not another CLI build. Use the
pinned Rust version with a native host toolchain (MSVC for Windows tests;
the shipped images still use GNU/LLVM-MinGW). Include Windows Job Object
membership and reparse tests and Darwin mode/xattr replacement. A runner
without required privileges or filesystem support is not a pass.

The workflow is dispatch-only. Its definition and local Linux execution do not
establish an executed hosted job. This bounded probe does not qualify native
interactive UI/PTY behavior, platform filesystem contracts, public downloads, TLS
or providers, billing, identity signing, notarization or publication. Those
outcomes retain their own unchecked gates. Runner labels follow the
[GitHub runner matrix](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

On an available matching host, a private bundle contains the exact asset, its
`.sha256`, `VERSION`, and a `source-revision` file naming the builder's full
commit plus newline. From that same checked-out revision:

```sh
python tests/native_release_asset.py PRIVATE_BUNDLE ASSET --revision FULL_COMMIT
```

## Completion and remaining work

Keep one current checkbox per outcome in the appropriate plan TODO, linked from the [root TODO](../plans/TODO.md). After coordinator verification, record the test command/result and implementation commit; remove resolved duplicates. Temporary raw reports and logs are useful while diagnosing a run, but no historical evidence archive or byte ledger is required for an accepted checkpoint.

Keep blocked, failed, cancelled and unexecuted work open. In particular, release readiness must distinguish successful target builds from canonical assembly, actual execution of the shipped assets, permitted live-provider use, signing and publication. Do not replace those gates with a source-only report or a remembered earlier pass.
