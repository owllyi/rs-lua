#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_lengths_use_only_the_non_graph_bits() {
        for n in 0..=40 {
            let mut gc = GCObject::new_string(StringStorage::Short, 17, n);
            gc.set_visits(0);
            assert_eq!(gc.visits(), 0);
            assert_eq!(gc.short_len(), n);
            assert_eq!(gc.storage(), StringStorage::Short);
            assert!(gc.hashed());
            assert!(!gc.registered());
        }
    }

    #[test]
    fn string_ownership_and_hash_survive_gc_reset() {
        use StringStorage::*;
        assert_eq!(size_of::<GCObject>(), 16);
        for kind in [Short, Long, Borrowed, Owned] {
            let mut gc = GCObject::new_string(kind, u32::MAX, 39);
            assert_eq!(gc.storage(), kind);
            assert_eq!(gc.hashed(), kind == Short);
            assert_eq!(gc.string_hash(), u32::MAX);
            if kind != Short {
                gc.cache_hash(0);
            }
            // leave_minor resets visits even on non-graph objects.
            gc.set_visits(0);
            assert_eq!(gc.visits(), 0);
            assert_eq!(gc.storage(), kind);
            assert!(gc.hashed());
            assert_eq!(gc.string_hash(), if kind == Short { u32::MAX } else { 0 });
        }
    }

    #[test]
    fn incremental_colors_do_not_change_the_epoch_or_table_flags() {
        let owner = GCObject::new(LUA_TTABLE);
        let key = GCObject::new(LUA_VSHRSTR);
        owner.invalidate_index_flags();
        owner.remember_index_miss(1);
        owner.set_marked(true);
        owner.mark_reached();
        assert!(!owner.needs_back_barrier(&key));
        owner.finish_table_scan();
        assert!(owner.needs_back_barrier(&key));
        key.mark_reached();
        assert!(!owner.needs_back_barrier(&key));
        key.clear_color();
        assert!(owner.needs_back_barrier(&key));
        owner.gray_table();
        assert!(!owner.needs_back_barrier(&key));
        owner.finish_table_scan();
        owner.clear_color();
        assert!(owner.marked() && !key.marked());
        assert!(!owner.needs_back_barrier(&key));
        assert!(!owner.index_absent(0) && owner.index_absent(1));
    }

    #[test]
    fn table_metamethod_misses_are_independent_of_gc_and_capacity() {
        let mut gc = GCObject::new(LUA_TTABLE);
        assert!(gc.index_absent(0) && gc.index_absent(1));
        for event in 0..=1 {
            gc.invalidate_index_flags();
            gc.remember_index_miss(event);
            for epoch in [true, false, true] {
                gc.set_marked(epoch);
                gc.set_registered(true);
                gc.set_visits(2);
                gc.set_table_hash_size(256);
                gc.set_table_array_size(513);
                assert!(gc.index_absent(event));
                assert!(!gc.index_absent(1 - event));
                assert_eq!(gc.marked(), epoch);
            }
            gc.invalidate_index_flags();
            assert!(gc.marked() && gc.registered());
            assert_eq!(
                (gc.visits(), gc.table_hash_size(), gc.table_array_size()),
                (2, 256, 513)
            );
        }
    }

    #[test]
    fn remembered_set_and_finalization_are_independent() {
        let mut gc = GCObject::new(LUA_TTABLE);
        for bits in 0..=31 {
            let capacity = (1usize << bits) >> 1;
            for n in [0, 1, 2] {
                gc.set_visits(n);
                gc.set_registered(true);
                gc.set_table_array_size(1 << 31);
                gc.set_table_hash_size(capacity);
                assert_eq!(gc.visits(), n);
                gc.set_visits(2 - n);
                assert!(gc.registered());
                gc.set_registered(false);
                assert_eq!(gc.visits(), 2 - n);
                assert!(!gc.registered());
                assert_eq!(gc.table_hash_size(), capacity);
                assert_eq!(gc.table_array_size(), 1 << 31);
            }
        }
    }

    #[test]
    fn numeric_accessors_require_exact_tags_and_preserve_bits() {
        for bits in [
            0,
            (-0.0_f64).to_bits(),
            0x7ff8_0000_0000_0042,
            f64::INFINITY.to_bits(),
        ] {
            let n = TValue::float(f64::from_bits(bits));
            assert_eq!(n.as_float().unwrap().to_bits(), bits);
            assert_eq!(n.as_integer(), None);
        }
        for i in [i64::MIN, 0, i64::MAX] {
            let n = TValue::integer(i);
            assert_eq!(n.as_integer(), Some(i));
            assert_eq!(n.as_float(), None);
        }
        for other in [TValue::NIL, TValue::boolean(false), TValue::boolean(true)] {
            assert_eq!(other.as_integer(), None);
            assert_eq!(other.as_float(), None);
        }
    }

    #[test]
    fn stack_layout_and_close_link() {
        assert_eq!(size_of::<TValue>(), 16);
        assert_eq!(size_of::<StackValue>(), 16);
        assert_eq!(std::mem::offset_of!(StackValue, delta), 10);
        let mut slot = StackValue {
            delta: 37,
            ..StackValue::EMPTY
        };
        slot.set(TValue::integer(-24));
        assert_eq!(slot.get().as_integer(), Some(-24));
        assert_eq!(slot.delta, 37);
    }
}
