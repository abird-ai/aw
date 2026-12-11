# Write a Process Extension in TypeScript or JavaScript

[`hello.mts`](hello.mts) exports an echo tool, a prompt veto and an inert greeting through the shipping ABI 2. Run it with Node 24: native type stripping, no npm dependencies or build step. A plain `.mjs` author imports the same [`sdk.mts`](sdk.mts) and gets the same runtime checks.

From the checkout, with `aw` and `node` on your path:

```sh
node_bin=$(command -v node)
example=$PWD/examples/process-extension-ts/hello.mts
aw extension --extension-process "box=$node_bin" --extension-arg "box=$example" --output-json
aw extension --extension-process "box=$node_bin" --extension-arg "box=$example" render box hello name=Ada
```

`box` is the host's local alias. Discovery grants nothing; rendering returns text, not an instruction. To attach to an Agent, select the same executable and argument and explicitly add `--extension-allow box:echo` or `--extension-hook box:prompt`. Neither grants the other. The executable runs as the OS user: a cleared environment is **not** a filesystem or network sandbox.

## Author a callback

- Pass tool, prompt and hook definitions to `serveExtension`. `defineTool` pairs the tool's JSON Schema with an argument parser and a typed `run` callback. The host validates the entire offer and checks the schema before invocation. The parser narrows the wire object to the author's domain type; it is not a second JSON Schema compiler.
- Return `{content, is_error}` from tools, a string from prompt renderers, or a boolean from hooks. `false` vetoes the action without disconnecting. Use `is_error: true` for an expected tool error. A thrown callback or malformed result ends this connection; the SDK does not expose exception text, dispatch a queued successor, or retry.
- Reserve stdout for the SDK. Requests are serialized, newline-terminated UTF-8 JSON (256 KiB including newline; 128 KiB manifest). The SDK requires increasing positive, safe-integer request IDs and rejects unsafe integers in arguments rather than dispatching on a rounded identity. Use strings for larger domain identifiers.
- This SDK has no child-to-host capabilities, automatic reload, or durable Event handlers. There is no package installer or second Agent runtime.

Check the typed author and the plain-JS child regressions without fetching packages:

```sh
deno check --no-config --no-lock --no-remote --no-npm examples/process-extension-ts/hello.mts
node --test examples/process-extension-ts/sdk.test.mjs
```
