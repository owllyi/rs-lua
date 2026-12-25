#include "lua.h"
int probe(lua_State *L) {
    if (lua_toboolean(L, 2) && !lua_checkstack(L, 65536))
        return 0;
    lua_settop(L, 1);
    return 1;
}
