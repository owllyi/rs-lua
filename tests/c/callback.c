#include "lua.h"
int run_callback(lua_State *L) {
  if (!lua_gettop(L)) {
    lua_pushinteger(L,99);
    return lua_error(L);
  }
  lua_pushinteger(L,lua_tointeger(L,1)+2);
  return 1;
}
