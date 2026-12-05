# Cross-OS & Cross-Architecture Virtualization (`tooling/vm/`)

This directory provides reproducible, Nix/devenv-managed QEMU and Lima virtualization for testing Cinch across the 36-target OS and architecture matrix (modeled on the Go 1.27.4 port matrix, excluding Plan 9).

For the per-target codegen, syscall (`Prim.Sys` / `Prim.Sys.Io`), runtime, and live-execution verification status across all 38 triples (including `wasm32-unknown-unknown` and `wasm64-unknown-unknown`), see the [Platform compatibility matrix](../../reference/19-targets-and-components.md#platform-compatibility-matrix).

## Quickstart

You can either run the flake's runnable `vm-test` / `cinch-vm` packages directly or enter `devenv shell`:

```sh
# Check host/QEMU readiness and verify live command execution across all configured targets
nix run .#vm-test

# Auto-provision and live-test specific cloud-init targets (e.g. FreeBSD arm64 + illumos)
nix run .#vm-test -- --provision freebsd-arm64 illumos-amd64

# Require every target in the selection to be provisioned and passing (fail on skipped targets)
nix run .#vm-test -- --strict freebsd-arm64 darwin-arm64 darwin-amd64

# Or run the CLI directly via Nix or inside devenv shell
nix run .#cinch-vm -- list
devenv shell
cinch-vm doctor
```

All downloaded base images, copy-on-write `qcow2` overlays, ephemeral SSH keys, and UEFI NVRAM files are stored outside the repo in `$CINCH_VM_CACHE` (default: `~/.cache/cinch-vm`), so they are shared across `jj` lanes and never pollute git/jj status.

## Execution Strategy by Platform

| Family | Targets | Fast Path | Full-System VM |
| --- | --- | --- | --- |
| **macOS** | `darwin-arm64`, `darwin-amd64` | Native (`arm64`) / Rosetta 2 (`amd64`) | N/A |
| **Linux (13 arches)** | `amd64`, `arm64`, `386`, `armv6l`, `riscv64`, `ppc64`, `ppc64le`, `s390x`, `mips`, `mipsle`, `mips64`, `mips64le`, `loong64` | `qemu-user` on Linux, or `cinch-vm lima-init` on macOS (`aarch64-linux` VZ VM + `qemu-user-static` + `binfmt_misc`) | `cinch-vm init linux-arm64 --download` (HVF/KVM-accelerated) |
| **FreeBSD** | `arm64`, `amd64`, `386`, `arm` | `freebsd-arm64` is HVF-accelerated on Apple Silicon; official `BASIC-CLOUDINIT` images auto-configure SSH | `cinch-vm init freebsd-arm64 --download && cinch-vm start freebsd-arm64` |
| **OpenBSD** | `arm64`, `amd64`, `386`, `arm`, `ppc64`, `riscv64` | `openbsd-arm64` is HVF-accelerated on Apple Silicon | `cinch-vm init openbsd-arm64 --download && cinch-vm start openbsd-arm64 --install` |
| **NetBSD** | `arm64`, `amd64`, `386`, `arm` | `netbsd-arm64` is HVF-accelerated on Apple Silicon | `cinch-vm init netbsd-arm64 --download && cinch-vm start netbsd-arm64` |
| **DragonFlyBSD** | `amd64` | QEMU TCG on Apple Silicon / KVM on x86_64 Linux | `cinch-vm init dragonfly-amd64 --download && cinch-vm start dragonfly-amd64 --install` |
| **illumos** | `amd64` | OmniOS CE official cloud-init image (`virtio` disk + net) | `cinch-vm init illumos-amd64 --download && cinch-vm start illumos-amd64` |
| **Solaris** | `amd64` | Manual Oracle Solaris 11.4 CBE ISO (Oracle license gate) | `cinch-vm init solaris-amd64 --iso /path/to/sol-11_4-cbe-x86.iso && cinch-vm start solaris-amd64 --install` |
| **Windows** | `arm64`, `amd64`, `386` | `windows-arm64` is HVF-accelerated on Apple Silicon with `swtpm` TPM 2.0 + UEFI + auto `autounattend.iso` + auto `virtio-win.iso`; `windows-amd64` also runs `windows-386` via WoW64 | `cinch-vm init windows-arm64 --iso /path/to/Win11_Eval_ARM64.iso && cinch-vm start windows-arm64 --install --background` |
| **AIX** | `ppc64` | Hardware/cloud only (IBM PowerVS or GCC Compile Farm `cfarm119`) | Proprietary PowerVM/LPAR; not bootable on QEMU `pseries` without IBM hardware |

## Common Workflows

### 1. Fast user-mode testing for all 13 Linux architectures (from macOS)

```sh
# One-time setup: boots an Apple Silicon VZ Linux VM with qemu-user-static
cinch-vm lima-init

# Run cross-compiled Linux binaries directly
cinch-vm exec linux-riscv64 ./build/hello-riscv64
cinch-vm exec linux-s390x ./build/hello-s390x
cinch-vm exec linux-loong64 ./build/hello-loong64
```

### 2. Cloud-init VMs (FreeBSD, illumos OmniOS, Linux)

```sh
cinch-vm init freebsd-arm64 --download
cinch-vm start freebsd-arm64
cinch-vm ssh freebsd-arm64 -- uname -a
cinch-vm exec freebsd-arm64 ./build/hello-freebsd-arm64
cinch-vm stop freebsd-arm64
```

### 3. Unattended Windows (free Microsoft Evaluation ISOs)

Download an official free evaluation ISO from Microsoft:
- **Windows 11 Enterprise Evaluation (Arm64 or x64, 90 days):** https://www.microsoft.com/en-us/evalcenter/download-windows-11-enterprise
- **Windows Server 2025 Evaluation (x64, 180 days, Server Core / Desktop):** https://www.microsoft.com/en-us/evalcenter/download-windows-server-2025

`cinch-vm init` automatically caches Fedora's official `virtio-win.iso` driver ISO and generates an `autounattend.iso` that partitions the disk, loads VirtIO drivers, skips OOBE/Microsoft Account prompts, installs & starts **OpenSSH Server**, opens port 22, and installs Cinch's SSH public key into `C:\ProgramData\ssh\administrators_authorized_keys`:

```sh
# Windows 11 ARM64 (Apple Silicon HVF + swtpm TPM 2.0 + UEFI + auto virtio-win.iso)
cinch-vm init windows-arm64 --iso ~/Downloads/Win11_Enterprise_Eval_ARM64.iso
cinch-vm start windows-arm64 --install --background
cinch-vm wait-ssh windows-arm64 --timeout 1800

# Or Windows Server 2025 / Windows 11 x64 (--image-index 1 = Server Core, 2 = Desktop Experience)
cinch-vm init windows-amd64 --iso ~/Downloads/WinServer2025_Eval_x64.iso --image-index 1
cinch-vm start windows-amd64 --install --background
cinch-vm wait-ssh windows-amd64 --timeout 1800

# Once provisioned, stop the install boot and use normally:
cinch-vm stop windows-arm64
cinch-vm start windows-arm64
cinch-vm ssh windows-arm64 -- cmd /c ver
cinch-vm exec windows-arm64 ./build/hello-windows-arm64.exe
```

Pass `--gui` instead of `--background` during `--install` if you want to watch Windows Setup interactively.

### 4. Other ISO-installed VMs (OpenBSD, Solaris)

```sh
# OpenBSD arm64 (serial console install; set tty com0 if prompted)
cinch-vm init openbsd-arm64 --download
cinch-vm start openbsd-arm64 --install

# Oracle Solaris 11.4 CBE x86-64
cinch-vm init solaris-amd64 --iso ~/Downloads/sol-11_4-cbe-x86.iso
cinch-vm start solaris-amd64 --install
```

### 5. Cross-compiling & smoke-testing the self-hosted `cinch` compiler

Use `tooling/cross-build.sh --target <triple> --vm <vm-name>` to compile all 111 `compiler/` modules + `base.o` on the host in parallel, stream the target `.o` bundle into the guest VM to link the native `cinch` binary, and execute a live `Fib.cinch` smoke test inside the guest:

```sh
tooling/cross-build.sh --target x86_64-unknown-linux-gnu --vm linux-arm64
tooling/cross-build.sh --target aarch64-unknown-freebsd   --vm freebsd-arm64
```
