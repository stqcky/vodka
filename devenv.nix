{ pkgs, ... }:
{
  packages = [
    pkgs.stdenv.cc
    # rustup reads rust-toolchain.toml; enterShell installs that toolchain
    # with the Windows target linux/build.sh cross-compiles for.
    pkgs.rustup
    pkgs.cargo-xwin
    # Unwrapped clang avoids injecting Linux glibc headers into clang-cl while
    # keeping stdenv.cc (cc) available for host build.rs and proc-macro crates.
    pkgs.llvmPackages_latest.clang-unwrapped
    pkgs.llvmPackages_latest.lld
    pkgs.llvmPackages_latest.llvm
    pkgs.directx-shader-compiler
    pkgs.umu-launcher
    pkgs.cabextract
    pkgs.curl
    pkgs.shellcheck
  ];

  scripts = {
    vodka-build = {
      description = "Cross-compile vodka.exe and replacement DXIL shaders";
      exec = ''exec "$DEVENV_ROOT/linux/build.sh" "$@"'';
    };
    vodka-setup = {
      description = "Check or prepare the Linux runner, prefix and shader compiler";
      exec = ''exec "$DEVENV_ROOT/linux/setup.sh" "$@"'';
    };
    vodka-run = {
      description = "Launch the title via vodka.exe under Proton or Wine";
      exec = ''exec "$DEVENV_ROOT/linux/run.sh" "$@"'';
    };
    vodka-check = {
      description = "Lint and test the Linux scripts and check the build tools";
      exec = ''
        set -e
        bash -n "$DEVENV_ROOT"/linux/*.sh "$DEVENV_ROOT"/linux/tests/*.sh
        shellcheck -s bash "$DEVENV_ROOT"/linux/*.sh "$DEVENV_ROOT"/linux/tests/*.sh
        bash "$DEVENV_ROOT/linux/tests/launcher.sh"
        "$DEVENV_ROOT/linux/build.sh" --check-deps
      '';
    };
  };

  enterShell = ''
    # The toolchain rust-toolchain.toml pins, with its Windows target and
    # components; installed once, then left alone.
    channel=$(sed -n 's/^channel = "\([^"]*\)".*/\1/p' "$DEVENV_ROOT/rust-toolchain.toml")
    target=x86_64-pc-windows-msvc
    # Nixpkgs' rustup patches the toolchains it installs: their linker script
    # (gcc-ld/ld.lld) calls a helper in that rustup's store path. Once that
    # rustup is updated away or garbage-collected, every link fails with
    # "ld-wrapper.sh: No such file or directory", so install it again.
    ld_lld="$(rustup run "$channel" rustc --print sysroot 2>/dev/null)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld/ld.lld"
    if [ "$(head -c 2 "$ld_lld" 2>/dev/null)" = '#!' ]; then
      helper=$(grep -o '/nix/store/[^"[:space:]]*' "$ld_lld" | head -n 1)
      if [ -n "$helper" ] && [ ! -e "$helper" ]; then
        echo "Rust $channel calls a rustup that is no longer installed ($helper); installing it again"
        rustup toolchain uninstall "$channel"
      fi
    fi
    if ! rustup target list --installed --toolchain "$channel" 2>/dev/null | grep -Fxq "$target"; then
      echo "Installing Rust $channel with the $target target"
      rustup toolchain install "$channel" --profile minimal --component rustfmt,clippy --target "$target"
    fi
    unset channel target ld_lld helper
  '';
}
