#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MATRIX_FILE="${CINCH_VM_MATRIX:-$SCRIPT_DIR/matrix.json}"
VM_CACHE="${CINCH_VM_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/cinch-vm}"
IMAGES_DIR="$VM_CACHE/images"
VMS_DIR="$VM_CACHE/vms"
SSH_DIR="$VM_CACHE/ssh"
SSH_KEY="$SSH_DIR/id_ed25519"
LIMA_INSTANCE="${CINCH_LIMA_INSTANCE:-cinch-linux-cross}"
VIRTIO_WIN_URL="${CINCH_VIRTIO_WIN_URL:-https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/latest-virtio/virtio-win.iso}"
WIN_ADMIN_PASSWORD="${CINCH_WIN_PASSWORD:-CinchTest123!}"

HOST_OS="$(uname -s)"
HOST_ARCH="$(uname -m)"

die() {
  echo "cinch-vm: error: $*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "required command '$1' not found (run inside 'devenv shell')"
}

find_qemu_share() {
  if [[ -n "${CINCH_QEMU_SHARE:-}" && -d "$CINCH_QEMU_SHARE" ]]; then
    echo "$CINCH_QEMU_SHARE"
    return 0
  fi
  local qbin
  qbin="$(command -v qemu-system-x86_64 2>/dev/null || command -v qemu-system-aarch64 2>/dev/null || true)"
  if [[ -n "$qbin" ]]; then
    local candidate
    candidate="$(cd "$(dirname "$qbin")/.." && pwd)/share/qemu"
    if [[ -d "$candidate" ]]; then
      echo "$candidate"
      return 0
    fi
  fi
  echo ""
}

host_arch_norm() {
  case "$HOST_ARCH" in
    arm64|aarch64) echo "arm64" ;;
    x86_64|amd64)  echo "amd64" ;;
    *)             echo "$HOST_ARCH" ;;
  esac
}

detect_accel() {
  local target_arch="$1"
  local force_tcg="${2:-0}"
  if [[ "$force_tcg" == "1" ]]; then
    echo "tcg"
    return 0
  fi
  local harch
  harch="$(host_arch_norm)"
  if [[ "$HOST_OS" == "Darwin" ]]; then
    if [[ "$harch" == "$target_arch" ]] || [[ "$harch" == "amd64" && "$target_arch" == "386" ]]; then
      echo "hvf"
      return 0
    fi
  elif [[ "$HOST_OS" == "Linux" && -r /dev/kvm && -w /dev/kvm ]]; then
    if [[ "$harch" == "$target_arch" ]] || [[ "$harch" == "amd64" && "$target_arch" == "386" ]]; then
      echo "kvm"
      return 0
    fi
  fi
  echo "tcg"
}

target_exists() {
  jq -e --arg t "$1" '.targets[$t] != null' "$MATRIX_FILE" >/dev/null 2>&1
}

tfield() {
  jq -r --arg t "$1" --arg f "$2" '.targets[$t][$f] // ""' "$MATRIX_FILE"
}

ensure_ssh_key() {
  mkdir -p "$SSH_DIR"
  chmod 700 "$SSH_DIR"
  if [[ ! -f "$SSH_KEY" ]]; then
    need_cmd ssh-keygen
    ssh-keygen -t ed25519 -N "" -C "cinch-vm" -f "$SSH_KEY" >/dev/null
  fi
}

vm_is_running() {
  local target="$1"
  local pidfile="$VMS_DIR/$target/qemu.pid"
  if [[ -f "$pidfile" ]]; then
    local pid
    pid="$(cat "$pidfile" 2>/dev/null || true)"
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      return 0
    fi
  fi
  return 1
}

cmd_doctor() {
  echo "Cinch VM Host & Virtualization Diagnostics"
  echo "=========================================="
  echo "Host OS:        $HOST_OS ($HOST_ARCH)"
  echo "Matrix file:    $MATRIX_FILE"
  echo "VM cache dir:   $VM_CACHE"
  local qshare
  qshare="$(find_qemu_share)"
  echo "QEMU share dir: ${qshare:-<not found>}"

  if [[ "$HOST_OS" == "Darwin" ]]; then
    local hv_support
    hv_support="$(sysctl -n kern.hv_support 2>/dev/null || echo 0)"
    echo "Apple HVF:      $( [[ "$hv_support" == "1" ]] && echo "available (arm64 guests accelerated)" || echo "unavailable" )"
  elif [[ "$HOST_OS" == "Linux" ]]; then
    echo "Linux KVM:      $( [[ -r /dev/kvm && -w /dev/kvm ]] && echo "available (/dev/kvm)" || echo "unavailable" )"
  fi

  echo ""
  echo "Tools:"
  for tool in qemu-img jq xorriso swtpm socat ssh scp xz zstd limactl; do
    if command -v "$tool" >/dev/null 2>&1; then
      printf "  %-16s %s\n" "$tool" "$(command -v "$tool")"
    else
      printf "  %-16s MISSING\n" "$tool"
    fi
  done

  echo ""
  echo "QEMU System Emulators:"
  for qbin in \
    qemu-system-x86_64 qemu-system-aarch64 qemu-system-i386 qemu-system-arm \
    qemu-system-riscv64 qemu-system-ppc64 qemu-system-s390x \
    qemu-system-mips qemu-system-mipsel qemu-system-mips64 qemu-system-mips64el \
    qemu-system-loongarch64; do
    if command -v "$qbin" >/dev/null 2>&1; then
      local ver
      ver="$("$qbin" --version | head -n1 | awk '{print $4}')"
      printf "  %-26s OK (%s)\n" "$qbin" "$ver"
    else
      printf "  %-26s MISSING\n" "$qbin"
    fi
  done

  echo ""
  echo "Firmware blobs (in ${qshare:-<none>}):"
  for fw in edk2-aarch64-code.fd edk2-arm-vars.fd edk2-x86_64-code.fd edk2-i386-vars.fd edk2-arm-code.fd opensbi-riscv64-generic-fw_dynamic.bin; do
    if [[ -n "$qshare" && -f "$qshare/$fw" ]]; then
      printf "  %-42s OK\n" "$fw"
    else
      printf "  %-42s MISSING\n" "$fw"
    fi
  done

  if [[ -d "$VM_CACHE" ]]; then
    echo ""
    echo "Cache usage:"
    du -sh "$VM_CACHE" 2>/dev/null | sed 's/^/  /'
  fi
}

cmd_list() {
  need_cmd jq
  local filter_os="" filter_arch="" filter_tier=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --os)   filter_os="$2"; shift 2 ;;
      --arch) filter_arch="$2"; shift 2 ;;
      --tier) filter_tier="$2"; shift 2 ;;
      *) die "unknown option for list: $1" ;;
    esac
  done

  printf "%-18s %-4s %-16s %-24s %-6s %-6s %-10s\n" \
    "TARGET" "TIER" "MODE" "QEMU_BIN" "ACCEL" "SSH" "STATE"
  printf "%-18s %-4s %-16s %-24s %-6s %-6s %-10s\n" \
    "------" "----" "----" "--------" "-----" "---" "-----"

  while IFS=$'\t' read -r name os arch tier mode qbin port; do
    [[ -n "$filter_os" && "$os" != "$filter_os" ]] && continue
    [[ -n "$filter_arch" && "$arch" != "$filter_arch" ]] && continue
    [[ -n "$filter_tier" && "$tier" != "$filter_tier" ]] && continue

    local accel="-"
    if [[ "$mode" == "qemu-system" || "$mode" == "qemu-user-or-vm" ]]; then
      accel="$(detect_accel "$arch" 0)"
    elif [[ "$mode" == "native" || "$mode" == "rosetta" ]]; then
      accel="$mode"
    fi

    local state="uninit"
    if [[ "$mode" == "native" || "$mode" == "rosetta" ]]; then
      state="host"
    elif [[ "$mode" == "hardware-only" ]]; then
      state="hw-only"
    elif vm_is_running "$name"; then
      state="running"
    elif [[ -f "$VMS_DIR/$name/disk.qcow2" ]]; then
      state="ready"
    fi

    local port_disp="-"
    [[ "$port" != "0" && -n "$port" ]] && port_disp="$port"
    local qbin_disp="${qbin:-"-"}"

    printf "%-18s %-4s %-16s %-24s %-6s %-6s %-10s\n" \
      "$name" "$tier" "$mode" "$qbin_disp" "$accel" "$port_disp" "$state"
  done < <(jq -r '.targets | to_entries[] | [.key, .value.os, .value.arch, (.value.tier|tostring), .value.mode, (.value.qemu_bin // "-"), (.value.ssh_port|tostring)] | @tsv' "$MATRIX_FILE")
}

