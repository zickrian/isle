# Installing Isle on NixOS

This document describes three ways to install Isle on NixOS:

1. **Standard `configuration.nix`** — simplest, system-wide
2. **Flakes + NixOS module** — reproducible, declarative
3. **Home Manager** — per-user, works on any NixOS or non-NixOS Linux with Home Manager

Both modules default to fetching the **latest upstream release** (`github:zickrian/isle`) from GitHub. No manual clone required.

---

## 1. Standard `configuration.nix`

Copy `nix/module.nix` and `nix/package.nix` into your NixOS configuration, then add:

```nix
# /etc/nixos/configuration.nix
{ config, pkgs, ... }: {
  imports = [
    /path/to/isle/nix/module.nix
  ];

  programs.isle = {
    enable = true;
    enableGnomeShellExtension = true;
    settings = {
      top-bar-style = "glass";
      island-in-top-bar = true;
    };
  };
}
```

Rebuild:

```bash
sudo nixos-rebuild switch
```

Log out and back in for GNOME Shell to load the extension.

---

## 2. Flakes + NixOS Module

Add Isle as a flake input:

```nix
# flake.nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    isle = {
      url = "github:zickrian/isle";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, isle, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        isle.nixosModules.default
        ./configuration.nix
      ];
    };
  };
}
```

Then in `configuration.nix`:

```nix
{ config, pkgs, ... }: {
  programs.isle = {
    enable = true;
    enableGnomeShellExtension = true;
    settings = {
      top-bar-style = "glass";
      island-in-top-bar = true;
    };
  };
}
```

Rebuild:

```bash
sudo nixos-rebuild switch --flake .#myhost
```

---

## 3. Home Manager

Add Isle as a Home Manager module:

```nix
# home.nix or flake.nix
{ config, pkgs, ... }: {
  imports = [
    # If using flakes:
    # inputs.isle.homeManagerModules.default
  ];

  programs.isle = {
    enable = true;
    linkIntoLocalBin = true;
    settings = {
      top-bar-style = "glass";
      island-in-top-bar = true;
    };
  };
}
```

Switch:

```bash
home-manager switch
```

---

## Updating to a Newer Release

With the flake (sections 2 and 3), `nix flake update isle` is all it takes: its modules install the flake's own
build. A copied module (section 1) fetches a pinned release instead; to move it on, update `version` and `srcHash`:

```nix
programs.isle = {
  enable = true;
  version = "1.8.6";  # new upstream tag
  srcHash = "sha256-…";  # see below
};
```

Get the new hash:

```bash
nix hash convert --hash-algo sha256 --to sri \
  "$(nix-prefetch-url --unpack https://github.com/zickrian/isle/archive/refs/tags/v1.8.6.tar.gz)"
```

Copy the `sha256-…` it prints into `srcHash`.

---

## Options Reference

### NixOS Module (`programs.isle`)

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `enable` | bool | `false` | Enable Isle |
| `package` | package | upstream release | The Isle package to use |
| `version` | string | `"1.8.6"` | Upstream release tag (e.g., `1.8.6` → `v1.8.6`) |
| `srcHash` | string | pinned hash | SRI hash of the upstream source tarball |
| `enableGnomeShellExtension` | bool | `true` | Enable the GNOME Shell extension |
| `settings` | attrs | `{}` | dconf settings for `org/gnome/shell/extensions/isle` |

### Home Manager Module (`programs.isle`)

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `enable` | bool | `false` | Enable Isle |
| `package` | package | upstream release | The Isle package to use |
| `version` | string | `"1.8.6"` | Upstream release tag |
| `srcHash` | string | pinned hash | SRI hash of the upstream source tarball |
| `linkIntoLocalBin` | bool | `true` | Symlink commands to `~/.local/bin` |
| `settings` | attrs | `{}` | dconf settings for `org/gnome/shell/extensions/isle` |

---

## Notes

- **Upstream by default**: Both modules fetch `github:zickrian/isle` automatically. Override `package` if you want to build from a local checkout.
- **Cava**: Install `cava` separately if you want audio visualizer bars.
- **PipeWire / PulseAudio**: Required for cava and media controls.
- **GNOME Shell**: Isle is a GNOME Shell extension; it only works on GNOME.
