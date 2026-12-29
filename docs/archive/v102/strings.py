import sys,pathlib
s=pathlib.Path(__file__).with_name('original.rs').read_text()
if sys.argv[1] in ('text','both'):
 i=s.index('        // Only skip starts')
 j=s.index('        while count',i)
 fn='    fn required_byte(p: &[u8]) -> Option<u8> {\n'+s[i:j].replace('let required = match','match').rstrip()[:-1]+'\n    }\n\n'
 s=s[:i]+'        let required = required_byte(p);\n'+s[j:]
 s=s.replace('    fn literal_pattern',fn+'    fn literal_pattern')
 skip="""if let Some(byte) = required && src.get(start) != Some(&byte) {
 let Some(delta)=locate(&src[start..],byte) else {break;};
 start+=delta;
 }"""
 s=s.replace('let mut start = init;\n            while start <= src.len() {','let required=required_byte(p); let mut start = init; while start <= src.len() {'+skip)
 s=s.replace('for start in init..=matcher.src.len() {','let required=required_byte(p.bytes()); let mut start=init; while start<=matcher.src.len(){'+skip.replace('src.', 'matcher.src.').replace('&src[','&matcher.src['))
 s=s.replace('            }\n        }\n        Ok(0)\n    }\n\n    #[cfg(all(feature = "rust-api", feature = "c-api"))]\n    pub(super) const NEXT','            }\n start+=1; }\n Ok(0)\n }\n\n    #[cfg(all(feature = "rust-api", feature = "c-api"))]\n    pub(super) const NEXT')
 s=s.replace('let mut buf = [0; 64];','if v.string().is_some(){return Ok(Text(v));} let mut buf = [0; 64];',1)
if sys.argv[1] in ('binary','both'):
 s=s.replace('        // Sign-extend signed','''        if dst.len()<=8 {
 let width=dst.len();
 if little {dst.copy_from_slice(&n.to_le_bytes()[..width]);} else {dst.copy_from_slice(&n.to_be_bytes()[8-width..]);}
 return;
 }
        // Sign-extend signed''')
 s=s.replace('let mut bytes = [0; 16];','''if n<=8 {
 let mut word=[0u8;8];
 let raw=if little {word[..n].copy_from_slice(src);u64::from_le_bytes(word)}else{word[8-n..].copy_from_slice(src);u64::from_be_bytes(word)};
 let shift=if signed {8*(8-n)}else{0};
 return Ok(((raw<<shift) as i64)>>shift);
 }
 let mut bytes = [0; 16];''',1).replace('out.extend(s, pad)?.fill(0);','if pad!=0 {out.extend(s, pad)?.fill(0);}')
pathlib.Path('src/libs/lstrlib.rs').write_text(s)
