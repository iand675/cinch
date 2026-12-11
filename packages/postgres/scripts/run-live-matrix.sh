#!/usr/bin/env bash
# Reusable Nix multi-version PostgreSQL live test harness for `packages/postgres`.
#
# Provisions an ephemeral Primary + `pg_basebackup -R` Hot-Standby Streaming Replica
# for each requested PostgreSQL major release from `<nixpkgs>` (default: 15 16 17 18 19),
# bundled with `pgvector` and `postgis`, enforces `SCRAM-SHA-256` TCP authentication
# alongside a local Unix-domain socket, and runs TWO end-to-end native stages per version
# under `CINCH_LEAK_CHECK=1`:
#   Stage A (`tests/live_matrix_harness.cinch`):
#     Executes all 11 protocol, transport, dependent version matrix, binary codec,
#     custom user type, relocated extension, HKD query, `sql!{}`, pipelining, `COPY`,
#     `StmtCache` wire eviction, `UNLISTEN` hygiene, savepoint recovery, concurrent
#     fiber `CancelRequest`, concurrent fiber `SERIALIZABLE` `40001` retry, version
#     feature ladder, streaming replication, and live `capture-pg-catalog-snapshot` suites.
#   Stage B (`tests/live_snapshot_consumer_test.cinch`):
#     Feeds the captured live `pg_catalog` + `information_schema` JSON snapshot into
#     Cinch's compile-time `snapshot` + `meta table` + `meta rule` engine
#     (`CINCH_SNAPSHOT_LIVE_DB`), compiles synthesized OID/enum/column/constraint
#     definitions + `PgOidDef`/`PgColumnDef` facts and the `postgres/reflect` typed
#     bindings (enum ADTs, row records, `PgTable` descriptors) into a native binary,
#     and runs it against the live cluster to prove snapshot OID parity and use the
#     generated bindings on the wire.
#
# Usage:
#   ./scripts/run-live-matrix.sh                     # run full PG 15, 16, 17, 18, 19 matrix
#   ./scripts/run-live-matrix.sh --versions "15 19"  # run selected major versions
#   ./scripts/run-live-matrix.sh --no-build          # reuse existing compiled Stage A binary

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PKG_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$PKG_DIR/../.." && pwd)"

VERSIONS="15 16 17 18 19"
DO_BUILD=1
BIN_PATH="${PG_MATRIX_BIN:-/tmp/cinch_pg_live_matrix}"
CINCH_BIN="${CINCH_BIN:-$REPO_ROOT/seed/target/debug/cinch}"
CINCH_BASE_DIR="${CINCH_BASE:-$REPO_ROOT/seed/prelude}"

while [ $# -gt 0 ]; do
  case "$1" in
    --versions)
      VERSIONS="$2"
      shift 2
      ;;
    --no-build)
      DO_BUILD=0
      shift
      ;;
    --bin)
      BIN_PATH="$2"
      shift 2
      ;;
    *)
      echo "usage: $0 [--versions \"15 16 17 18 19\"] [--no-build] [--bin <path>]" >&2
      exit 2
      ;;
  esac
done

ACTIVE_TMP=""
ACTIVE_PRI=""
ACTIVE_REP=""
ACTIVE_PG_ENV=""

stop_active_cluster() {
  if [ -n "$ACTIVE_PG_ENV" ] && [ -n "$ACTIVE_REP" ] && [ -d "$ACTIVE_REP" ]; then
    "$ACTIVE_PG_ENV/bin/pg_ctl" -D "$ACTIVE_REP" -m immediate stop >/dev/null 2>&1 || true
  fi
  if [ -n "$ACTIVE_PG_ENV" ] && [ -n "$ACTIVE_PRI" ] && [ -d "$ACTIVE_PRI" ]; then
    "$ACTIVE_PG_ENV/bin/pg_ctl" -D "$ACTIVE_PRI" -m immediate stop >/dev/null 2>&1 || true
  fi
  if [ -n "$ACTIVE_TMP" ] && [ -d "$ACTIVE_TMP" ]; then
    rm -rf "$ACTIVE_TMP"
  fi
  ACTIVE_TMP=""
  ACTIVE_PRI=""
  ACTIVE_REP=""
  ACTIVE_PG_ENV=""
}

