/* Run each mode in a separate process. A panic must never jump past Rust.
 * Each nested level has a live lua_resume between two C callbacks. */
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static lua_State *child;
static int original, replacement, closed, remaining;

static int panic_exit(lua_State *L) {
  fprintf(stderr, "panic: child=%d status=%d top=%d replacement=%d closed=%d\n",
          L == child, lua_status(L), lua_gettop(L),
          lua_touserdata(L, -1) == &replacement, closed);
  _Exit(2);
}

static int replace_error(lua_State *L) {
  assert(L == child && lua_touserdata(L, 2) == &original);
  closed++;
  lua_pushlightuserdata(L, &replacement);
  return lua_error(L);
}

static int throw_on_child(lua_State *L) {
  (void)L;
  lua_newtable(child);
  lua_newtable(child);
  lua_pushcfunction(child, replace_error);
  lua_setfield(child, -2, "__close");
  lua_setmetatable(child, -2);
  lua_toclose(child, -1);
  lua_pushlightuserdata(child, &original);
  return lua_error(child);
}

static int handler(lua_State *L) {
  (void)L;
  abort(); /* Only the failing thread processes its own error handler. */
}

static int hook_mode, no_from, fired;

static void trigger(lua_State *L, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKLINE);
  lua_sethook(L, NULL, 0, 0);
  assert(lua_checkstack(L, 2048));
  lua_gc(L, LUA_GCCOLLECT);
  fired++;
  throw_on_child(L);
  abort();
}

static int reading, writing, caught, mixed, followup, handled;

static int local_handler(lua_State *L) {
  assert(lua_touserdata(L, 1) == &original);
  handled++;
  return 1;
}

static const char *reader(lua_State *L, void *ud, size_t *len) {
  int *phase = ud;
  if (!(*phase)++) {
    *len = 7;
    return "return ";
  }
  throw_on_child(L);
  abort();
}

static int writer(lua_State *L, const void *p, size_t len, void *ud) {
  (void)p; (void)len; (void)ud;
  if (mixed) {
    int phase = 0;
    (void)lua_load(L, reader, &phase, "=nested", "t");
    abort();
  }
  return throw_on_child(L);
}

static int outer(lua_State *L) {
  if (!remaining) {
    if (reading) {
      int phase = 0;
      int code = lua_load(L, reader, &phase, "=probe", "t");
      /* The main reader itself is protected by lua_load. A reader
       * on a resumed thread must instead propagate to the main state. */
      assert(code == LUA_ERRRUN && lua_gettop(L) == 1);
      caught++;
      if (followup) {
        lua_pushlightuserdata(L, &original);
        return lua_error(L);
      }
      return 1;
    }
    if (writing) {
      assert(luaL_loadstring(L, "return 23") == LUA_OK);
      (void)lua_dump(L, writer, NULL, 0);
      abort();
    }
    return throw_on_child(L);
  }
  remaining--;
  lua_State *middle = lua_newthread(L);
  if (hook_mode && !remaining) {
    assert(luaL_loadstring(middle, "local n = 1; return n") == LUA_OK);
    lua_sethook(middle, trigger, LUA_MASKLINE, 0);
  } else {
    lua_pushcfunction(middle, outer);
  }
  int n = 0;
  (void)lua_resume(middle, no_from ? NULL : L, 0, &n);
  abort();  /* The main protected call must catch the error. */
}

int main(int argc, char **argv) {
  int depth = argc == 1 ? 0 : atoi(argv[1]);
  remaining = depth;
  hook_mode = argc > 3 && !strcmp(argv[3], "hook");
  followup = argc > 3 && !strcmp(argv[3], "reader-local");
  reading = followup || (argc > 3 && !strcmp(argv[3], "reader"));
  mixed = argc > 3 && !strcmp(argv[3], "mixed");
  writing = mixed || (argc > 3 && !strcmp(argv[3], "writer"));
  no_from = argc > 4;
  assert(depth >= 0 && depth <= 160 && (!hook_mode || depth));
  lua_State *L = luaL_newstate();
  assert(L);
  lua_atpanic(L, panic_exit);
  child = lua_newthread(L);
  if (argc > 1 && !strcmp(argv[1], "direct-load")) {
    int phase = 0;
    int status = lua_load(L, reader, &phase, "=direct", "t");
    assert(status == LUA_ERRRUN && closed == 1 && lua_gettop(L) == 2);
    assert(lua_touserdata(L, -1) == &replacement);
    lua_settop(L, 0);
    assert(luaL_dostring(L, "return 42") == LUA_OK && lua_tointeger(L, -1) == 42);
    lua_close(L);
    puts("direct load OK");
    return 0;
  }
  int errfunc = argc > 2 && !strcmp(argv[2], "handler") ? 2 : 0;
  if (errfunc) lua_pushcfunction(L, followup ? local_handler : handler);
  lua_pushcfunction(L, outer);
  int local = reading && !depth;
  int status = lua_pcall(L, 0, 1, errfunc);
  assert(status == (local && !followup ? LUA_OK : LUA_ERRRUN) && closed == 1);
  assert(caught == local && handled == followup);
  assert(lua_status(child) == LUA_ERRRUN && lua_gettop(child) == 1);
  assert(lua_gettop(L) == 2 + !!errfunc && lua_status(L) == LUA_OK);
  assert(lua_touserdata(child, -1) == &replacement);
  assert(lua_touserdata(L, -1) == (followup ? &original : &replacement));
  assert(!remaining && fired == hook_mode);
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  assert(luaL_dostring(L, "return 6*7") == LUA_OK);
  assert(lua_tointeger(L, -1) == 42);
  lua_close(L);
  printf("resume depth %d handler %d entry %s null %d OK\n", depth, !!errfunc,
         argc > 3 ? argv[3] : "callback", no_from);
  return 0;
}
