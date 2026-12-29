from pathlib import Path
def edit(f,a,b):
 p=Path('crates/lua-vm/src/'+f+'.rs')
 s=p.read_text()
 assert s.count(a)==1
 p.write_text(s.replace(a,b+a))
edit('verify','    LuaProto::set_exec_code(proto, mode_bit, exec.into_boxed_slice());','''    static MASK: std::sync::LazyLock<u128> = std::sync::LazyLock::new(||std::env::var("DROP_OP").unwrap_or_default().parse().unwrap_or(0));
    for (i,ins) in exec.iter_mut().enumerate(){
        if (*MASK >> (ins.raw() & 127)) & 1 != 0 { *ins=code[i]; }
    }
''')
edit('vm','    let Some(cells) = proto.exec_code_cells(mode_bit) else {','''    static OFF: std::sync::LazyLock<bool> = std::sync::LazyLock::new(||std::env::var_os("NO_FLOAT").is_some());
    if *OFF { return; }
''')
edit('state','            g.ipairs_aux_id = Some(id);','''            if std::env::var_os("NO_IP").is_some(){ return; }
''')
