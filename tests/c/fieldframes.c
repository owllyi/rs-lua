/* Inspect the C caller from __index and __newindex, including a stack
 * relocation and collection. Use only the public Lua 5.5 API. */
#include "lauxlib.h"
#include "lua.h"
#include <stdio.h>
#include <string.h>

enum operation { POSITIVE, NEGATIVE, UPVALUE, GLOBAL, TABLE, INTEGER };
static enum operation mode;
static int writing, raise_error, calls;
static const char *key;

static int slot(lua_State *L, lua_Debug *frame, int index, int arg) {
  const char *name = lua_getlocal(L, frame, index);
  if (!name) return 0;
  int ok = strcmp(name, "(C temporary)") == 0 && lua_rawequal(L, -1, arg);
  lua_pop(L, 1);
  return ok;
}

static int observe(lua_State *L) {
  lua_Debug frame;
  int next = 3;
  calls++;
  if (lua_gettop(L) != 2 + writing || !lua_checkstack(L, 2048))
    return luaL_error(L, "unexpected arguments or stack limit");
  lua_gc(L, LUA_GCCOLLECT);
  if (!lua_getstack(L, 1, &frame) || !slot(L, &frame, 2, 1))
    return luaL_error(L, "missing receiver");
  /* settable has an explicit key below its value. setfield and
   * setglobal add a temporary key above the existing value. */
  if (mode == TABLE && !slot(L, &frame, next++, 2))
    return luaL_error(L, "missing explicit key");
  if (writing && !slot(L, &frame, next++, 3))
    return luaL_error(L, "missing value");
  if (mode != TABLE && mode != INTEGER && !slot(L, &frame, next++, 2))
    return luaL_error(L, "missing temporary key");
  if (lua_getlocal(L, &frame, next))
    return luaL_error(L, "unexpected extra slot");
  if (raise_error)
    return luaL_error(L, "intentional callback error");
  if (writing) return 0;
  lua_pushvalue(L, 2);
  return 1;
}

static int access_field(lua_State *L) {
  lua_pushliteral(L, "prefix");
  lua_pushvalue(L, lua_upvalueindex(1));
  lua_newtable(L);
  lua_pushcfunction(L, observe);
  lua_setfield(L, -2, writing ? "__newindex" : "__index");
  lua_setmetatable(L, 2);

  int index = mode == UPVALUE ? lua_upvalueindex(1)
              : mode == NEGATIVE ? -1 - writing : 2;
  if (mode == TABLE) lua_pushstring(L, key);
  if (writing) {
    lua_pushinteger(L, 41);
    switch (mode) {
      case GLOBAL: lua_setglobal(L, key); break;
      case TABLE: lua_settable(L, -3); break;
      case INTEGER: lua_seti(L, -2, 99); break;
      default: lua_setfield(L, index, key); break;
    }
  }
  else {
    int type;
    switch (mode) {
      case GLOBAL: type = lua_getglobal(L, key); break;
      case TABLE: type = lua_gettable(L, -2); break;
      case INTEGER: type = lua_geti(L, -1, 99); break;
      default: type = lua_getfield(L, index, key); break;
    }
    if (mode == INTEGER ? type != LUA_TNUMBER || lua_tointeger(L, -1) != 99
                        : type != LUA_TSTRING || strcmp(lua_tostring(L, -1), key))
      return luaL_error(L, "incorrect field result");
    lua_pop(L, 1);
  }
  if (lua_gettop(L) != 2 || !lua_rawequal(L, 2, lua_upvalueindex(1)) ||
      lua_type(L, 1) != LUA_TSTRING || strcmp(lua_tostring(L, 1), "prefix"))
    return luaL_error(L, "caller stack changed");
  /* Existing keys must bypass both metamethods. */
  lua_pushinteger(L, 31);
  lua_setfield(L, -2, "present");
  if (lua_getfield(L, -1, "present") != LUA_TNUMBER ||
      lua_tointeger(L, -1) != 31 || lua_gettop(L) != 3)
    return luaL_error(L, "incorrect direct access");
  return 0;
}

static int test_case(void) {
  lua_State *L = luaL_newstate();
  if (!L) return 0;
  if (mode == GLOBAL) lua_pushglobaltable(L);
  else lua_newtable(L);
  lua_pushboolean(L, 1);
  lua_setfield(L, -2, "present");
  lua_pushcclosure(L, access_field, 1);
  calls = 0;
  int status = lua_pcall(L, 0, 0, 0);
  const char *message = lua_gettop(L) ? lua_tostring(L, -1) : NULL;
  int ok = calls == 1 && (raise_error
    ? status == LUA_ERRRUN && lua_gettop(L) == 1 && message &&
      !strcmp(message, "intentional callback error")
    : status == LUA_OK && lua_gettop(L) == 0);
  if (!ok)
    fprintf(stderr, "mode=%d write=%d raise=%d calls=%d status=%d: %s\n",
            mode, writing, raise_error, calls, status, message ? message : "(none)");
  lua_close(L);
  return ok;
}

int main(void) {
  int total = 0, passed = 0;
  for (mode = POSITIVE; mode <= INTEGER; mode++)
    for (writing = 0; writing < 2; writing++)
      for (raise_error = 0; raise_error < 2; raise_error++) {
        key = raise_error ? "absent" : "field-name-longer-than-the-short-string-limit-0123456789";
        passed += test_case();
        total++;
      }
  printf("%d/%d C caller frames, GC, field results and protected errors\n", passed, total);
  return passed != total;
}
