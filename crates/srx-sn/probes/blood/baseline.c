/*
 * G0 Blood effect-overhead ISO C11 baseline (`design/shulini.md` section 10).
 * Strict ISO C11: compile with -std=c11 -pedantic-errors -Werror -ffp-contract=off.
 */

#include <stddef.h>
#include <stdint.h>

typedef uint64_t (*srx_blood_handler_fn)(uint64_t acc, uint64_t step);

static uint64_t srx_blood_mix_add(uint64_t acc, uint64_t step) {
    uint64_t v = acc + (step * 11400714819323198485ull) + 1u;
    return v ^ (v >> 17u);
}

static uint64_t srx_blood_mix_rot(uint64_t acc, uint64_t step) {
    uint64_t v = acc ^ (step + 0x9e3779b97f4a7c15ull);
    return (v << 13u) | (v >> 51u);
}

static uint64_t srx_blood_mix_fold(uint64_t acc, uint64_t step) {
    uint64_t v = acc + ((step ^ 0xbf58476d1ce4e5b9ull) * 0x94d049bb133111ebull);
    return v ^ (v >> 31u);
}

uint64_t srx_blood_baseline_run(uint32_t rounds, uint64_t seed) {
    static const srx_blood_handler_fn table[3] = {
        srx_blood_mix_add,
        srx_blood_mix_rot,
        srx_blood_mix_fold
    };
    uint64_t acc = seed;
    uint32_t i = 0u;
    for (i = 0u; i < rounds; ++i) {
        size_t slot = (size_t)(i % 3u);
        acc = table[slot](acc, (uint64_t)i + 1u);
    }
    return acc;
}

#ifdef SRX_BLOOD_STANDALONE
#include <stdio.h>

int main(void) {
    uint64_t first = srx_blood_baseline_run(100000u, 0x243f6a8885a308d3ull);
    uint64_t second = srx_blood_baseline_run(100000u, 0x243f6a8885a308d3ull);
    if (first == 0u || first != second) {
        fprintf(stderr, "blood baseline checksum check failed\n");
        return 1;
    }
    printf("blood baseline ok: checksum=0x%016llx rounds=100000\n",
           (unsigned long long)first);
    return 0;
}
#endif
