/* Private native package test fixtures. No I/O or process state changes. */
#include "lua.h"

#ifdef PKG_CONSUMER
extern int rs_lua_probe_value(void);

int luaopen_pkgconsumer(lua_State *L) {
  lua_pushinteger(L, rs_lua_probe_value());
  return 1;
}

#else

int rs_lua_probe_value(void) {
  return 67;
}

static int module(lua_State *L, const char *name) {
  lua_settop(L, 2);
  lua_createtable(L, 3, 0);
  lua_pushstring(L, name); lua_rawseti(L, 3, 1);
  lua_pushvalue(L, 1); lua_rawseti(L, 3, 2);
  lua_pushvalue(L, 2); lua_rawseti(L, 3, 3);
  return 1;
}

int luaopen_pkgprobe(lua_State *L) {
  return module(L, "main");
}

int luaopen_pkgprobe_sub(lua_State *L) {
  return module(L, "sub");
}

int luaopen_legacy(lua_State *L) {
  return module(L, "legacy");
}

int luaopen_failure(lua_State *L) {
  lua_pushliteral(L, "probe raised an error");
  return lua_error(L);
}

int pkg_swap(lua_State *L) {
  lua_settop(L, 2);
  lua_pushvalue(L, 2);
  lua_pushvalue(L, 1);
  return 2;
}

static void *release(void *ud, void *p, size_t osize, size_t nsize) {
  (void)p;
  (void)osize;
  (void)nsize;
  ++*(unsigned *)ud;
  return NULL;
}

int pkg_external(lua_State *L) {
  static const char data[] = "owned by the local package probe";
  if (!lua_islightuserdata(L, 1) || !lua_touserdata(L, 1)) return 0;
  lua_pushexternalstring(L, data, sizeof(data)-1, release, lua_touserdata(L, 1));
  return 1;
}
#endif
