{
  lib,
  rustPlatform,
  src,
  version,
  pkg-config,
  cmake,
  ninja,
  perl,
  glib,
  gtk4,
  libadwaita,
  wrapGAppsHook4,
  makeWrapper,
  vulkan-headers,
  vulkan-loader,
  shaderc,
  curl,
  coreutils,
  gnugrep,
  gnused,
  findutils,
}:
rustPlatform.buildRustPackage {
  pname = "isle";
  inherit version src;

  cargoLock = {
    lockFile = "${src}/Cargo.lock";
  };

  doCheck = false;

  nativeBuildInputs = [
    pkg-config
    cmake
    ninja
    perl
    shaderc
    glib # glib-compile-schemas
    makeWrapper
    wrapGAppsHook4
    rustPlatform.bindgenHook # sets LIBCLANG_PATH for whisper-rs bindgen
  ];

  buildInputs = [
    gtk4
    libadwaita
    vulkan-headers
    vulkan-loader
  ];

  # cmake is only used by whisper.cpp's build script inside whisper-rs-sys;
  # don't let it configure the top-level project.
  dontUseCmakeConfigure = true;

  # Wrap only isle-shelf (GTK); isled/isle-whisper stay plain.
  dontWrapGApps = true;

  # Do not run cargo install (we handle installation manually).
  doInstallCargoBinaries = false;

  buildPhase = ''
    runHook preBuild
    export AWS_LC_SYS_USE_SYSTEM=0
    export AWS_LC_SYS_CMAKE_BUILDER=1
    cargo build --release --locked -p isle-daemon -p isle-shelf -p isle-whisper
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall

    mkdir -p $out/bin
    install -Dm755 -t $out/bin \
      target/release/isled \
      target/release/isle-shelf \
      target/release/isle-whisper

    # Helper scripts install.sh puts in ~/.local/bin
    install -Dm755 scripts/setup-voice.sh    $out/bin/isle-setup-voice
    install -Dm755 scripts/isle-charge-limit $out/bin/isle-charge-limit

    # GNOME Shell extension (+ compiled settings schema)
    uuid=isle@zickrian.github.io
    ext=$out/share/gnome-shell/extensions/$uuid
    mkdir -p "$ext"
    cp -r gnome-extension/. "$ext"/
    glib-compile-schemas "$ext/schemas"

    # D-Bus activation + systemd user unit: @BINDIR@ -> $out/bin
    mkdir -p $out/share/dbus-1/services
    for f in io.github.zickrian.isle.Daemon.service \
             io.github.zickrian.isle.ShelfWindow.service; do
      substitute data/$f $out/share/dbus-1/services/$f \
        --subst-var-by BINDIR "$out/bin"
    done

    mkdir -p $out/lib/systemd/user
    substitute data/isled.service $out/lib/systemd/user/isled.service \
      --subst-var-by BINDIR "$out/bin"

    # Inter typeface the island is set in
    install -Dm644 data/fonts/InterVariable.ttf  $out/share/fonts/truetype/isle/InterVariable.ttf
    install -Dm644 data/fonts/Inter-LICENSE.txt  $out/share/fonts/truetype/isle/Inter-LICENSE.txt

    install -Dm644 README.md $out/share/doc/isle/README.md

    runHook postInstall
  '';

  postFixup = ''
    wrapGApp $out/bin/isle-shelf
    wrapProgram $out/bin/isle-setup-voice \
      --prefix PATH : ${lib.makeBinPath [curl coreutils gnugrep gnused findutils]}
  '';

  meta = {
    description = "A notch-style island for the GNOME Shell top bar";
    homepage = "https://github.com/zickrian/isle";
    license = lib.licenses.gpl3Plus;
    platforms = ["x86_64-linux"];
    mainProgram = "isled";
  };
}
