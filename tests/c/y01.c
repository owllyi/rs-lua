#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static lua_State *thread(lua_State *L) {
  lua_State *T = lua_newthread(L);
  assert(T && T != L && lua_tothread(L, -1) == T);
  assert(lua_status(T) == LUA_OK && lua_gettop(T) == 0);
  assert(!memcmp(lua_getextraspace(T), lua_getextraspace(L), LUA_EXTRASPACE));
  assert(!lua_pushthread(T));
  lua_xmove(T, L, 1);
  assert(lua_rawequal(L, -1, -2));
  lua_pop(L, 1);
  assert(lua_rawgeti(T, LUA_REGISTRYINDEX, LUA_RIDX_MAINTHREAD) == LUA_TTHREAD);
  assert(lua_tothread(T, 1) == L);
  lua_pop(T, 1);
  return T;  /* still rooted on the main stack */
}

static void same(lua_State *L, int idx, const char *name) {
  idx = lua_absindex(L, idx);
  assert(lua_istable(L, idx) && lua_checkstack(L, 1));
  assert(lua_getglobal(L, name) == LUA_TTABLE && lua_rawequal(L, idx, -1));
  lua_pop(L, 1);
}

static void resume(lua_State *T, lua_State *from, int nargs, int status, int n) {
  int got = -1;
  int rc = lua_resume(T, from, nargs, &got);
  if (rc != status || (rc != LUA_ERRRUN && got != n))
    fprintf(stderr, "resume expected (%d,%d), got (%d,%d)\n", status, n, rc, got);
  assert(rc == status && lua_status(T) == status);
  /* On an error only the top error object is specified by the API. */
  if (status == LUA_ERRRUN) assert(lua_gettop(T) > 0);
  else if (status == LUA_YIELD) assert(got == n && lua_gettop(T) >= n);
  else assert(got == n && lua_gettop(T) == n);
}