cmd_info() {
  need_cmd jq
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm info <target>"
  target_exists "$target" || die "unknown target '$target' (run 'cinch-vm list')"

  jq --arg t "$target" '.targets[$t]' "$MATRIX_FILE"
  local arch mode
  arch="$(tfield "$target" arch)"
  mode="$(tfield "$target" mode)"
  echo ""
  echo "Detected host accel: $(detect_accel "$arch" 0)"
  echo "VM directory:        $VMS_DIR/$target"
  if [[ "$mode" == "qemu-system" || "$mode" == "qemu-user-or-vm" ]]; then
    echo ""
    echo "Dry-run QEMU command:"
    cmd_start "$target" --dry-run || true
  fi
}

create_cidata_iso() {
  local target="$1"
  local vm_dir="$VMS_DIR/$target"
  local ssh_user pubkey
  ssh_user="$(tfield "$target" ssh_user)"
  ensure_ssh_key
  pubkey="$(cat "$SSH_KEY.pub")"

  need_cmd xorriso
  local tmpdir="$vm_dir/cidata"
  mkdir -p "$tmpdir"

  cat > "$tmpdir/meta-data" <<EOF
instance-id: cinch-$target
local-hostname: cinch-$target
EOF

  cat > "$tmpdir/user-data" <<EOF
#cloud-config
ssh_authorized_keys:
  - $pubkey
users:
  - name: $ssh_user
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/sh
    ssh_authorized_keys:
      - $pubkey
ssh_pwauth: false
package_update: false
EOF

  rm -f "$vm_dir/cidata.iso"
  xorriso -as genisoimage \
    -output "$vm_dir/cidata.iso" \
    -volid cidata -joliet -rock \
    "$tmpdir/user-data" "$tmpdir/meta-data" >/dev/null 2>&1
}

ensure_virtio_win_iso() {
  local dst="$IMAGES_DIR/virtio-win.iso"
  if [[ -f "$dst" ]]; then
    echo "Using cached VirtIO drivers ISO: $dst" >&2
    echo "$dst"
    return 0
  fi
  need_cmd curl
  mkdir -p "$IMAGES_DIR"
  echo "Downloading official Fedora virtio-win.iso -> $dst ..." >&2
  if ! curl -fL --progress-bar -o "$dst.part" "$VIRTIO_WIN_URL"; then
    rm -f "$dst.part"
    die "failed to download virtio-win.iso from $VIRTIO_WIN_URL (pass --virtio-iso <path> or --no-virtio-download)"
  fi
  mv "$dst.part" "$dst"
  echo "$dst"
}

create_windows_unattend_iso() {
  local target="$1"
  local image_index="${2:-1}"
  local vm_dir="$VMS_DIR/$target"
  local arch fw
  arch="$(tfield "$target" arch)"
  fw="$(tfield "$target" firmware)"
  ensure_ssh_key
  need_cmd xorriso

  local win_arch vio_arch hostname
  case "$arch" in
    arm64) win_arch="arm64"; vio_arch="ARM64"; hostname="cinch-win-arm64" ;;
    amd64) win_arch="amd64"; vio_arch="amd64"; hostname="cinch-win-amd64" ;;
    386)   win_arch="x86";   vio_arch="x86";   hostname="cinch-win-386" ;;
    *)     die "unsupported Windows architecture: $arch" ;;
  esac

  local tmpdir="$vm_dir/unattend"
  rm -rf "$tmpdir"
  mkdir -p "$tmpdir"
  cp "$SSH_KEY.pub" "$tmpdir/authorized_keys"

  # Build VirtIO WinPE driver search paths across common CD-ROM drive letters
  local driver_paths=""
  local idx=1
  for drv in D E F G; do
    for subdir in "viostor\\w11\\${vio_arch}" "vioscsi\\w11\\${vio_arch}" "NetKVM\\w11\\${vio_arch}" "viostor\\2k25\\${vio_arch}" "NetKVM\\2k25\\${vio_arch}" "viostor\\w10\\${vio_arch}" "NetKVM\\w10\\${vio_arch}"; do
      driver_paths="${driver_paths}        <PathAndCredentials wcm:action=\"add\" wcm:keyValue=\"${idx}\"><Path>${drv}:\\${subdir}</Path></PathAndCredentials>
"
      idx=$((idx + 1))
    done
  done

  local disk_config="" install_partition_id=""
  if [[ "$fw" == uefi-* ]]; then
    install_partition_id="3"
    disk_config=$(cat <<'DISK_UEFI'
        <Disk wcm:action="add">
          <DiskID>0</DiskID>
          <WillWipeDisk>true</WillWipeDisk>
          <CreatePartitions>
            <CreatePartition wcm:action="add">
              <Order>1</Order>
              <Type>EFI</Type>
              <Size>260</Size>
            </CreatePartition>
            <CreatePartition wcm:action="add">
              <Order>2</Order>
              <Type>MSR</Type>
              <Size>16</Size>
            </CreatePartition>
            <CreatePartition wcm:action="add">
              <Order>3</Order>
              <Type>Primary</Type>
              <Extend>true</Extend>
            </CreatePartition>
          </CreatePartitions>
          <ModifyPartitions>
            <ModifyPartition wcm:action="add">
              <Order>1</Order>
              <PartitionID>1</PartitionID>
              <Label>System</Label>
              <Format>FAT32</Format>
            </ModifyPartition>
            <ModifyPartition wcm:action="add">
              <Order>2</Order>
              <PartitionID>3</PartitionID>
              <Label>Windows</Label>
              <Letter>C</Letter>
              <Format>NTFS</Format>
            </ModifyPartition>
          </ModifyPartitions>
        </Disk>
DISK_UEFI
)
  else
    install_partition_id="2"
    disk_config=$(cat <<'DISK_BIOS'
        <Disk wcm:action="add">
          <DiskID>0</DiskID>
          <WillWipeDisk>true</WillWipeDisk>
          <CreatePartitions>
            <CreatePartition wcm:action="add">
              <Order>1</Order>
              <Type>Primary</Type>
              <Size>500</Size>
            </CreatePartition>
            <CreatePartition wcm:action="add">
              <Order>2</Order>
              <Type>Primary</Type>
              <Extend>true</Extend>
            </CreatePartition>
          </CreatePartitions>
          <ModifyPartitions>
            <ModifyPartition wcm:action="add">
              <Order>1</Order>
              <PartitionID>1</PartitionID>
              <Label>System Reserved</Label>
              <Format>NTFS</Format>
              <Active>true</Active>
            </ModifyPartition>
            <ModifyPartition wcm:action="add">
              <Order>2</Order>
              <PartitionID>2</PartitionID>
              <Label>Windows</Label>
              <Letter>C</Letter>
              <Format>NTFS</Format>
            </ModifyPartition>
          </ModifyPartitions>
        </Disk>
DISK_BIOS
)
  fi

  cat > "$tmpdir/autounattend.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend"
          xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
  <settings pass="windowsPE">
    <component name="Microsoft-Windows-International-Core-WinPE"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <SetupUILanguage>
        <UILanguage>en-US</UILanguage>
      </SetupUILanguage>
      <InputLocale>0409:00000409</InputLocale>
      <SystemLocale>en-US</SystemLocale>
      <UILanguage>en-US</UILanguage>
      <UserLocale>en-US</UserLocale>
    </component>
    <component name="Microsoft-Windows-PnpCustomizationsWinPE"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <DriverPaths>
