#!/bin/sh
# shellcheck shell=sh
#
# Install the native Stage 3 Cinch nightly compiler.
# Usage:
#   curl --proto '=https' --tlsv1.2 -fsSL https://cinch.systems/install.sh | sh
#
# All execution happens inside main() at the bottom of the file so a truncated
# download piped into `sh` never runs partial commands. Functions that can fail
# return values via RETVAL (following rustup-init.sh) instead of subshells so
# `err` always terminates the top-level shell immediately.

set -eu

# Global mutable state managed by main() and cleanup().
CINCH_TMP_DIR=""
CINCH_STAGED_TARGET=""
CINCH_QUIET="no"
CINCH_ANSI="no"
RETVAL=""

cleanup() {
    if [ -n "$CINCH_STAGED_TARGET" ] && [ -e "$CINCH_STAGED_TARGET" ]; then
        rm -f -- "$CINCH_STAGED_TARGET" 2>/dev/null || true
    fi
    if [ -n "$CINCH_TMP_DIR" ] && [ -d "$CINCH_TMP_DIR" ]; then
        rm -rf -- "$CINCH_TMP_DIR" 2>/dev/null || true
    fi
}

print_msg() {
    if [ "$CINCH_ANSI" = "yes" ]; then
        printf '\033[1m%s:\033[0m %s\n' "$1" "$2" >&2
    else
        printf '%s: %s\n' "$1" "$2" >&2
    fi
}

say() {
    if [ "$CINCH_QUIET" = "no" ]; then
        print_msg "info" "$*"
    fi
}

warn() {
    print_msg "warn" "$*"
}

err() {
    print_msg "error" "$*"
    exit 1
}

check_cmd() {
    command -v "$1" >/dev/null 2>&1
}

need_cmd() {
    if ! check_cmd "$1"; then
        err "need '$1' (command not found)"
    fi
}

ensure() {
    if ! "$@"; then
        err "command failed: $*"
    fi
}

usage() {
    cat <<'EOF'
Usage: install.sh [OPTIONS]

Install the latest checked Cinch nightly compiler binary as `cinch`.

Options:
  --dir DIR           Install directory (default: $HOME/.local/bin or $CINCH_INSTALL_DIR)
  --tag TAG           Install a specific nightly release tag (default: latest complete nightly)
  --system SYS        Target platform: aarch64-darwin, x86_64-linux, aarch64-linux
  -q, --quiet         Disable informational output
  --no-modify-path    Do not modify shell profile files (default behavior)
  -h, --help          Show this help message

Environment variables:
  CINCH_INSTALL_DIR       Default install directory
  CINCH_TAG               Nightly release tag to install
  CINCH_SYSTEM            Override target platform detection
  CINCH_TLS_CIPHERSUITES  Override TLS cipher suites passed to curl/wget
  GITHUB_TOKEN            Optional GitHub API token (sent only to api.github.com)
EOF
}

