/* One shared object for stock Lua, the rs-lua CLI and the native Rust VM.
 * Lua supplies every API symbol at load time. Never link a second VM. */
#include "lauxlib.h"

static int inspect(lua_State *L) {
  lua_pushboolean(L, lua_iscfunction(L, 1));
  lua_pushboolean(L, lua_tocfunction(L, 1) != NULL);
  return 2;
}

static int detach(lua_State *L) {
  lua_CFunction fn = lua_tocfunction(L, 1);
  if (!fn) return luaL_error(L, "C function expected");
  lua_pushcfunction(L, fn);
  return 1;
}

/* A C pointer may be copied into a fresh C closure with a different
 * upvalue. It must not inherit the original Rust callback's capture. */
static int rebind(lua_State *L) {
  lua_CFunction fn = lua_tocfunction(L, 1);
  if (!fn) return luaL_error(L, "C function expected");
  luaL_checkany(L, 2);
  lua_pushvalue(L, 2);
  lua_pushcclosure(L, fn, 1);
  return 1;
}

static int first_upvalue(lua_State *L) {
  luaL_checktype(L, 1, LUA_TFUNCTION);
  int top = lua_gettop(L);
  const char *name = lua_getupvalue(L, 1, 1);
  if (lua_gettop(L) != top + (name != NULL))
    return luaL_error(L, "unexpected upvalue result count");
  return name != NULL;
}

static int same_entry(lua_State *L) {
  lua_CFunction a = lua_tocfunction(L, 1), b = lua_tocfunction(L, 2);
  lua_pushboolean(L, a && a == b);
  return 1;
}

static int identity(lua_State *L) {
  return lua_gettop(L);
}

static int captured(lua_State *L) {
  if (lua_isnone(L, lua_upvalueindex(1)))
    return luaL_error(L, "C closure needs its upvalue");
  lua_pushvalue(L, lua_upvalueindex(1));
  return 1;
}

static int capture(lua_State *L) {
  luaL_checkany(L, 1);
  lua_pushvalue(L, 1);
  lua_pushcclosure(L, captured, 1);
  return 1;
}

static int invoke(lua_State *L) {
  luaL_checktype(L, 1, LUA_TFUNCTION);
  lua_call(L, lua_gettop(L) - 1, LUA_MULTRET);
  return lua_gettop(L);
}

/* Exercise the same protected continuation with a Lua or Rust callee. */
static int finished(lua_State *L, int status, lua_KContext ctx) {
  if (ctx != 73) return luaL_error(L, "lost context");
  lua_pushinteger(L, status);
  lua_insert(L, 1);
  return lua_gettop(L);
}

static int protected_step(lua_State *L) {
  luaL_checktype(L, 1, LUA_TFUNCTION);
  int status = lua_pcallk(L, lua_gettop(L) - 1, LUA_MULTRET, 0, 73, finished);
  return finished(L, status, 73);
}

static int drive(lua_State *L) {
  luaL_checktype(L, 1, LUA_TTHREAD);
  lua_State *T = lua_tothread(L, 1);
  int n = lua_gettop(L) - 1;
  luaL_checkstack(T, n, "resume arguments");
  lua_xmove(L, T, n);
  int status = lua_resume(T, L, n, &n);
  if (status != LUA_YIELD && status != LUA_OK)
    return luaL_error(L, "unhandled coroutine error");
  luaL_checkstack(L, n + 1, "resume results");
  lua_pushinteger(L, status);
  lua_xmove(T, L, n);
  return n + 1;
}

static int attempt(lua_State *L) {
  luaL_checktype(L, 1, LUA_TFUNCTION);
  int status = lua_pcall(L, lua_gettop(L) - 1, LUA_MULTRET, 0);
  if (status != LUA_OK && lua_gettop(L) != 1)
    return luaL_error(L, "unexpected values after failed call");
  lua_pushinteger(L, status);
  lua_insert(L, 1);
  return lua_gettop(L);
}

/* The original error object remains owned by the shared Lua heap.
 * There is no protection on the sibling itself. */
static int sibling_error(lua_State *L) {
  luaL_checkany(L, 1);
  lua_State *sibling = lua_newthread(L);
  lua_pushvalue(L, 1);
  lua_xmove(L, sibling, 1);
  return lua_error(sibling);
}

static int fail(lua_State *L) {
  luaL_checkany(L, 1);
  lua_settop(L, 1);
  return lua_error(L);
}

int luaopen_native_ffi(lua_State *L) {
  static const luaL_Reg functions[] = {
    {"inspect", inspect}, {"detach", detach}, {"same_entry", same_entry},
    {"rebind", rebind}, {"first_upvalue", first_upvalue},
    {"identity", identity}, {"capture", capture}, {"invoke", invoke},
    {"protected_step", protected_step}, {"drive", drive},
    {"attempt", attempt}, {"fail", fail}, {"sibling_error", sibling_error},
    {NULL, NULL}
  };
  luaL_checkversion(L);
  luaL_newlib(L, functions);
  return 1;
}
