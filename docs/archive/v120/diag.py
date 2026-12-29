from pathlib import Path
p=Path('src/core/ltable.rs')
s=p.read_text().replace('    fn write_slot(&self, key: TValue) -> WriteSlot {','''    pub(crate) fn record(&self, key:TValue, pc:usize, val:TValue) {
 let mut depth=0;
 if self.capacity()>0 {
 let mut j=self.main(key);
 loop {depth+=1;let n=self.node(j);
 if n.live() && n.key().raw_equal(key) {
 eprintln!("S {pc} {j} {depth} {}",val.as_integer().is_some() as u8);return;
 }
 if n.link==0 {break;} j=n.link as usize-1;
 }
 }
 eprintln!("S {pc} - {depth} 0");
 }
    fn write_slot(&self, key: TValue) -> WriteSlot {''')
p.write_text(s)
p=Path('src/core/lvm/runtime/execute.rs')
p.write_text(p.read_text().replace('if !ltm::probe_set(l, object, key, value) {','''if op==OP_SETFIELD && key.tt==(LUA_VSHRSTR|64) && let Some(t)=object.table(){(*t).record(key,code.save().address() as usize,value);}
 if !ltm::probe_set(l, object, key, value) {'''))
