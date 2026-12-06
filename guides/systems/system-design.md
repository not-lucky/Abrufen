# Subject Guide: System Design

Authoring guide for System Design and Distributed Systems decks (`decks/systems/<topic>.yaml`, `topic.id: sys.<slug>`). System Design cards must avoid vague buzzwords ("add a load balancer for scalability") and instead drill **quantitative numbers, concrete trade-offs, protocol mechanics, and failure modes**.

---

## 1. Core Deck Structure & Target Mix (20–35 Cards per Topic)

For any System Design topic (e.g., Caching, Sharding, Messaging, or a full system like URL Shortener / News Feed / Rate Limiter), distribute cards across these 8 dimensions:

| # | Dimension | Preferred Card Types | What Must Be Tested |
| --- | --- | --- | --- |
| 1 | **Requirements & Bottlenecks** | `basic`, `mcq` | Functional vs. non-functional requirements (latency SLOs, availability nines, consistency model, read:write ratio) and which single constraint drives architecture. |
| 2 | **Back-of-the-Envelope Capacity Math** | `cloze`, `basic` | QPS, peak-to-average multiplier (2–5×), storage per day/year, bandwidth (MB/s), memory for 80/20 cache rule, and latency numbers every engineer should know. |
| 3 | **Read & Write Scaling** | `comparison`, `basic` | Read replicas, CDN, caching, materialized views (read-heavy) vs. LSM-trees, sharding, write-ahead logs, async queues, batching (write-heavy). |
| 4 | **Caching Strategies & Invalidation** | `comparison`, `cloze`, `mcq` | Cache-Aside vs. Read-Through vs. Write-Through vs. Write-Back; eviction (LRU/LFU/TinyLFU); stampede/thundering herd, penetration, avalanche, and stale-write races. |
| 5 | **Partitioning / Sharding & Consistent Hashing** | `basic`, `cloze`, `mcq` | Hash vs. range vs. directory partitioning; hot-key mitigation (salting, split ranges); consistent hashing ring + virtual nodes (rebalancing $K/N$ keys vs. $(N-1)/N$). |
| 6 | **Replication & CAP / PACELC** | `comparison`, `mcq`, `basic` | Single-leader, multi-leader, leaderless (quorum $W + R > N$); sync vs. async replication lag; read-your-writes / monotonic reads; CAP during partitions & PACELC in normal operation. |
| 7 | **Queues, Backpressure & Idempotency** | `basic`, `cloze`, `mcq` | At-most-once vs. at-least-once vs. exactly-once (actually at-least-once + idempotent consumer); idempotency keys, dead-letter queues (DLQ), transactional outbox, backpressure/load shedding. |
| 8 | **Failure Modes & Operational Resilience** | `mcq`, `basic`, `comparison` | Cascading failures, retry storms (exponential backoff + jitter), circuit breakers, split-brain (fencing tokens), thundering herd, gray failures. |

---

## 2. Must-Drill Quantitative Anchors (`cloze` & `basic`)

Drill these orders of magnitude so back-of-the-envelope calculations are instant:

### Time & Throughput Shortcuts
- $1\text{ day} = 86{,}400\text{ s} \approx 10^5\text{ s}$ (so $100\text{M}$ requests/day $\approx 1{,}150\text{ QPS} \approx 1\text{K QPS}$).
- $1\text{ year} \approx 3.15 \times 10^7\text{ s}$.
- Availability nines: `99.9%` = **8.76 hours/yr** downtime; `99.99%` = **52.6 min/yr**; `99.999%` = **5.26 min/yr**.

### Latency Hierarchy (Order of Magnitude)
- L1 cache: ~1 ns | RAM access: ~100 ns | NVMe SSD random read: ~100 $\mu$s
- Same-AZ network RTT: ~0.5 ms | Cross-region RTT (US coast-to-coast): ~40–80 ms | Intercontinental RTT: ~150 ms
- Single-node benchmarks (ballpark): Redis ~100K ops/s; Postgres OLTP ~5K–20K QPS; Kafka partition ~100K+ msg/s.

---

## 3. High-Signal Mechanism Cards to Author

