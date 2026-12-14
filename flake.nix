{
  description = "Isle — a notch-style island for the GNOME Shell top bar";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    home-manager = {
      url = "github:nix-community/home-manager/release-26.11";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, home-manager, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      version = "1.8.6";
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

      # NixOS module
      nixosModules.default = ./nix/module.nix;
      nixosModules.isle = self.nixosModules.default;

      # Home Manager module
      homeManagerModules.default = ./nix/home-manager.nix;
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

      # VM for testing — standard NixOS module
      nixosConfigurations.isle-vm = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [
          ./vm-hardware.nix
          ./vm-config.nix
        ];
      };

      # VM for testing — flakes + Home Manager module
      nixosConfigurations.isle-vm-flake = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [
          ./vm-hardware.nix
          ./vm-config-flake.nix
          home-manager.nixosModules.home-manager
          {
            home-manager.useGlobalPkgs = true;
            home-manager.useUserPackages = true;
          }
        ];
      };
    };
}
