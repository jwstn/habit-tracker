# Rune Native App

A minimal native desktop app built with [Rune](https://github.com/anomalyco/rune),
a GPU-rendered Rust UI framework.

The starter shows a dark-mode switch to demonstrate state, theming, springs and input.
Rune is pre-release, so this project pins a specific `dev` rev in `Cargo.toml`.

## Run

```sh
cargo run
```

Rune bundles Inter for native builds, so there are no font files to install.
`rust-toolchain.toml` pins Rust 1.99.1; rustup installs it on first use.

Linux also needs a working Vulkan driver and either X11 or Wayland, plus the
development packages that Rune links at build time:

```sh
# Fedora
sudo dnf install gcc gcc-c++ libxkbcommon-devel wayland-devel

# Debian / Ubuntu
sudo apt-get install build-essential libxkbcommon-dev libwayland-dev

# Arch
sudo pacman -S gcc libxkbcommon wayland
```

## Check it headlessly

Rune apps can render without a window, which makes them easy to inspect from a
terminal or an agent:

```sh
# Render the default scene to a PNG
cargo run -- --snap app.png

# Render a named scene (see AppSpec::scenes in src/main.rs)
cargo run -- --snap app-light.png --scene light

# Dump the element tree
cargo run -- --tree
```

## Test

```sh
cargo test
```

The test drives the switch through Rune's headless runtime and asserts the state
changes.

## Layout

```text
src/main.rs   State, view and the headless test
Cargo.toml    Rune dependency pinned to a dev rev
```

## Updating Rune

Change the `rev` in `Cargo.toml`, then refresh the lockfile:

```sh
cargo update -p rune
```

Check `CHANGELOG.md` in the Rune repo for breaking changes before updating.
