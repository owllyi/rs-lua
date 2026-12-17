/* Build the same host under C11 and C++17 against each archive.
 * All callbacks are defined here. The two chunks are compiled, never run.
 * stdout contains tabular measurements for tools/abi.py. */
#ifdef __cplusplus
#include <lua.hpp>
#else
#include <lua.h>
#include <lauxlib.h>
#include <lualib.h>
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif
static void *allocate(void *ud, void *ptr, size_t old, size_t size) {
    (void)old;
    if (!size) {
        if (ptr) --*(size_t *)ud;
        free(ptr);
        return NULL;
    }
    int fresh = !ptr;
    void *result = realloc(ptr, size);
    if (fresh && result) ++*(size_t *)ud;
    return result;
}
static int increment(lua_State *L) {
    lua_pushinteger(L, lua_tointeger(L, 1) + 1);
    return 1;
}
static int hook_calls;
static void hook(lua_State *L, lua_Debug *ar) {
    if (ar->event == LUA_HOOKCALL && lua_getinfo(L, "S", ar) &&
        !strcmp(ar->what, "C")) ++hook_calls;
}
static void warning(void *ud, const char *message, int cont) {
    if (!cont && !strcmp(message, "probe")) ++*(int *)ud;
}
static int continuation(lua_State *L, int status, lua_KContext ctx) {
    lua_pushboolean(L, status == LUA_YIELD && ctx == (lua_KContext)INTPTR_MAX);
    return 1;
}
static int suspend_probe(lua_State *L) {
    return lua_yieldk(L, 0, (lua_KContext)INTPTR_MAX, continuation);
}
static const char *reader(lua_State *L, void *ud, size_t *len) {
    (void)L;
    static const char input[] = "return 1";
    *len = (*(int *)ud)++ ? 0 : sizeof(input) - 1;
    return *len ? input : NULL;
}
static int writer(lua_State *L, const void *data, size_t len, void *ud) {
    (void)L;
    if (len && !data) return 1;
    *(size_t *)ud += len;
    return 0;
}
static const char *format_probe(lua_State *L, const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    const char *result = lua_pushvfstring(L, fmt, args);
    va_end(args);
    return result;
}
static int variadic_error(lua_State *L) {
    return luaL_error(L, "probe %I %f", (lua_Integer)42, (lua_Number)3.25);
}
static int version_check(lua_State *L) {
    luaL_checkversion_(L, lua_version(L), (size_t)lua_tointeger(L, 1));
    return 0;
}
#ifdef __cplusplus
}
#endif
/* Discover these values through each linked archive, without supplying
 * the expected constants from the headers as the measured values. */
