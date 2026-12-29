# som, built from this source, with the standard library beside it, and what it runs: zig, its C compiler, and git, which
# fetches packages. Those come after what's on the PATH, so a zig or git there is used instead.
{
  lib,
  rustPlatform,
  makeWrapper,
  zig,
  gitMinimal,
  # What's added to the version for source that isn't a release's, whose Cargo.toml says 0.1.0 (`.github/set-version.sh`).
  versionSuffix ? "",
}:
let
  root = ../.;
  released = (lib.importTOML (root + "/crates/tools/cli/Cargo.toml")).package.version;
in
rustPlatform.buildRustPackage {
  pname = "som";
  version = released + lib.optionalString (released == "0.1.0") versionSuffix;

  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (root + "/Cargo.toml")
      (root + "/Cargo.lock")
      (root + "/crates")
      (root + "/std")
      (root + "/.github/hello")
      # In the workspace, so cargo reads its manifest. Its programs aren't needed.
      (root + "/tests/Cargo.toml")
      (root + "/tests/src")
    ];
  };

  cargoLock.lockFile = root + "/Cargo.lock";
  cargoBuildFlags = [ "-p" "som-cli" ];

  # The tests are CI's, and compile hundreds of programs. That it works installed is checked below.
  doCheck = false;

  nativeBuildInputs = [ makeWrapper ];

  # som looks for `std` beside itself.
  postInstall = ''
    mkdir -p $out/lib/som
    mv $out/bin/som $out/lib/som/som
    cp -r std $out/lib/som/std
    makeWrapper $out/lib/som/som $out/bin/som \
      --suffix PATH : ${lib.makeBinPath [ zig gitMinimal ]}
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    cp -r .github/hello $TMPDIR/hello
    said=$(HOME=$TMPDIR $out/bin/som run $TMPDIR/hello)
    echo "$said"
    [ "$said" = "Hello, world!" ]
    runHook postInstallCheck
  '';

  meta = {
    description = "Compiled language without a garbage collector, whose memory use is checked by a borrow checker";
    homepage = "https://github.com/Somfic/som";
    license = with lib.licenses; [
      gpl3Plus
      # The standard library.
      asl20
      llvm-exception
    ];
    mainProgram = "som";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
