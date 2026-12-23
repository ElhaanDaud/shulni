### Fixed

* Stop new generic instances at the first of two limits, and report only that limit.
* Use `GEN_MONO_BUDGET` for more than `4096` generic instances in one file or merged package build.
* Use `GEN_MONO_TYPE_SIZE` for a generic instance or written builtin generic type with a mangled name longer than `1024` bytes.
* Report `GEN_MONO_DEPTH` once for each file or merged package build.
