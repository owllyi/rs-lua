/* Every level is a distinct coroutine:
 *   protected -> lua_pcallk -> bridge -> lua_callk -> relay -> lua_resume
 * The innermost relay yields twice. The chain propagates each yield out
 * to the main thread, then routes the resume arguments back down. */
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef NDEBUG
#error "The continuation test requires assertions"
#endif

enum Mode { NORMAL, FAIL, RECOVER, CANCEL, CLOSE_FAIL, FOREIGN, EARLY, MODES };
static const char *const names[] = {
  "normal", "fail", "recover", "cancel", "close-fail", "foreign", "early"
};
static int mode, depth, closed, handled, calls, protected_calls, pauses;
static int original, replacement, other_closed;
static lua_State *other;

static int panic_report(lua_State *L) {
  fprintf(stderr, " unexpected panic, sibling=%d status=%d top=%d\n",
          L == other, lua_status(L), lua_gettop(L));
  _Exit(3);
}

static int replace(lua_State *L) {
  assert(L == other && lua_touserdata(L, 2) == &original);
  ++other_closed;
  lua_pushlightuserdata(L, &replacement);
  return lua_error(L);
}

static void mark(lua_State *L) {
  /* The __close closure is on top, above the object being marked. */
  lua_createtable(L, 0, 1);
  lua_insert(L, -2);
  lua_setfield(L, -2, "__close");
  lua_setmetatable(L, -2);
  lua_toclose(L, -1);
}

/* Only the unprotected sibling closes on foreign errors. Its replacement
 * travels directly to the protected main thread, bypassing local handlers. */
static int foreign_error(void) {
  lua_newtable(other);
  lua_pushcfunction(other, replace);
  mark(other);
  lua_pushlightuserdata(other, &original);
  return lua_error(other);
}

static int release(lua_State *L) {
  lua_State *child = lua_tothread(L, lua_upvalueindex(1));
  int d = (int)lua_tointeger(L, lua_upvalueindex(2));
  ++closed;
  int failed = mode == FAIL || (mode == RECOVER && d == 0);
  const char *error = lua_isnoneornil(L, 2) ? "ok" :
                      lua_touserdata(L, 2) == &replacement ? "replacement" : "unknown";
  printf(" close%d:%d:%s", d, lua_gettop(L), error);
  if (mode != FOREIGN && mode != EARLY) {
    assert(lua_gettop(L) == 1 + failed);
    if (failed) assert(lua_touserdata(L, 2) == &replacement);
  }
  if (child && lua_status(child) == LUA_YIELD) {
    int rc = lua_closethread(child, L);
    if (rc != LUA_OK) {
      assert(lua_gettop(child) == 1);
      lua_xmove(child, L, 1);
      return lua_error(L);
    }
  }
  if (mode == CLOSE_FAIL && d == 0) {
    lua_pushlightuserdata(L, &replacement);
    return lua_error(L);
  }
  return 0;
}

static int transform(lua_State *L) {
  int d = (int)lua_tointeger(L, lua_upvalueindex(1));
  assert(!lua_isyieldable(L) && lua_gettop(L) == 1);
  assert(lua_touserdata(L, 1) == (d == 0 ? &original : &replacement));
  ++handled;
  printf(" handler%d", d);
  lua_pushlightuserdata(L, &replacement);
  return 1;
}

