//! End-to-end contract tests for `sn-bridge` (`specs/abi.md` §1–3, `features/interop.md` §3).

use sn_bridge::codegen;
use sn_bridge::runtime::{
    self, BackendRoute, BridgeStatus, BufferEditOp, FLAG_SECRET_IN_ARENA, FoundationHost,
    MAX_BATCH_OPS, ParseDelta, PolicyRequest, StreamFrameMeta, SyntaxSpan, TxBatchHeader,
};
use sn_bridge::schema::{
    self, BridgeCrate, BridgeOpSpec, BridgeParam, PodField, PodStructSpec, PodTy, SRX_ABI_VERSION,
};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir =
        std::env::temp_dir().join(format!("sn-bridge-{label}-{}-{nanos}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn detect_c11_cc() -> Option<(String, bool)> {
    if let Ok(explicit) = std::env::var("SRX_SN_CC")
        && !explicit.trim().is_empty()
    {
        let bin = explicit.trim().to_owned();
        let lower = bin.to_ascii_lowercase();
        return Some((bin, lower == "cl" || lower.ends_with("cl.exe")));
    }
    if cfg!(target_env = "msvc") && Command::new("cl").output().is_ok() {
        return Some(("cl".to_owned(), true));
    }
    for cand in ["clang", "gcc", "cc"] {
        if Command::new(cand).arg("--version").output().is_ok() {
            return Some((cand.to_owned(), false));
        }
    }
    None
}

#[test]
fn all_five_canonical_seams_emit_valid_sn_c11_headers_and_compile_strict_c11() -> Result<(), String>
{
    let seams = schema::canonical_seams();
    assert_eq!(seams.len(), 5);
    let dir = temp_dir("all-seams");
    let mut includes = String::new();

    for spec in &seams {
        let emitted = codegen::emit_seam(spec).map_err(|e| e.join("; "))?;
        let ast =
            srx_sn::frontend::parse_module(&format!("{}.sn", spec.seam_name), &emitted.sn_source)
                .map_err(|e| format!("parse {}.sn failed: {e:?}", spec.seam_name))?;
        let _formatted = srx_sn::frontend::format_module(&ast);
        let ir = srx_sn::check_source(&format!("{}.sn", spec.seam_name), &emitted.sn_source)
            .map_err(|e| format!("check {}.sn failed: {e:?}", spec.seam_name))?;
        let _c11 = srx_sn::c11::emit_c11(&ir, spec.seam_name)
            .map_err(|e| format!("emit_c11 {} failed: {e:?}", spec.seam_name))?;

        assert!(emitted.c11_header.contains("#define SRX_ABI_VERSION 1u"));
        assert!(emitted.c11_header.contains("_Static_assert(sizeof("));
        assert!(emitted.c11_header.contains("_Static_assert(offsetof("));
        assert!(emitted.rust_host_stub.contains("catch_unwind"));
        assert!(emitted.rust_host_stub.contains(spec.kind.env_key()));

        codegen::write_emitted_seam(&emitted, &dir)?;
        includes.push_str(&format!("#include \"abi/{}.h\"\n", spec.seam_name));
    }

    if let Some((cc, is_msvc)) = detect_c11_cc() {
        let tu = dir.join("verify_all.c");
        let obj = dir.join(if is_msvc {
            "verify_all.obj"
        } else {
            "verify_all.o"
        });
        let c_body = format!(
            "{includes}\nint srx_bridge_verify_dummy(void) {{ return (int)SRX_ABI_VERSION; }}\n"
        );
        fs::write(&tu, c_body).map_err(|e| format!("write verify_all.c: {e}"))?;
        let mut cmd = Command::new(&cc);
        if is_msvc {
            cmd.args(["/nologo", "/std:c11", "/W4", "/WX", "/permissive-", "/c"])
                .arg(format!("/I{}", dir.display()))
                .arg(&tu)
                .arg(format!("/Fo:{}", obj.display()));
        } else {
            cmd.args([
                "-std=c11",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-c",
            ])
            .arg("-I")
            .arg(&dir)
            .arg(&tu)
            .arg("-o")
            .arg(&obj);
        }
        let out = cmd.output().map_err(|e| format!("spawn {cc}: {e}"))?;
        assert!(
            out.status.success(),
            "strict C11 header check failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn granularity_linter_rejects_prohibited_fine_grained_and_secret_patterns() {
    let mut bad = schema::canonical_seams()[0].clone();
    bad.ops.push(BridgeOpSpec {
        name: "ropey_char_at",
        params: vec![BridgeParam {
            name: "ptr",
            sn_ty: "U64",
            c_ty: "uint8_t *",
            rust_ty: "*mut u8",
        }],
        ret_sn: "Secret<U64>",
        ret_c: "uint64_t",
        ret_rust: "u64",
        effects: vec![],
        is_batched: false,
    });
    bad.structs.push(PodStructSpec {
        name: "BadSecretCarrier",
        fields: vec![PodField {
            name: "secret_bytes",
            ty: PodTy::U64,
        }],
    });
    let errs = schema::validate_seam_spec(&bad).err().unwrap_or_default();
    assert!(errs.iter().any(|e| e.contains("coarse-grained")));
    assert!(errs.iter().any(|e| e.contains("char_at")));
    assert!(errs.iter().any(|e| e.contains("raw pointer")));
    assert!(errs.iter().any(|e| e.contains("Secret<T>")));
    assert!(errs.iter().any(|e| e.contains("plaintext secret")));
}

#[test]
fn runtime_catch_unwind_aba_handles_draining_quarantine_and_secret_denial() -> Result<(), String> {
    assert_eq!(
        runtime::dispatch_checked(SRX_ABI_VERSION + 1, || Ok(1u32)),
        Err(BridgeStatus::AbiMismatch)
    );
    assert_eq!(
        runtime::dispatch_checked(SRX_ABI_VERSION, || -> Result<u32, BridgeStatus> {
            panic!("simulated host panic")
        }),
        Err(BridgeStatus::PanicCaught)
    );

    let mut host = FoundationHost::<4>::new();

    // BufferHandle batch edits + stale handle rejection.
    let buf = host.open_buffer().map_err(|e| format!("{e:?}"))?;
    let vp = host
        .apply_edit_batch(
            buf,
            &[
                BufferEditOp {
                    start_byte: 0,
                    end_byte: 0,
                    text_offset: 0,
                    text_len: 12,
                },
                BufferEditOp {
                    start_byte: 0,
                    end_byte: 2,
                    text_offset: 12,
                    text_len: 4,
                },
            ],
        )
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(vp.byte_len, 14);
    assert_eq!(vp.line_count, 2);
    host.close_buffer(buf).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        host.apply_edit_batch(buf, &[]),
        Err(BridgeStatus::StaleGeneration)
    );

    // ParseHandle incremental spans.
    let parser = host.open_parser().map_err(|e| format!("{e:?}"))?;
    let mut spans = [SyntaxSpan {
        start_byte: 0,
        end_byte: 0,
        kind_id: 0,
        flags: 0,
    }; 4];
    let n = host
        .parse_delta_batch(
            parser,
            &[ParseDelta {
                edit_start: 5,
                old_end: 8,
                new_end: 15,
                reserved: 0,
            }],
            &mut spans,
        )
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(n, 1);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 15);
    host.close_parser(parser).map_err(|e| format!("{e:?}"))?;

    // PolicyBatch 64-bit allow mask + BatchTooLarge cap.
    let pol = host
        .eval_policy_batch(&[
            PolicyRequest {
                principal_id: 1,
                action_id: 2,
                resource_id: 3,
                context_hash: 0,
            },
            PolicyRequest {
                principal_id: 0,
                action_id: 2,
                resource_id: 3,
                context_hash: 0,
            },
            PolicyRequest {
                principal_id: 7,
                action_id: 8,
                resource_id: 9,
                context_hash: 0,
            },
        ])
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(pol.evaluated, 3);
    assert_eq!(pol.allow_mask_lo, 0b101);
    let too_many = vec![
        PolicyRequest {
            principal_id: 1,
            action_id: 1,
            resource_id: 1,
            context_hash: 0,
        };
        MAX_BATCH_OPS + 1
    ];
    assert_eq!(
        host.eval_policy_batch(&too_many),
        Err(BridgeStatus::BatchTooLarge)
    );

    // Storage doc tx commit.
    let doc = host.open_doc().map_err(|e| format!("{e:?}"))?;
    let c1 = host
        .commit_tx_batch(
            doc,
            TxBatchHeader {
                tx_id: 1,
                op_count: 5,
                schema_version: 1,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(c1.revision, 1);
    assert_eq!(c1.applied_ops, 5);
    host.close_doc(doc).map_err(|e| format!("{e:?}"))?;

    // StreamFrame Draining quarantine + SecretDenied + ABA rejection.
    let stream = host.open_stream().map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        host.submit_stream_frame(StreamFrameMeta {
            lease_raw: stream.raw(),
            stream_id: 1,
            payload_len: 32,
            flags: FLAG_SECRET_IN_ARENA,
            epoch: 1,
        }),
        Err(BridgeStatus::SecretDenied)
    );
    let sent = host
        .submit_stream_frame(StreamFrameMeta {
            lease_raw: stream.raw(),
            stream_id: 1,
            payload_len: 64,
            flags: 0,
            epoch: 1,
        })
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(sent, 64);
    host.begin_stream_drain(stream)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        host.submit_stream_frame(StreamFrameMeta {
            lease_raw: stream.raw(),
            stream_id: 1,
            payload_len: 8,
            flags: 0,
            epoch: 1,
        }),
        Err(BridgeStatus::InvalidHandle)
    );
    host.complete_stream_drain(stream)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        host.submit_stream_frame(StreamFrameMeta {
            lease_raw: stream.raw(),
            stream_id: 1,
            payload_len: 8,
            flags: 0,
            epoch: 1,
        }),
        Err(BridgeStatus::StaleGeneration)
    );
    Ok(())
}

