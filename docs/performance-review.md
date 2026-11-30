# Performance review guide

Choose a workload and measurable target before optimizing. Use the
[performance sketch](../templates/performance-sketch.md) to record assumptions.

## Workload and hot path

Name the entry point, steady-state and peak loads, and primary target: tail
latency, throughput, memory, or queue depth. Identify the path expected to
dominate cost.

## Napkin math

Estimate throughput/storage and split the latency budget using explicit units.
Include item size, request rate, retention, batching, and round trips.

Example: `1 KB/event × 50,000 events/s ≈ 50 MB/s ≈ 4.3 TB/day`, before
replication and retention multipliers.

## Resource sketch: network, disk, memory, CPU

| Resource | Record |
| --- | --- |
| Network | Bytes per request, round trips, p95/p99 latency |
| Disk | Read/write volume, sync frequency, stall tolerance |
| Memory | Working set, cache fit, queue residency, peak bytes |
| CPU | Operations/scans per item and work per batch |

Check each resource's bandwidth and latency; name the actual bottleneck.

## Cost × frequency ranking

Rank the top three operations by local cost multiplied by frequency. Explain
why expensive but infrequent work can wait.

## Control plane vs data plane

Separate rare coordination/reconfiguration from per-request work. Check whether
logging, metadata lookup, allocation, or flexible dispatch adds avoidable cost
to the hot path.

## Batching, limits, queues, and backpressure

Give every queue a bound, every batch a size/flush trigger, and every overload
path a response. Include backlog growth and added latency in the estimate.

## CPU predictability and compiler luck

Inspect memory access, branches, allocations, and per-item call overhead.
Use straightforward batch loops where they fit; measure whether abstractions
or dispatch affect the chosen workload.

## Measurement and validation

Test the dominant hypothesis with representative load, profiles, counters, or
benchmarks. Compare throughput, tail latency, queue depth, memory, and CPU time
with the estimate. Revise the design when the measured bottleneck differs.
