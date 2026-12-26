#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdlib.h>
#include <stddef.h>
#include <stdio.h>
typedef union { max_align_t alignment; size_t capacity; } Header;
static int growing, inside;
static void *reserve(void *ud, void *p, size_t old, size_t n) {
    (void)ud;
    Header *h = p ? (Header *)p - 1 : NULL;
    if (!n) { free(h); return NULL; }
    if (h && n <= h->capacity) {
        if (inside && n > old) growing++;
        return p;
    }
    if (n > (size_t)-1 - sizeof(Header)) return NULL;
    size_t cap = n < 131072 ? 131072 : n;
    h = realloc(h, sizeof(Header) + cap);
    if (!h) return NULL;
    h->capacity = cap;
    return h + 1;
}
static int grow(lua_State *L) {
    inside = 1;
    assert(lua_checkstack(L, 2048));
    inside = 0;
    assert(growing);
    return 0;
}
int main(void) {
    lua_State *L = lua_newstate(reserve, NULL, 17);
    assert(L);
    lua_pushcfunction(L, grow);
    lua_setglobal(L, "grow");
    assert(luaL_dostring(L,"local x=3 local function get() return x end grow() x=x+5 return get()")==LUA_OK);
    assert(lua_tointeger(L, -1)==8);
    lua_close(L);
    puts("same-address growth OK");
}
