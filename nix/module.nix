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
      default = "1.8.6";
      description = ''
        Version string for the Isle package. This is used to construct the
        upstream GitHub release tag (e.g., v1.8.5).
      '';
    };

    srcHash = lib.mkOption {
      type = lib.types.str;
      default = "sha256-HcnNKuDFO5BzzXFOgRjJC2tktirDT40iVxUTZFisGMI=";
      description = ''
        SRI hash of the upstream source tarball. You must update this when
        bumping `version`. Use `nix-prefetch-url --unpack` or leave it as the
        placeholder and copy the correct hash from the build error.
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

    # GNOME Shell extension — enable via dconf (requires programs.dconf.enable = true)
    programs.dconf.enable = true;

    # Use a one-shot activation script to set dconf values, since
    # environment.etc cannot safely write under /etc/dconf/db.
    system.activationScripts.isle-dconf = lib.mkIf cfg.enableGnomeShellExtension ''
      ${pkgs.dconf}/bin/dconf write /org/gnome/shell/enabled-extensions "['${uuid}']" 2>/dev/null || true
    '';

    # User-provided settings via activation script
    system.activationScripts.isle-settings = lib.mkIf (cfg.settings != {}) (
      let
        dconfValue = v:
          if builtins.isBool v then (if v then "true" else "false")
          else if builtins.isString v then "'${v}'"
          else builtins.toString v;
        settingsLines = lib.mapAttrsToList (k: v: "${pkgs.dconf}/bin/dconf write /org/gnome/shell/extensions/isle/${k} ${dconfValue v} 2>/dev/null || true") cfg.settings;
      in
      lib.concatStringsSep "\n" settingsLines
    );
  };
}