### Caching Failure Modes (Distinguish All Three!)
Never conflate these—make a `comparison` + `mcq` set:
- **Cache Penetration:** Queries for keys that **never exist** in DB bypass cache every time → fix with **Bloom filter** or caching null/sentinel values with short TTL.
- **Cache Stampede (Thundering Herd / Dogpile):** A single hot key expires and thousands of concurrent requests hit the DB simultaneously → fix with **singleflight / mutex coalescing**, probabilistic early expiration, or background refresh.
- **Cache Avalanche:** Many keys expire at the same instant (or a cache node dies) → fix with **TTL jitter**, tiered caches, and circuit breakers.

### Consistent Hashing & Virtual Nodes
- **Why naive `hash(key) % N` fails:** Changing $N \to N+1$ remaps almost all keys ($\approx \frac{N-1}{N}$), causing a massive cache miss storm or terabyte resharding.
- **Consistent hashing ring:** Adding/removing a node only remaps $\approx K/N$ keys (the predecessor arc).
- **Why virtual nodes (vnodes) are mandatory:** Without vnodes, physical nodes cluster unevenly on the hash ring (skewed load) and a failed node dumps 100% of its traffic onto a single neighbor. With 100–200 vnodes per node, load variance drops to $< 5\%$ and failure load spreads across all remaining nodes.

### Replication, Quorums & CAP / PACELC
- **Quorum math:** With $N$ replicas, write quorum $W$, read quorum $R$: setting **$W + R > N$** guarantees overlap between the latest write set and any read set.
  - **Subtlety (`mcq` trap):** $W + R > N$ alone does **not** guarantee linearizability! Sloppy quorums, hinted handoff, concurrent writes with unsynchronized clocks, or failed partial writes can still return stale data without read-repair/version vectors or consensus.
- **PACELC over CAP:** CAP only speaks to network partitions (P: Availability vs. Consistency). PACELC adds the **Else** branch (normal operation without partitions): **Latency vs. Consistency** (e.g., DynamoDB/Cassandra = PA/EL; Spanner/HBase/Raft = PC/EC).
- **Split-brain & fencing tokens:** If a lease-holding leader pauses (e.g., GC pause) and a new leader is elected, the old leader can wake up and issue stale writes. Storage must reject any write with a **monotonically increasing fencing token** lower than the highest token already seen.

### Queues, Outbox & Idempotency
- **Dual-write bug:** Writing to Postgres *and* publishing to Kafka in application code is non-atomic—a crash between the two leaves DB and stream permanently out of sync.
- **Fix:** **Transactional Outbox Pattern** (write business row + outbox event in the same local DB transaction; a CDC/poller relays the outbox to the broker) + **idempotent consumer** (dedup table / unique constraint on `event_id` or idempotency key).
- **Retry storms:** Synchronized retries from failed clients multiply traffic on an already struggling service. Fix: **exponential backoff with full jitter** + retry budgets + circuit breakers.

---

## 4. Recommended `comparison` & `mcq` Matrices

System Design decks shine with `comparison` and scenario-based `mcq` cards:

| Comparison Matrix | Items to Compare | Criteria Rows |
| --- | --- | --- |
| **Caching Write Policies** | Cache-Aside, Write-Through, Write-Back (Write-Behind) | Write latency, Read-miss penalty, Data-loss risk on crash, Consistency with DB, Best workload |
| **Partitioning Strategies** | Hash Partitioning, Range Partitioning, Directory/Lookup | Range queries, Hot-spot risk, Rebalancing complexity, Cross-shard joins |
| **SQL vs. NoSQL Engines** | Relational (B-Tree), Wide-Column (LSM), Document, Key-Value | Write throughput, Read amplification, ACID transactions, Schema flexibility, Ideal use case |
| **Streaming vs. Task Queues** | Kafka (Log-based) vs. RabbitMQ/SQS (Broker-based) | Message retention/replay, Ordering scope, Consumer fan-out, Per-message ack/routing |
| **Real-Time Push** | Short Polling, Long Polling, SSE, WebSockets | Directionality, Protocol overhead, Proxy/firewall friendliness, Best use case |
| **Rate-Limiting Algorithms** | Token Bucket, Leaky Bucket, Fixed Window, Sliding Window Log/Counter | Burst handling, Boundary spike bug?, Memory per user, Typical use |

### `mcq` Scenario Design Rules
- Anchor every `mcq` in a **concrete workload** (e.g., *"A global payment ledger with 5K writes/s requires zero lost transactions and strict balance invariants..."*) rather than abstract textbook trivia.
- Always explain *why* each distractor fails under that specific workload in `options[].why`.
- Never use positional phrasing (`"All of the above"`, `"Both A and B"`) when `shuffle: true` (`W001`).