${driver_paths}      </DriverPaths>
    </component>
    <component name="Microsoft-Windows-Setup"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <RunSynchronous>
        <RunSynchronousCommand wcm:action="add">
          <Order>1</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassTPMCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add">
          <Order>2</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassSecureBootCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add">
          <Order>3</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassRAMCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add">
          <Order>4</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassCPUCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add">
          <Order>5</Order>
          <Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassStorageCheck /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
      </RunSynchronous>
      <DiskConfiguration>
${disk_config}
      </DiskConfiguration>
      <ImageInstall>
        <OSImage>
          <InstallFrom>
            <MetaData wcm:action="add">
              <Key>/IMAGE/INDEX</Key>
              <Value>${image_index}</Value>
            </MetaData>
          </InstallFrom>
          <InstallTo>
            <DiskID>0</DiskID>
            <PartitionID>${install_partition_id}</PartitionID>
          </InstallTo>
          <WillShowUI>OnError</WillShowUI>
        </OSImage>
      </ImageInstall>
      <UserData>
        <AcceptEula>true</AcceptEula>
        <FullName>Cinch CI</FullName>
        <Organization>Cinch</Organization>
      </UserData>
    </component>
  </settings>

  <settings pass="specialize">
    <component name="Microsoft-Windows-Shell-Setup"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <ComputerName>${hostname}</ComputerName>
      <TimeZone>UTC</TimeZone>
    </component>
    <component name="Microsoft-Windows-Deployment"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <RunSynchronous>
        <RunSynchronousCommand wcm:action="add">
          <Order>1</Order>
          <Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f</Path>
        </RunSynchronousCommand>
      </RunSynchronous>
    </component>
  </settings>

  <settings pass="oobeSystem">
    <component name="Microsoft-Windows-International-Core"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <InputLocale>0409:00000409</InputLocale>
      <SystemLocale>en-US</SystemLocale>
      <UILanguage>en-US</UILanguage>
      <UserLocale>en-US</UserLocale>
    </component>
    <component name="Microsoft-Windows-Shell-Setup"
               processorArchitecture="${win_arch}"
               publicKeyToken="31bf3856ad364e35"
               language="neutral"
               versionScope="nonSxS">
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <HideLocalAccountScreen>true</HideLocalAccountScreen>
        <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>
        <HideOnlineAccountScreens>true</HideOnlineAccountScreens>
        <HideWirelessSetupInOOBE>true</HideWirelessSetupInOOBE>
        <ProtectYourPC>3</ProtectYourPC>
        <SkipMachineOOBE>true</SkipMachineOOBE>
        <SkipUserOOBE>true</SkipUserOOBE>
      </OOBE>
      <UserAccounts>
        <AdministratorPassword>
          <Value>${WIN_ADMIN_PASSWORD}</Value>
          <PlainText>true</PlainText>
        </AdministratorPassword>
      </UserAccounts>
      <AutoLogon>
        <Enabled>true</Enabled>
        <LogonCount>1</LogonCount>
        <Username>Administrator</Username>
        <Password>
          <Value>${WIN_ADMIN_PASSWORD}</Value>
          <PlainText>true</PlainText>
        </Password>
      </AutoLogon>
      <FirstLogonCommands>
        <SynchronousCommand wcm:action="add">
          <Order>1</Order>
          <Description>Provision VirtIO drivers and OpenSSH Server for cinch-vm</Description>
          <CommandLine>powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "Get-Volume | Where-Object { \$_.FileSystemLabel -eq 'AUTOUNATTEND' } | ForEach-Object { &amp; (\$_.DriveLetter + ':\setup-ssh.ps1') }"</CommandLine>
          <RequiresUserInput>false</RequiresUserInput>
        </SynchronousCommand>
      </FirstLogonCommands>
    </component>
  </settings>
</unattend>
EOF

  cat > "$tmpdir/setup-ssh.ps1" <<'PS1'
$ErrorActionPreference = 'Continue'
Start-Transcript -Path 'C:\cinch-provision.log' -Force

Write-Output "[cinch-vm] Starting Windows unattended provisioning..."

# 1. Install any VirtIO drivers (NetKVM, Balloon, etc.) if virtio-win CD is attached
foreach ($vol in (Get-Volume | Where-Object { $_.DriveType -eq 'CD-ROM' -and $_.DriveLetter })) {
  $root = "$($vol.DriveLetter):\"
  if (Test-Path (Join-Path $root 'virtio-win-guest-tools.exe')) {
    Write-Output "[cinch-vm] Found VirtIO ISO on $root; installing NetKVM/viostor drivers..."
    Get-ChildItem -Path $root -Filter '*.inf' -Recurse -ErrorAction SilentlyContinue |
      Where-Object { $_.FullName -match '(NetKVM|viostor|vioscsi|Balloon)' -and $_.FullName -match '(w11|2k25|w10)' } |
      ForEach-Object { pnputil.exe /add-driver $_.FullName /install | Out-Null }
  }
}

# 2. Install & enable OpenSSH Server
$sshCap = Get-WindowsCapability -Online -Name 'OpenSSH.Server*' | Select-Object -First 1
if ($sshCap -and $sshCap.State -ne 'Installed') {
  Write-Output "[cinch-vm] Installing $($sshCap.Name)..."
  Add-WindowsCapability -Online -Name $sshCap.Name
}

if (Get-Service -Name sshd -ErrorAction SilentlyContinue) {
  Set-Service -Name sshd -StartupType Automatic
  Start-Service -Name sshd
} else {
  Write-Output "[cinch-vm] WARNING: sshd service not found after Add-WindowsCapability"
}

# 3. Open Firewall TCP/22
if (-not (Get-NetFirewallRule -Name 'Cinch-OpenSSH-Server-In-TCP' -ErrorAction SilentlyContinue)) {
  New-NetFirewallRule -Name 'Cinch-OpenSSH-Server-In-TCP' `
    -DisplayName 'OpenSSH Server (Cinch VM)' `
    -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 | Out-Null
}

# 4. Install Cinch SSH public key for Administrator with strict Windows ACLs
$unattendVol = Get-Volume | Where-Object { $_.FileSystemLabel -eq 'AUTOUNATTEND' -and $_.DriveLetter } | Select-Object -First 1
if ($unattendVol) {
  $srcKey = "$($unattendVol.DriveLetter):\authorized_keys"
  if (Test-Path $srcKey) {
    $sshDir = 'C:\ProgramData\ssh'
    New-Item -ItemType Directory -Force -Path $sshDir | Out-Null
    $dstKey = Join-Path $sshDir 'administrators_authorized_keys'
    Copy-Item -Force $srcKey $dstKey
    icacls.exe $dstKey /inheritance:r /grant "Administrators:F" /grant "SYSTEM:F" | Out-Null
    Write-Output "[cinch-vm] Installed authorized_keys -> $dstKey"
  }
}

# 5. Disable sleep/hibernation so headless VM stays reachable
powercfg.exe /change standby-timeout-ac 0 | Out-Null
powercfg.exe /change hibernate-timeout-ac 0 | Out-Null

# Restart sshd to pick up authorized_keys cleanly
if (Get-Service -Name sshd -ErrorAction SilentlyContinue) {
  Restart-Service -Name sshd
}

Write-Output "[cinch-vm] Provisioning complete."
Stop-Transcript
PS1

  rm -f "$vm_dir/autounattend.iso"
  xorriso -as genisoimage \
    -output "$vm_dir/autounattend.iso" \
    -volid AUTOUNATTEND -joliet -rock \
    "$tmpdir/autounattend.xml" "$tmpdir/setup-ssh.ps1" "$tmpdir/authorized_keys" >/dev/null 2>&1
}

