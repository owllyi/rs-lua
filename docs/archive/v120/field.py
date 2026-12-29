from pathlib import Path
p=Path('src/core/ltable.rs')
s=p.read_text();i=s.index('    fn write_slot(')
s=s[:i]+'''    // An untrusted index hint only. No table or key address survives.
    #[inline(never)]
    pub(crate) fn try_hint(&mut self, alloc: Allocator, pc: usize, key:TValue, v:TValue)->bool{
        thread_local!{static HINT:[Cell<u32>;256]=const{[const{Cell::new(u32::MAX)};256]};}
        HINT.with(|slots|{
          let slot=&slots[(pc>>2)&255];
          let j=slot.get() as usize;
          if j<self.capacity(){
            let n=self.node(j);
            if n.live() && n.key().tt==LUA_VSHRSTR|64 && n.key().gc_object()==key.gc_object() {
              self.write_node(alloc,j,v);
              return true
            }
          }
          if let WriteSlot::Occupied(k)=self.write_slot(key){
            slot.set(k as u32);
            self.write_node(alloc,k,v);
            return true
          }
          false
        })
    }

'''+s[i:];p.write_text(s)
p=Path('src/core/lvm/runtime/execute.rs')
p.write_text(p.read_text().replace('if !ltm::probe_set(l, object, key, value) {','''let updated=op==OP_SETFIELD && key.tt==(LUA_VSHRSTR|64) && value.as_integer().is_some() && object.table().is_some_and(|t| (*t).try_hint((*(*l).global).alloc,code.save().address() as usize,key,value));
 if !updated && !ltm::probe_set(l, object, key, value) {'''))