cleanup_all() {
  stop_active_cluster
  find "$PKG_DIR" "$CINCH_BASE_DIR" -name build -type d -exec rm -rf {} + 2>/dev/null || true
}
trap cleanup_all EXIT

if [ "$DO_BUILD" -eq 1 ] || [ ! -x "$BIN_PATH" ]; then
  echo "=== Building pure-Cinch live_matrix_harness binary ==="
  (
    cd "$PKG_DIR"
    CINCH_BASE="$CINCH_BASE_DIR" "$CINCH_BIN" build --opt-level 0 tests/live_matrix_harness.cinch -o "$BIN_PATH"
  )
fi

PASS_SUMMARY=()
BASE_PORT=55600
IDX=0

for MAJOR in $VERSIONS; do
  IDX=$((IDX + 1))
  PRI_PORT=$((BASE_PORT + IDX * 10 + 1))
  REP_PORT=$((BASE_PORT + IDX * 10 + 2))
  EXPECTED_NUM=$((MAJOR * 10000))

  echo ""
  echo "========================================================================"
  echo " Provisioning Nix PostgreSQL ${MAJOR} (Primary :${PRI_PORT}, Replica :${REP_PORT})"
  echo "========================================================================"
  PG_ENV="$(nix build --no-link --print-out-paths --impure --expr "(import <nixpkgs> {}).postgresql_${MAJOR}.withPackages (ps: [ ps.pgvector ps.postgis ])")"
  PG_VER_STR="$("$PG_ENV/bin/postgres" --version)"
  echo "  Nix store : $PG_ENV"
  echo "  Server    : $PG_VER_STR"

  ACTIVE_PG_ENV="$PG_ENV"
  ACTIVE_TMP="$(mktemp -d "/tmp/cinch_pg${MAJOR}_matrix.XXXXXX")"
  ACTIVE_PRI="$ACTIVE_TMP/primary"
  ACTIVE_REP="$ACTIVE_TMP/replica"
  SOCK_DIR="$ACTIVE_TMP/sock"
  SNAP_JSON_PATH="$ACTIVE_TMP/live_catalog.snapshot.json"
  SNAP_BIN_PATH="$ACTIVE_TMP/live_snapshot_consumer"
  mkdir -p "$SOCK_DIR"

  "$PG_ENV/bin/initdb" -N -D "$ACTIVE_PRI" -U postgres --encoding=UTF8 --no-locale --auth=trust >/dev/null
  cat >> "$ACTIVE_PRI/postgresql.conf" <<EOF
listen_addresses = '127.0.0.1'
port = ${PRI_PORT}
unix_socket_directories = '${SOCK_DIR}'
wal_level = replica
max_wal_senders = 6
hot_standby = on
password_encryption = 'scram-sha-256'
max_pred_locks_per_transaction = 64
fsync = off
full_page_writes = off
EOF

  cat > "$ACTIVE_PRI/pg_hba.conf" <<EOF
local   all             all                                     trust
local   replication     all                                     trust
host    replication     postgres        127.0.0.1/32            trust
host    all             cinch_app       127.0.0.1/32            scram-sha-256
host    all             postgres        127.0.0.1/32            trust
EOF

  "$PG_ENV/bin/pg_ctl" -D "$ACTIVE_PRI" -l "$ACTIVE_TMP/primary.log" -w start >/dev/null
  "$PG_ENV/bin/psql" -h "$SOCK_DIR" -p "$PRI_PORT" -U postgres -v ON_ERROR_STOP=1 <<'EOSQL' >/dev/null
SET password_encryption = 'scram-sha-256';
CREATE ROLE cinch_app WITH LOGIN SUPERUSER PASSWORD 'S3cr3t!PgMatrix#Cinch';
CREATE DATABASE cinch_live OWNER cinch_app;
EOSQL

  "$PG_ENV/bin/pg_basebackup" -h "$SOCK_DIR" -p "$PRI_PORT" -U postgres -D "$ACTIVE_REP" -Fp -Xs -c fast --no-sync -R >/dev/null 2>&1
  cat >> "$ACTIVE_REP/postgresql.conf" <<EOF