validate_repo() {
    case "$1" in
        *[!A-Za-z0-9._/-]*|*/*/*|/*|*/|"")
            err "invalid repository slug: $1"
            ;;
        */*) ;;
        *)
            err "invalid repository slug: $1"
            ;;
    esac
}

validate_tag() {
    case "$1" in
        ""|.|..|-*|*[!A-Za-z0-9._-]*)
            err "invalid release tag: $1"
            ;;
    esac
}

validate_url_scheme() {
    case "$1" in
        https://*)
            return 0
            ;;
        *)
            if [ "${CINCH_ALLOW_INSECURE_URLS:-0}" = "1" ]; then
                return 0
            fi
            err "refusing non-HTTPS URL: $1"
            ;;
    esac
}

detect_host_system() {
    _os="$(uname -s 2>/dev/null || printf unknown)"
    _arch="$(uname -m 2>/dev/null || printf unknown)"
    case "$_os" in
        Darwin)
            case "$_arch" in
                arm64|aarch64)
                    RETVAL="aarch64-darwin"
                    return 0
                    ;;
                x86_64)
                    # Running under Rosetta 2 on Apple Silicon still executes arm64 natively.
                    if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || printf 0)" = "1" ]; then
                        RETVAL="aarch64-darwin"
                        return 0
                    fi
                    err "prebuilt macOS binaries target Apple Silicon (aarch64-darwin); build from source on Intel macOS: https://github.com/$1"
                    ;;
                *)
                    err "unsupported macOS architecture: $_arch (supported: arm64)"
                    ;;
            esac
            ;;
        Linux)
            case "$_arch" in
                x86_64|amd64)
                    RETVAL="x86_64-linux"
                    return 0
                    ;;
                aarch64|arm64)
                    RETVAL="aarch64-linux"
                    return 0
                    ;;
                *)
                    err "unsupported Linux architecture: $_arch (supported: x86_64, aarch64)"
                    ;;
            esac
            ;;
        *)
            err "unsupported operating system: $_os (prebuilt nightlies support Apple Silicon macOS and Linux x86-64/ARM64; see https://github.com/$1)"
            ;;
    esac
}

check_help_for() {
    _cmd="$1"
    shift

    _category=""
    if "$_cmd" --help 2>&1 | grep -q '"--help all"'; then
        _category="all"
    fi

    for _flag in "$@"; do
        if [ -n "$_category" ]; then
            if ! "$_cmd" --help "$_category" 2>&1 | grep -q -- "$_flag"; then
                return 1
            fi
        else
            if ! "$_cmd" --help 2>&1 | grep -q -- "$_flag"; then
                return 1
            fi
        fi
    done
    return 0
}

strong_ciphersuites_for() {
    if [ "$1" = "openssl" ]; then
        RETVAL="TLS_AES_128_GCM_SHA256:TLS_CHACHA20_POLY1305_SHA256:TLS_AES_256_GCM_SHA384:ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384"
    elif [ "$1" = "gnutls" ]; then
        RETVAL="SECURE128:-VERS-SSL3.0:-VERS-TLS1.0:-VERS-TLS1.1:-VERS-DTLS-ALL:-CIPHER-ALL:-MAC-ALL:-KX-ALL:+AEAD:+ECDHE-ECDSA:+ECDHE-RSA:+AES-128-GCM:+CHACHA20-POLY1305:+AES-256-GCM"
    else
        RETVAL=""
    fi
}

ciphersuites_for_curl() {
    RETVAL=""
    if [ -n "${CINCH_TLS_CIPHERSUITES:-}" ]; then
        RETVAL="$CINCH_TLS_CIPHERSUITES"
        return 0
    fi
    _curl_ver="$(curl -V 2>/dev/null || true)"
    _syntax=""
    if printf '%s\n' "$_curl_ver" | grep -iqE ' (OpenSSL|LibreSSL|BoringSSL)/'; then
        _syntax="openssl"
    elif printf '%s\n' "$_curl_ver" | grep -iq ' GnuTLS/'; then
        _syntax="gnutls"
    else
        return 0
    fi
    if check_help_for curl --tlsv1.2 --ciphers --proto; then
        strong_ciphersuites_for "$_syntax"
    fi
}

ciphersuites_for_wget() {
    RETVAL=""
    if [ -n "${CINCH_TLS_CIPHERSUITES:-}" ]; then
        RETVAL="$CINCH_TLS_CIPHERSUITES"
        return 0
    fi
    _wget_ver="$(wget -V 2>/dev/null || true)"
    if printf '%s\n' "$_wget_ver" | grep -q -- '-DHAVE_LIBSSL'; then
        if check_help_for wget TLSv1_2 --ciphers --https-only --secure-protocol; then
            strong_ciphersuites_for "openssl"
        fi
    elif printf '%s\n' "$_wget_ver" | grep -q -- '-DHAVE_LIBGNUTLS'; then
        if check_help_for wget TLSv1_2 --ciphers --https-only --secure-protocol; then
            strong_ciphersuites_for "gnutls"
        fi
    fi
}

select_downloader() {
    if check_cmd curl; then
        _curl_path="$(command -v curl)"
        case "$_curl_path" in
            */snap/*)
                if check_cmd wget; then
                    RETVAL="wget"
                    return 0
                fi
                err "curl installed via snap cannot be used due to confinement restrictions; install curl via your system package manager or install wget"
                ;;
            *)
                RETVAL="curl"
                return 0
                ;;
        esac
    elif check_cmd wget; then
        RETVAL="wget"
        return 0
    else
        err "need 'curl' or 'wget' (neither was found)"
    fi
}

fetch_file() {
    _dld="$1"
    _url="$2"
    _dest="$3"
    _accept="${4:-}"
    _auth_token="${GITHUB_TOKEN:-${GH_TOKEN:-}}"

    validate_url_scheme "$_url"

    # Only ever send GitHub auth tokens to api.github.com over HTTPS.
    _send_auth="no"
    case "$_url" in
        https://api.github.com/*)
            if [ -n "$_auth_token" ]; then
                _send_auth="yes"
            fi
            ;;
    esac

    if [ "$_dld" = "curl" ]; then
        set -- --silent --show-error --fail --location --output "$_dest"
        if check_help_for curl --retry; then
            set -- --retry 3 "$@"
        fi
        case "$_url" in
            https://*)
                if ! check_help_for curl --proto --tlsv1.2; then
                    err "installed curl does not support --proto and --tlsv1.2"
                fi
                set -- --proto '=https' --tlsv1.2 "$@"
                if check_help_for curl --proto-redir; then
                    set -- --proto-redir '=https' "$@"
                fi
                ciphersuites_for_curl
                if [ -n "$RETVAL" ]; then
                    set -- --ciphers "$RETVAL" "$@"
                fi
                ;;
        esac
        if [ -n "$_accept" ]; then
            set -- "$@" -H "Accept: $_accept"
        fi
        _curl_cfg=""
        if [ "$_send_auth" = "yes" ]; then
            # Pass auth header via a mode-0600 temp config file, never on argv.
            _curl_cfg="$CINCH_TMP_DIR/curl-auth.cfg"
            _sanitized_tok="$(printf '%s' "$_auth_token" | tr -d '\r\n"\\')"
            printf 'header = "Authorization: Bearer %s"\n' "$_sanitized_tok" > "$_curl_cfg"
            chmod -- 600 "$_curl_cfg"
            set -- "$@" --config "$_curl_cfg"
        fi
        _rc=0
        curl "$@" -- "$_url" || _rc=$?
        if [ -n "$_curl_cfg" ]; then
            rm -f -- "$_curl_cfg" 2>/dev/null || true
        fi
        return "$_rc"
    fi

    if [ "$_dld" = "wget" ]; then
        set -- --quiet -O "$_dest"
        case "$_url" in
            https://*)
                if [ "$(wget -V 2>&1 | head -n 2 | tail -n 1 | cut -f1 -d' ')" = "BusyBox" ]; then
                    warn "using BusyBox wget; TLS 1.2 and strong cipher suites cannot be enforced explicitly"
                elif check_help_for wget --https-only --secure-protocol; then
                    set -- --https-only --secure-protocol=TLSv1_2 "$@"
                    ciphersuites_for_wget
                    if [ -n "$RETVAL" ]; then
                        set -- --ciphers "$RETVAL" "$@"
                    fi
                else
                    err "installed wget does not support --https-only and --secure-protocol=TLSv1_2"
                fi
                ;;
        esac
        if [ -n "$_accept" ]; then
            set -- "$@" --header="Accept: $_accept"
        fi
        if [ "$_send_auth" = "yes" ]; then
            _sanitized_tok="$(printf '%s' "$_auth_token" | tr -d '\r\n')"
            set -- "$@" --header="Authorization: Bearer $_sanitized_tok"
        fi
        wget "$@" -- "$_url"
        return $?
    fi

    err "unknown downloader: $_dld"
}

select_tag_python() {
    python3 - "$1" "$2" <<'PY'
import json, re, sys

with open(sys.argv[1], "r", encoding="utf-8") as fh:
    releases = json.load(fh)
bin_name = sys.argv[2]
chk_name = bin_name + ".sha256"
tag_re = re.compile(r"^nightly-\d{8}-[a-f0-9]{12}-\d+$")

best_pub = ""
best_tag = ""
for rel in releases if isinstance(releases, list) else []:
    if not isinstance(rel, dict):
        continue
    if rel.get("draft") is not False or rel.get("prerelease") is not True:
        continue
    tag = rel.get("tag_name") or ""
    pub = rel.get("published_at") or ""
    if not isinstance(tag, str) or not tag_re.match(tag) or not isinstance(pub, str) or not pub:
        continue
    names = {
        a.get("name")
        for a in (rel.get("assets") or [])
        if isinstance(a, dict)
    }
    if bin_name in names and chk_name in names and pub > best_pub:
        best_pub = pub
        best_tag = tag

if best_tag:
    print(best_tag)
PY
}

select_tag_jq() {
    jq -r --arg bin "$2" --arg chk "${2}.sha256" '
      [
        .[]
        | select(.draft == false and .prerelease == true)
        | select((.tag_name // "") | test("^nightly-[0-9]{8}-[a-f0-9]{12}-[0-9]+$"))
        | select((.published_at // "") != "")
        | select(
            ((.assets // []) | any(.name == $bin))
            and ((.assets // []) | any(.name == $chk))
          )
      ]
      | sort_by(.published_at)
      | last
      | .tag_name // empty
    ' "$1"
}

select_tag_awk() {
    # Portable POSIX awk parser for GitHub Releases API JSON (compact or pretty-printed).
    tr '\r\n' '  ' < "$1" | awk -v bin="$2" '
      function extract_string(chunk, key,   pat, pos, rest, endp) {
        pat = "\"" key "\""
        pos = index(chunk, pat)
        if (pos == 0) return ""
        rest = substr(chunk, pos + length(pat))
        sub(/^[ \t]*:[ \t]*"/, "", rest)
        endp = index(rest, "\"")
        if (endp == 0) return ""
        return substr(rest, 1, endp - 1)
      }
      function is_bool(chunk, key, expected,   pat, pos, rest) {
        pat = "\"" key "\""
        pos = index(chunk, pat)
        if (pos == 0) return 0
        rest = substr(chunk, pos + length(pat))
        sub(/^[ \t]*:[ \t]*/, "", rest)
        return (index(rest, expected) == 1)
      }
      {
        data = data $0
      }
      END {
        chk = bin ".sha256"
        best_pub = ""
        best_tag = ""
        marker = "\"tag_name\""
        pos = index(data, marker)
        while (pos > 0) {
          rest = substr(data, pos + length(marker))
          next_pos = index(rest, marker)
          if (next_pos > 0) {
            chunk = marker substr(rest, 1, next_pos - 1)
            data = substr(rest, next_pos)
            pos = 1
          } else {
            chunk = marker rest
            pos = 0
          }
          tag = extract_string(chunk, "tag_name")
          if (tag !~ /^nightly-[0-9]{8}-[a-f0-9]{12}-[0-9]+$/) continue
          if (!is_bool(chunk, "draft", "false")) continue
          if (!is_bool(chunk, "prerelease", "true")) continue
          pub = extract_string(chunk, "published_at")
          if (pub == "") continue
          if (index(chunk, "\"" bin "\"") == 0) continue
          if (index(chunk, "\"" chk "\"") == 0) continue
          if (pub > best_pub) {
            best_pub = pub
            best_tag = tag
          }
        }
        if (best_tag != "") print best_tag
      }
    '
}

