/* A failed tail-call reserve must leave the old function and its PC paired. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

typedef struct { int armed, failures; } Policy;
static void *allocate(void *ud, void *old, size_t was, size_t now) {
  Policy *p = ud;
  if (now == 0) { free(old); return NULL; }
  if (p->armed && old && now > was && now >= 2400) {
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

static void check(const char *params) {
  Policy policy = {0, 0};
  lua_State *L = lua_newstate(allocate, &policy, 42);
  assert(L);
  lua_pushcfunction(L, arm);
  lua_setglobal(L, "arm");
  char code[4096] = "local function wide()\n local ";
  for (int i = 0; i < 180; ++i)
    sprintf(code + strlen(code), "%sx%d", i ? "," : "", i);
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
  assert(ar.linedefined == 5 && ar.currentline == 7);
  lua_close(L);
}
int main(void) {
  check("");
  check("...");
  return 0;
}
