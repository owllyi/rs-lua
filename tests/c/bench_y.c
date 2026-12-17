#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

/* Command line: MODE COUNT. Emit digest and CPU ns for tools/paired.py. */
enum { YIELDK, CALLK, PCALLK, C_CLOSE, LUA_CLOSE, UNWIND, ERRFUNC,
       LEAF, ONE_C, ONE_YIELD, SYNC_MAIN, SYNC_CO, LOCAL_SYNC, LOCAL_YIELD };
static int closed;

static void *alloc(void *ud, void *p, size_t old, size_t n) {
  (void)ud; (void)old;
  if (n) return realloc(p, n);
  free(p);
  return NULL;
}

static int64_t ns(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ts)) abort();
  return ts.tv_sec * 1000000000LL + ts.tv_nsec;
}

#include "bench_steps.h"

static int pause_value(lua_State *T) { return lua_yield(T, 1); }

static int after(lua_State *T, int status, lua_KContext ctx) {
  if (status != LUA_YIELD || ctx != 17) abort();
  lua_pushinteger(T, lua_tointeger(T, 1) + 1);
  return 1;
}

static int bridge(lua_State *T) {
  lua_callk(T, 1, 1, 17, after);
  abort();
}

static int protected_bridge(lua_State *T) {
  lua_pcallk(T, 1, 1, 0, 17, after);
  abort();
}

static int passthrough(lua_State *T) { (void)T; return 1; }
static int sync_bridge(lua_State *T) {
  lua_callk(T, 1, 1, 17, after);
  lua_pushinteger(T, lua_tointeger(T, 1) + 1);
  return 1;
}

static int64_t thread_work(lua_State *L, int mode, int n) {
  lua_State *T = lua_newthread(L);
  lua_pushvalue(L, 1);
  lua_xmove(L, T, 1);
  lua_pushinteger(T, n);
  int nr, status = lua_resume(T, L, 1, &nr);
  int64_t sum = 0;
  if (mode == LEAF || mode == ONE_C || mode == SYNC_CO || mode == LOCAL_SYNC) {
    if (status != LUA_OK || nr != 1) abort();
    sum = lua_tointeger(T, -1);
  } else if (mode == YIELDK) {
    if (status != LUA_YIELD || nr != 0) abort();
    for (int i = 0; i < n; ++i) {
      lua_pushinteger(T, i);
      status = lua_resume(T, L, 1, &nr);
      if (status != (i == n-1 ? LUA_OK : LUA_YIELD) || nr != 1) abort();
      sum += lua_tointeger(T, -1);
      lua_pop(T, 1);
    }
  } else {
    for (int i = 0; i < n; ++i) {
      if (status != LUA_YIELD || nr != 1 || lua_tointeger(T, -1) != i) abort();
      lua_pop(T, 1);
      lua_pushinteger(T, i);
      status = lua_resume(T, L, 1, &nr);
    }
    if (status != LUA_OK || nr != 1) abort();
    sum = lua_tointeger(T, -1);
  }
  lua_pop(L, 1);
  return sum;
}

static int onclose(lua_State *L) {
  (void)L;
  ++closed;
  return 0;
}

static int slot(lua_State *L) {
  lua_toclose(L, 1);
  return 1;
}

static int unwind(lua_State *L) {
  lua_toclose(L, 1);
  return lua_error(L);
}

static int fail(lua_State *L) { return lua_error(L); }

static int handler(lua_State *L) {
  lua_pushinteger(L, lua_tointeger(L, 1) + 1);
  return 1;
}

