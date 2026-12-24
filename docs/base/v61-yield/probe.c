#include "lua.h"
int pass(lua_State *L){ (void)L; return 1; }
int copy(lua_State *L){ lua_pushvalue(L,1); return 1; }
int none(lua_State *L){(void)L;return 0;}
