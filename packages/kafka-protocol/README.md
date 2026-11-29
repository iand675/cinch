# `kafka/protocol`

Pure-Cinch Apache Kafka wire protocol implementation (204 modules, zero external C link dependencies).

## What is included

- **Wire Primitives & Codecs** (`Kafka.Protocol.Primitives`, `Kafka.Protocol.Wire`, `Kafka.Protocol.Wire.Primitives`, `Kafka.Protocol.Message`):
  - `%1`-linear `Data.BytesBuilder` encoder and bounds-checked cursor decoder
  - Big-endian fixed integers, signed/unsigned LEB128 varints & ZigZag encoding, nullable/compact strings, nullable/compact bytes, compact arrays, UUIDs, tagged field sections, and versioned request/response header framing (including the `ApiVersionsResponse` v0 rule)
- **All 189 Apache Kafka Protocol Schemas** (`Kafka.Protocol.Generated.*`, `Kafka.Protocol.ApiVersions`):
  - Generated deterministically from `data/kafka-protocol-schemas/*.json` via `python3 tools/gen_kafka_protocol.py`
- **API Version Negotiation** (`Kafka.Protocol.VersionNegotiation`):
  - Intersects client-supported ranges with broker `ApiVersionsResponse` ranges
- **CRC-32C (Castagnoli)** (`Kafka.Protocol.Crc32c`):
  - Delegates to stdlib `Text.Crc32` with polynomial `0x82F63B78`
- **Pure-Cinch Compression Codecs** (`Kafka.Protocol.Compression.*`):
  - `NoCompression`, `Gzip` (via stdlib `Text.Gzip`), `Snappy` (block + xerial framing), `Lz4` (LZ4 Frame + xxHash32), and `Zstd` (RFC 8878 frame + xxHash64)
- **RecordBatch v2** (`Kafka.Protocol.RecordBatch`):
  - Full v2 batch framing, CRC-32C verification, transparent 5-codec compression/decompression, multi-batch `FetchResponse` decoding, and transactional control record markers

## Usage

Add `kafka/protocol` to your `.cinchpkg` dependencies:

```json
{
  "dependencies": [
    { "name": "kafka/protocol", "source": "path", "path": "../kafka-protocol" }
  ]
}
```

Then install and import the facade:

```sh
cinch pkg install
```

```cinch
import Kafka.Protocol
```

## Regenerating protocol modules

```sh
python3 tools/gen_kafka_protocol.py
```

## Testing

```sh
cp tests/TestProtocol.cinch ./TestProtocol.cinch
cinch run ./TestProtocol.cinch
rm -f ./TestProtocol.cinch
```
