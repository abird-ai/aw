# Independent Rust process extension — JSONL v2

This is a **standalone executable**, not a Rust dylib or a second aw Agent.

Build from the aw workspace:

    cargo build --locked -p aw-process-extension-rust-example

Inspect what it advertises (discovery does not grant tool use):

    aw extension --extension-process box=/ABS/PATH/aw-process-extension-rust-example --output-json

Render its **untrusted text** explicitly:

    aw extension --extension-process box=/ABS/PATH/aw-process-extension-rust-example \
        render box hello name=Alex

Run it with an already configured model, a precise tool grant and optional policy hooks:

    aw --provider-profile llama --model-id MODEL \
        --extension-process box=/ABS/PATH/aw-process-extension-rust-example \
        --extension-allow box:echo \
        --extension-hook box:prompt \
        --extension-hook box:tool.call \
        --extension-hook box:tool.result --output-print "Example extension action"

The child implements the [ABI 2 process extension protocol](../../.agents/docs/CLI.md). A request or reply is one UTF-8 JSON line, at most 256 KiB including its newline. The first request must be `describe`; subsequent callbacks use strictly increasing IDs. An invalid envelope ends the connection without a reply. A valid request with invalid callback inputs gets `ok:false` and the child stops, whereas a policy veto returns `ok:true` with `allow:false` and leaves the child usable.

The child owns no provider/account selector, SecretStore, SQLite connection or Session history. Only the current host's explicitly granted tools and hooks are active. An external executable remains OS-user-trusted code, **not** an OS sandbox. The source/hook policy is separate from a model-generated request or remote metadata.

The executable uses std/serde_json as a standard Rust process; the core-only/alloc no_std embedded Agent E2/E3 remains separate, and R7 does not claim it is implemented.