from pathlib import Path
p=Path('src/libs/builtin.rs')
s=p.read_text().replace('let entries = lmathlib','''let end=match std::env::var("ROUTE").as_deref(){Ok("iter")=>3,Ok("type")=>4,Ok("all")=>5,_=>0};
        let entries = lmathlib''').replace('.chain(lbaselib::BODIES)', '.chain(&lbaselib::BODIES[..end])')
p.write_text(s)
p=Path('src/libs/lstrlib.rs')
s=p.read_text().replace('let required = match p {','''static SCAN:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        let required = if !*SCAN.get_or_init(||std::env::var_os("SCAN").is_some()){None}else{match p {''').replace('            _ => None,\n        };\n        while count < limit','            _ => None,\n        }};\n        while count < limit')
p.write_text(s)