resolve_latest_tag() {
    _dld="$1"
    _repo="$2"
    _system="$3"
    _bin_name="$4"
    _api_url="${CINCH_RELEASES_API_URL:-https://api.github.com/repos/$_repo/releases?per_page=30}"
    _releases_json="$CINCH_TMP_DIR/releases.json"

    if ! fetch_file "$_dld" "$_api_url" "$_releases_json" "application/vnd.github+json"; then
        err "could not query GitHub releases at $_api_url (check network access, or pass --tag NIGHTLY_TAG)"
    fi

    _parser="${CINCH_INSTALL_PARSER:-}"
    _selected=""
    if [ "$_parser" = "python3" ] || { [ -z "$_parser" ] && check_cmd python3; }; then
        _selected="$(select_tag_python "$_releases_json" "$_bin_name")" \
            || err "failed to parse GitHub releases JSON with python3"
    elif [ "$_parser" = "jq" ] || { [ -z "$_parser" ] && check_cmd jq; }; then
        _selected="$(select_tag_jq "$_releases_json" "$_bin_name")" \
            || err "failed to parse GitHub releases JSON with jq"
    else
        _selected="$(select_tag_awk "$_releases_json" "$_bin_name")" \
            || err "failed to parse GitHub releases JSON with awk"
    fi

    if [ -z "$_selected" ]; then
        err "no complete nightly release found for $_system (browse https://github.com/$_repo/releases)"
    fi
    validate_tag "$_selected"
    RETVAL="$_selected"
}

