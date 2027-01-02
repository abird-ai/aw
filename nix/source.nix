# Shared workspace source for native and cross Cargo builds and checks.
{
  lib,
  sourceRoot,
}:
let
  inherit (lib) fileset;
  at = path: sourceRoot + "/${path}";
  cargoLock = at "Cargo.lock";
  hasCargoLock = builtins.pathExists cargoLock;

  # Prune before fileset traversal, and only within selected paths.
  generatedDirs = [
    ".cache"
    ".direnv"
    ".git"
    ".npm"
    ".venv"
    ".vite"
    "dist"
    "node_modules"
    "target"
  ];

  guardedTree =
    tree:
    fileset.fromSource (
      lib.cleanSourceWith {
        src = at tree;
        filter =
          path: type:
          let
            name = baseNameOf path;
          in
          !((type == "directory" || type == "symlink") && lib.elem name generatedDirs)
          && name != "__pycache__"
          && !lib.hasSuffix ".pyc" name
          && !lib.hasSuffix ".pyo" name;
      }
    );

  # Workspace members, tests and fixtures. Require the SQLite schema by name.
  cargoFiles = fileset.unions (
    map at [
      ".cargo/config.toml"
      "Cargo.toml"
      "crates/aw-store-sqlite/schema.sql"
      "rust-toolchain.toml"
    ]
    ++ lib.optional hasCargoLock cargoLock
    ++ map guardedTree [
      "src"
      "crates"
      "examples"
      "tests"
    ]
  );

  # Select committed web/dist directly; the guard only filters descendants.
  embeddedWebFiles = fileset.unions (
    [ (guardedTree "web/dist") ]
    ++ map at [
      "web/context-flow.js"
      "web/model.js"
      "web/settings.js"
      "web/workspace-model.js"
      "web/workspace-sidebars.js"
      "web/workspace.css"
      "web/workspace.js"
    ]
  );

  # src/web.rs tests also read these with include_str!.
  webTestFiles = fileset.unions (
    map at [
      "web/package.json"
      "web/src/code-surface.jsx"
      "web/src/main.jsx"
      "web/src/styles.css"
    ]
  );

  source = fileset.toSource {
    root = sourceRoot;
    fileset = fileset.unions [
      cargoFiles
      embeddedWebFiles
      webTestFiles
    ];
  };

  requireLock =
    value:
    if hasCargoLock then
      value
    else
      throw ''
        Resolve a real Cargo.lock first:
          nix develop -c bash scripts/bootstrap.sh
        Then run `cargo test --workspace --locked`. Do not invent a lockfile.
      '';
in
{
  inherit
    hasCargoLock
    requireLock
    source
    ;
}
