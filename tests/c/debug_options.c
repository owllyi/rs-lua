/* lua_getinfo can emit 'f' and 'L' before reporting an unsupported option.
 * Check the slots seen by a message handler and on a selected thread. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static const char *option;
static int other, inactive, invalid, outputs, handled;

static void hook(lua_State *L, lua_Debug *ar) { (void)L; (void)ar; }

static void check_outputs(lua_State *L, int start) {
  if (strchr(option, 'f')) assert(lua_isfunction(L, start++));
  if (strchr(option, 'L')) {
    assert(lua_istable(L, start));
    lua_pushnil(L);
    assert(lua_next(L, start) && lua_isinteger(L, -2) && lua_toboolean(L, -1));
    lua_pop(L, 2);
  }
}

static int handler(lua_State *L) {
  assert(++handled == 1 && lua_gettop(L) == 1);
  assert(strstr(lua_tostring(L, 1), "invalid option"));
  lua_Debug ar;
  assert(lua_getstack(L, 1, &ar) && lua_getinfo(L, "n", &ar));
  assert(ar.name && !strcmp(ar.name, "getinfo"));
  int slot = 3 + other;
  if (inactive && option[0] != '>') {
    assert(lua_getlocal(L, &ar, slot++));
    const char *prefix = lua_tostring(L, -1);
    assert(prefix && *prefix == '>' && !strcmp(prefix + 1, option));
    lua_pop(L, 1);
  }
  if (!other && outputs) {
    for (int j = 0; j < outputs; ++j) assert(lua_getlocal(L, &ar, slot++));
    check_outputs(L, 2);
    lua_pop(L, outputs);
  }
  assert(!lua_getlocal(L, &ar, slot) && lua_gettop(L) == 1);
  return 1;
}

static void run(lua_State *L, const char *query) {
  other = !strncmp(query, "co,", 3);
  inactive = query[other ? 3 : 0] == 'f';
  int absent = query[other ? 3 : 0] == '9';
  invalid = option[0] == '>' || (!absent && strspn(option, "nSlutrfL") != strlen(option));
  outputs = invalid && option[0] != '>' ? !!strchr(option, 'f') + !!strchr(option, 'L') : 0;
  handled = 0;
  char code[512];
  snprintf(code, sizeof(code),
           "local function f(x) return x end\n"
           "co=coroutine.create(function() coroutine.yield(54) end)\n"
           "assert(coroutine.resume(co))\n"
           "return debug.getinfo(%s,'%s')", query, option);
  lua_pushcfunction(L, handler);
  assert(luaL_loadbufferx(L, code, strlen(code), "=debug-options", "t") == LUA_OK);
  int rc = lua_pcall(L, 0, LUA_MULTRET, 1);
  assert(rc == (invalid ? LUA_ERRRUN : LUA_OK) && handled == invalid);
  assert(lua_gettop(L) == 2);
  if (!invalid) assert(absent ? lua_isnil(L, -1) : lua_istable(L, -1));
  lua_getglobal(L, "co");
  lua_State *T = lua_tothread(L, -1);
  assert(T && lua_status(T) == LUA_YIELD);
  assert(lua_gettop(T) == (other ? outputs : 0));
  if (other && outputs) {
    assert(lua_checkstack(T, 1024));
    lua_gc(L, LUA_GCCOLLECT);
    check_outputs(T, 1);
  }
  printf("%s %s %d %d\n", query, option, rc, lua_gettop(T));
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(void) {
  static const char *opts[] = {"?", "L?", "?f", "f?L", "Luf?frSLnr", "SfLruntl????",
                               ">f", "x>y", "fL", ""};
  static const char *queries[] = {"f", "1", "co,f", "co,1", "999", "co,999"};
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 10);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK | LUA_COLIBK, 0);
  for (int hooks = 0; hooks <= 1; ++hooks) {
    if (hooks) lua_sethook(L, hook, LUA_MASKRET, 0);
    for (size_t i = 0; i < sizeof(opts)/sizeof(opts[0]); ++i) {
      option = opts[i];
      for (size_t j = 0; j < sizeof(queries)/sizeof(queries[0]); ++j)
        run(L, queries[j]);
    }
    // '>' crosses the short-string boundary at 40 option bytes.
    // Repeated flags still appear verbatim in the error handler's frame.
    for (size_t n = 38; n <= 41; ++n) {
      char buf[42];
      memset(buf, 'f', n);
      buf[n - 2] = 'L';
      buf[n] = 0;
      option = buf;
      for (int valid = 0; valid <= 1; ++valid) {
        buf[n - 1] = valid ? 'S' : '?';
        run(L, "f");
        run(L, "co,f");
      }
    }
  }
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  return 0;
}
