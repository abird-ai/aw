# 0.17 sandbox and mount convergence

Base: `796225e9b50e824606586859d7bcc88722b4919e`

Status: Linux mount scope complete and published. See [design](README.md).

## Committed

### `aa145910` — shared mount policy and Linux binding

#### S1 — shared mount semantic types

- [x] Finalize `MountAccess`, `MountRequirement`, `SandboxMountSpec`.
- [x] Define host-selected sandbox layout and reserved target/env policy.
- [x] Preserve non-UTF-8/platform path correctness.

#### S2 — layer merge and structural validation

- [x] Target-keyed deterministic whole-record replacement.
- [x] Required/optional source classification.
- [x] Nested/overlapping target rejection.
- [x] Reserved/conflicting environment validation.
- [x] Host-integration target/environment collision checks.

#### S3 — pinned capability preparation

- [x] Pin exact source identities once.
- [x] Carry exact authority into runtime binding/fingerprint.
- [x] Never reopen a path to bind after preparation; live guards can refuse it.
- [x] Required source failure vs optional source skip semantics.

#### S4 — Linux Bubblewrap generic mounts

- [x] Extend BwrapPlan with RO/RW descriptor-backed generic mounts.
- [x] Deterministic target-parent creation.
- [x] Preserve executable/workspace/proc/dev/tmp protections.
- [x] Inject only validated environment.

### `f711e95c` — validation order

- [x] Report nested targets before conflicts in derived environment.
- [x] Distinguish non-directory sources from temporary I/O failures.

### dotlink `a1c4fe8` — S5: profile v13 and shell mounts

- [x] Add profile `mounts`.
- [x] Add v12 → v13 migration.
- [x] Add `DOTLINK_MOUNTS`.
- [x] Add repeatable `--mount`.
- [x] Map developer caches to optional shared mount specs.
- [x] Preserve precedence caches → profile → env → CLI.
- [x] Keep NixOS use of `DOTLINK_MOUNTS`.

#### S6 — reference semantics and docs

- [x] Match mount rules from `ae4d623`, `d855672` and `0983d39`.
- [x] Update configuration/security/Nix docs.
- [x] Full Bubblewrap smoke and host-independent tests.

## Uncommitted

None for mounts. Deployment remains separate.

## Tests and verification

- [x] AW `f711e95c`: locked all-feature `aw-tools` library **361 passed**;
      merge, validation, original indices after skips, pinning and authority.
      `cargo test --no-run -p aw-process --test sandbox_repository`, then
      the binary with `--ignored`: **1 passed** in isolated Linux Bubblewrap.
      Exercised RO/RW, guest environment, private files,
      workspace write limits and loopback refusal.
- [x] AW: `cargo fmt --all -- --check`, strict Clippy (Tools and Process
      smoke), `cargo check -p aw-tools --no-default-features` with and without
      `--features sandbox`, scoped `git diff --check`.
- [x] dotlink `a1c4fe8` pins AW `f711e95c`. With unrelated edits excluded,
      **62** focused tests (including AW differential), **2** child-environment
      and **16** exit-status tests passed. Real stdio MCP exercised Bubblewrap
      precedence, RO/RW and surviving environment. Isolated CLI verified
      migration, cancellation, profile edits, exit 2/78 and late-source retry.
- [x] Both locked all-feature suites (ordinary and `DOTLINK_TEST_BWRAP=1`)
      passed on the working tree; strict Clippy, formatting, whitespace,
      Markdown and local NixOS module evaluation passed. No Nix build claimed.

Clean-source limit: two unrelated Job assertions fail both on dotlink
`c054bcc` with AW `20a63a4d` and on `a1c4fe8`. Existing local fixes are not
part of this work. See dotlink's `017-sandbox-consumer-deferred-2026-11-18/TODO.md`.

Publication: verified GitHub `main` by `git ls-remote` after pushing AW
`9e4d0610` then dotlink `696ec0d`. The consumer keeps the implementation
pin `f711e95c`. Targeted dotlink Nix evaluation passed without a Git
override; no build or activation.
