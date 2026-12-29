from pathlib import Path
for mode in 'it':
 s=Path('../gen.py').read_text().replace('sys.argv[1]',repr(mode)).replace('leaf(',mode+'leaf(').replace('Ok(true)',f'eprintln!("{mode}");Ok(true)')
 exec(s)
exec(Path('../field.py').read_text().replace('self.write_node(alloc,j,v);','eprintln!("f");self.write_node(alloc,j,v);'))
p=Path('src/core/ldo.rs')
s=p.read_text().replace('let target = Target::get(cl)?;', '''let target = Target::get(cl)?;
 if !TAIL {eprintln!("l {} {} {}",(*(*l).ci).next.is_null() as u8, ((*l).top.ptr.offset_from(func)-1==(*target.proto).params as isize) as u8, (wanted==1) as u8);}''',1)
p.write_text(s)