init_uefi_vars() {
  local target="$1"
  local fw="$2"
  local vm_dir="$VMS_DIR/$target"
  local qshare
  qshare="$(find_qemu_share)"
  local vars_dst="$vm_dir/efi-vars.fd"
  [[ -f "$vars_dst" ]] && return 0

  case "$fw" in
    uefi-aarch64|uefi-arm)
      if [[ -n "$qshare" && -f "$qshare/edk2-arm-vars.fd" ]]; then
        cp "$qshare/edk2-arm-vars.fd" "$vars_dst"
      else
        dd if=/dev/zero of="$vars_dst" bs=1m count=64 2>/dev/null || dd if=/dev/zero of="$vars_dst" bs=1048576 count=64 2>/dev/null
      fi
      chmod u+w "$vars_dst"
      ;;
    uefi-x86_64)
      if [[ -n "$qshare" && -f "$qshare/edk2-i386-vars.fd" ]]; then
        cp "$qshare/edk2-i386-vars.fd" "$vars_dst"
      else
        dd if=/dev/zero of="$vars_dst" bs=1m count=2 2>/dev/null || dd if=/dev/zero of="$vars_dst" bs=1048576 count=2 2>/dev/null
      fi
      chmod u+w "$vars_dst"
      ;;
  esac
}

cmd_init() {
  need_cmd jq
  need_cmd qemu-img
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm init <target> [--download | --image <path> | --iso <path>] [--virtio-iso <path>] [--no-virtio-download] [--image-index N] [--disk-size 20G]"
  shift
  target_exists "$target" || die "unknown target '$target'"

  local mode
  mode="$(tfield "$target" mode)"
  if [[ "$mode" == "native" || "$mode" == "rosetta" || "$mode" == "hardware-only" ]]; then
    die "target '$target' has mode '$mode' and does not use a QEMU VM"
  fi

  local do_download=0 image_path="" iso_path="" virtio_iso="" disk_size="" image_index="1" no_virtio_download=0
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --download)           do_download=1; shift ;;
      --image)              image_path="$2"; shift 2 ;;
      --iso)                iso_path="$2"; shift 2 ;;
      --virtio-iso)         virtio_iso="$2"; shift 2 ;;
      --no-virtio-download) no_virtio_download=1; shift ;;
      --image-index)        image_index="$2"; shift 2 ;;
      --disk-size)          disk_size="$2"; shift 2 ;;
      *) die "unknown option for init: $1" ;;
    esac
  done

  local os fw cloud_init url fmt
  os="$(tfield "$target" os)"
  fw="$(tfield "$target" firmware)"
  cloud_init="$(tfield "$target" cloud_init)"
  url="$(tfield "$target" image_url)"
  fmt="$(tfield "$target" image_format)"

  if [[ -z "$disk_size" ]]; then
    if [[ "$os" == "windows" ]]; then
      disk_size="40G"
    else
      disk_size="20G"
    fi
  fi

  local vm_dir="$VMS_DIR/$target"
  mkdir -p "$IMAGES_DIR" "$vm_dir"
  ensure_ssh_key

  if [[ "$do_download" == "1" ]]; then
    [[ -n "$url" ]] || die "target '$target' has no direct download URL (notes: $(tfield "$target" notes))"
    need_cmd curl
    local fname
    fname="$(basename "$url")"
    local dl_path="$IMAGES_DIR/$fname"
    if [[ ! -f "$dl_path" ]]; then
      echo "Downloading $url -> $dl_path ..."
      if ! curl -fL --progress-bar -o "$dl_path.part" "$url"; then
        rm -f "$dl_path.part"
        return 1
      fi
      mv "$dl_path.part" "$dl_path"
    else
      echo "Using cached download: $dl_path"
    fi

    case "$fmt" in
      qcow2)
        image_path="$dl_path"
        ;;
      qcow2.xz)
        local out="${dl_path%.xz}"
        if [[ ! -f "$out" ]]; then
          need_cmd xz
          echo "Decompressing $dl_path ..."
          xz -dk "$dl_path"
        fi
        image_path="$out"
        ;;
      raw.xz)
        local out="${dl_path%.xz}"
        if [[ ! -f "$out" ]]; then
          need_cmd xz
          echo "Decompressing $dl_path ..."
          xz -dk "$dl_path"
        fi
        image_path="$out"
        ;;
      raw.zst)
        local out="${dl_path%.zst}"
        if [[ ! -f "$out" ]]; then
          need_cmd zstd
          echo "Decompressing $dl_path ..."
          zstd -dk "$dl_path" -o "$out"
        fi
        image_path="$out"
        ;;
      raw.gz)
        local out="${dl_path%.gz}"
        if [[ ! -f "$out" ]]; then
          echo "Decompressing $dl_path ..."
          gzip -dk "$dl_path"
        fi
        image_path="$out"
        ;;
      iso)
        iso_path="$dl_path"
        ;;
      iso.gz)
        local out="${dl_path%.gz}"
        if [[ ! -f "$out" ]]; then
          echo "Decompressing $dl_path ..."
          gzip -dk "$dl_path"
        fi
        iso_path="$out"
        ;;
      iso.bz2)
        local out="${dl_path%.bz2}"
        if [[ ! -f "$out" ]]; then
          echo "Decompressing $dl_path ..."
          bzip2 -dk "$dl_path"
        fi
        iso_path="$out"
        ;;
      install-img)
        iso_path="$dl_path"
        ;;
      *)
        die "unsupported image_format '$fmt' for $target"
        ;;
    esac
  fi

  if [[ -n "$image_path" ]]; then
    [[ -f "$image_path" ]] || die "image not found: $image_path"
    local abs_img
    abs_img="$(cd "$(dirname "$image_path")" && pwd)/$(basename "$image_path")"
    local backing_fmt="qcow2"
    case "$abs_img" in
      *.raw|*.img) backing_fmt="raw" ;;
    esac
    echo "Creating copy-on-write overlay $vm_dir/disk.qcow2 (backing: $abs_img, $backing_fmt) ..."
    qemu-img create -f qcow2 -F "$backing_fmt" -b "$abs_img" "$vm_dir/disk.qcow2" "$disk_size" >/dev/null
    echo "$abs_img" > "$vm_dir/backing.path"
  else
    if [[ ! -f "$vm_dir/disk.qcow2" ]]; then
      echo "Creating blank $disk_size disk at $vm_dir/disk.qcow2 ..."
      qemu-img create -f qcow2 "$vm_dir/disk.qcow2" "$disk_size" >/dev/null
    fi
  fi

  if [[ -n "$iso_path" ]]; then
    [[ -f "$iso_path" ]] || die "ISO/install image not found: $iso_path"
    local abs_iso
    abs_iso="$(cd "$(dirname "$iso_path")" && pwd)/$(basename "$iso_path")"
    ln -sf "$abs_iso" "$vm_dir/install.media"
    echo "Linked install media: $vm_dir/install.media -> $abs_iso"
  fi

  if [[ "$os" == "windows" && -n "$iso_path" && -z "$virtio_iso" && "$no_virtio_download" == "0" ]]; then
    local disk_bus nic
    disk_bus="$(tfield "$target" disk_bus)"
    nic="$(tfield "$target" nic)"
    if [[ "$disk_bus" == "virtio" || "$nic" == "virtio-net-pci" || -f "$IMAGES_DIR/virtio-win.iso" ]]; then
      virtio_iso="$(ensure_virtio_win_iso)"
    fi
  fi

  if [[ -n "$virtio_iso" ]]; then
    [[ -f "$virtio_iso" ]] || die "VirtIO ISO not found: $virtio_iso"
    local abs_vio
    abs_vio="$(cd "$(dirname "$virtio_iso")" && pwd)/$(basename "$virtio_iso")"
    ln -sf "$abs_vio" "$vm_dir/virtio-win.iso"
    echo "Linked VirtIO drivers ISO: $vm_dir/virtio-win.iso -> $abs_vio"
  fi

  if [[ "$fw" == uefi-* ]]; then
    init_uefi_vars "$target" "$fw"
  fi

  if [[ "$cloud_init" == "true" ]]; then
    echo "Generating cloud-init seed ISO ($vm_dir/cidata.iso) ..."
    create_cidata_iso "$target"
  fi

  if [[ "$os" == "windows" && -n "$iso_path" ]]; then
    echo "Generating Windows unattended setup ISO ($vm_dir/autounattend.iso, image index=$image_index) ..."
    create_windows_unattend_iso "$target" "$image_index"
  fi

  echo "Initialized VM '$target' in $vm_dir"
  if [[ "$os" == "windows" && -n "$iso_path" ]]; then
    echo "Next (headless unattended install): cinch-vm start $target --install --background && cinch-vm wait-ssh $target --timeout 1800"
    echo "Or watch with GUI:                  cinch-vm start $target --install --gui"
  elif [[ -n "$iso_path" ]]; then
    echo "Next: cinch-vm start $target --install"
  else
    echo "Next: cinch-vm start $target"
  fi
}

