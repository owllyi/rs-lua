"""Diagnostic build only. Rebind without replaying the opcode, hook or poll."""
from pathlib import Path
if Path('.git').exists():raise SystemExit('archive only')
p=Path('src/core/lvm/runtime/execute.rs')
s=p.read_text()
assert 'issued.delegate()' in s
s=s.replace("        'frame: loop {",'''        let phase = std::env::var("R1_PHASE").unwrap_or_default();
        'frame: loop {
            eprintln!("frame");''')
s=s.replace('            let mut events =', '''            macro_rules! cut {
                ($at:literal) => {{
                    if phase == $at {
                        let saved = code.save();
                        window.retire();
                        code = Code::restore(&(*p).code, saved).ok_or(LUA_ERRRUN)?;
                        window = Window::restore(l, ci, cl, slots)?;
                    }
                }};
            }
            let mut events =''')
s=s.replace('                let pending =','                cut!("before");\n                let pending =')
s=s.replace('                let op = i.op();','''                cut!("issued");
                let op = i.op();
                eprintln!("word {} {} {}",code.position(&(*p).code).unwrap(),op,events);''')
s=s.replace('                }\n            }\n        }\n    }\n}\n','''                }
                cut!("done");
                eprintln!("next {}",code.position(&(*p).code).unwrap());
            }
        }
    }
}
''')
assert s.count('cut!(')==3
p.write_text(s)