#[test]
fn rollback_switch_and_n_minus_1_additive_schema_decoding() -> Result<(), String> {
    assert_eq!(runtime::parse_backend_route("rust"), Ok(BackendRoute::Rust));
    assert_eq!(runtime::parse_backend_route("sn"), Ok(BackendRoute::Sn));
    assert_eq!(
        runtime::parse_backend_route("wasm"),
        Err(BridgeStatus::InvalidRoute)
    );
    assert_eq!(BridgeCrate::Ropey.env_key(), "SRX_BACKEND_ROPEY");
    assert_eq!(BridgeCrate::TreeSitter.env_key(), "SRX_BACKEND_TREE_SITTER");

    let env = runtime::decode_additive_envelope(
        "schema_version = 1\nname = demo\nfuture_field = preserved\n",
        &["name"],
        1,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(env.schema_version, 1);
    assert_eq!(
        env.known_fields.get("name").map(String::as_str),
        Some("demo")
    );
    assert_eq!(
        env.unknown_additive_fields
            .get("future_field")
            .map(String::as_str),
        Some("preserved")
    );
    assert_eq!(
        runtime::decode_additive_envelope("schema_version = 2\n", &[], 1),
        Err(BridgeStatus::SchemaUnsupported)
    );
    assert_eq!(
        runtime::decode_additive_envelope("name = missing_ver\n", &["name"], 1),
        Err(BridgeStatus::SchemaUnsupported)
    );
    Ok(())
}

#[test]
fn cli_binary_list_check_and_emit_roundtrip() -> Result<(), String> {
    let bin = env!("CARGO_BIN_EXE_sn-bridge");
    let ver = Command::new(bin)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(ver.status.success());
    assert!(
        String::from_utf8_lossy(&ver.stdout)
            .contains(&format!("sn-bridge {}", env!("CARGO_PKG_VERSION")))
    );

    let list = Command::new(bin)
        .arg("list")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("ropey_buffer"));
    assert!(list_out.contains("transport_stream"));

    let check = Command::new(bin)
        .arg("check")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(check.status.success());

    let dir = temp_dir("cli-emit");
    let emit = Command::new(bin)
        .args(["emit", "--seam", "all", "--out-dir"])
        .arg(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        emit.status.success(),
        "emit failed: {}",
        String::from_utf8_lossy(&emit.stderr)
    );
    for spec in schema::canonical_seams() {
        assert!(dir.join(format!("{}.sn", spec.seam_name)).is_file());
        assert!(
            dir.join("abi")
                .join(format!("{}.h", spec.seam_name))
                .is_file()
        );
        assert!(dir.join(format!("{}_host.rs", spec.seam_name)).is_file());
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
