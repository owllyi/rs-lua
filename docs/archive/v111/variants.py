from pathlib import Path
def change(role,file,a,b):
 p=Path(role+'/src/core/'+file+'.rs')
 s=p.read_text()
 assert s.count(a)==1
 p.write_text(s.replace(a,b))
change('key','ltable','if node.key().raw_equal(key) {\n                    return WriteSlot::Occupied(pos);','''let stored = node.key();
                let same = if key.tt == (LUA_VSHRSTR | 64) && stored.tt == key.tt {
                    // Interned short strings have unique identity within a state.
                    stored.gc_object() == key.gc_object()
                } else {
                    stored.raw_equal(key)
                };
                if same {
                    return WriteSlot::Occupied(pos);''')
change('call','ldo','let copy = source.is_some() && wanted != 0;','''if wanted == 1 && let Some(src) = source {
            StackValue::move_value(dest, src);
            return Ok(Returned::commit(l, ci, dest.add(1)));
        }
        let copy = source.is_some() && wanted != 0;''')
change('meta','ltm','obj = tm;\n            match luaV_fastget(obj, key) {','obj = tm;\n            match field(obj, key) {')
change('mem','ltable/runtime','active::scope(l, &[value], || resize(l, p, Growth { array, hash }))?;', '''active::scope(l, &[value], || {
                        if array != 0 {
                            return resize(l, p, Growth { array, hash });
                        }
                        // A fresh hash-only table has nothing to migrate.
                        if (*p).allocate_hash(alloc, hash).is_none() {
                            lgc::emergency(l);
                            (*p).allocate_hash(alloc, hash)?;
                        }
                        Some(())
                    })?;''')
