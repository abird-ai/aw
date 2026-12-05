# Development shell and Nix formatter for aw.
{ native }:
let
  inherit (native) pkgs rustToolchain;
  # Rust/full validation links and executes the no_std consumers. Keep their
  # target and matching linker in development, separate from release compilers.
  validationToolchain = rustToolchain.override (previous: {
    targets = pkgs.lib.unique ((previous.targets or [ ]) ++ [ "wasm32v1-none" ]);
  });
  wasmLinker = pkgs.runCommand "aw-validation-wasm-linker" { } ''
    # The generic driver also accepts rustc's explicit -flavor wasm arguments.
    linker=${validationToolchain}/lib/rustlib/${pkgs.stdenv.hostPlatform.rust.rustcTarget}/bin/rust-lld
    test -x "$linker"
    mkdir -p "$out/bin"
    ln -s "$linker" "$out/bin/wasm-ld"
  '';
in
{
  shell = pkgs.mkShell {
    packages = [
      validationToolchain
      wasmLinker
      pkgs.rust-analyzer
      pkgs.python3
      pkgs.nodejs
      pkgs.git
      pkgs.bash
      pkgs.tmux # Visible-screen validation must not rely on runner image tools.
    ];
    AW_GIT = "${pkgs.git}/bin/git";
    RUST_BACKTRACE = "1";
    AW_BASH = "${pkgs.bash}/bin/bash";
    # Resolve per invocation: one shell may visit multiple linked worktrees.
    shellHook = ''
      aw_git_dir=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || :)
      aw_dev_bin="''${aw_git_dir%/.git}/scripts/dev-bin"
      if [ -n "$aw_git_dir" ] && [ -x "$aw_dev_bin/cargo" ]; then
        export AW_DEV_CARGO_BIN=${validationToolchain}/bin/cargo
        export PATH="$aw_dev_bin:$PATH"
      fi
    '';
  };
  formatter = pkgs.nixfmt-rfc-style;
}
