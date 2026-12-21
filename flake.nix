{
  description = "Isle — a notch-style island for the GNOME Shell top bar";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    home-manager = {
      url = "github:nix-community/home-manager/release-26.11";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
      islePackage = pkgs.callPackage ./nix/package.nix {
        src = self;
        inherit version;
      };
    in
    {
      # Package
      packages.${system} = {
        default = islePackage;
        isle = islePackage;
      };

      # Overlays
      overlays.default = final: prev: {
        isle = final.callPackage ./nix/package.nix {
          src = self;
          inherit version;
        };
      };

      # The modules from the flake install this checkout's Isle, not the release pinned in them for copying.
      nixosModules.default = { lib, pkgs, ... }: {
        imports = [ ./nix/module.nix ];
        programs.isle.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      };
      nixosModules.isle = self.nixosModules.default;

      homeManagerModules.default = { lib, pkgs, ... }: {
        imports = [ ./nix/home-manager.nix ];
        programs.isle.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      };
      homeManagerModules.isle = self.homeManagerModules.default;

      # Development shell
      devShells.${system}.default = pkgs.mkShell {
        name = "isle-dev";
        nativeBuildInputs = with pkgs; [
          pkg-config cmake clang llvmPackages.libclang glslang rustup nodejs
        ];
        buildInputs = with pkgs; [
          gtk4 libadwaita glib gsettings-desktop-schemas
        ];
        LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
      };
    };
}
