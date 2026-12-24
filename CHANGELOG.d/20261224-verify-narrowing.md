### Fixed

* Model an implicit integer narrowing, a sign change, and integer overflow at a typed `let`, an assignment, a compound assignment, and an `ensures` result in `sn-verify` as modulo `2^N` wraparound. The old model clipped the interval to the type range and kept the source alias, so `sn-verify` reported `proved` for false contracts.
