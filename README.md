# Game Saver

A fast and simple desktop application for Linux to manage, back up, and restore game save files. Built with Rust, GTK4, and Libadwaita.

## Features
* **Track Saves**: Register your game save files via a graphical file picker.
* **Instant Backups**: Create timestamped snapshots of your game saves.
* **Easy Restore**: Quickly revert to a previous backup with a single click.
* **Organized**: Safe and reliable storage adhering to your local XDG data directories.

## Prerequisites
Ensure you have the Rust toolchain and the required GTK4/Libadwaita development libraries installed on your system.

## Build & Run
Clone the repository and run via Cargo:
```bash
cargo run --release
```

## Documentation
For more detailed information on architecture, data storage, and the future roadmap, see the [High Level Design Document](docs/DESIGN.md).
