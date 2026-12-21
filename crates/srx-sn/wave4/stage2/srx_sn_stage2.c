/*
 * Wave 4 G8 Stage 2 unified 5-module driver (strict ISO C11).
 * Links lexer.o + parser.o + checker.o + emitter.o + cas.o into one binary
 * and exercises cross-module ABI integration plus G15 edit-CAS lease checks.
 */

#include "cas.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Cross-module Stage 2 prototypes (avoid duplicate srx_slice_t header includes). */
extern uint64_t sn_lex_poly131_step(uint64_t sn_v_acc, uint8_t sn_v_byte);
extern uint8_t sn_lex_is_forbidden_kw(uint32_t sn_v_len, uint64_t sn_v_poly);
extern uint16_t sn_parse_effect_bit(uint8_t sn_v_eff_ord);
extern uint32_t sn_chk_effect_bit(uint32_t sn_v_len, uint64_t sn_v_poly);
extern uint32_t sn_chk_validate_call(
    uint32_t sn_v_caller_effects,
    uint32_t sn_v_callee_effects,
    uint8_t sn_v_in_cycle);
extern uint32_t sn_emit_align_up(uint32_t sn_v_offset, uint32_t sn_v_align);
extern uint32_t sn_emit_validate_fn_lowering(
    uint8_t sn_v_is_crypto_leaf,
    uint32_t sn_v_switch_cases,
    uint32_t sn_v_block_depth,
    uint32_t sn_v_abi_version,
    uint8_t sn_v_has_secret_field);

_Static_assert(SRX_ABI_VERSION == 1u, "SRX_ABI_VERSION mismatch");
_Static_assert(sizeof(srx_CasLeasePod_t) == 40u, "CasLeasePod size");
_Static_assert(sizeof(srx_CasBatchPod_t) == 24u, "CasBatchPod size");
_Static_assert(sizeof(srx_CasDiagPolicyPod_t) == 8u, "CasDiagPolicyPod size");

static uint64_t poly131_bytes(const uint8_t *bytes, size_t len) {
    uint64_t acc = 0u;
    size_t i = 0u;
    for (i = 0u; i < len; ++i) {
        acc = sn_lex_poly131_step(acc, bytes[i]);
    }
    return acc;
}

static uint8_t *read_file_bytes(const char *path, size_t *out_len) {
    FILE *fp = fopen(path, "rb");
    uint8_t *buf = NULL;
    size_t cap = 4096u;
    size_t len = 0u;
    if (fp == NULL) return NULL;
    buf = (uint8_t *)malloc(cap + 1u);
    if (buf == NULL) {
        fclose(fp);
        return NULL;
    }
    for (;;) {
        size_t avail = cap - len;
        size_t got = 0u;
        if (avail == 0u) {
            uint8_t *grown = NULL;
            cap *= 2u;
            grown = (uint8_t *)realloc(buf, cap + 1u);
            if (grown == NULL) {
                free(buf);
                fclose(fp);
                return NULL;
            }
            buf = grown;
            avail = cap - len;
        }
        got = fread(buf + len, 1u, avail, fp);
        len += got;
        if (got < avail) {
            if (ferror(fp)) {
                free(buf);
                fclose(fp);
                return NULL;
            }
            break;
        }
    }
    fclose(fp);
    buf[len] = 0u;
    *out_len = len;
    return buf;
}

