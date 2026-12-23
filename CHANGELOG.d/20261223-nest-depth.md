### Fixed

* Reject a `.sn` tree deeper than 512 levels with `SYN_NEST_DEPTH`, so deep input no longer stops `srx-sn` with a stack overflow.

### Changed

* Increase the `srx-sn` worker thread stack from 8 MiB to 64 MiB, so the CLI accepts trees up to the 512-level limit in debug builds.