static void clean(lua_State *L) {
  assert(lua_tointeger(L, 1) == 1234);
  lua_settop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

static int pause_values(lua_State *T) {
  assert(lua_isyieldable(T) && lua_status(T) == LUA_OK);
  return lua_yield(T, lua_gettop(T));
}

/* Both continuations retain the C closure and the non-yielded stack prefix. */
static int again(lua_State *T, int status, lua_KContext ctx) {
  assert(status == LUA_YIELD && lua_status(T) == LUA_OK && lua_isyieldable(T));
  assert(lua_tointeger(T, lua_upvalueindex(1)) == 19);
  assert(lua_tointeger(T, 2) == 40 && lua_tointeger(T, 3) == 777);
  assert(lua_isnil(T, 4) && lua_tointeger(T, 5) == 7);
  same(T, 1, "token");
  if (ctx == -317) {
    assert(lua_gettop(T) == 5);
    return lua_yieldk(T, 0, 911, again);
  }
  assert(ctx == 911 && lua_gettop(T) == 6 && lua_tointeger(T, 6) == 8);
  lua_pushnil(T);
  return 3;
}

static int begin(lua_State *T) {
  assert(lua_isyieldable(T) && lua_gettop(T) == 2);
  same(T, 1, "token");
  lua_pushinteger(T, 777);
  lua_pushinteger(T, lua_tointeger(T, 2) + 2);
  lua_pushvalue(T, 1);
  return lua_yieldk(T, 2, -317, again);
}

static void exchange(lua_State *L) {
  lua_State *T = thread(L);
  lua_pushinteger(L, 19); lua_pushcclosure(L, begin, 1);
  lua_getglobal(L, "token"); lua_pushinteger(L, 40);
  lua_xmove(L, T, 3);
  resume(T, NULL, 2, LUA_YIELD, 2);
  lua_xmove(T, L, 2);
  assert(lua_gettop(L) == 4 && lua_tointeger(L, 3) == 42);
  same(L, 4, "token");
  lua_pop(L, 2);
  assert(lua_gettop(T) == 3 && lua_checkstack(T, 2048));
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushnil(L); lua_pushinteger(L, 7); lua_xmove(L, T, 2);
  resume(T, L, 2, LUA_YIELD, 0);
  lua_pushinteger(T, 8);
  resume(T, L, 1, LUA_OK, 3);
  assert(lua_tointeger(T, 1) == 7 && lua_tointeger(T, 2) == 8 && lua_isnil(T, 3));

  lua_settop(T, 0);
  int n = -1;
  assert(lua_resume(T, L, 0, &n) == LUA_ERRRUN);  /* no entry function */
  assert(lua_status(T) == LUA_OK && lua_type(T, -1) == LUA_TSTRING);
  assert(lua_resetthread(T) == LUA_OK && lua_gettop(T) == 0);
  lua_pushcfunction(T, pause_values);
  resume(T, L, 0, LUA_YIELD, 0);
  lua_pushnil(T); lua_getglobal(T, "token"); lua_pushnil(T);
  resume(T, NULL, 3, LUA_OK, 3);
  assert(lua_isnil(T, 1) && lua_isnil(T, 3));
  same(T, 2, "token");
  clean(L);
}

static int raise_error(lua_State *T) {
  assert(lua_gettop(T) == 1);
  return lua_error(T);
}

/* The prefix is mode, Lua function, sentinel. A protected call requests
   four results so its continuation must also see the padded nil. */
static int completed;

static int finish(lua_State *T, int status, lua_KContext ctx) {
  int protected_call = (int)lua_tointeger(T, 1);
  assert(ctx == (protected_call ? 215 : -125));
  assert(lua_gettop(T) >= 4 && lua_isfunction(T, 2) && lua_tointeger(T, 3) == 765);
  assert(lua_status(T) == LUA_OK && lua_isyieldable(T));
  assert(lua_checkstack(T, 4096));
  lua_gc(T, LUA_GCCOLLECT);
  assert(completed == -1);
  completed = status;
  if (status == LUA_ERRRUN) {
    assert(protected_call && lua_gettop(T) == 4);
    same(T, 4, "token");
    return 1;
  }
  assert(status == LUA_OK || status == LUA_YIELD);
  assert(lua_gettop(T) == 6 + protected_call && lua_tointeger(T, 4) == 42);
  same(T, 5, "token");
  assert(lua_tointeger(T, 6) == 40);
  if (protected_call) assert(lua_isnil(T, 7));
  return 3 + protected_call;
}

static int after_call(lua_State *T, int status, lua_KContext ctx) {
  assert(status == LUA_YIELD || status == LUA_ERRRUN);
  return finish(T, status, ctx);
}

static int bridge(lua_State *T) {
  assert(lua_gettop(T) == 2 && lua_isfunction(T, 2));
  int protected_call = (int)lua_tointeger(T, 1);
  lua_KContext ctx = protected_call ? 215 : -125;
  lua_pushinteger(T, 765);
  lua_pushvalue(T, 2);
  lua_pushinteger(T, 40);
  lua_getglobal(T, "token");
  if (protected_call) {
    assert(lua_pcallk(T, 2, 4, 0, ctx, after_call) == LUA_OK);
  } else {
    lua_callk(T, 2, LUA_MULTRET, ctx, after_call);
  }
  return finish(T, LUA_OK, ctx);  /* reached only on direct success */
}

static void bridges(lua_State *L) {
  for (int protected_call = 0; protected_call <= 1; ++protected_call)
    for (int yield = 0; yield <= 1; ++yield)
      for (int error = 0; error <= 1; ++error) {
        lua_State *T = thread(L);
        char src[240];
        snprintf(src, sizeof src, "local a,b=...; local v,t=%s; %s",
                 yield ? "pause(a,b)" : "41,b",
                 error ? "raise(t)" : "return v+1,t,a");
        completed = -1;
        lua_pushcfunction(T, bridge);
        lua_pushinteger(T, protected_call);
        assert(luaL_loadstring(T, src) == LUA_OK);
        int nargs = 2;
        if (yield) {
          resume(T, L, nargs, LUA_YIELD, 2);
          assert(completed == -1 && lua_tointeger(T, -2) == 40);
          same(T, -1, "token");
          lua_pop(T, 2);
          assert(lua_checkstack(T, 2000));
          lua_gc(L, LUA_GCCOLLECT);
          lua_pushinteger(T, 41);
          lua_getglobal(T, "token");
        }
        int uncaught = error && !protected_call;
        resume(T, L, nargs, uncaught ? LUA_ERRRUN : LUA_OK, error ? 1 : 3 + protected_call);
        if (error) {
          assert(completed == (uncaught ? -1 : LUA_ERRRUN));
          same(T, -1, "token");
          if (uncaught) {
            assert(lua_closethread(T, L) == LUA_ERRRUN);
            assert(lua_status(T) == LUA_OK && lua_gettop(T) == 1);
            same(T, 1, "token");
          }
        } else {
          assert(completed == (yield ? LUA_YIELD : LUA_OK));
          assert(lua_tointeger(T, 1) == 42 && lua_tointeger(T, 3) == 40);
          same(T, 2, "token");
          if (protected_call) assert(lua_isnil(T, 4));
        }
        clean(L);
      }
}

/* Two live stacks, both reachable only through the parent. Each getter
   crosses stacks while its captured cell is open, then after it closes. */
static void interleave(lua_State *L) {
  lua_State *co[2];
  for (int i = 0; i < 2; ++i) {
    lua_State *T = co[i] = thread(L);
    assert(luaL_loadstring(T, "local box={n=...};"
        "local d=pause(function() return box.n end);"
        "box.n=box.n+d; return box.n") == LUA_OK);
    lua_pushinteger(T, 40 + i);
    resume(T, L, 1, LUA_YIELD, 1);
    lua_xmove(T, L, 1);
    assert(lua_checkstack(T, 3000));
    lua_gc(L, LUA_GCCOLLECT);
  }
  for (int i = 1; i >= 0; --i) {
    lua_pushvalue(L, 3 + 2*i); lua_call(L, 0, 1);
    assert(lua_tointeger(L, -1) == 40 + i);
    lua_pop(L, 1);
    lua_pushinteger(co[i], 2);
    resume(co[i], L, 1, LUA_OK, 1);
    assert(lua_tointeger(co[i], 1) == 42 + i);
    lua_gc(L, LUA_GCCOLLECT);
    lua_pushvalue(L, 3 + 2*i); lua_call(L, 0, 1);
    assert(lua_tointeger(L, -1) == 42 + i);
    lua_pop(L, 1);
  }
  clean(L);
}

static int blocked(lua_State *T) {
  assert(!lua_isyieldable(T));
  return lua_yield(T, 0);
}

static int boundary(lua_State *T) {
  assert(lua_isyieldable(T));
  lua_pushcfunction(T, blocked);
  assert(lua_pcall(T, 0, 0, 0) == LUA_ERRRUN);
  assert(lua_type(T, -1) == LUA_TSTRING && lua_isyieldable(T));
  lua_pop(T, 1);
  return lua_yield(T, 0);
}

static void boundaries(lua_State *L) {
  assert(!lua_isyieldable(L));
  lua_pushcfunction(L, blocked);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN && lua_type(L, -1) == LUA_TSTRING);
  lua_pop(L, 1);
  lua_State *T = thread(L);
  lua_pushcfunction(T, boundary);
  resume(T, L, 0, LUA_YIELD, 0);
  resume(T, L, 0, LUA_OK, 0);
  clean(L);
}

