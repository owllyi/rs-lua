remaining:
	"$(LUA_SRC)/lua" -E tests/binary_reader.lua
	target/release/lua -E tests/binary_reader.lua
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/runtime_edges.lua >target/host/runtime-edges-c.out
	target/release/lua -E tests/runtime_edges.lua >target/host/runtime-edges-rs.out
	cmp target/host/runtime-edges-c.out target/host/runtime-edges-rs.out
	"$(LUA_SRC)/lua" -E tests/sum_copies.lua >target/host/sum-copies-c.out
	target/release/lua -E tests/sum_copies.lua >target/host/sum-copies-rs.out
	cmp target/host/sum-copies-c.out target/host/sum-copies-rs.out
	"$(LUA_SRC)/lua" -E tests/numeric_paths.lua >target/host/numeric-paths-c.out
	target/release/lua -E tests/numeric_paths.lua >target/host/numeric-paths-rs.out
	cmp target/host/numeric-paths-c.out target/host/numeric-paths-rs.out
	LC_ALL=C "$(LUA_SRC)/lua" -E tests/string_buffers.lua >target/host/string-buffers-c.out
	LC_ALL=C target/release/lua -E tests/string_buffers.lua >target/host/string-buffers-rs.out
	cmp target/host/string-buffers-c.out target/host/string-buffers-rs.out
	"$(LUA_SRC)/lua" -E tests/register_edges.lua >target/host/register-edges-c.out
	target/release/lua -E tests/register_edges.lua >target/host/register-edges-rs.out
	cmp target/host/register-edges-c.out target/host/register-edges-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_storage.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-storage-c
	$(CC) $(HOST_FLAGS) tests/c/table_storage.c $(RSLIB) $(LDLIBS) -o target/host/table-storage-rs
	target/host/table-storage-c >target/host/table-storage-c.out
	target/host/table-storage-rs >target/host/table-storage-rs.out
	cmp target/host/table-storage-c.out target/host/table-storage-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_borders.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-borders-c
	$(CC) $(HOST_FLAGS) tests/c/table_borders.c $(RSLIB) $(LDLIBS) -o target/host/table-borders-rs
	target/host/table-borders-c >target/host/table-borders-c.out
	target/host/table-borders-rs >target/host/table-borders-rs.out
	cmp target/host/table-borders-c.out target/host/table-borders-rs.out
	"$(LUA_SRC)/lua" -E tests/table_borders.lua >target/host/table-borders-lua-c.out
	target/release/lua -E tests/table_borders.lua >target/host/table-borders-lua-rs.out
	cmp target/host/table-borders-lua-c.out target/host/table-borders-lua-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_order.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-order-c
	$(CC) $(HOST_FLAGS) tests/c/table_order.c $(RSLIB) $(LDLIBS) -o target/host/table-order-rs
	target/host/table-order-c >target/host/table-order-c.out
	target/host/table-order-rs >target/host/table-order-rs.out
	cmp target/host/table-order-c.out target/host/table-order-rs.out
	TZ=UTC LC_ALL=C "$(LUA_SRC)/lua" -E tests/os_diagnostics.lua >target/host/os-diag-c.out
	TZ=UTC LC_ALL=C target/release/lua -E tests/os_diagnostics.lua >target/host/os-diag-rs.out
	cmp target/host/os-diag-c.out target/host/os-diag-rs.out
	TZ=UTC LC_ALL=C "$(LUA_SRC)/lua" -E tests/os_format.lua >target/host/os-format-c.out
	TZ=UTC LC_ALL=C target/release/lua -E tests/os_format.lua >target/host/os-format-rs.out
	cmp target/host/os-format-c.out target/host/os-format-rs.out

