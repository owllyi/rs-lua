#include "lauxlib.h"

/* Result values can legitimately be negative (e.g. LUA_REFNIL). Keep
 * them separate from the status used to raise errors after Rust returns. */
extern int rs_luaL_ref(lua_State *, int, int *);
extern int rs_luaL_unref(lua_State *, int, int);
extern int rs_luaL_getsubtable(lua_State *, int, const char *, int *);
extern int rs_luaL_requiref(lua_State *, const char *, lua_CFunction, int);
extern int rs_luaL_setfuncs(lua_State *, const luaL_Reg *, int);
extern int rs_luaL_newmetatable(lua_State *, const char *, int *);
extern int rs_luaL_setmetatable(lua_State *, const char *);
extern int rs_luaL_len(lua_State *, int, lua_Integer *);

int luaL_ref(lua_State *L, int t) {
  int ref;
  CHECK(rs_luaL_ref(L, t, &ref));
  return ref;
}
void luaL_unref(lua_State *L, int t, int ref) {
  CHECK(rs_luaL_unref(L, t, ref));
}
int luaL_getsubtable(lua_State *L, int idx, const char *name) {
  int found;
  CHECK(rs_luaL_getsubtable(L, idx, name, &found));
  return found;
}
void luaL_requiref(lua_State *L, const char *name, lua_CFunction openf, int glb) {
  CHECK(rs_luaL_requiref(L, name, openf, glb));
}
void luaL_setfuncs(lua_State *L, const luaL_Reg *functions, int nup) {
  CHECK(rs_luaL_setfuncs(L, functions, nup));
}
int luaL_newmetatable(lua_State *L, const char *name) {
  int created;
  CHECK(rs_luaL_newmetatable(L, name, &created));
  return created;
}
void luaL_setmetatable(lua_State *L, const char *name) {
  CHECK(rs_luaL_setmetatable(L, name));
}
lua_Integer luaL_len(lua_State *L, int idx) {
  lua_Integer len;
  CHECK(rs_luaL_len(L, idx, &len));
  return len;
}

#include "lualib.h"
extern int rs_luaL_openselectedlibs(lua_State *, int, int);
void luaL_openselectedlibs(lua_State *L, int load, int preload) {
  CHECK(rs_luaL_openselectedlibs(L, load, preload));
}