static int closes, fail_close, had_error;

static int onclose(lua_State *T) {
  assert(++closes == 1 && lua_istable(T, 1));
  assert(lua_gettop(T) == 1 + had_error);
  if (had_error) same(T, 2, "token");
  if (fail_close) {
    lua_getglobal(T, "replacement");
    return lua_error(T);
  }
  return 0;
}

static int self_close(lua_State *T) {
  lua_closethread(T, T);
  assert(0 && "self-close must return to the resumer");
  return 0;
}

static void closing(lua_State *L) {
  for (had_error = 0; had_error <= 1; ++had_error)
    for (fail_close = 0; fail_close <= 1; ++fail_close) {
      closes = 0;
      lua_State *T = thread(L);
      assert(luaL_loadstring(T, "local g <close> = guard; pause(42); raise(token)") == LUA_OK);
      resume(T, L, 0, LUA_YIELD, 1);
      assert(lua_tointeger(T, -1) == 42);
      lua_pop(T, 1);
      if (had_error) {
        resume(T, L, 0, LUA_ERRRUN, -1);
        same(T, -1, "token");
      }
      assert(closes == 0);  /* an unprotected resume error does not unwind */
      lua_gc(L, LUA_GCCOLLECT);
      int error = had_error || fail_close;
      assert(lua_closethread(T, L) == (error ? LUA_ERRRUN : LUA_OK));
      assert(closes == 1 && lua_gettop(T) == error && lua_status(T) == LUA_OK);
      if (error) same(T, 1, fail_close ? "replacement" : "token");
      assert(lua_resetthread(T) == LUA_OK && lua_gettop(T) == 0 && closes == 1);
      clean(L);
    }
  had_error = fail_close = closes = 0;
  lua_State *T = thread(L);
  assert(luaL_loadstring(T, "local g <close> = guard; close_self(); return 99") == LUA_OK);
  resume(T, L, 0, LUA_OK, 0);
  assert(closes == 1);
  clean(L);
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 81);
  assert(L && lua_status(L) == LUA_OK);
  memset(lua_getextraspace(L), 0x6d, LUA_EXTRASPACE);
  assert(lua_pushthread(L) && lua_tothread(L, -1) == L);
  lua_pop(L, 1);
  lua_register(L, "pause", pause_values);
  lua_register(L, "raise", raise_error);
  lua_register(L, "close_self", self_close);
  lua_newtable(L); lua_setglobal(L, "token");
  lua_newtable(L); lua_setglobal(L, "replacement");
  lua_newtable(L); lua_newtable(L);
  lua_pushcfunction(L, onclose); lua_setfield(L, -2, "__close");
  lua_setmetatable(L, -2); lua_setglobal(L, "guard");
  lua_pushinteger(L, 1234);
  exchange(L);
  bridges(L);
  interleave(L);
  boundaries(L);
  closing(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("Y01 threads, yield/resume, callk/pcallk, open upvalues, reset and close OK");
}
