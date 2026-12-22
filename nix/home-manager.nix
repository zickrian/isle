{ config, lib, pkgs, ... }:

let
  cfg = config.programs.isle;
  uuid = "isle@zickrian.github.io";
  share = "${cfg.package}/share";

  # Default: fetch the latest upstream release from GitHub.
  upstreamIsle = pkgs.callPackage ./package.nix {
    src = pkgs.fetchFromGitHub {
      owner = "zickrian";
      repo = "isle";
      rev = "v${cfg.version}";
      hash = cfg.srcHash;
    };
    version = cfg.version;
  };
in
{
  options.programs.isle = {
    enable = lib.mkEnableOption "Isle, a notch-style island for GNOME";

    package = lib.mkOption {
      type = lib.types.package;
      default = upstreamIsle;
      defaultText = lib.literalExpression ''
        pkgs.callPackage ./package.nix {
          src = pkgs.fetchFromGitHub {
            owner = "zickrian";
            repo = "isle";
            rev = "v''${cfg.version}";
            hash = cfg.srcHash;
          };
          version = cfg.version;
        }
      '';
      description = ''
        The Isle package to install. Defaults to the latest upstream release.
        Override with a local build or a different version if desired.
      '';
    };

    version = lib.mkOption {
      type = lib.types.str;
      default = "1.9.0";
      description = ''
        Version string for the Isle package. This is used to construct the
        upstream GitHub release tag (e.g., v1.8.5).
      '';
    };

    srcHash = lib.mkOption {
      type = lib.types.str;
      default = "sha256-4naLgM4La4X7MGExfEn0/wkmydDH0v9zXXEVQoBLq0g=";
      description = ''
        SRI hash of the upstream source tarball. You must update this when
        bumping `version`. Use `nix-prefetch-url --unpack` or leave it as the
        placeholder and copy the correct hash from the build error.
      '';
    };

    linkIntoLocalBin = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Also symlink Isle's commands into ~/.local/bin, where upstream's
        installer and docs expect them (isle-setup-voice, isled --doctor, ...).
      '';
    };

    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = {};
      description = ''
        dconf settings for org/gnome/shell/extensions/isle.
        These are merged with the defaults.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [cfg.package];

    # Same places upstream's install.sh writes to, but as store symlinks.
    # Note: D-Bus activation files are omitted because home.packages already
    # makes them available via the user profile (/etc/profiles/per-user/...).
    # Symlinking them here too would create duplicate-name warnings in dbus-broker.
    xdg.dataFile = {
      "gnome-shell/extensions/${uuid}".source = "${share}/gnome-shell/extensions/${uuid}";
      "fonts/isle/InterVariable.ttf".source = "${share}/fonts/truetype/isle/InterVariable.ttf";
    };

    home.file = lib.mkIf cfg.linkIntoLocalBin (
      lib.listToAttrs (
        map
        (n: {
          name = ".local/bin/${n}";
          value.source = "${cfg.package}/bin/${n}";
        })
        ["isled" "isle-shelf" "isle-whisper" "isle-setup-voice" "isle-charge-limit"]
      )
    );

    # Enable the systemd user service
    systemd.user.services.isled = {
      Unit = {
        Description = "Isle daemon";
        PartOf = ["graphical-session.target"];
      };
      Service = {
        ExecStart = "${cfg.package}/bin/isled";
        Restart = "on-failure";
      };
      Install = {
        WantedBy = ["graphical-session.target"];
      };
    };

    # Default settings
    dconf.settings."org/gnome/shell/extensions/isle" = lib.mkMerge [
      {
        top-bar-style = lib.mkDefault "glass";
        island-in-top-bar = lib.mkDefault true;
      }
      (lib.mapAttrs (k: v: lib.mkDefault v) cfg.settings)
    ];
  };
}
