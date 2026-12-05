{
  description = "Development environment for the Som programming language";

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
      in {
        # som reads C headers with `cc -Xclang -ast-dump=json`, so `cc` must be clang.
        devShells.default = pkgs.mkShell.override { stdenv = pkgs.clangStdenv; } {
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
          ];

          shellHook = ''
            export PATH="$HOME/.cargo/bin:$PATH"

            # libs/cui: `use extern "cui"` reads cui/cui.h and links libcui.a, which `make -C libs/cui` builds.
            cui_root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)/libs/cui"
            export CPATH="$cui_root/c/include:$cui_root/c/host:$CPATH"
            export LIBRARY_PATH="$cui_root/build:$LIBRARY_PATH"

            # libs/image: `use extern "stb_image"`, built by `make -C libs/image`.
            image_root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)/libs/image"
            export CPATH="$image_root/c:$CPATH"
            export LIBRARY_PATH="$image_root/build:$LIBRARY_PATH"

            # Install committer if not already installed
            if ! command -v committer &> /dev/null; then
              echo "Installing committer..."
              cargo install committer
            fi
          '';

          # libs/wgpu includes `webgpu.h` bare, as Homebrew installs it; Nix keeps it in include/webgpu.
          CPATH = "${wgpu-native.dev}/include/webgpu";
          # wgpu loads Vulkan at runtime rather than linking it.
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.vulkan-loader ];

          RUST_BACKTRACE = "1";
          RUST_LOG = "debug";
        };

        formatter = pkgs.nixpkgs-fmt;
      });
}
