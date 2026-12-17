/* Exceptions from metamethods must propagate after Rust has returned. */
#include "lauxlib.h"
extern int rs_l_getmetafield(lua_State *, int, const char *);
extern int rs_l_callmeta(lua_State *, int, const char *);
extern int rs_l_tolstring(lua_State *, int, size_t *, const char **);
int luaL_getmetafield(lua_State *L, int idx, const char *event) {
  int tag = rs_l_getmetafield(L, idx, event);
  if (tag < 0) raise_status(L, -tag);
  return tag;
}
int luaL_callmeta(lua_State *L, int idx, const char *event) {
  int found = rs_l_callmeta(L, idx, event);
  if (found < 0) raise_status(L, -found);
  return found;
}
const char *luaL_tolstring(lua_State *L, int idx, size_t *len) {
  const char *result;
  CHECK(rs_l_tolstring(L, idx, len, &result));
  return result;
}
