/* Build from rs-lua as shown in README.md. */
#include <stdio.h>
#include "lua.h"
#include "lauxlib.h"

int main(void) {
    lua_State *L = luaL_newstate();
    if (!L) return 1;
    int status = luaL_loadstring(L, "local x = ...; return x * 2");
    if (status == LUA_OK) {
        lua_pushinteger(L, 21);
        status = lua_pcall(L, 1, 1, 0);
    }
    int valid = status == LUA_OK && lua_isinteger(L, -1)
                && lua_tointeger(L, -1) == 42;
    if (valid) {
        printf(LUA_INTEGER_FMT "\n", lua_tointeger(L, -1));
    } else if (status != LUA_OK) {
        const char *msg = lua_tostring(L, -1);
        fprintf(stderr, "%s\n", msg ? msg : "Lua error");
    }
    lua_close(L);
    return valid ? 0 : 1;
}
