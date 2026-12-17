/* Cross-checks that require Y01, Y02 and message handlers together. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static int guard(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  lua_newtable(L); lua_newtable(L);
  lua_pushvalue(L, 1); lua_setfield(L, -2, "__close");
  lua_setmetatable(L, -2);
  return 1;
}

static int pause_values(lua_State *T) {
  return lua_yield(T, lua_gettop(T));
}

static int results(lua_State *T) {
  lua_toclose(T, 1);
  lua_pushinteger(T, 23); lua_pushnil(T); lua_pushinteger(T, 42);
  return 3;
}

static void suspended(lua_State *T, lua_State *L, int nargs, int id) {
  int n = -1;
  assert(lua_resume(T, L, nargs, &n) == LUA_YIELD);
  assert(n == 1 && lua_tointeger(T, -1) == id);
  lua_pop(T, 1);
  assert(lua_checkstack(T, 2048));
  lua_gc(L, LUA_GCCOLLECT);
}

static void returns(lua_State *L) {
  lua_State *T = lua_newthread(L);
  assert(luaL_loadstring(T, "local function g(i) return guard(function()"
         " if pause(i) ~= i+10 then raise(-1) end end) end;"
         "local a <close> = g(1); do local b <close> = g(3) end;"
         "return results(g(2))") == LUA_OK);
  /* OP_CLOSE, marked C result frame, then open-ended OP_RETURN. */
  for (int i = 3; i > 0; --i) {
    suspended(T, L, i == 3 ? 0 : 1, i);
    lua_pushinteger(T, i + 10);
  }
  int n = -1;
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 3 && lua_gettop(T) == 3);
  assert(lua_tointeger(T, 1) == 23 && lua_isnil(T, 2) && lua_tointeger(T, 3) == 42);
  lua_pop(L, 1);
}

static int handled, closed, continued, yielding;

static int handler(lua_State *T) {
  assert(lua_gettop(T) == 1 && !lua_isyieldable(T));
  assert(handled == closed && handled < 2);
  int err = 10 * ++handled;
  assert(lua_tointeger(T, 1) == err);
  lua_pushinteger(T, err + 1);
  return 1;
}

static int observe(lua_State *T) {
  ++closed;
  assert(lua_gettop(T) == 2 && handled == closed);
  assert(lua_tointeger(T, 1) == 3 - closed);
  assert(lua_tointeger(T, 2) == 10 * closed + 1);
  return yielding ? lua_yield(T, 1) : 0;
}

static int after(lua_State *T, int status, lua_KContext ctx) {
  ++continued;
  assert(status == LUA_ERRRUN && ctx == 81 && closed == 2);
  assert(lua_gettop(T) == 3 && lua_tocfunction(T, 2) == handler);
  assert(lua_tointeger(T, 3) == 21);
  return 1;
}

static int protect(lua_State *T) {
  lua_pushcfunction(T, handler);
  lua_pushvalue(T, 1);
  lua_pcallk(T, 0, 0, 2, 81, after);
  assert(0 && "error should enter continuation");
  return 0;
}

static void errors(lua_State *L) {
  const char *src =
    "local a <close> = guard(function(_, e) observe(1,e) end);"
    "local b <close> = guard(function(_, e) observe(2,e); raise(20) end);"
    "raise(10)";
  handled = closed = continued = yielding = 0;
  lua_pushcfunction(L, handler);
  assert(luaL_loadstring(L, src) == LUA_OK);
  assert(lua_pcall(L, 0, 0, -2) == LUA_ERRRUN);
  assert(handled == 2 && closed == 2 && lua_tointeger(L, -1) == 21);
  lua_pop(L, 2);

  handled = closed = 0;
  yielding = 1;
  lua_State *T = lua_newthread(L);
  lua_pushcfunction(T, protect);
  assert(luaL_loadstring(T, src) == LUA_OK);
  suspended(T, L, 1, 11);
  assert(handled == 1 && closed == 1 && !continued);
  suspended(T, L, 0, 21);
  assert(handled == 2 && closed == 2 && !continued);
  int n = -1;
  assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1);
  assert(continued == 1 && lua_tointeger(T, 1) == 21);
  lua_pop(L, 1);
}

static int finish(lua_State *T) {
  assert(lua_gettop(T) == 1 && !lua_isyieldable(T));
  ++closed;
  return 0;
}

static void cancel(lua_State *L) {
  closed = 0;
  lua_State *T = lua_newthread(L);
  assert(luaL_loadstring(T, "local a <close> = guard(finish);"
         "local b <close> = guard(function() pause(2); raise(-1) end);"
         "return 42") == LUA_OK);
  suspended(T, L, 0, 2);
  /* The suspended close is already unlinked. Only 'a' remains. */
  assert(lua_closethread(T, L) == LUA_OK && closed == 1 && lua_gettop(T) == 0);
  assert(luaL_loadstring(T, "local a <close> = guard(function() pause(2) end);"
         "pause(1)") == LUA_OK);
  suspended(T, L, 0, 1);
  assert(lua_closethread(T, L) == LUA_ERRRUN);
  assert(lua_status(T) == LUA_OK && lua_gettop(T) == 1 && lua_type(T, 1) == LUA_TSTRING);
  lua_pop(L, 1);
}

/* A C function returns with a pending close that raises an error. Its
 * failed frame stays available until the caller closes the coroutine. */
static void c_return_error(lua_State *L) {
  lua_State *T = lua_newthread(L);
  assert(luaL_loadstring(T,
    "local a <close> = guard(function(_,e) if e==31 then raise(32) end end);"
    "return results(guard(function()raise(31)end))") == LUA_OK);
  int n = 0;
  assert(lua_resume(T, L, 0, &n) == LUA_ERRRUN);
  assert(n >= 1 && lua_tointeger(T,-1) == 31);
  lua_Debug frame;
  assert(lua_getstack(T,0,&frame) && lua_getinfo(T,"S",&frame));
  assert(!strcmp(frame.what,"C"));
  lua_pop(T,1);
  assert(lua_closethread(T,L)==LUA_ERRRUN && lua_tointeger(T,-1)==32);
  lua_pop(L,1);
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 88);
  assert(L);
  lua_register(L, "pause", pause_values);
  lua_register(L, "guard", guard);
  lua_register(L, "results", results);
  lua_register(L, "raise", lua_error);
  lua_register(L, "observe", observe);
  lua_register(L, "finish", finish);
  for (int i = 0; i < 32; ++i) {
    lua_gc(L, i % 2 ? LUA_GCGEN : LUA_GCINC);
    returns(L);
    errors(L);
    cancel(L);
    c_return_error(L);
    assert(lua_gettop(L) == 0);
  }
  assert(lua_gettop(L) == 0);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("yielding close, result preservation, protected unwind and cancellation OK");
}