cmd_start() {
  need_cmd jq
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm start <target> [--install] [--gui] [--foreground|--background] [--tcg] [--memory MB] [--cpus N] [--dry-run]"
  shift
  target_exists "$target" || die "unknown target '$target'"

  local install_mode=0 gui_mode=0 fg_mode=0 bg_explicit=0 force_tcg=0 dry_run=0
  local mem_override="" cpu_override=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --install)             install_mode=1; shift ;;
      --gui)                 gui_mode=1; shift ;;
      --foreground)          fg_mode=1; shift ;;
      --background|--daemon) bg_explicit=1; fg_mode=0; shift ;;
      --tcg)                 force_tcg=1; shift ;;
      --memory)              mem_override="$2"; shift 2 ;;
      --cpus)                cpu_override="$2"; shift 2 ;;
      --dry-run)             dry_run=1; shift ;;
      *) die "unknown option for start: $1" ;;
    esac
  done
  if [[ "$install_mode" == "1" && "$bg_explicit" == "0" ]]; then
    fg_mode=1
  fi

  local os mode qbin arch machine cpu_cfg fw nic disk_bus mem cpus ssh_port tpm
  os="$(tfield "$target" os)"
  mode="$(tfield "$target" mode)"
  qbin="$(tfield "$target" qemu_bin)"
  arch="$(tfield "$target" arch)"
  machine="$(tfield "$target" machine)"
  cpu_cfg="$(tfield "$target" cpu)"
  fw="$(tfield "$target" firmware)"
  nic="$(tfield "$target" nic)"
  disk_bus="$(tfield "$target" disk_bus)"
  mem="${mem_override:-$(tfield "$target" memory_mb)}"
  cpus="${cpu_override:-$(tfield "$target" cpus)}"
  ssh_port="$(tfield "$target" ssh_port)"
  tpm="$(tfield "$target" tpm)"

  [[ -n "$qbin" ]] || die "target '$target' does not use QEMU"
  if [[ "$dry_run" == "0" ]]; then
    need_cmd "$qbin"
  fi

  local vm_dir="$VMS_DIR/$target"
  if [[ "$dry_run" == "0" ]]; then
    [[ -f "$vm_dir/disk.qcow2" ]] || die "VM '$target' is not initialized (run: cinch-vm init $target ...)"
    if vm_is_running "$target"; then
      die "VM '$target' is already running (pid $(cat "$vm_dir/qemu.pid"))"
    fi
  fi

  local accel
  accel="$(detect_accel "$arch" "$force_tcg")"

  local cpu_arg="$cpu_cfg"
  if [[ "$cpu_cfg" == "host-or-max" ]]; then
    if [[ "$accel" == "hvf" || "$accel" == "kvm" ]]; then
      cpu_arg="host"
    else
      cpu_arg="max"
    fi
  elif [[ "$accel" == "hvf" || "$accel" == "kvm" ]]; then
    cpu_arg="host"
  fi

  local -a args=()
  args+=("$qbin")
  args+=(-name "cinch-$target")
  args+=(-machine "$machine")
  args+=(-accel "$accel")
  args+=(-cpu "$cpu_arg")
  args+=(-smp "$cpus")
  args+=(-m "${mem}M")

  local qshare
  qshare="$(find_qemu_share)"
  case "$fw" in
    uefi-aarch64)
      local code="${qshare}/edk2-aarch64-code.fd"
      args+=(-drive "if=pflash,format=raw,readonly=on,file=$code")
      args+=(-drive "if=pflash,format=raw,file=$vm_dir/efi-vars.fd")
      ;;
    uefi-x86_64)
      local code="${qshare}/edk2-x86_64-code.fd"
      args+=(-drive "if=pflash,format=raw,readonly=on,file=$code")
      args+=(-drive "if=pflash,format=raw,file=$vm_dir/efi-vars.fd")
      ;;
    uefi-arm)
      local code="${qshare}/edk2-arm-code.fd"
      args+=(-drive "if=pflash,format=raw,readonly=on,file=$code")
      args+=(-drive "if=pflash,format=raw,file=$vm_dir/efi-vars.fd")
      ;;
    opensbi-riscv64)
      if [[ -n "$qshare" && -f "$qshare/opensbi-riscv64-generic-fw_dynamic.bin" ]]; then
        args+=(-bios "$qshare/opensbi-riscv64-generic-fw_dynamic.bin")
      fi
      ;;
  esac

  case "$disk_bus" in
    virtio)
      args+=(-drive "file=$vm_dir/disk.qcow2,format=qcow2,if=virtio,cache=writeback")
      ;;
    ahci)
      args+=(-device ahci,id=ahci0)
      args+=(-drive "id=disk0,file=$vm_dir/disk.qcow2,format=qcow2,if=none")
      args+=(-device ide-hd,drive=disk0,bus=ahci0.0)
      ;;
    ide)
      args+=(-drive "file=$vm_dir/disk.qcow2,format=qcow2,if=ide")
      ;;
    sd)
      args+=(-drive "file=$vm_dir/disk.qcow2,format=qcow2,if=sd")
      ;;
  esac

  if [[ -f "$vm_dir/cidata.iso" ]]; then
    args+=(-drive "file=$vm_dir/cidata.iso,format=raw,media=cdrom,readonly=on")
  fi

  local xhci_added=0
  if [[ "$install_mode" == "1" ]]; then
    [[ -e "$vm_dir/install.media" ]] || die "no install media linked for '$target' (run 'cinch-vm init $target --iso <path>')"
    local fmt
    fmt="$(tfield "$target" image_format)"
    if [[ "$fmt" == "install-img" ]]; then
      args+=(-drive "file=$vm_dir/install.media,format=raw,if=virtio,readonly=on")
    elif [[ "$machine" == "virt" ]]; then
      # ARM64/RISC-V virt has no IDE bus; attach ISOs via xHCI USB storage so
      # UEFI boots directly and WinPE sees all ISOs without extra drivers.
      args+=(-device qemu-xhci,id=xhci)
      xhci_added=1
      args+=(-drive "id=cd0,if=none,format=raw,media=cdrom,readonly=on,file=$vm_dir/install.media")
      args+=(-device "usb-storage,drive=cd0,bus=xhci.0,bootindex=1")
      if [[ -e "$vm_dir/virtio-win.iso" ]]; then
        args+=(-drive "id=cd1,if=none,format=raw,media=cdrom,readonly=on,file=$vm_dir/virtio-win.iso")
        args+=(-device "usb-storage,drive=cd1,bus=xhci.0")
      fi
      if [[ -f "$vm_dir/autounattend.iso" ]]; then
        args+=(-drive "id=cd2,if=none,format=raw,media=cdrom,readonly=on,file=$vm_dir/autounattend.iso")
        args+=(-device "usb-storage,drive=cd2,bus=xhci.0")
      fi
    else
      args+=(-cdrom "$vm_dir/install.media")
      args+=(-boot "order=d,once=d")
      if [[ -e "$vm_dir/virtio-win.iso" ]]; then
        args+=(-drive "file=$vm_dir/virtio-win.iso,media=cdrom,readonly=on")
      fi
      if [[ -f "$vm_dir/autounattend.iso" ]]; then
        args+=(-drive "file=$vm_dir/autounattend.iso,media=cdrom,readonly=on")
      fi
    fi
  fi

  if [[ -n "$nic" && "$ssh_port" != "0" ]]; then
    args+=(-netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${ssh_port}-:22")
    args+=(-device "${nic},netdev=net0")
  fi

  if [[ "$tpm" == "true" ]]; then
    if [[ "$dry_run" == "0" ]]; then
      need_cmd swtpm
      mkdir -p "$vm_dir/tpm"
      rm -f "$vm_dir/tpm.sock" "$vm_dir/swtpm.pid"
      swtpm socket \
        --tpmstate "dir=$vm_dir/tpm" \
        --ctrl "type=unixio,path=$vm_dir/tpm.sock" \
        --pid "file=$vm_dir/swtpm.pid" \
        --tpm2 --daemon
    fi
    args+=(-chardev "socket,id=chrtpm,path=$vm_dir/tpm.sock")
    args+=(-tpmdev "emulator,id=tpm0,chardev=chrtpm")
    if [[ "$machine" == "virt" ]]; then
      args+=(-device "tpm-tis-device,tpmdev=tpm0")
    else
      args+=(-device "tpm-tis,tpmdev=tpm0")
    fi
  fi

  args+=(-qmp "unix:$vm_dir/qmp.sock,server=on,wait=off")

  if [[ "$gui_mode" == "1" ]]; then
    if [[ "$machine" == "virt" ]]; then
      args+=(-device ramfb)
      if [[ "$xhci_added" == "0" ]]; then
        args+=(-device qemu-xhci,id=xhci)
        xhci_added=1
      fi
      args+=(-device usb-kbd -device usb-tablet)
    fi
  else
    args+=(-nographic)
  fi

  if [[ "$dry_run" == "1" ]]; then
    printf '%q ' "${args[@]}"
    echo ""
    return 0
  fi

  if [[ "$fg_mode" == "1" || "$gui_mode" == "1" ]]; then
    echo "Starting $target in foreground (SSH port: $ssh_port, accel: $accel)..."
    echo "Tip: press Ctrl-A then X to exit QEMU serial console."
    exec "${args[@]}"
  else
    args+=(-pidfile "$vm_dir/qemu.pid")
    args+=(-serial "file:$vm_dir/console.log")
    args+=(-daemonize)
    # Remove -nographic when daemonizing with -serial file:... and use -display none
    local -a daemon_args=()
    for a in "${args[@]}"; do
      if [[ "$a" == "-nographic" ]]; then
        daemon_args+=(-display none)
      else
        daemon_args+=("$a")
      fi
    done
    if [[ -f "$vm_dir/efi-vars.fd" ]]; then
      chmod u+w "$vm_dir/efi-vars.fd"
    fi
    if ! "${daemon_args[@]}"; then
      return 1
    fi
    echo "Started $target (pid $(cat "$vm_dir/qemu.pid"), accel=$accel, ssh=127.0.0.1:$ssh_port)"
    echo "Console log: $vm_dir/console.log"
    if [[ "$install_mode" == "1" && "$os" == "windows" ]] && command -v socat >/dev/null 2>&1; then
      # Automatically dismiss Windows UEFI ISO's "Press any key to boot from CD or DVD..." prompt
      (
        for delay in 3 3 3 3; do
          sleep "$delay"
          [[ -S "$vm_dir/qmp.sock" ]] || break
          printf '{"execute":"qmp_capabilities"}\n{"execute":"send-key","arguments":{"keys":[{"type":"qcode","data":"ret"}]}}\n' \
            | socat - "UNIX-CONNECT:$vm_dir/qmp.sock" >/dev/null 2>&1 || true
        done
      ) >/dev/null 2>&1 &
    fi
  fi
}

