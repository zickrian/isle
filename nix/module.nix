{ config, lib, pkgs, ... }:

let
  cfg = config.programs.isle;
  uuid = "isle@zickrian.github.io";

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
        bumping `version`: see NIXOS.md, or copy the correct hash from the
        build error. The flake's module uses the flake's own build instead.
      '';
    };

    enableGnomeShellExtension = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Enable the GNOME Shell extension for all users.
        Set to false if you only want the daemon and no extension.
      '';
    };

    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = {};
      description = ''
        dconf settings for org/gnome/shell/extensions/isle.
        Example: { top-bar-style = "glass"; island-in-top-bar = true; }
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    # Isle binaries on system PATH
    environment.systemPackages = [ cfg.package ];

    # D-Bus activation services
    services.dbus.packages = [ cfg.package ];

    # systemd user units
    systemd.packages = [ cfg.package ];

    # Fonts
    fonts.packages = [ cfg.package ];

    # Defaults in the system dconf database: activation runs as root with no user session, so `dconf write` there
    # reached nobody. A user's own value still wins over these.
    programs.dconf = {
      enable = true;
      profiles.user.databases = [
        {
          settings =
            lib.optionalAttrs cfg.enableGnomeShellExtension {
              "org/gnome/shell".enabled-extensions = [ uuid ];
            }
            // lib.optionalAttrs (cfg.settings != { }) {
              "org/gnome/shell/extensions/isle" = cfg.settings;
            };
        }
      ];
    };
  };
}
