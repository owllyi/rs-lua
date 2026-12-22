/* A failed tail-call reserve must leave the old function and its PC paired. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

typedef struct { int armed, failures, missing; } Policy;
static void *allocate(void *ud, void *old, size_t was, size_t now) {
  Policy *p = ud;
  if (now == 0) { free(old); return NULL; }
  if (p->armed && old && now > was && now >= (p->missing ? 5000u : 2400u)) {
    ++p->failures;
    return NULL;
  }
  return realloc(old, now);
}

static int arm(lua_State *L) {
  void *ud;
  lua_getallocf(L, &ud);
  ((Policy *)ud)->armed = 1;
  return 0;
}

static void check(const char *params, int missing) {
  Policy policy = {0, 0, missing};
  lua_State *L = lua_newstate(allocate, &policy, 42);
  assert(L);
  lua_pushcfunction(L, arm);
  lua_setglobal(L, "arm");
  char code[4096] = "local function wide(";
  if (!missing) strcat(code, ")\n local ");
  for (int i = 0; i < 180; ++i)
    sprintf(code + strlen(code), "%sx%d", i ? "," : "", i);
  if (missing) strcat(code, ",...)");
  sprintf(code + strlen(code), "\n return x179\nend\nreturn function(%s)\n arm()\n return wide()\nend", params);
  lua_State *co = lua_newthread(L);
  assert(luaL_loadstring(co, code) == LUA_OK);
  lua_call(co, 0, 1);
  int count = 0;
  int status = lua_resume(co, L, 0, &count);
  policy.armed = 0;
  assert(status == LUA_ERRMEM && policy.failures > 0);
  assert(lua_type(co, -1) == LUA_TSTRING);
  lua_Debug ar;
  assert(lua_getstack(co, 0, &ar));
  assert(lua_getinfo(co, "Sl", &ar));
  printf("%s %d %d %s\n", params, ar.linedefined, ar.currentline, lua_tostring(co, -1));
  if (missing) {
    assert(ar.linedefined == 1 && ar.currentline == 1);
    assert(count == 181 && lua_gettop(co) == 181);
    for (int i = 1; i <= 180; ++i) {
      assert(lua_getlocal(co, &ar, i));
      assert(lua_isnil(co, -1));
      lua_pop(co, 1);
    }
  } else {
    assert(ar.linedefined == 5 && ar.currentline == 7);
    assert(count == (*params ? 3 : 2) && lua_gettop(co) == count);
  }
  lua_close(L);
}
int main(void) {
  for (int missing = 0; missing <= 1; ++missing) {
    check("", missing);
    check("...", missing);
  }
  return 0;
}
