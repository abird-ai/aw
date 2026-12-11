# Rust extension consumer library

This library depends only on `aw-agent-core`. `PolicyExtension` publishes a typed `HookKey<ExamplePolicy>` under `example-policy`, revision `v1`. Installing the definition alone does not run it. The host resolves that key from the registry snapshot and selects it for one Agent. `ExamplePolicy` gates a literal prompt marker and adds a request-local system message; it is not a secret detector.

[Source](src/lib.rs) · [SDK guide](../../.agents/docs/SDK.md) · [host consumer](../sdk-host/README.md).

No shared library/dynamic plugin is loaded. The host deliberately compiles and registers this trusted Rust type. The same current SDK also supports typed tools and journaled sessions; this intentionally minimal extension example needs neither implementation dependency.