compute_sha256() {
    if check_cmd shasum; then
        RETVAL="$(shasum -a 256 -- "$1" | awk '{print $1}')" \
            || err "failed to compute SHA-256 with shasum"
    elif check_cmd sha256sum; then
        RETVAL="$(sha256sum -- "$1" | awk '{print $1}')" \
            || err "failed to compute SHA-256 with sha256sum"
    elif check_cmd openssl; then
        RETVAL="$(openssl dgst -sha256 "$1" | awk '{print $NF}')" \
            || err "failed to compute SHA-256 with openssl"
    else
        err "cannot verify SHA-256: install shasum, sha256sum, or openssl"
    fi
}

verify_sha256_file() {
    _bin_path="$1"
    _sha_path="$2"
    _bin_name="$3"
    _sha_url="$4"

    _line_count="$(awk 'NF > 0 { n++ } END { print n + 0 }' "$_sha_path")"
    if [ "$_line_count" -ne 1 ]; then
        err "unexpected checksum file format from $_sha_url (expected 1 line, got $_line_count)"
    fi

    _expected_line="$(tr -d '\r' < "$_sha_path")"
    _expected_hash="$(printf '%s\n' "$_expected_line" | awk 'NR==1 {print $1}')"
    _expected_file="$(printf '%s\n' "$_expected_line" | awk 'NR==1 {print $2}')"
    _extra_fields="$(printf '%s\n' "$_expected_line" | awk 'NR==1 {print NF}')"

    case "$_expected_hash" in
        *[!a-f0-9]*)
            err "invalid SHA-256 checksum digest from $_sha_url"
            ;;
    esac
    if [ "${#_expected_hash}" -ne 64 ] || [ "$_expected_file" != "$_bin_name" ] || [ "$_extra_fields" -ne 2 ]; then
        err "unexpected checksum file format from $_sha_url"
    fi

    compute_sha256 "$_bin_path"
    _actual_hash="$RETVAL"
    if [ "$_actual_hash" != "$_expected_hash" ]; then
        err "SHA-256 mismatch for $_bin_name (expected $_expected_hash, got $_actual_hash)"
    fi
    RETVAL="$_actual_hash"
}

