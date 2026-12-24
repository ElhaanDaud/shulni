### Fixed

* Resolve a call in `sn-verify` only by its exact callee name. A call to an extern or an effectful function no longer takes the return bound, `ensures` facts, or return type of a different function whose name ends with the callee name.