static int run_self_tests(void) {
    srx_CasLeasePod_t lease;
    srx_CasDiagPolicyPod_t pol;
    uint64_t io_poly = 0u;
    uint64_t async_poly = 0u;
    uint32_t chk_io = 0u;
    uint16_t parse_io = 0u;

    /* 1. cas.sn batch and cache caps. */
    if (sn_cas_max_batch_fns() != 4u || sn_cas_max_cache_bytes() != 52428800ull) {
        fprintf(stderr, "cas cap constants mismatch\n");
        return 1;
    }
    if (sn_cas_validate_batch_len(4u) != SRX_CASSTATUS_CASOK
        || sn_cas_validate_batch_len(5u) != SRX_CASSTATUS_CASSPLITREQUIRED
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSPLITREQUIRED) != 2u) {
        fprintf(stderr, "cas batch length guard mismatch\n");
        return 1;
    }
    if (!sn_cas_needs_eviction(52428801ull, 52428800ull)
        || sn_cas_needs_eviction(52428800ull, 52428800ull)
        || sn_cas_evict_bytes(100u, 30u) != 70u
        || sn_cas_evict_bytes(30u, 100u) != 0u) {
        fprintf(stderr, "cas eviction arithmetic mismatch\n");
        return 1;
    }

    /* 2. All 4 stale-lease checks and exit code mapping. */
    lease.prompt_epoch = 7u;
    lease.fn_index = 3u;
    lease.pad0 = 0u;
    lease.body_hash64 = 111u;
    lease.sig_hash64 = 222u;
    lease.file_hash64 = 333u;
    if (sn_cas_check_lease(lease, 7u, 111u, 222u, 333u) != SRX_CASSTATUS_CASOK
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASOK) != 0u
        || sn_cas_check_lease(lease, 8u, 111u, 222u, 333u) != SRX_CASSTATUS_CASSTALEEPOCH
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSTALEEPOCH) != 2u
        || sn_cas_check_lease(lease, 7u, 999u, 222u, 333u) != SRX_CASSTATUS_CASSTALEBODYHASH
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSTALEBODYHASH) != 2u
        || sn_cas_check_lease(lease, 7u, 111u, 999u, 333u) != SRX_CASSTATUS_CASSTALESIGHASH
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSTALESIGHASH) != 2u
        || sn_cas_check_lease(lease, 7u, 111u, 222u, 999u) != SRX_CASSTATUS_CASSTALEFILEHASH
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSTALEFILEHASH) != 2u
        || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASCACHEEVICTNEEDED) != 1u) {
        fprintf(stderr, "cas lease check mismatch\n");
        return 1;
    }

    /* 3. All 6 CasFixKind safety policies + unknown fail-closed default. */
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXMECHANICAL);
    if (!pol.auto_fixable || pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXSIGNATUREWIDENING);
    if (pol.auto_fixable || !pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXCAPABILITYCHANGE);
    if (pol.auto_fixable || !pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXPQCUNSAFE);
    if (pol.auto_fixable || !pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXSTALEHANDLE);
    if (pol.auto_fixable || pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(SRX_CASFIXKIND_FIXSPLITREQUIRED);
    if (pol.auto_fixable || pol.requires_human_approval) return 1;
    pol = sn_cas_fix_policy(99u);
    if (pol.auto_fixable || !pol.requires_human_approval) return 1;

    /* 4. Cross-module 5-object ABI integration (lexer + parser + checker + emitter + cas). */
    async_poly = poly131_bytes((const uint8_t *)"async", 5u);
    if (!sn_lex_is_forbidden_kw(5u, async_poly)) {
        fprintf(stderr, "cross-module lexer check failed\n");
        return 1;
    }
    io_poly = poly131_bytes((const uint8_t *)"Io", 2u);
    parse_io = sn_parse_effect_bit(3u);
    chk_io = sn_chk_effect_bit(2u, io_poly);
    if ((uint32_t)parse_io != chk_io || chk_io != 8u) {
        fprintf(stderr, "cross-module parser/checker Io bit mismatch: parse=%u chk=%u\n",
                (unsigned)parse_io, chk_io);
        return 1;
    }
    if (sn_chk_validate_call(0u, chk_io, 0u) == 0u || sn_chk_validate_call(chk_io, chk_io, 0u) != 0u) {
        fprintf(stderr, "cross-module checker call check failed\n");
        return 1;
    }
    if (sn_emit_align_up(10u, 8u) != 16u
        || sn_emit_validate_fn_lowering(0u, 16u, 8u, SRX_ABI_VERSION, 0u) != 0u) {
        fprintf(stderr, "cross-module emitter check failed\n");
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    int argi = 1;
    uint32_t leases = 0u;
    if (run_self_tests() != 0) {
        return 1;
    }
    for (argi = 1; argi < argc; ++argi) {
        size_t len = 0u;
        uint8_t *bytes = read_file_bytes(argv[argi], &len);
        uint64_t h = 0u;
        srx_CasLeasePod_t lease;
        if (bytes == NULL) {
            fprintf(stderr, "srx-sn-stage2: failed reading %s\n", argv[argi]);
            return 1;
        }
        h = poly131_bytes(bytes, len);
        free(bytes);
        lease.prompt_epoch = 1u;
        lease.fn_index = leases;
        lease.pad0 = 0u;
        lease.body_hash64 = h;
        lease.sig_hash64 = h;
        lease.file_hash64 = h;
        if (sn_cas_check_lease(lease, 1u, h, h, h) != SRX_CASSTATUS_CASOK
            || sn_cas_check_lease(lease, 1u, h, h, h ^ 1u) != SRX_CASSTATUS_CASSTALEFILEHASH
            || sn_cas_exit_code_for_status(SRX_CASSTATUS_CASSTALEFILEHASH) != 2u
            || sn_emit_validate_fn_lowering(0u, 0u, 1u, SRX_ABI_VERSION, 0u) != 0u) {
            fprintf(stderr, "srx-sn-stage2: lease verification failed on %s\n", argv[argi]);
            return 1;
        }
        leases += 1u;
    }
    printf("srx-sn-stage2 linked ok: modules=5 files=%d leases=%u\n", argc - 1, leases);
    return 0;
}
