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