port = ${REP_PORT}
hot_standby = on
EOF

  "$PG_ENV/bin/pg_ctl" -D "$ACTIVE_REP" -l "$ACTIVE_TMP/replica.log" -w start >/dev/null

  UNIX_SOCK_PATH="${SOCK_DIR}/.s.PGSQL.${PRI_PORT}"
  T0="$(date +%s)"
  STAGE_A_LOG="$ACTIVE_TMP/stage_a.log"
  set +e
  PG_LIVE_PRIMARY_PORT="$PRI_PORT" \
  PG_LIVE_REPLICA_PORT="$REP_PORT" \
  PG_LIVE_UNIX_SOCK="$UNIX_SOCK_PATH" \
  PG_LIVE_EXPECTED_MAJOR="$EXPECTED_NUM" \
  PG_LIVE_SNAPSHOT_OUT="$SNAP_JSON_PATH" \
  CINCH_LEAK_CHECK=1 \
  perl -e 'alarm 20; exec @ARGV' "$BIN_PATH" >"$STAGE_A_LOG" 2>&1
  RC=$?
  set -e
  LEAK_OUT="$(cat "$STAGE_A_LOG")"
  printf "%s\n" "$LEAK_OUT"
  if [ "$RC" -ne 0 ]; then
    echo "FAILED Stage A on PostgreSQL ${MAJOR} with exit code ${RC}!" >&2
    echo "--- primary.log ---" >&2
    tail -n 40 "$ACTIVE_TMP/primary.log" >&2 || true
    echo "--- replica.log ---" >&2
    tail -n 40 "$ACTIVE_TMP/replica.log" >&2 || true
    exit "$RC"
  fi

  if ! printf "%s\n" "$LEAK_OUT" | grep -q "leaked=0"; then
    echo "LEAK CHECK FAILED in Stage A on PostgreSQL ${MAJOR}!" >&2
    exit 99
  fi

  # Stage B: Compile & execute `live_snapshot_consumer_test.cinch` against the live captured
  # `pg_catalog` + `information_schema` snapshot (`CINCH_SNAPSHOT_LIVE_DB`), verifying compile-time
  # `meta table` + `meta rule` OID & schema definition synthesis!
  SNAP_PAYLOAD="$(cat "$SNAP_JSON_PATH")"
  (
    cd "$PKG_DIR"
    CINCH_SNAPSHOT_LIVE_DB="$SNAP_PAYLOAD" \
    CINCH_BASE="$CINCH_BASE_DIR" \
    "$CINCH_BIN" build --opt-level 0 tests/live_snapshot_consumer_test.cinch -o "$SNAP_BIN_PATH"
  )
  set +e
  SNAP_OUT="$(
    PG_LIVE_PRIMARY_PORT="$PRI_PORT" \
    CINCH_LEAK_CHECK=1 \
    "$SNAP_BIN_PATH" 2>&1
  )"
  SNAP_RC=$?
  set -e
  if [ "$SNAP_RC" -ne 0 ] || ! printf "%s\n" "$SNAP_OUT" | grep -q "leaked=0"; then
    echo "FAILED Stage B (snapshot -> meta rule definition synthesis) on PostgreSQL ${MAJOR} (rc=${SNAP_RC})!" >&2
    printf "%s\n" "$SNAP_OUT" >&2
    exit "${SNAP_RC:-98}"
  fi
  echo "  [PG ${EXPECTED_NUM}] PASS 12: Compile-time snapshot -> meta table facts (PgTypeFact/PgEnumFact/PgColumnFact/PgConstraintFact) -> emitted OID & column defs + postgres/reflect typed bindings (OrderState, accounts-table) verified on live wire (leaked=0)"

  T1="$(date +%s)"
  ELAPSED=$((T1 - T0))
  PASS_SUMMARY+=("PostgreSQL ${MAJOR} (${PG_VER_STR}) | primary+replica + meta-snapshot codegen | leaked=0 | ${ELAPSED}s")
  stop_active_cluster
done

echo ""
echo "========================================================================"
echo " Live Nix PostgreSQL Matrix Summary: ALL PASSED (${#PASS_SUMMARY[@]} major releases)"
echo "========================================================================"
for row in "${PASS_SUMMARY[@]}"; do
  echo "  * $row"
done
