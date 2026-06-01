//! Integration test for the EIP-7990 RUNCODE (0xF6) opcode.
//!
//! Executes an in-memory program through RUNCODE and checks it runs natively in
//! the caller's context. The inner program is the verbatim output of pydefi's
//! ProgramContext (embed_and_load → data section + CODECOPY → RETURN), so this
//! also confirms CODECOPY inside a RUNCODE frame addresses the in-memory blob.

use primitives::{hardfork::SpecId, Bytes};
use revm::{
    context::TxEnv,
    database::BenchmarkDB,
    state::Bytecode,
    Context, ExecuteEvm, MainBuilder, MainContext,
};

/// Wrap `program` in a RUNCODE prologue: CODECOPY it into memory at 0x40,
/// RUNCODE it (no args, all gas), and return the 32 bytes it wrote to mem[0:32].
fn runcode_wrap(program: &[u8]) -> Vec<u8> {
    let ll = program.len() as u8;
    let mut code = vec![
        0x60, ll, 0x60, 0x1b, 0x60, 0x40, 0x39, // CODECOPY program -> mem[0x40]
        0x60, 0x20, 0x60, 0x00, // retLength, retOffset
        0x60, 0x00, 0x60, 0x00, // argsLength, argsOffset
        0x60, ll, 0x60, 0x40, // codeLength, codeOffset
        0x5a, 0xf6, 0x50, // GAS, RUNCODE, POP
        0x60, 0x20, 0x60, 0x00, 0xf3, // RETURN mem[0:32]
    ];
    assert_eq!(code.len(), 0x1b);
    code.extend_from_slice(program);
    code
}

#[test]
fn test_runcode_executes_inmemory_pydefi_program() {
    // pydefi: prog.embed_and_load(1..=32); prog.return_(buf, 32)
    //   -> 60 20 / 61 000b / 5f / 39 (CODECOPY) / 60 20 / 5f / f3 / <1..32>
    let mut inner: Vec<u8> = vec![
        0x60, 0x20, 0x61, 0x00, 0x0b, 0x5f, 0x39, 0x60, 0x20, 0x5f, 0xf3,
    ];
    inner.extend(1u8..=32u8);

    let code = runcode_wrap(&inner);

    let mut evm = Context::mainnet()
        .modify_cfg_chained(|cfg| cfg.spec = SpecId::AMSTERDAM)
        .with_db(BenchmarkDB::new_bytecode(Bytecode::new_raw(Bytes::from(code))))
        .build_mainnet();

    let result = evm
        // Amsterdam enforces the EIP-7825 tx gas cap (2^24); the bench default
        // of 1e9 exceeds it, so cap the limit at 2^24 (ample for this program).
        .transact_one(TxEnv::builder_for_bench().gas_limit(16_777_216).build_fill())
        .unwrap();

    let out = result.output().cloned().unwrap_or_default();
    let expected: Vec<u8> = (1u8..=32u8).collect();
    assert_eq!(
        out.as_ref(),
        expected.as_slice(),
        "RUNCODE-executed pydefi program returned {out:?}, want 1..=32 (got success={})",
        result.is_success()
    );
}
