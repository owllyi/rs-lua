from pathlib import Path
p=Path('src/libs/lstrlib.rs')
s=p.read_text()
key='        while count < limit {\n            let found = matcher.at(unsafe { &mut *l }, pos)?;'
assert s.count(key)==1
p.write_text(s.replace(key,'''        // Only skip starts that must fail on the first literal byte.
        // Keep anchors, captures, classes, and nullable atoms on the
        // matcher path so that empty matches and deferred errors survive.
        let required = match p {
            [first, ..]
                if !b"^$()%.[".contains(first)
                    && !matches!(p.get(1), Some(b'*' | b'-' | b'?')) =>
            {
                Some(*first)
            }
            _ => None,
        };
        while count < limit {
            if let Some(byte) = required
                && src.get(pos) != Some(&byte)
            {
                let Some(delta) = locate(&src[pos..], byte) else {
                    break;
                };
                pos += delta;
            }
            let found = matcher.at(unsafe { &mut *l }, pos)?;'''))
