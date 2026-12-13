# os_tkmonitor 2.0

A tiny Windows system monitor. The original Python/Tkinter app has been rewritten
from scratch as a **single Rust file** with a native Win32 GUI: ~350 KB, no runtime,
no dependencies, no installation.

![CPU tab](docs/screenshots/cpu.png)

## Tabs

- **CPU** - total load graph, live gauge, per-core bars with current clock
- **Memory** - physical, commit and available memory + usage history
- **Disks** - volumes, space usage, aggregate read/write throughput
- **Network** - download/upload rates, totals, per-interface rates, history
- **GPU** - adapter, dedicated VRAM, utilization (vendor-neutral)
- **System** - OS, host, CPU, RAM, display, uptime, own footprint

| | |
|---|---|
| ![Network](docs/screenshots/network.png) | ![GPU](docs/screenshots/gpu.png) |
| ![System](docs/screenshots/system.png) | ![Memory](docs/screenshots/memory.png) |

## Download

Grab the latest `os_tkmonitor.exe` from
[Releases](https://github.com/viialbq/os_tkmonitor/releases/latest) and run it.
Windows 10/11, x64. Portable - nothing to install.

## Usage

- `1` ... `6` - switch tabs
- `Left` / `Right` - switch tabs
- `Esc` - quit

Samples once per second. No config files, no telemetry, no network access.

## Build

Requires a Rust toolchain (GNU or MSVC):

```powershell
cd rust
.\build.ps1
```

or directly:

```powershell
rustc --edition 2021 -O -C panic=abort -C lto=fat -C codegen-units=1 `
      -C strip=symbols -C debuginfo=0 -C target-feature=+crt-static `
      os_tkmonitor.rs -o os_tkmonitor.exe
```

## How it works

Pure Win32 through FFI - no crates, no Cargo. CPU load from `GetSystemTimes` and
`NtQuerySystemInformation`, memory from `GlobalMemoryStatusEx`, disks from
`GetLogicalDrives` + `GetDiskFreeSpaceExW`, network from `GetIfTable`, and GPU /
disk throughput from PDH performance counters (`GPU Engine`, `PhysicalDisk`).

## Tested on

Windows 11 (build 26200), x64 - Intel Core i5-12450H + NVIDIA GeForce RTX 3050 Ti
Laptop. AMD and Intel GPU utilization uses the same vendor-neutral PDH counters,
but it has **not been verified on AMD/Intel hardware** yet. Bug reports are welcome.

## Known limitations

- **GPU load on hybrid laptops** is summed across all adapters, so it can read
  slightly high when both an iGPU and a dGPU are active. Windows exposes the
  counters per engine, not per "primary" GPU.
- **No temperatures.** Windows has no reliable vendor-neutral temperature source;
  the Python version only had them on Linux via `lm-sensors`.
- **Disk throughput is aggregate** (`\PhysicalDisk(_Total)`), not per volume.
- **Network filter drivers** are folded into their physical adapter by matching
  counters, so in a rare case two identical adapters could be merged.
- AMD/Intel GPUs are untested (see above); everything else was verified on the
  hardware listed under "Tested on".

## Legacy version

The original Python 3 + Tkinter implementation is kept in [`python/`](python/) for
reference. It only supports NVIDIA; the empty AMD/Intel/Nouveau/Radeon stub modules
were removed.

## Credits

Original concept and Python version by
[frank38](https://github.com/frank038/os_tkmonitor).

License: same as the original - free to use and modify, just remember the author.