static int64_t run(lua_State *L, int mode, int n) {
  int64_t sum = 0;
  closed = 0;
  if (mode == SYNC_MAIN) {
    lua_pushvalue(L, 1); lua_pushinteger(L, n);
    if (lua_pcall(L, 1, 1, 0) != LUA_OK) abort();
    sum = lua_tointeger(L, -1); lua_pop(L, 1);
  } else if (mode <= PCALLK || mode >= LEAF) sum = thread_work(L, mode, n);
  else if (mode == LUA_CLOSE) {
    lua_pushvalue(L, 1); lua_pushvalue(L, 2); lua_pushinteger(L, n);
    if (lua_pcall(L, 2, 1, 0) != LUA_OK) abort();
    sum = lua_tointeger(L, -1);
    lua_pop(L, 1);
  } else if (mode == ERRFUNC) {
    for (int i = 0; i < n; ++i) {
      lua_pushcfunction(L, fail); lua_pushinteger(L, i);
      if (lua_pcall(L, 1, 1, 1) != LUA_ERRRUN) abort();
      sum += lua_tointeger(L, -1);
      lua_pop(L, 1);
    }
  } else {
    int status = mode == UNWIND ? LUA_ERRRUN : LUA_OK;
    for (int i = 0; i < n; ++i) {
      lua_pushvalue(L, 1); lua_pushvalue(L, 2); lua_pushinteger(L, i + 1);
      if (lua_pcall(L, 2, 1, 0) != status) abort();
      sum += lua_tointeger(L, -1);
      lua_pop(L, 1);
    }
  }
  int slots = mode >= C_CLOSE && mode <= UNWIND;
  if (sum != (int64_t)n * (n + 1LL) / 2 || closed != (slots ? n : 0)
      || lua_gettop(L) != 1 + slots) abort();
  return sum;
}

int main(int argc, char **argv) {
  assert(argc == 3);
  int mode = atoi(argv[1]), n = atoi(argv[2]);
  assert(mode >= YIELDK && mode <= LOCAL_YIELD && n > 0);
  lua_State *L = lua_newstate(alloc, NULL, 86);
  assert(L);
  if (mode == YIELDK) lua_pushcfunction(L, start);
  else if (mode >= LEAF) {
    int yielding = mode == ONE_YIELD || mode == LOCAL_YIELD;
    lua_register(L, "pause", yielding ? pause_value : passthrough);
    lua_register(L, "bridge", yielding ? bridge : sync_bridge);
    const char *source = mode == LEAF
      ? "local n=...; local function pause(i) return i end; local s=0; for i=0,n-1 do s=s+pause(i)+1 end; return s"
      : (mode == ONE_C || mode == ONE_YIELD)
      ? "local n=...; local pause=pause; local s=0; for i=0,n-1 do s=s+pause(i)+1 end; return s"
      : mode >= LOCAL_SYNC
      ? "local n=...; local bridge,pause=bridge,pause; local function f(i) return pause(i) end; local s=0; for i=0,n-1 do s=s+bridge(f,i) end; return s"
      : "local n=...; local function f(i) return pause(i) end; local s=0; for i=0,n-1 do s=s+bridge(f,i) end; return s";
    if (luaL_loadstring(L, source)) abort();
  }
  else if (mode == CALLK || mode == PCALLK) {
    lua_register(L, "pause", pause_value);
    lua_register(L, "bridge", mode == CALLK ? bridge : protected_bridge);
    if (luaL_loadstring(L, "local n=...; local function f(i) return pause(i) end;"
                          "local s=0; for i=0,n-1 do s=s+bridge(f,i) end; return s")) abort();
  } else if (mode == ERRFUNC) lua_pushcfunction(L, handler);
  else {
    if (mode == LUA_CLOSE) {
      if (luaL_loadstring(L, "local g,n=...; local s=0;"
          "for i=1,n do local v <close> = g; s=s+i end; return s")) abort();
    } else lua_pushcfunction(L, mode == UNWIND ? unwind : slot);
    lua_newtable(L); lua_newtable(L);
    lua_pushcfunction(L, onclose); lua_setfield(L, -2, "__close");
    lua_setmetatable(L, -2);
  }
  run(L, mode, n < 20 ? 1 : n / 20);
  int64_t t = ns();
  int64_t digest = run(L, mode, n);
  int64_t elapsed = ns() - t;
  lua_close(L);
  printf("%lld %lld\n", (long long)digest, (long long)elapsed);
}
