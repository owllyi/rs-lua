#ifdef __cplusplus
#include <lua.hpp>
#else
#include <lua.h>
#include <lauxlib.h>
#include <lualib.h>
#endif
#include <stdio.h>

int main(void) {
  for (int i = 0; i < 32; ++i) {
    lua_State *L = luaL_newstate();
    if (!L) return 1;
    luaL_openlibs(L);
    int status = luaL_dostring(L,
        "package.path='' package.cpath='./modules/?.so' "
        "local m,path=require('pkgprobe') "
        "assert(m[1]=='main' and m[2]=='pkgprobe' and m[3]==path) "
        "assert(path=='./modules/pkgprobe.so' and require('pkgprobe')==m) "
        "assert(not pcall(require,'missing')) "
        "return 6*7");
    if (status) fprintf(stderr, "%s\n", lua_tostring(L, -1));
    int ok = !status && lua_gettop(L) == 1 && lua_isinteger(L, 1)
             && lua_tointeger(L, 1) == 42;
    lua_close(L);
    if (!ok) return 2;
  }
  return 0;
}
