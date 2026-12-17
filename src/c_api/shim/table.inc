#include "lualib.h"

/* Return through Rust before raising into the enclosing C protection point. */
static int table_result(lua_State *L, int n) {
  if (n < 0) raise_status(L, -n);
  return n;
}

#define TABLE_CALLBACK(name) \
  extern int rs_table_##name(lua_State *); \
  static int table_##name(lua_State *L) { \
    return table_result(L, rs_table_##name(L)); \
  } \
  const lua_CFunction rs_table_fn_##name = table_##name

TABLE_CALLBACK(concat);
TABLE_CALLBACK(create);
TABLE_CALLBACK(insert);
TABLE_CALLBACK(pack);
TABLE_CALLBACK(unpack);
TABLE_CALLBACK(remove);
TABLE_CALLBACK(move);
TABLE_CALLBACK(sort);
#undef TABLE_CALLBACK

extern int rs_luaopen_table(lua_State *);
int luaopen_table(lua_State *L) {
  return table_result(L, rs_luaopen_table(L));
}