cmd_stop() {
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm stop <target> [--force]"
  shift
  local force=0
  [[ "${1:-}" == "--force" ]] && force=1

  local vm_dir="$VMS_DIR/$target"
  if ! vm_is_running "$target"; then
    echo "VM '$target' is not running."
    return 0
  fi

  local pid
  pid="$(cat "$vm_dir/qemu.pid")"
  if [[ "$force" == "0" && -S "$vm_dir/qmp.sock" ]] && command -v socat >/dev/null 2>&1; then
    echo "Sending ACPI powerdown to $target (pid $pid)..."
    printf '{"execute":"qmp_capabilities"}\n{"execute":"system_powerdown"}\n' \
      | socat - "UNIX-CONNECT:$vm_dir/qmp.sock" >/dev/null 2>&1 || true
    for _ in $(seq 1 15); do
      if ! kill -0 "$pid" 2>/dev/null; then
        echo "Stopped $target."
        rm -f "$vm_dir/qemu.pid"
        return 0
      fi
      sleep 1
    done
  fi

  echo "Terminating $target (pid $pid)..."
  kill "$pid" 2>/dev/null || true
  rm -f "$vm_dir/qemu.pid"
  if [[ -f "$vm_dir/swtpm.pid" ]]; then
    kill "$(cat "$vm_dir/swtpm.pid")" 2>/dev/null || true
    rm -f "$vm_dir/swtpm.pid"
  fi
}

