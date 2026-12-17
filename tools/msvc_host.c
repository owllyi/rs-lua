#include <windows.h>
#include <stdio.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"

int main(int argc, char **argv) {
    LARGE_INTEGER freq, start, end;
    lua_State *L = luaL_newstate();
    if (!L || argc != 2) return 1;
    luaL_openlibs(L);
    if (luaL_loadfilex(L, argv[1], "b")) goto fail;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&start);
    if (lua_pcall(L, 0, 1, 0)) goto fail;
    QueryPerformanceCounter(&end);
    if (lua_type(L, -1) != LUA_TNUMBER) goto fail;
    if (lua_isinteger(L, -1)) printf("i%lld ", (long long)lua_tointeger(L, -1));
    else {
        union { double n; unsigned long long bits; } value;
        value.n = lua_tonumber(L, -1);
        printf("f%016llx ", value.bits);
    }
    printf("%.0f\n", (end.QuadPart - start.QuadPart) * 1e9 / freq.QuadPart);
    lua_close(L);
    return 0;
fail:
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    lua_close(L);
    return 1;
}
