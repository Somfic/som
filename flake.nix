{
  description = "The som programming language";

  # som already built, by CI (`nix` in ci.yaml). Nix asks before it uses it.
  nixConfig = {
    extra-substituters = [ "https://som.cachix.org" ];
    extra-trusted-public-keys = [ "som.cachix.org-1:ddzZ+rqeUMWrhff5MljC0I50wvAm98zhTr/n5JZIVoo=" ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, rust-overlay, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [ "rust-src" "rust-analyzer" "clippy" ];
        };

        # wgpu-native with ray tracing acceleration structures in its C API, which no release
        # has yet: Somfic/wgpu-native's `ray-tracing` branch, v29.0.1.1 and three commits, the
        # last a vendored wgpu-hal making Metal's acceleration structures resident. Its crates
        # are vendored from its own Cargo.lock, which the vendored wgpu-hal changes.
        wgpu-native-src = pkgs.fetchFromGitHub {
          owner = "Somfic";
          repo = "wgpu-native";
          rev = "1f4b2a223a1ca0b45f444ac491823bae6e53aa0a";
          fetchSubmodules = true;
          hash = "sha256-pjYF/v9jyKS64eTUL7YPTvvGYZBj+u/vcXmr/qU9I7s=";
        };
        wgpu-native = pkgs.wgpu-native.overrideAttrs (_: {
          src = wgpu-native-src;
          cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
            src = wgpu-native-src;
            hash = "sha256-EqCfKYOPPPlxO6SxDswmlY6T1+D3kppL/y1vWIdDpKQ=";
          };
        });
        som = pkgs.callPackage ./nix/package.nix { };

        # What a program using wgpu needs, to build and to run.
        wgpuEnv = {
          # The `wgpu` package includes `webgpu.h` bare, as Homebrew installs it; Nix keeps it in include/webgpu.
          CPATH = "${wgpu-native.dev}/include/webgpu";
          # wgpu loads Vulkan at runtime rather than linking it.
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.vulkan-loader ];
        };
      in {
        # `nix run github:Somfic/som`, or a release: `nix run github:Somfic/som/v1.2.0`.
        packages = {
          inherit som;
          default = som;
          # No other cache has this one: CI puts it in som's.
          inherit wgpu-native;
        };

        # For working on the packages (github.com/som-language), in a clone of any: som, and the C libraries they use.
        # `nix develop github:Somfic/som#packages`
        devShells.packages = pkgs.mkShell (wgpuEnv // {
          packages = [ som ];
          buildInputs = [ pkgs.sdl3 wgpu-native ];
        });

        # som reads C headers with `cc -Xclang -ast-dump=json`, so `cc` must be clang.
        devShells.default = pkgs.mkShell.override { stdenv = pkgs.clangStdenv; } (wgpuEnv // {
          buildInputs = with pkgs; [
            rustToolchain
            pkg-config
            cargo-llvm-cov
            just
            cargo-edit
            cargo-watch
            cargo-deny
            llvm
            ripgrep
            fd
            bat
            raylib
            box2d
            sqlite
            sdl3
            wgpu-native
            # som's C compiler where it is installed, and what reads the C library's headers for the systems it isn't built on
            # (`som generate-libc`, `--target`).
            zig
          ];

          shellHook = ''
            export PATH="$HOME/.cargo/bin:$PATH"

            # Install committer if not already installed
            if ! command -v committer &> /dev/null; then
              echo "Installing committer..."
              cargo install committer
            fi
          '';

          RUST_BACKTRACE = "1";
          RUST_LOG = "debug";
        });

        formatter = pkgs.nixpkgs-fmt;
      });
}