main() {
    if [ -t 2 ]; then
        case "${TERM:-}" in
            xterm*|rxvt*|urxvt*|linux*|vt*)
                CINCH_ANSI="yes"
                ;;
        esac
    fi

    _repo="${CINCH_REPO:-iand675/cinch}"
    _install_dir="${CINCH_INSTALL_DIR:-${HOME:-}/.local/bin}"
    _tag="${CINCH_TAG:-}"
    _system="${CINCH_SYSTEM:-}"
    _system_overridden=0
    if [ -n "$_system" ]; then
        _system_overridden=1
    fi

    while [ $# -gt 0 ]; do
        case "$1" in
            --dir)
                [ $# -ge 2 ] || err "--dir requires a directory path"
                _install_dir="$2"
                shift 2
                ;;
            --dir=*)
                _install_dir="${1#--dir=}"
                shift
                ;;
            --tag)
                [ $# -ge 2 ] || err "--tag requires a release tag"
                _tag="$2"
                shift 2
                ;;
            --tag=*)
                _tag="${1#--tag=}"
                shift
                ;;
            --system)
                [ $# -ge 2 ] || err "--system requires a platform name"
                _system="$2"
                _system_overridden=1
                shift 2
                ;;
            --system=*)
                _system="${1#--system=}"
                _system_overridden=1
                shift
                ;;
            -q|--quiet)
                CINCH_QUIET="yes"
                shift
                ;;
            --no-modify-path)
                shift
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            *)
                err "unrecognized option: $1 (run with --help for usage)"
                ;;
        esac
    done

    [ -n "$_install_dir" ] || err "cannot determine install directory (set --dir or HOME)"
    if [ "$(printf '%s\n' "$_install_dir" | awk 'END { print NR }')" -ne 1 ]; then
        err "install directory must not contain newlines"
    fi
    validate_repo "$_repo"

    need_cmd uname
    need_cmd mktemp
    need_cmd chmod
    need_cmd mkdir
    need_cmd cp
    need_cmd mv
    need_cmd rm
    need_cmd awk
    need_cmd tr
    need_cmd grep
    select_downloader
    _dld="$RETVAL"

    if ! check_cmd shasum && ! check_cmd sha256sum && ! check_cmd openssl; then
        err "need 'shasum', 'sha256sum', or 'openssl' to verify SHA-256 checksums"
    fi

    _host_os="$(uname -s 2>/dev/null || printf unknown)"
    if [ -z "$_system" ]; then
        detect_host_system "$_repo"
        _system="$RETVAL"
    fi

    case "$_system" in
        aarch64-darwin|x86_64-linux|aarch64-linux) ;;
        *)
            err "unsupported target system: $_system (expected aarch64-darwin, x86_64-linux, or aarch64-linux)"
            ;;
    esac

    trap cleanup EXIT INT TERM HUP
    umask 077
    CINCH_TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/cinch-install.XXXXXX")" \
        || err "failed to create temporary directory"
    ensure chmod -- 700 "$CINCH_TMP_DIR"

    _bin_name="cinch-$_system"
    if [ -z "$_tag" ]; then
        say "finding latest Cinch nightly for $_system"
        resolve_latest_tag "$_dld" "$_repo" "$_system" "$_bin_name"
        _tag="$RETVAL"
    else
        validate_tag "$_tag"
    fi

    _download_base="${CINCH_DOWNLOAD_BASE_URL:-https://github.com/$_repo/releases/download}"
    _bin_url="$_download_base/$_tag/$_bin_name"
    _sha_url="$_download_base/$_tag/$_bin_name.sha256"

    _tmp_bin="$CINCH_TMP_DIR/$_bin_name"
    _tmp_sha="$CINCH_TMP_DIR/$_bin_name.sha256"

    say "downloading $_bin_name ($_tag)"
    fetch_file "$_dld" "$_bin_url" "$_tmp_bin" || err "failed to download $_bin_url"
    fetch_file "$_dld" "$_sha_url" "$_tmp_sha" || err "failed to download $_sha_url"

    verify_sha256_file "$_tmp_bin" "$_tmp_sha" "$_bin_name" "$_sha_url"
    say "verified SHA-256: $RETVAL"

    ensure chmod -- 755 "$_tmp_bin"

    if [ "$_host_os" = "Darwin" ] && [ "$_system" = "aarch64-darwin" ]; then
        if check_cmd xattr; then
            xattr -d com.apple.quarantine "$_tmp_bin" 2>/dev/null || true
        fi
        if check_cmd codesign; then
            if ! codesign --verify --strict "$_tmp_bin" >/dev/null 2>&1; then
                codesign --force --sign - --identifier systems.cinch.cli "$_tmp_bin" >/dev/null 2>&1 \
                    || err "failed to ad-hoc sign $_bin_name on macOS"
            fi
        fi
    fi

    # Verify the downloaded binary executes cleanly when installing for the host platform.
    if [ "$_system_overridden" -eq 0 ] && [ "${CINCH_INSTALL_SKIP_SMOKE:-0}" != "1" ]; then
        _probe_src="$CINCH_TMP_DIR/Probe.cinch"
        printf 'main: Int\nmain = 2 + 3 * 4\n' > "$_probe_src"
        if ! "$_tmp_bin" --check "$_probe_src" "$CINCH_TMP_DIR/probe" >/dev/null 2>&1; then
            if [ "$_host_os" = "Darwin" ]; then
                err "downloaded binary failed to start on macOS; check System Settings -> Privacy & Security"
            fi
            err "downloaded binary failed its self-check on this system"
        fi
    fi

    umask 022
    ensure mkdir -p -- "$_install_dir"
    if [ -d "$_install_dir/cinch" ]; then
        err "cannot install: $_install_dir/cinch is a directory"
    fi

    CINCH_STAGED_TARGET="$(mktemp "$_install_dir/.cinch.install.XXXXXX")" \
        || err "failed to create staging file in $_install_dir"
    ensure cp -- "$_tmp_bin" "$CINCH_STAGED_TARGET"
    ensure chmod -- 755 "$CINCH_STAGED_TARGET"
    if [ "$_host_os" = "Darwin" ] && check_cmd xattr; then
        xattr -d com.apple.quarantine "$CINCH_STAGED_TARGET" 2>/dev/null || true
    fi
    ensure mv -f -- "$CINCH_STAGED_TARGET" "$_install_dir/cinch"
    CINCH_STAGED_TARGET=""

    say "installed cinch ($_tag) to $_install_dir/cinch"

    _in_path=0
    case ":${PATH:-}:" in
        *":$_install_dir:"*) _in_path=1 ;;
    esac

    if [ "$CINCH_QUIET" = "no" ]; then
        if [ "$_in_path" -eq 0 ]; then
            printf '\n%s is not in your PATH. Add it to your shell profile:\n' "$_install_dir" >&2
            case "${SHELL:-}" in
                */zsh)
                    printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.zshrc && source ~/.zshrc\n' "$_install_dir" >&2
                    ;;
                */bash)
                    printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.bashrc && source ~/.bashrc\n' "$_install_dir" >&2
                    ;;
                */fish)
                    printf '  fish_add_path "%s"\n' "$_install_dir" >&2
                    ;;
                *)
                    printf '  export PATH="%s:$PATH"\n' "$_install_dir" >&2
                    ;;
            esac
        fi

        printf '\nTry it:\n' >&2
        if [ "$_in_path" -eq 1 ]; then
            printf '  cinch --check Main.cinch check\n' >&2
            printf '  cinch --emit-ir-only Main.cinch program.ll\n' >&2
        else
            printf '  "%s/cinch" --check Main.cinch check\n' "$_install_dir" >&2
            printf '  "%s/cinch" --emit-ir-only Main.cinch program.ll\n' "$_install_dir" >&2
        fi
        if ! check_cmd clang; then
            printf '\nNote: --check and --emit-ir-only work standalone; linking generated executables requires Clang 20.\n' >&2
        fi
    fi
}

main "$@"
