# `kafka/client`

Pure-Cinch Apache Kafka client and `Kafka.Streams` engine built on top of `kafka/protocol` (32 modules, zero external C link dependencies).

## Architecture

- **Core Domain** (`Kafka.Errors`, `Kafka.Common`, `Kafka.Headers`, `Kafka.Serde`, `Kafka.Topic`, `Kafka.Client.Murmur2`):
  - Structured Kafka error codes (0–120) with KIP-487 retriability & fatality classification
  - Typed `Serde a` (`bytes`, `string`, `i32`, `i64`, `u64`, `f64`, `bool`, `uuid`, `unit`) and `Topic k v`
  - Exact Apache Kafka JVM-compatible `murmur2` partitioner
- **Networking & SASL Auth** (`Kafka.Network.*`):
  - Length-prefixed `FrameParser` and unified `Transport` over TCP (`Effect.Net`), TLS 1.3 (`Effect.Tls`), and deterministic in-process `LoopbackTransport`
  - SASL `PLAIN`, `SCRAM-SHA-256`, `SCRAM-SHA-512` (RFC 5802 / RFC 7677), `OAUTHBEARER` (RFC 7628), and `AWS_MSK_IAM` (SigV4)
  - `BrokerConnection` with automatic `ApiVersions` negotiation and SASL authentication
- **Clients** (`Kafka.Client.*`):
  - `Producer` (idempotent `InitProducerId`, Murmur2/round-robin routing, per-partition `BatchAccumulator`, all 5 compression codecs)
  - `Consumer` (`subscribe`, `assign`, `poll`, `seek`, `seek-to-beginning`, `seek-to-end`, `pause`/`resume`, `commit-sync`, `committed`)
  - `Group` (`FindCoordinator`, Classic Join/Sync/Heartbeat/Leave, KIP-848 `ConsumerGroupHeartbeat`, KIP-932 `ShareGroupHeartbeat`) and partition assignors (`Range`, `RoundRobin`, `Sticky`, `CooperativeSticky`)
  - `Transaction` (transactional state machine: `txn-init`, `txn-begin`, `txn-send`, `txn-send-offsets`, `txn-commit`, `txn-abort`)
  - `AdminClient` (`create-topics`, `delete-topics`, `describe-cluster`, `list-groups`, `describe-groups`, `delete-groups`)
  - `Kafka.Client.Mock.Cluster`: wire-compatible in-process mock broker with fault injection
- **Kafka Streams** (`Kafka.Streams.*`):
  - `StreamsBuilder`, `KStream`, `KTable`, `KGroupedStream`, `TimeWindowedKStream`
  - Stateless ops (`filter`, `filter-not`, `map`, `map-values`, `flat-map`, `flat-map-values`, `select-key`, `branch`, `merge`, `to-topic`)
  - Stateful aggregations (`count`, `reduce`, `aggregate`), tumbling/hopping windows, Stream–KTable inner/left joins, and windowed Stream–Stream inner joins
  - State stores: `KeyValueStore`, `TimestampedKvStore`, `VersionedKvStore`, `TtlKvStore`, `WindowStore`, `SessionStore`
  - Topology description + Graphviz DOT export (`describe-topology`, `topology-to-dot`)
  - `TopologyTestDriver` and live `run-streams-poll-cycle` (`Consumer` → Topology → `Producer`)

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