static int protected_entry(lua_State *L);
static int relay_step(lua_State *L, int status, lua_KContext round) {
  int d = (int)lua_tointeger(L, 1);
  assert(lua_gettop(L) == 3 + (round != 0));
  assert(status == (round ? LUA_YIELD : LUA_OK));
  if (round) {
    assert(lua_tointeger(L, 4) == 100 + round);
    lua_pop(L, 1);
  }
  if (d == 0) {
    if (mode == EARLY || (round == 2 && mode == FOREIGN)) return foreign_error();
    if (round == 2) {
      if (mode == FAIL || mode == RECOVER) {
        lua_pushlightuserdata(L, &original);
        return lua_error(L);
      }
      lua_pushinteger(L, 42);
      lua_pushnil(L);
      return 2;
    }
    lua_pushinteger(L, round + 1);
  } else {
    lua_State *child = lua_tothread(L, 2);
    assert(child);
    if (round) lua_pushinteger(child, 100 + round);
    int n = -1;
    int rc = lua_resume(child, L, 1, &n);
    if (rc == LUA_OK) {
      assert(n == 3 && lua_isnil(child, -1));
      lua_xmove(child, L, 3);
      return 3;
    }
    if (rc != LUA_YIELD) {
      assert(rc == LUA_ERRRUN && lua_touserdata(child, -1) == &replacement);
      assert(lua_closethread(child, L) == LUA_ERRRUN);
      assert(lua_gettop(child) == 1 && lua_touserdata(child, 1) == &replacement);
      lua_xmove(child, L, 1);
      return lua_error(L);
    }
    assert(n == 1 && lua_tointeger(child, -1) == round + 1);
    lua_xmove(child, L, 1);
  }
  return lua_yieldk(L, 1, round + 1, relay_step);
}

static int relay(lua_State *L) {
  int d = (int)lua_tointeger(L, 1);
  if (d) {
    lua_State *child = lua_newthread(L);
    lua_pushcfunction(child, protected_entry);
    lua_pushinteger(child, d - 1);
  } else lua_pushnil(L);
  lua_newtable(L);
  lua_pushvalue(L, 2);
  lua_pushvalue(L, 1);
  lua_pushcclosure(L, release, 2);
  mark(L);
  return relay_step(L, LUA_OK, 0);
}

static int bridge_done(lua_State *L, int status, lua_KContext ctx) {
  assert(status == LUA_YIELD && ctx == -100 - lua_tointeger(L, 1));
  assert(lua_gettop(L) == 4 && lua_tointeger(L, 2) == 42);
  assert(lua_isnil(L, 3) && lua_isnil(L, 4));
  ++calls;
  printf(" call%d", (int)lua_tointeger(L, 1));
  return 3;
}

static int bridge(lua_State *L) {
  lua_pushcfunction(L, relay);
  lua_pushvalue(L, 1);
  lua_callk(L, 1, 3, -100 - lua_tointeger(L, 1), bridge_done);
  abort(); /* no synchronous return */
}

static int recovered(lua_State *L, int status, lua_KContext ctx) {
  assert(ctx == 77 && status == LUA_YIELD && lua_gettop(L) == 4);
  assert(lua_touserdata(L, 3) == &replacement && lua_tointeger(L, 4) == 103);
  lua_pushinteger(L, 42);
  lua_pushnil(L);
  lua_pushnil(L);
  return 3;
}

static int protected_done(lua_State *L, int status, lua_KContext ctx) {
  int d = (int)lua_tointeger(L, 1);
  assert(ctx == 200 + d && lua_tocfunction(L, 2) == transform);
  assert(lua_isyieldable(L) && lua_status(L) == LUA_OK);
  ++protected_calls;
  printf(" pcall%d:%d", d, status);
  if (status == LUA_ERRRUN) {
    assert(lua_gettop(L) == 3 && lua_touserdata(L, 3) == &replacement);
    if (mode == RECOVER && d == 0) {
      lua_pushinteger(L, 3);
      return lua_yieldk(L, 1, 77, recovered);
    }
    return lua_error(L);
  }
  assert(status == LUA_YIELD && lua_gettop(L) == 5);
  assert(lua_tointeger(L, 3) == 42 && lua_isnil(L, 4) && lua_isnil(L, 5));
  return 3;
}

static int protected_entry(lua_State *L) {
  lua_pushvalue(L, 1);
  lua_pushcclosure(L, transform, 1);
  lua_pushcfunction(L, bridge);
  lua_pushvalue(L, 1);
  lua_pcallk(L, 1, LUA_MULTRET, 2, 200 + lua_tointeger(L, 1), protected_done);
  abort();
}

