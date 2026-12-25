#include "lua.h"
/* Single-process diagnostic only. Every loop exhausts the same 256 items. */
static int i;
int echo(lua_State *L) {
    (void)L;
    if (++i <= 256) return 2;
    i = 0;
    return 0;
}
int synthetic(lua_State *L) {
    if (++i > 256) { i = 0; return 0; }
    lua_pushinteger(L, i);
    lua_pushinteger(L, i);
    return 2;
}
int indexed(lua_State *L) {
    if (++i > 256) { i = 0; return 0; }
    lua_pushinteger(L, i);
    lua_geti(L, 1, i);
    return 2;
}
