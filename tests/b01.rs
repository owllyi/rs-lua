use rs_lua::{ChunkError, luaU_undump};

const B01: &[u8] = include_bytes!("fixtures/b01.luac");

#[test]
fn complete_and_truncated() {
    assert_eq!(luaU_undump(B01).unwrap().execute_integer(), Ok(42));
    for len in 0..B01.len() {
        assert!(luaU_undump(&B01[..len]).is_err(), "length {len}");
    }
}

#[test]
fn independent_diagnostics() {
    let mut buf = B01.to_vec();
    buf[4] = 0x54;
    assert!(matches!(
        luaU_undump(&buf),
        Err(ChunkError::Invalid(4, "header"))
    ));
    buf[4] = B01[4];
    buf[52] = 127;
    assert!(matches!(
        luaU_undump(&buf),
        Err(ChunkError::Opcode { pc: 1, op: 127 })
    ));
    buf[52] = B01[52];
    buf[53] |= 2;
    assert!(matches!(
        luaU_undump(&buf),
        Err(ChunkError::InvalidOperand(1))
    ));
}

#[test]
fn offline_decoder_requires_exact_input() {
    let joined = [B01, B01].concat();
    assert!(matches!(
        luaU_undump(&joined),
        Err(ChunkError::Invalid(end, "trailing bytes")) if end == B01.len()
    ));
}

#[test]
fn selectors_share_the_vm_and_observers_can_reenter() {
    use rs_lua::Dispatch::*;
    let p = luaU_undump(B01).unwrap();
    for mode in [Compact, Decoded, Predict, DecodedPredict, CachedLoop] {
        let mut log = vec![];
        let v = p.trace_with(mode, |pc, word, r0| {
            assert_eq!(p.execute_integer(), Ok(42));
            log.push((pc, word, r0));
        });
        assert_eq!(v, Ok(42));
        assert_eq!(log, [(1, 0x80148001, None), (2, 0x01020046, Some(42))]);
    }
}

#[test]
fn offline_diagnostics_and_loop_trace() {
    fn compile(code: &[u8]) -> rs_lua::Proto {
        let chunk = rs_lua::BinaryChunk::compile(code, b"=test").unwrap();
        luaU_undump(&chunk.encode(true)).unwrap()
    }
    let p = compile(b"local s=0; for i=5,1,-2 do s=s+i end; for i=1,3 do s=s+i end; return s");
    let mut trace = Vec::new();
    assert_eq!(p.trace_integer(|pc, _, r0| trace.push((pc, r0))), Ok(15));
    assert_eq!(
        trace
            .iter()
            .filter(|(pc, _)| *pc == 8 || *pc == 15)
            .map(|&(_, r)| r.unwrap())
            .collect::<Vec<_>>(),
        [5, 8, 9, 10, 12, 15]
    );
    assert_eq!(
        compile(b"for i=1,2,0 do end; return 0").execute_integer(),
        Err(ChunkError::Unsupported("zero for step"))
    );
    assert_eq!(
        compile(b"return").execute_integer(),
        Err(ChunkError::Unsupported("expected one result"))
    );
    assert_eq!(
        compile(b"return 'a'").execute_integer(),
        Err(ChunkError::Unsupported("integer constant required"))
    );
    assert_eq!(
        rs_lua::Proto::default().execute_integer(),
        Err(ChunkError::MissingReturn)
    );
}

#[test]
#[cfg(panic = "unwind")]
fn observer_unwinds_outside_the_vm() {
    let p = luaU_undump(B01).unwrap();
    let interrupted = std::panic::catch_unwind(|| p.trace_integer(|_, _, _| panic!("stop")));
    assert!(interrupted.is_err());
    assert_eq!(p.execute_integer(), Ok(42));
}