static int drive(lua_State *L) {
  lua_State *T = lua_newthread(L);
  lua_pushcfunction(T, protected_entry);
  lua_pushinteger(T, depth);
  for (;;) {
    int n = -1;
    int status = lua_resume(T, L, 1, &n);
    if (status == LUA_YIELD) {
      ++pauses;
      printf(" yield%d", pauses);
      assert(n == 1 && lua_tointeger(T, -1) == pauses && pauses <= 3);
      lua_pop(T, 1);
      assert(lua_checkstack(T, 256));
      lua_gc(L, LUA_GCCOLLECT);
      if (mode == CANCEL || mode == CLOSE_FAIL) {
        status = lua_closethread(T, L);
        assert(status == (mode == CANCEL ? LUA_OK : LUA_ERRRUN));
        assert(lua_gettop(T) == (mode == CANCEL ? 0 : 1));
        if (mode == CLOSE_FAIL) assert(lua_touserdata(T, -1) == &replacement);
        break;
      }
      lua_pushinteger(T, 100 + pauses);
    } else {
      if (mode == FAIL) {
        assert(status == LUA_ERRRUN && lua_touserdata(T, -1) == &replacement);
        assert(lua_closethread(T, L) == LUA_ERRRUN);
        assert(lua_gettop(T) == 1 && lua_touserdata(T, 1) == &replacement);
      } else {
        assert(status == LUA_OK && n == 3 && lua_gettop(T) == 3);
        assert(lua_tointeger(T, 1) == 42 && lua_isnil(T, 2) && lua_isnil(T, 3));
      }
      break;
    }
  }
  assert(lua_closethread(T, L) == LUA_OK && lua_gettop(T) == 0);
  assert(luaL_loadstring(T, "return 42") == LUA_OK);
  int n = -1;
  assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1 && lua_tointeger(T, 1) == 42);
  return 0;
}

static int unexpected(lua_State *L) { (void)L; abort(); }
int main(int argc, char **argv) {
  assert(argc == 3);
  for (mode = 0; mode < MODES && strcmp(argv[1], names[mode]); ++mode) {}
  depth = atoi(argv[2]);
  assert(mode < MODES && depth >= 0 && depth <= 24);
  setbuf(stdout, NULL);
  printf("%s %d", names[mode], depth);
  lua_State *L = luaL_newstate();
  assert(L);
  lua_atpanic(L, panic_report);
  other = lua_newthread(L);
  lua_pushcfunction(L, unexpected);
  lua_pushcfunction(L, drive);
  int status = lua_pcall(L, 0, 0, 2);
  if (mode == EARLY || mode == FOREIGN) {
    assert(status == LUA_ERRRUN && lua_gettop(L) == 3);
    assert(lua_status(other) == LUA_ERRRUN && lua_gettop(other) == 1);
    assert(lua_touserdata(other, 1) == &replacement && lua_touserdata(L, 3) == &replacement);
    /* No local close or continuation may observe this non-local transfer. */
    if (other_closed != 1 || closed || handled || calls || protected_calls) {
      fprintf(stderr, " wrong transfer: sibling=%d closes=%d handlers=%d calls=%d pcalls=%d\n",
              other_closed, closed, handled, calls, protected_calls);
      return 1;
    }
    assert(pauses == (mode == EARLY ? 0 : 2));
  } else {
    int cancel = mode == CANCEL || mode == CLOSE_FAIL;
    assert(status == LUA_OK && lua_gettop(L) == 2);
    assert(closed == depth + 1 && !other_closed);
    assert(pauses == (cancel ? 1 : mode == RECOVER ? 3 : 2));
    assert(protected_calls == (cancel ? 0 : depth + 1));
    assert(handled == (mode == FAIL ? depth + 1 : mode == RECOVER));
    assert(calls == (cancel || mode == FAIL ? 0 : depth + (mode != RECOVER)));
  }
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  assert(luaL_dostring(L, "return 6*7") == LUA_OK && lua_tointeger(L, 1) == 42);
  lua_close(L);
  puts(" OK");
}
