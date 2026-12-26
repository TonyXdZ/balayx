<p align="center">
  <img src="assets/logo.png" width="160" alt="Balayx logo">
</p>

<h1 align="center">Balayx</h1>

<p align="center">A fast disk space scanner and cleaner for Ubuntu, written in Rust.</p>

**Website:** https://tonyxdz.github.io/balayx/

![Balayx window](docs/screenshot.png)

## Features

- Parallel scanner that reports real disk usage
- Live progress and scan time
- Safe caches, big files and long-unused items listed separately
- Short explanations for common system folders and app data
- Cleaning from the window, always after a confirmation
- Dark and light modes
- A terminal command for quick reports

## Install

You need the build tools and [Rust](https://rustup.rs):

```bash
sudo apt update
sudo apt install build-essential curl git
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Open a new terminal, then:

```bash
git clone https://github.com/TonyXdZ/balayx.git
cd balayx
./install.sh
```

Open **Balayx** from your applications, or run `balayx-gui`.

## Terminal use

```bash
balayx ~                      # scan your home folder
balayx ~ --days 90 --big 100  # change what counts as unused and big
sudo ~/.cargo/bin/balayx /    # scan the whole drive
```

The terminal command only reports. It never deletes anything.

## What cleaning does

| Item | What happens |
|---|---|
| Known caches | Deleted permanently. Close your apps first. |
| Your own files | Moved to the Trash. |
| System files, hidden settings, standard folders | Cannot be selected. |

"Empty Trash" permanently deletes everything in the Trash. Cleaning is turned
off when the app runs as administrator.

"Unused" is based on the file access and change times Linux records, which are
approximate. Check before deleting.

## Uninstall

```bash
./uninstall.sh
```

## Development

```bash
cargo test
cargo run --release --bin balayx-gui
```

Balayx is an early version. Keep backups of anything important.