static int runtime_values(lua_State *L) {
    unsigned major, minor, release;
    if (sscanf(lua_ident, "$LuaVersion: Lua %u.%u.%u", &major, &minor, &release) != 3) return 11;
    printf("value LUA_VERSION_RELEASE_NUM %u\n", (major * 100 + minor) * 100 + release);
    int status = luaL_loadbufferx(L, "local =", 7, "=bad", "t");
    if (!status) return 12;
    printf("value LUA_ERRSYNTAX %d\n", status);
    lua_pop(L, 1);
    int globals = -1, main_thread = -1, sizes = -1;
    lua_pushlightuserdata(L, &globals);
    lua_setglobal(L, "abi_marker");
    for (int i = 1; i <= 32; i++) {
        lua_rawgeti(L, LUA_REGISTRYINDEX, i);
        if (lua_tothread(L, -1) == L) main_thread = i;
        if (lua_istable(L, -1)) {
            lua_getfield(L, -1, "abi_marker");
            if (lua_touserdata(L, -1) == &globals) globals = i;
            lua_pop(L, 1);
        }
        lua_pop(L, 1);
    }
    lua_pushnil(L);
    lua_setglobal(L, "abi_marker");
    if (globals < 0 || main_thread < 0) return 13;
    printf("value LUA_RIDX_MAINTHREAD %d\nvalue LUA_RIDX_GLOBALS %d\n", main_thread, globals);
    /* Probe the size accepted by luaL_checkversion_ under a protected call. */
    for (int n = 0; n <= 512; n++) {
        lua_pushcfunction(L, version_check);
        lua_pushinteger(L, n);
        if (lua_pcall(L, 1, 0, 0)) lua_pop(L, 1);
        else if (sizes != -1) return 14;
        else sizes = n;
    }
    if (sizes < 0) return 15;
    printf("value LUAL_NUMSIZES %d\n", sizes);
    return 0;
}
int main(void) {
    size_t live = 0;
    lua_State *probe = lua_newstate(allocate, &live, 123);
    void *ud = NULL;
    if (!probe || !live || lua_getallocf(probe, &ud) != allocate || ud != &live) return 20;
    lua_close(probe);
    if (live) return 21;
    lua_State *L = luaL_newstate();
    if (!L || lua_version(L) != LUA_VERSION_NUM || lua_gettop(L) != 0) return 1;
    memset(lua_getextraspace(L), 0x57, LUA_EXTRASPACE);
    lua_pushinteger(L, LUA_MAXINTEGER - 1);
    lua_pushnumber(L, 3.125);
    lua_pushlstring(L, "x\0y", 3);
    if (lua_tointeger(L, 1) != LUA_MAXINTEGER - 1 || lua_tonumber(L, 2) != 3.125) return 2;
    size_t len;
    const char *s = lua_tolstring(L, 3, &len);
    if (!s || len != 3 || memcmp(s, "x\0y", 3)) return 3;
    const luaL_Reg functions[] = {{"inc", increment}, {NULL, NULL}};
    luaL_newlib(L, functions);
    lua_getfield(L, -1, "inc");
    lua_remove(L, -2);
    lua_pushinteger(L, 41);
    lua_sethook(L, hook, LUA_MASKCALL, 0);
    if (lua_gethook(L) != hook) return 22;
    if (lua_pcall(L, 1, 1, 0) != LUA_OK || lua_tointeger(L, -1) != 42) return 4;
    lua_sethook(L, NULL, 0, 0);
    if (!hook_calls || lua_gethook(L)) return 23;
    if (lua_gc(L, LUA_GCSTEP, (size_t)1) < 0) return 5;
    lua_pop(L, 4);
    if (lua_gettop(L) || *(unsigned char *)lua_getextraspace(L) != 0x57) return 6;
    luaL_Buffer b;
    luaL_buffinit(L, &b);
    if (luaL_buffaddr(&b) != b.init.b || b.size != LUAL_BUFFERSIZE) return 7;
    luaL_addlstring(&b, "x\0y", 3);
    luaL_addgsub(&b, "a-b", "-", "+");
    luaL_pushresult(&b);
    s = lua_tolstring(L, 1, &len);
    if (lua_gettop(L) != 1 || !s || len != 6 || memcmp(s, "x\0ya+b", 6)) return 8;
    lua_pop(L, 1);
    s = format_probe(L, "%s %d %I %f", "mixed", -3, (lua_Integer)42, (lua_Number)3.25);
    if (!s || strcmp(s, "mixed -3 42 3.25")) return 9;
    lua_pop(L, 1);
    s = lua_pushfstring(L, "%c %d", 'x', 91);
    if (!s || strcmp(s, "x 91")) return 10;
    lua_pop(L, 1);
    lua_pushcfunction(L, variadic_error);
    if (lua_pcall(L, 0, 0, 0) != LUA_ERRRUN) return 16;
    s = lua_tostring(L, -1);
    if (!s || strcmp(s, "probe 42 3.25")) return 17;
    lua_pop(L, 1);
    int warnings = 0;
    lua_setwarnf(L, warning, &warnings);
    lua_warning(L, "probe", 0);
    lua_setwarnf(L, NULL, NULL);
    if (warnings != 1) return 24;
    lua_State *T = lua_newthread(L);
    if (memcmp(lua_getextraspace(L), lua_getextraspace(T), LUA_EXTRASPACE)) return 25;
    lua_pushcfunction(T, suspend_probe);
    int results;
    if (lua_resume(T, L, 0, &results) != LUA_YIELD || results) return 26;
    if (lua_resume(T, L, 0, &results) != LUA_OK || results != 1 || !lua_toboolean(T, -1)) return 27;
    lua_pop(L, 1);
    int reads = 0;
    size_t dumped = 0;
    if (lua_load(L, reader, &reads, "=dump", "t") || !reads) return 18;
    if (lua_dump(L, writer, &dumped, 1) || !dumped) return 19;
    lua_pop(L, 1);
    int status = runtime_values(L);
    lua_close(L);
    return status;
}