cmd_status() {
  need_cmd jq
  printf "%-18s %-8s %-8s %-10s\n" "TARGET" "PID" "SSH_PORT" "STATUS"
  printf "%-18s %-8s %-8s %-10s\n" "------" "---" "--------" "------"
  local found=0
  if [[ -d "$VMS_DIR" ]]; then
    for d in "$VMS_DIR"/*; do
      [[ -d "$d" ]] || continue
      local target
      target="$(basename "$d")"
      if vm_is_running "$target"; then
        local pid port
        pid="$(cat "$d/qemu.pid")"
        port="$(tfield "$target" ssh_port)"
        printf "%-18s %-8s %-8s %-10s\n" "$target" "$pid" "$port" "running"
        found=1
      fi
    done
  fi
  if [[ "$found" == "0" ]]; then
    echo "(no running QEMU VMs)"
  fi
}

cmd_ssh() {
  need_cmd jq
  need_cmd ssh
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm ssh <target> [-- <cmd...>]"
  shift
  target_exists "$target" || die "unknown target '$target'"
  [[ "${1:-}" == "--" ]] && shift

  local port user
  port="$(tfield "$target" ssh_port)"
  user="$(tfield "$target" ssh_user)"
  [[ "$port" != "0" ]] || die "target '$target' has no SSH port"
  ensure_ssh_key

  exec ssh \
    -F /dev/null \
    -i "$SSH_KEY" \
    -p "$port" \
    -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null \
    -o LogLevel=ERROR \
    "${user}@127.0.0.1" "$@"
}

cmd_exec() {
  need_cmd jq
  local target="${1:-}"
  local bin="${2:-}"
  [[ -n "$target" && -n "$bin" ]] || die "usage: cinch-vm exec <target> <binary> [-- <args...>]"
  shift 2
  [[ "${1:-}" == "--" ]] && shift
  [[ -f "$bin" ]] || die "binary not found: $bin"
  target_exists "$target" || die "unknown target '$target'"

  local os arch mode quser
  os="$(tfield "$target" os)"
  arch="$(tfield "$target" arch)"
  mode="$(tfield "$target" mode)"
  quser="$(tfield "$target" qemu_user_bin)"

  # 1. Native / Rosetta on macOS
  if [[ "$mode" == "native" && "$HOST_OS" == "Darwin" && "$(host_arch_norm)" == "$arch" ]]; then
    exec "$bin" "$@"
  fi
  if [[ "$mode" == "rosetta" && "$HOST_OS" == "Darwin" ]]; then
    exec arch -x86_64 "$bin" "$@"
  fi

  # 2. Linux targets via host qemu-user (on Linux) or Lima cinch-linux-cross (on macOS)
  if [[ "$os" == "linux" ]]; then
    if [[ "$HOST_OS" == "Linux" ]]; then
      if [[ "$(host_arch_norm)" == "$arch" ]]; then
        exec "$bin" "$@"
      elif [[ -n "$quser" ]] && command -v "$quser" >/dev/null 2>&1; then
        exec "$quser" "$bin" "$@"
      fi
    elif [[ "$HOST_OS" == "Darwin" ]] && command -v limactl >/dev/null 2>&1; then
      if limactl list -q 2>/dev/null | grep -qx "$LIMA_INSTANCE"; then
        local abs_bin
        abs_bin="$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")"
        if [[ -n "$quser" ]]; then
          exec limactl shell "$LIMA_INSTANCE" -- "${quser}-static" "$abs_bin" "$@"
        else
          exec limactl shell "$LIMA_INSTANCE" -- "$abs_bin" "$@"
        fi
      fi
    fi
  fi

  # 3. Full-system VM via SCP + SSH
  vm_is_running "$target" || die "VM '$target' is not running (start with: cinch-vm start $target)"
  local port user remote_bin
  port="$(tfield "$target" ssh_port)"
  user="$(tfield "$target" ssh_user)"
  ensure_ssh_key

  if [[ "$os" == "windows" ]]; then
    local base_name
    base_name="$(basename "$bin")"
    [[ "$base_name" == *.exe ]] || base_name="${base_name}.exe"
    remote_bin="C:/Windows/Temp/cinch-run-$$-${base_name}"
    scp -F /dev/null -i "$SSH_KEY" -P "$port" \
      -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
      "$bin" "${user}@127.0.0.1:${remote_bin}" >/dev/null
    local win_path="${remote_bin//\//\\}"
    ssh -F /dev/null -i "$SSH_KEY" -p "$port" \
      -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
      "${user}@127.0.0.1" "cmd /c \"${win_path} $* & set rc=%ERRORLEVEL% & del /f /q ${win_path} >nul 2>&1 & exit /b %rc%\""
    return $?
  fi

  remote_bin="/tmp/cinch-run-$$-$(basename "$bin")"

  scp -F /dev/null -i "$SSH_KEY" -P "$port" \
    -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
    "$bin" "${user}@127.0.0.1:${remote_bin}" >/dev/null

  ssh -F /dev/null -i "$SSH_KEY" -p "$port" \
    -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
    "${user}@127.0.0.1" "chmod +x '$remote_bin' && '$remote_bin' $(printf '%q ' "$@"); rc=\$?; rm -f '$remote_bin'; exit \$rc"
}

cmd_lima_init() {
  need_cmd limactl
  if limactl list -q 2>/dev/null | grep -qx "$LIMA_INSTANCE"; then
    echo "Lima instance '$LIMA_INSTANCE' already exists; ensuring it is started..."
    limactl start "$LIMA_INSTANCE"
  else
    echo "Creating Lima instance '$LIMA_INSTANCE' from $SCRIPT_DIR/lima-linux-cross.yaml ..."
    limactl start --yes --name="$LIMA_INSTANCE" "$SCRIPT_DIR/lima-linux-cross.yaml"
  fi
}

ssh_probe() {
  local target="$1"
  local probe_cmd="$2"
  local port user
  port="$(tfield "$target" ssh_port)"
  user="$(tfield "$target" ssh_user)"
  ensure_ssh_key
  local -a cmd=(
    ssh
    -F /dev/null
    -i "$SSH_KEY"
    -p "$port"
    -o StrictHostKeyChecking=no
    -o UserKnownHostsFile=/dev/null
    -o LogLevel=ERROR
    -o BatchMode=yes
    -o ConnectTimeout=5
    -o ServerAliveInterval=3
    -o ServerAliveCountMax=2
    "${user}@127.0.0.1" "$probe_cmd"
  )
  if command -v timeout >/dev/null 2>&1; then
    timeout 10 "${cmd[@]}"
  else
    "${cmd[@]}"
  fi
}

cmd_wait_ssh() {
  need_cmd jq
  need_cmd ssh
  local target="${1:-}"
  [[ -n "$target" ]] || die "usage: cinch-vm wait-ssh <target> [--timeout SEC]"
  shift
  target_exists "$target" || die "unknown target '$target'"
  local timeout=180
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --timeout) timeout="$2"; shift 2 ;;
      *) die "unknown option for wait-ssh: $1" ;;
    esac
  done

  local os probe_cmd
  os="$(tfield "$target" os)"
  if [[ "$os" == "windows" ]]; then
    probe_cmd="cmd /c ver"
  else
    probe_cmd="uname -a"
  fi

  local start_ts now_ts out
  start_ts="$(date +%s)"
  while true; do
    if ! vm_is_running "$target"; then
      echo "VM '$target' exited before SSH became ready (see $VMS_DIR/$target/console.log)" >&2
      return 1
    fi
    if out="$(ssh_probe "$target" "$probe_cmd" 2>/dev/null)" && [[ -n "$out" ]]; then
      echo "$out" | tr -d '\r' | head -n1
      return 0
    fi
    now_ts="$(date +%s)"
    if (( now_ts - start_ts >= timeout )); then
      echo "Timed out after ${timeout}s waiting for SSH on '$target' (see $VMS_DIR/$target/console.log)" >&2
      return 1
    fi
    sleep 3
  done
}

cmd_test() {
  need_cmd jq
  local do_provision=0 strict=0 keep_running=0 full_vm=0 timeout=180 select_all=0
  local -a targets=()

  while [[ $# -gt 0 ]]; do
    case "$1" in
      --all)          select_all=1; shift ;;
      --provision)    do_provision=1; shift ;;
      --strict)       strict=1; shift ;;
      --keep-running) keep_running=1; shift ;;
      --full-vm)      full_vm=1; shift ;;
      --timeout)      timeout="$2"; shift 2 ;;
      -h|--help)
        cat <<'EOF'
Usage: cinch-vm test [options] [target...]

Verifies that targets are set up and usable by executing a live command in each.
If no targets are passed, tests all currently initialized VMs plus host/Lima targets.
Pass --all to iterate over the entire 39-target matrix.

Options:
  --all             Test all 39 targets in matrix.json
  --provision       Auto-download & initialize cloud-init targets (and Lima on macOS)
  --strict          Fail if any requested target is skipped/unprovisioned
  --keep-running    Do not stop VMs that this test started
  --full-vm         For linux-* targets, boot full QEMU VMs instead of Lima/qemu-user
  --timeout <sec>   SSH readiness timeout per VM (default: 180)
EOF
        return 0
        ;;
      -*) die "unknown option for test: $1" ;;
      *)  targets+=("$1"); shift ;;
    esac
  done

  if [[ "$select_all" == "1" ]]; then
    while IFS= read -r t; do
      targets+=("$t")
    done < <(jq -r '.targets | keys_unsorted[]' "$MATRIX_FILE")
  elif [[ ${#targets[@]} -eq 0 ]]; then
    # Default: host targets + any already-initialized VMs + Lima Linux targets if available
    while IFS=$'\t' read -r name os mode; do
      if [[ "$mode" == "native" || "$mode" == "rosetta" ]]; then
        targets+=("$name")
      elif [[ -f "$VMS_DIR/$name/disk.qcow2" ]]; then
        targets+=("$name")
      elif [[ "$os" == "linux" && "$HOST_OS" == "Darwin" ]] && command -v limactl >/dev/null 2>&1 && limactl list -q 2>/dev/null | grep -qx "$LIMA_INSTANCE"; then
        targets+=("$name")
      elif [[ "$os" == "linux" && "$HOST_OS" == "Linux" ]]; then
        targets+=("$name")
      fi
    done < <(jq -r '.targets | to_entries[] | [.key, .value.os, .value.mode] | @tsv' "$MATRIX_FILE")
  fi

  local passed=0 failed=0 skipped=0
  local -a report_lines=()

  for target in "${targets[@]}"; do
    if ! target_exists "$target"; then
      report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "FAIL" "0s" "unknown target")")
      failed=$((failed + 1))
      continue
    fi

    local os arch mode quser cloud_init url
    os="$(tfield "$target" os)"
    arch="$(tfield "$target" arch)"
    mode="$(tfield "$target" mode)"
    quser="$(tfield "$target" qemu_user_bin)"
    cloud_init="$(tfield "$target" cloud_init)"
    url="$(tfield "$target" image_url)"

    local t0 t1 dt out
    t0="$(date +%s)"

    # 1. Hardware-only
    if [[ "$mode" == "hardware-only" ]]; then
      report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "SKIP" "0s" "hardware-only (requires IBM PowerVS/LPAR)")")
      skipped=$((skipped + 1))
      continue
    fi

    # 2. Native / Rosetta
    if [[ "$mode" == "native" ]]; then
      if [[ "$HOST_OS" == "Darwin" && "$(host_arch_norm)" == "$arch" ]]; then
        out="$(uname -smr)"
        t1="$(date +%s)"; dt=$((t1 - t0))
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "native: $out")")
        passed=$((passed + 1))
      else
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "SKIP" "0s" "requires $os/$arch host")")
        skipped=$((skipped + 1))
      fi
      continue
    fi

    if [[ "$mode" == "rosetta" ]]; then
      if [[ "$HOST_OS" == "Darwin" ]] && out="$(/usr/bin/arch -x86_64 /usr/bin/uname -smr 2>/dev/null)"; then
        t1="$(date +%s)"; dt=$((t1 - t0))
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "rosetta: $out")")
        passed=$((passed + 1))
      else
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "SKIP" "0s" "Rosetta 2 unavailable on this host")")
        skipped=$((skipped + 1))
      fi
      continue
    fi

    # 3. Linux user-mode fast path (unless --full-vm)
    if [[ "$os" == "linux" && "$full_vm" == "0" ]]; then
      if [[ "$HOST_OS" == "Linux" ]]; then
        if [[ "$(host_arch_norm)" == "$arch" ]]; then
          out="$(uname -smr)"
          t1="$(date +%s)"; dt=$((t1 - t0))
          report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "native: $out")")
          passed=$((passed + 1))
          continue
        elif [[ -n "$quser" ]] && command -v "$quser" >/dev/null 2>&1; then
          out="$("$quser" --version | head -n1)"
          t1="$(date +%s)"; dt=$((t1 - t0))
          report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "qemu-user: $out")")
          passed=$((passed + 1))
          continue
        fi
      elif [[ "$HOST_OS" == "Darwin" ]] && command -v limactl >/dev/null 2>&1; then
        if [[ "$do_provision" == "1" ]] && ! limactl list -q 2>/dev/null | grep -qx "$LIMA_INSTANCE"; then
          cmd_lima_init || true
        fi
        if limactl list -q 2>/dev/null | grep -qx "$LIMA_INSTANCE"; then
          if [[ -n "$quser" ]] && out="$(limactl shell "$LIMA_INSTANCE" -- "${quser}-static" --version 2>/dev/null | head -n1)"; then
            t1="$(date +%s)"; dt=$((t1 - t0))
            report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "lima/$quser: $out")")
            passed=$((passed + 1))
            continue
          fi
        fi
      fi
    fi

    # 4. Full-system QEMU VM
    local vm_dir="$VMS_DIR/$target"
    if [[ ! -f "$vm_dir/disk.qcow2" ]]; then
      if [[ "$do_provision" == "1" && "$cloud_init" == "true" && -n "$url" ]]; then
        echo "==> Provisioning $target via --download ..."
        if ! cmd_init "$target" --download; then
          t1="$(date +%s)"; dt=$((t1 - t0))
          report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "FAIL" "${dt}s" "auto-provision failed")")
          failed=$((failed + 1))
          continue
        fi
      else
        local hint="cinch-vm init $target --download"
        if [[ "$os" == "linux" && "$HOST_OS" == "Darwin" ]]; then
          hint="cinch-vm lima-init (all Linux arches) or cinch-vm init $target --download"
        elif [[ -z "$url" ]]; then
          hint="cinch-vm init $target --iso <path>"
        fi
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "SKIP" "0s" "not provisioned (run: $hint)")")
        skipped=$((skipped + 1))
        continue
      fi
    fi

    local started_here=0
    if ! vm_is_running "$target"; then
      echo "==> Starting VM $target ..."
      if ! cmd_start "$target"; then
        t1="$(date +%s)"; dt=$((t1 - t0))
        report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "FAIL" "${dt}s" "failed to start QEMU")")
        failed=$((failed + 1))
        continue
      fi
      started_here=1
    fi

    echo "==> Waiting for SSH command execution on $target (timeout ${timeout}s) ..."
    if out="$(cmd_wait_ssh "$target" --timeout "$timeout")"; then
      t1="$(date +%s)"; dt=$((t1 - t0))
      report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "PASS" "${dt}s" "$out")")
      passed=$((passed + 1))
    else
      t1="$(date +%s)"; dt=$((t1 - t0))
      report_lines+=("$(printf "%-18s %-6s %-6s %s" "$target" "FAIL" "${dt}s" "SSH command check failed (see $vm_dir/console.log)")")
      failed=$((failed + 1))
    fi

    if [[ "$started_here" == "1" && "$keep_running" == "0" ]]; then
      cmd_stop "$target" || true
    fi
  done

  echo ""
  echo "Cinch VM Test Summary"
  echo "====================="
  printf "%-18s %-6s %-6s %s\n" "TARGET" "RESULT" "TIME" "DETAIL"
  printf "%-18s %-6s %-6s %s\n" "------" "------" "----" "------"
  for line in "${report_lines[@]}"; do
    echo "$line"
  done
  echo ""
  echo "Totals: $passed passed, $skipped skipped, $failed failed"

  if (( failed > 0 )); then
    return 1
  fi
  if [[ "$strict" == "1" ]] && (( skipped > 0 )); then
    echo "cinch-vm test: failing due to --strict with $skipped skipped target(s)" >&2
    return 1
  fi
  return 0
}

usage() {
  cat <<'EOF'
Usage: cinch-vm <command> [args...]

Commands:
  doctor                          Check host HVF/KVM, QEMU binaries, firmware, and tools
  list [--os OS] [--arch ARCH]    List all 39 cross-OS/arch targets in the matrix
  info <target>                   Show target config, LLVM triple, and QEMU command preview
  init <target> [options]         Initialize a target VM overlay in $CINCH_VM_CACHE
      --download                  Download official cloud/VM/install image (when available)
      --image <path>              Use an existing .qcow2 or .raw/.img backing image
      --iso <path>                Attach an install ISO (e.g. Windows, Solaris, OpenBSD)
      --virtio-iso <path>         Attach VirtIO Windows driver ISO
      --disk-size <size>          Overlay/disk size (default: 20G, 40G for Windows)
  start <target> [options]        Start a target VM
      --install                   Boot from linked install ISO in foreground
      --gui                       Launch with graphical display
      --foreground                Run in foreground with serial console attached
      --tcg                       Force software TCG emulation (disable HVF/KVM)
      --memory <MB>               Override guest RAM
      --cpus <N>                  Override guest vCPUs
      --dry-run                   Print the QEMU command without starting
  stop <target> [--force]         Gracefully shut down (QMP ACPI) or force-kill a VM
  status                          List currently running VMs
  wait-ssh <target> [--timeout S] Wait for SSH and run a probe command in the VM
  ssh <target> [-- <cmd...>]      SSH into a running VM using the managed key
  exec <target> <bin> [-- args]   Run a compiled binary on target (native/Rosetta/Lima/QEMU)
  test [options] [target...]      Verify targets are usable by running live commands in them
  lima-init                       Provision the macOS Lima VM with qemu-user-static for Linux
EOF
}

main() {
  local cmd="${1:-help}"
  shift || true
  case "$cmd" in
    doctor)    cmd_doctor "$@" ;;
    list)      cmd_list "$@" ;;
    info)      cmd_info "$@" ;;
    init)      cmd_init "$@" ;;
    start)     cmd_start "$@" ;;
    stop)      cmd_stop "$@" ;;
    status)    cmd_status "$@" ;;
    wait-ssh)  cmd_wait_ssh "$@" ;;
    ssh)       cmd_ssh "$@" ;;
    exec)      cmd_exec "$@" ;;
    test)      cmd_test "$@" ;;
    lima-init) cmd_lima_init "$@" ;;
    help|-h|--help) usage ;;
    *) die "unknown command '$cmd' (run 'cinch-vm help')" ;;
  esac
}

main "$@"
