#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
#include <string.h>

int main(void) {
    char pool[53 * 5];
    for (int g = 0; g < 2; ++g) {
        lua_State *L = luaL_newstate();
        if (!L) return 1;
        luaL_openlibs(L);
        lua_gc(L, g ? LUA_GCGEN : LUA_GCINC);
        for (int n = 0; n < 80; ++n) {
            lua_getglobal(L, "type");
            lua_pushinteger(L, n);
            if (lua_pcall(L, 1, 1, 0) || strcmp(lua_tostring(L,-1),"number")) return 2;
            lua_pop(L,1);
            /* For every possible row, push three distinct colliding addresses. */
            for (int i = 0; i < 53; ++i) {
                for (int j = 0; j < 3; ++j) {
                    char *p = pool + i + j*53;
                    snprintf(p, 32, "key-%d-%d-%d", n, i, j);
                    const char *v = lua_pushstring(L,p);
                    if (!v || strcmp(v,p)) return 3;
                    lua_pop(L,1);
                }
            }
            lua_gc(L, LUA_GCCOLLECT);
        }
        lua_close(L);
    }
    puts("collision OK");
    return 0;
}
