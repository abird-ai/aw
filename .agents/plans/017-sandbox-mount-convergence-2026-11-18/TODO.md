# 0.17 sandbox and mount convergence

Base: `796225e9b50e824606586859d7bcc88722b4919e`

Status: promoted by owner on AW `6e4e1678`, dotlink `c054bcc`. See [design](README.md).

## Committed

None.

## Uncommitted

### S1 — shared mount semantic types

- [x] Finalize `MountAccess`, `MountRequirement`, `SandboxMountSpec`.
- [x] Define host-selected sandbox layout and reserved target/env policy.
- [x] Preserve non-UTF-8/platform path correctness.

### S2 — layer merge and structural validation

- [x] Target-keyed deterministic whole-record replacement.
- [x] Required/optional source classification.
- [x] Nested/overlapping target rejection.
- [x] Reserved/conflicting environment validation.
- [x] Host-integration target/environment collision checks.

### S3 — pinned capability preparation

- [x] Pin exact source identities once.
- [x] Carry exact authority into runtime binding/fingerprint.
- [x] Never reopen a path to bind after preparation; live guards can refuse it.
- [x] Required source failure vs optional source skip semantics.

### S4 — Linux Bubblewrap generic mounts

- [x] Extend BwrapPlan with RO/RW descriptor-backed generic mounts.
- [x] Deterministic target-parent creation.
- [x] Preserve executable/workspace/proc/dev/tmp protections.
- [x] Inject only validated environment.

### S5 — dotlink consumer/config v13

- [ ] Add profile `mounts`.
- [ ] Add v12 -> v13 migration.
- [ ] Add `DOTLINK_MOUNTS`.
- [ ] Add repeatable `--mount`.
- [ ] Map developer caches to optional shared mount specs.
- [ ] Preserve precedence builtin < profile < env < CLI.
- [ ] Keep NixOS use of `DOTLINK_MOUNTS`.

### S6 — release equivalence and docs

- [ ] Mirror final `ae4d623 + d855672 + 0983d39` semantics.
- [ ] Update configuration/security/Nix docs.
- [ ] Full Bubblewrap smoke and host-independent tests.

## Tests and verification

- [x] shared mount merge/validation unit tests.
- [x] required vs optional source tests.
- [x] pinned capability/path-retarget tests.
- [x] Linux Bubblewrap RO/RW/env tests.
- [ ] dotlink config migration/parser/precedence tests.
- [ ] `DOTLINK_TEST_BWRAP=1` full affected smoke.
- [ ] strict Clippy/fmt/diff and Nix checks.

AW Linux: `cargo fmt --all -- --check`, locked `aw-tools` all-feature
library (361 passed), strict Clippy for Tools and the Process check,
sandbox-only and no-default builds, `git diff --check` passed.
`aw-process --test sandbox_repository -- --ignored` passed inside an
isolated Bubblewrap fixture (RO input, RW output, environment, private
host file, workspace write boundaries and loopback refusal).
