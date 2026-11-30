# `kafka/client`

Pure-Cinch Apache Kafka client and `Kafka.Streams` engine built on top of `kafka/protocol`, with no Rust runtime algorithm replacements.

## Architecture

- **Core Domain** (`Kafka.Errors`, `Kafka.Common`, `Kafka.Headers`, `Kafka.Serde`, `Kafka.Topic`, `Kafka.Client.Murmur2`):
  - Structured Kafka error codes (0–120) with KIP-487 retriability & fatality classification
  - Typed `Serde a` (`bytes`, `string`, `i32`, `i64`, `u64`, `f64`, `bool`, `uuid`, `unit`) and `Topic k v`
  - Exact Apache Kafka JVM-compatible `murmur2` partitioner
- **Networking & SASL Auth** (`Kafka.Network.*`):
  - Length-prefixed `FrameParser` and unified `Transport` over TCP (`Effect.Net`), TLS 1.3 (`Effect.Tls`), and deterministic in-process `LoopbackTransport`
  - SASL `PLAIN`, `SCRAM-SHA-256`, `SCRAM-SHA-512` (RFC 5802 / RFC 7677), `OAUTHBEARER` (RFC 7628), and `AWS_MSK_IAM` (SigV4)
  - `BrokerConnection` with automatic `ApiVersions` negotiation and SASL authentication
  - Shared `BrokerPool` caches connections by advertised address and routes partition requests to leaders, group/transaction requests to coordinators, and administrative requests to the controller.
  - Classified retries use bounded native backoff, refresh stale leader/coordinator routes, and replace broken connections without changing encoded request bodies.
- **Clients** (`Kafka.Client.*`):
  - `Producer` (idempotent `InitProducerId`, Murmur2/round-robin routing, per-partition `BatchAccumulator`, all 5 compression codecs)
  - `Consumer` (`subscribe`, `assign`, `poll`, `seek`, `seek-to-beginning`, `seek-to-end`, `pause`/`resume`, `commit-sync`, `committed`)
  - `Group` (`FindCoordinator`, Classic Join/Sync/Heartbeat/Leave, KIP-848 `ConsumerGroupHeartbeat`, KIP-932 `ShareGroupHeartbeat`) and partition assignors (`Range`, `RoundRobin`, `Sticky`, `CooperativeSticky`)
  - Cooperative assignment uses the same `rebal-kernel-transfer` checked by `Kafka.Client.Spec`; partitions remain unassigned until their previous owners advertise revocation.
  - Sticky balancing makes joining members eligible for existing partitions; `group-rejoin-and-sync` preserves member identity and advertises only ownership remaining after local revocation.
  - Idempotent Produce retries preserve the encoded batch and sequence; acknowledgements advance via the shared kernel. Exhausted/ambiguous failures retire the identity rather than reusing its sequence for new data.
  - Buffered batches are removed only after acknowledgement; failed flushes retain unsent data.
  - `*-from-pool` clients borrow their pool; closing one client does not close shared sockets. The owner closes the pool with `pool-close`. Existing `*-from-connection` constructors retain owning-close semantics.
  - Read-committed Fetch honors the last stable offset and aborted transaction ranges; stable OffsetFetch and transactional offset commits reject missing requested responses rather than inventing success.
  - `Transaction` installs coordinator PID/epoch into its underlying Producer, supports automatic or explicit partition routing, stages actual offsets with `TxnOffsetCommit`, and preserves unresolved EndTxn state until an acknowledged decision or a successful `txn-reinitialize` epoch barrier. Fencing is terminal.
  - Empty untouched transactions finish locally. A registration attempt is marked before sending, so a lost registration acknowledgement cannot be mistaken for an empty transaction.
  - `AdminClient` (`create-topics`, `delete-topics`, `describe-cluster`, `list-groups`, `describe-groups`, `delete-groups`)
  - `Kafka.Client.Mock.Cluster`: wire-compatible in-process mock broker with fault injection
- **Kafka Streams** (`Kafka.Streams.*`):
  - `StreamsBuilder`, `KStream`, `KTable`, `KGroupedStream`, `TimeWindowedKStream`
  - Stateless ops (`filter`, `filter-not`, `map`, `map-values`, `flat-map`, `flat-map-values`, `select-key`, `branch`, `merge`, `to-topic`)
  - Stateful aggregations (`count`, `reduce`, `aggregate`), tumbling/hopping windows, Stream–KTable inner/left joins, and windowed Stream–Stream inner joins
  - State stores: `KeyValueStore`, `TimestampedKvStore`, `VersionedKvStore`, `TtlKvStore`, `WindowStore`, `SessionStore`
  - Topology description + Graphviz DOT export (`describe-topology`, `topology-to-dot`)
  - `TopologyTestDriver` and live `run-streams-poll-cycle` (`Consumer` → Topology → `Producer`)
  - `driver-checkpoint`, `driver-crash`, `driver-restore`, and `driver-from-checkpoint` use the same recovery counters/transitions as `Kafka.Client.Spec`; restore discards uncommitted local changes.
  - Checkpoints are in-process values whose durable storage is caller-owned. The live bridge retains outputs on failed delivery and retries before polling again; delivery is **at least once**, not a remote EOS transaction. Callers must restore source offsets alongside checkpoints.
  - Formal scope: finite client/environment explorations plus scalar bit-vector proofs, not a proof of remote brokers or disk. Broker deduplication, durable/atomic checkpoint persistence, and atomic remote output/source commits are **external assumptions**; the native mock exercises the deduplication contract.

## Usage

Add `kafka/client` to your `.cinchpkg` dependencies (transitively installs `kafka/protocol`):

```json
{
  "dependencies": [
    { "name": "kafka/client", "source": "path", "path": "../kafka-client" }
  ]
}
```

Then install and import the facade:

```sh
cinch pkg install
```

```cinch
import Kafka
```

## Testing

```sh
cinch pkg install
cp tests/TestClient.cinch ./TestClient.cinch
cinch run ./TestClient.cinch
rm -f ./TestClient.cinch
```

The compiler checkout also runs the shipped native suite and its attached formal
contracts with `cd seed && cargo test -j 2 --test kafka_client_runtime --test kafka_formal_proofs`.

The native `TestRouting` entry exercises two independently addressed wire endpoints:
partition sharding, leader movement, coordinator movement, immutable retries,
connection replacement, and shared-pool close ownership. This is an executable
client/environment contract test, not evidence about a remote Kafka deployment.
