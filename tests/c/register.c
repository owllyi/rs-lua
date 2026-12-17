#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int reads, writes, opens, closes, handled, token;

static void number(lua_State *L, int i, lua_Integer expected) {
  assert(lua_isinteger(L, i) && lua_tointeger(L, i) == expected);
}

static void text(lua_State *L, int i, const char *s) {
  assert(lua_type(L, i) == LUA_TSTRING && !strcmp(lua_tostring(L, i), s));
}

static void relocate(lua_State *L) {
  assert(lua_checkstack(L, 4000 + reads + writes + opens));
  lua_gc(L, LUA_GCCOLLECT);
}

static int forbidden(lua_State *L) {
  lua_pushliteral(L, "unexpected metamethod");
  return lua_error(L);
}

static int via_upvalue(lua_State *L) {
  int t = lua_upvalueindex(1);
  lua_pushliteral(L, "upvalue");
  int id = luaL_ref(L, t);
  assert(lua_gettop(L) == 0);
  lua_rawgeti(L, t, id); text(L, -1, "upvalue");
  luaL_unref(L, t, id);
  return 1;
}

static void references(lua_State *L) {
  lua_newtable(L);
  lua_newtable(L);
  lua_pushcfunction(L, forbidden); lua_setfield(L, -2, "__index");
  lua_pushcfunction(L, forbidden); lua_setfield(L, -2, "__newindex");
  lua_pushcfunction(L, forbidden); lua_setfield(L, -2, "__len");
  lua_setmetatable(L, 1);
  lua_pushinteger(L, 55); lua_rawseti(L, 1, 0);
  lua_pushboolean(L, 0); lua_rawseti(L, 1, 1);
  lua_pushnil(L);
  assert(luaL_ref(L, -2) == LUA_REFNIL && lua_gettop(L) == 1);
  assert(lua_rawgeti(L, 1, 1) == LUA_TBOOLEAN); lua_pop(L, 1);
  lua_pushliteral(L, "first"); int a = luaL_ref(L, -2);
  lua_newtable(L); int b = luaL_ref(L, 1);
  lua_pushinteger(L, 31); int c = luaL_ref(L, -2);
  assert(a == 2 && b == 3 && c == 4 && lua_gettop(L) == 1);
  luaL_unref(L, -1, a);
  luaL_unref(L, 1, c);
  lua_rawgeti(L, 1, 1); number(L, -1, c); lua_pop(L, 1);
  lua_rawgeti(L, 1, c); number(L, -1, a); lua_pop(L, 1);
  luaL_unref(L, 1, LUA_REFNIL); luaL_unref(L, -1, LUA_NOREF);
  lua_pushboolean(L, 0); assert(luaL_ref(L, -2) == c);
  lua_pushvalue(L, 1); assert(luaL_ref(L, 1) == a);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_rawgeti(L, 1, b) == LUA_TTABLE); lua_pop(L, 1);
  lua_rawgeti(L, 1, a); assert(lua_rawequal(L, 1, 2)); lua_pop(L, 1);
  lua_rawgeti(L, 1, 0); number(L, -1, 55); lua_pop(L, 1);
  lua_pushvalue(L, 1); lua_pushcclosure(L, via_upvalue, 1);
  lua_call(L, 0, 1); text(L, -1, "upvalue"); lua_pop(L, 1);

  int id = luaL_ref(L, LUA_REGISTRYINDEX);
  assert(id == LUA_RIDX_LAST + 1 && !lua_gettop(L));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_rawgeti(L, LUA_REGISTRYINDEX, id) == LUA_TTABLE);
  lua_pop(L, 1);
  luaL_unref(L, LUA_REGISTRYINDEX, id);
  lua_pushliteral(L, "reuse"); assert(luaL_ref(L, LUA_REGISTRYINDEX) == id);
  luaL_unref(L, LUA_REGISTRYINDEX, id);
}

static int read_field(lua_State *L) {
  ++reads;
  relocate(L);
  if (!strcmp(lua_tostring(L, 2), "virtual")) lua_newtable(L);
  else lua_pushboolean(L, 0);
  return 1;
}

static int write_field(lua_State *L) {
  ++writes;
  relocate(L);
  assert(lua_gettop(L) == 3);
  lua_rawset(L, 1);
  return 0;
}

static int increment(lua_State *L) {
  lua_pushinteger(L, lua_tointeger(L, lua_upvalueindex(1)) + 1);
  lua_copy(L, -1, lua_upvalueindex(1));
  lua_pushvalue(L, lua_upvalueindex(2));
  return 2;
}

static const luaL_Reg fields[] = {
  {"next", increment}, {"other", increment}, {"missing", NULL}, {NULL, NULL}
};

static int close_upvalue(lua_State *L) {
  ++closes;
  assert(lua_istable(L, 1));
  return 0;
}

static void registration(lua_State *L) {
  /* Copying upvalues can force a stack move. */
  lua_settop(L, 0);
  luaL_newlibtable(L, fields);
  assert(lua_checkstack(L, 96));
  for (int i = 1; i <= 96; ++i) lua_pushinteger(L, i*3);
  luaL_setfuncs(L, fields, 96);
  assert(lua_gettop(L) == 1 && lua_getfield(L, 1, "next") == LUA_TFUNCTION);
  assert(lua_getupvalue(L, 2, 1)); number(L, 3, 3);
  assert(lua_getupvalue(L, 2, 96)); number(L, 4, 288);
  lua_settop(L, 0);
  lua_newtable(L);
  lua_newtable(L);
  lua_pushcfunction(L, read_field); lua_setfield(L, -2, "__index");
  lua_pushcfunction(L, write_field); lua_setfield(L, -2, "__newindex");
  lua_setmetatable(L, 1);
  assert(!luaL_getsubtable(L, -1, "child") && lua_istable(L, -1));
  assert(luaL_getsubtable(L, 1, "child") && lua_rawequal(L, 2, 3));
  lua_pop(L, 2);
  assert(luaL_getsubtable(L, -1, "virtual") && lua_istable(L, 2));
  lua_pop(L, 1);
  assert(reads == 2 && writes == 1);

  lua_pushinteger(L, 10); lua_pushliteral(L, "captured");
  luaL_setfuncs(L, fields, 2);
  assert(lua_gettop(L) == 1 && writes == 4);
  assert(lua_getfield(L, 1, "missing") == LUA_TBOOLEAN && !lua_toboolean(L, -1));
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  for (int i = 0; i < 3; ++i) {
    lua_getfield(L, 1, i == 2 ? "other" : "next");
    lua_call(L, 0, 2);
    number(L, 2, i == 1 ? 12 : 11); text(L, 3, "captured");
    lua_pop(L, 2);
  }
  lua_pushinteger(L, 42); lua_setfield(L, 1, "child");
  assert(!luaL_getsubtable(L, 1, "child") && lua_istable(L, 2));
  lua_pop(L, 1);

  /* The final pop must also honor to-be-closed upvalue slots. */
  lua_newtable(L); lua_newtable(L);
  lua_pushcfunction(L, close_upvalue); lua_setfield(L, -2, "__close");
  lua_setmetatable(L, 2); lua_toclose(L, 2);
  luaL_setfuncs(L, fields, 1);
  assert(lua_gettop(L) == 1 && closes == 1);
  lua_settop(L, 0);
}

static int length(lua_State *L) {
  relocate(L);
  lua_pushliteral(L, "-17");
  return 1;
}

static int bad_length(lua_State *L) {
  lua_pushnumber(L, 1.5);
  return 1;
}

static int do_length(lua_State *L) {
  lua_pushinteger(L, luaL_len(L, -1));
  return 1;
}

static void metatables(lua_State *L) {
  const char *name = "long namespace / object metatable with a name exceeding forty bytes";
  lua_pushlstring(L, "a\0b", 3);
  assert(luaL_len(L, 1) == 3 && lua_gettop(L) == 1);
  lua_pop(L, 1);
  assert(luaL_newmetatable(L, name) && lua_istable(L, 1));
  lua_getfield(L, 1, "__name"); text(L, -1, name); lua_pop(L, 1);
  lua_pushcfunction(L, length); lua_setfield(L, 1, "__len");
  assert(!luaL_newmetatable(L, name) && lua_rawequal(L, 1, 2));
  lua_pop(L, 1);
  lua_newtable(L);
  luaL_setmetatable(L, name);
  assert(lua_gettop(L) == 2 && lua_getmetatable(L, -1) && lua_rawequal(L, 1, 3));
  lua_pop(L, 1);
  assert(luaL_len(L, -1) == -17 && lua_gettop(L) == 2);
  lua_pushcfunction(L, bad_length); lua_setfield(L, 1, "__len");
  lua_pushcfunction(L, do_length); lua_pushvalue(L, 2);
  assert(lua_pcall(L, 1, 1, 0) == LUA_ERRRUN);
  assert(strstr(lua_tostring(L, -1), "object length is not an integer"));
  lua_pop(L, 1);
  luaL_setmetatable(L, "unregistered");
  assert(!lua_getmetatable(L, 2) && luaL_len(L, -1) == 0);
  lua_pushboolean(L, 0); lua_setfield(L, LUA_REGISTRYINDEX, "occupied");
  assert(!luaL_newmetatable(L, "occupied") && lua_isboolean(L, -1));
  lua_settop(L, 0);
}

static int loader(lua_State *L) {
  ++opens;
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  relocate(L);
  const char *name = lua_tostring(L, 1);
  if (!strcmp(name, "empty")) return 0;
  if (!strcmp(name, "false")) { lua_pushboolean(L, 0); return 1; }
  lua_newtable(L);
  lua_pushvalue(L, 1); lua_setfield(L, 2, "name");
  if (!strcmp(name, "parent")) {
    luaL_requiref(L, "child", loader, 0);
    lua_setfield(L, 2, "child");
  }
  lua_pushinteger(L, 42);
  return 2;  /* requiref keeps only the first result */
}

static int failing_loader(lua_State *L) {
  lua_pushlightuserdata(L, &token);
  return lua_error(L);
}

static int require_failure(lua_State *L) {
  luaL_requiref(L, "failed", failing_loader, 1);
  return 1;
}

static int handler(lua_State *L) {
  assert(lua_touserdata(L, 1) == &token);
  ++handled;
  return 1;
}

static void modules(lua_State *L) {
  lua_pushinteger(L, 91);
  luaL_requiref(L, "module.test", loader, 0);
  assert(opens == 1 && lua_istable(L, 2));
  assert(lua_getglobal(L, "module.test") == LUA_TNIL); lua_pop(L, 1);
  luaL_requiref(L, "module.test", forbidden, 1);
  assert(opens == 1 && lua_rawequal(L, 2, 3));
  lua_getglobal(L, "module.test"); assert(lua_rawequal(L, 2, 4));
  lua_settop(L, 2);
  assert(luaL_getsubtable(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE));
  lua_getfield(L, 3, "module.test"); assert(lua_rawequal(L, 2, 4)); lua_pop(L, 1);
  lua_pushinteger(L, 0); lua_setfield(L, 3, "truthy");
  luaL_requiref(L, "truthy", forbidden, 1); number(L, -1, 0);
  lua_getglobal(L, "truthy"); number(L, -1, 0);
  lua_settop(L, 1);
  for (int i = 0; i < 2; ++i) {
    luaL_requiref(L, "empty", loader, 0); assert(lua_isnil(L, -1)); lua_pop(L, 1);
    luaL_requiref(L, "false", loader, 1);
    assert(lua_isboolean(L, -1) && !lua_toboolean(L, -1)); lua_pop(L, 1);
  }
  luaL_requiref(L, "parent", loader, 0);
  assert(opens == 7 && lua_gettop(L) == 2);
  lua_getfield(L, 2, "child"); lua_getfield(L, 3, "name"); text(L, 4, "child");
  lua_settop(L, 1);
  lua_pushcfunction(L, handler); lua_pushcfunction(L, require_failure);
  assert(lua_pcall(L, 0, 1, 2) == LUA_ERRRUN);
  assert(handled == 1 && lua_touserdata(L, -1) == &token);
  lua_settop(L, 1);
  assert(lua_getglobal(L, "failed") == LUA_TNIL); lua_pop(L, 1);
  luaL_requiref(L, "failed", loader, 1);
  assert(opens == 8 && lua_gettop(L) == 2);
  number(L, 1, 91);
  lua_settop(L, 0);
}

static int populate(lua_State *L) {
  lua_newtable(L);
  lua_pushinteger(L, 0); lua_pushliteral(L, "captured");
  luaL_setfuncs(L, fields, 2);
  luaL_newmetatable(L, "registration-test"); lua_pop(L, 1);
  luaL_setmetatable(L, "registration-test");
  lua_pushvalue(L, -1);
  int id = luaL_ref(L, LUA_REGISTRYINDEX);
  luaL_unref(L, LUA_REGISTRYINDEX, id);
  return 1;
}

static int protected_open(lua_State *L) {
  luaL_requiref(L, "registration", populate, 1);
  return 1;
}

static void allocation_failures(void) {
  for (size_t i = 1; i <= 64; ++i) {
    Ledger mem = {0};
    lua_State *L = lua_newstate(tracked_alloc, &mem, 25);
    assert(L);
    lua_pushcfunction(L, protected_open);
    mem.fail_at = mem.allocations + i;
    int rc = lua_pcall(L, 0, 1, 0);
    mem.fail_at = 0;
    if (rc != LUA_OK) {
      assert(rc == LUA_ERRMEM);
      text(L, 1, "not enough memory");
      lua_pop(L, 1);
      lua_pushcfunction(L, protected_open);
      assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
    }
    assert(lua_getglobal(L, "registration") == LUA_TTABLE && lua_rawequal(L, 1, 2));
    lua_close(L); assert(!mem.live && !mem.bytes);
    if (rc == LUA_OK) { assert(i > 1); return; }
  }
  assert(0 && "no successful registration");
}

static const struct {
  int mask;
  const char *name, *field;
  lua_CFunction open;
} libs[] = {
  {LUA_MATHLIBK, LUA_MATHLIBNAME, "abs", luaopen_math},
  {LUA_TABLIBK, LUA_TABLIBNAME, "concat", luaopen_table},
  {LUA_UTF8LIBK, LUA_UTF8LIBNAME, "len", luaopen_utf8}
};

static int flags(int subset) {
  int result = 0;
  for (int i = 0; i < 3; ++i) {
    if (subset & (1 << i)) result |= libs[i].mask;
  }
  return result;
}

static void check_selection(int load, int preload) {
  lua_State *L = luaL_newstate();
  assert(L);
  lua_pushinteger(L, 91);
  luaL_openselectedlibs(L, load, preload);
  assert(lua_gettop(L) == 1);
  number(L, 1, 91);
  assert(lua_getfield(L, LUA_REGISTRYINDEX, LUA_PRELOAD_TABLE) == LUA_TTABLE);
  int type = lua_getfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  assert(type == (load ? LUA_TTABLE : LUA_TNIL));
  for (int i = 0; i < 3; ++i) {
    const char *name = libs[i].name;
    int active = load & libs[i].mask;
    int pending = !active && (preload & libs[i].mask);
    assert(lua_getglobal(L, name) == (active ? LUA_TTABLE : LUA_TNIL));
    if (load) {
      lua_getfield(L, 3, name);
      assert(lua_rawequal(L, 4, 5));
      lua_pop(L, 1);
    }
    if (active) {
      assert(lua_getfield(L, 4, libs[i].field) == LUA_TFUNCTION);
      lua_pop(L, 1);
    }
    assert(lua_getfield(L, 2, name) == (pending ? LUA_TFUNCTION : LUA_TNIL));
    if (pending) assert(lua_tocfunction(L, 5) == libs[i].open);
    lua_pop(L, 2);
  }
  lua_close(L);
}

static int preload_writes;
static int preload_hook(lua_State *L) {
  text(L, 2, libs[preload_writes].name);
  assert(lua_tocfunction(L, 3) == libs[preload_writes].open);
  relocate(L);
  if (++preload_writes == 2) {
    lua_pushlightuserdata(L, &token);
    return lua_error(L);
  }
  lua_rawset(L, 1);
  return 0;
}

static int preload_all(lua_State *L) {
  luaL_openselectedlibs(L, 0, flags(7));
  return 0;
}

static void selected(void) {
  for (int load = 0; load < 8; ++load)
    for (int preload = 0; preload < 8; ++preload)
      check_selection(flags(load), flags(preload));
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 54);
  assert(L);
  assert(!luaL_getsubtable(L, LUA_REGISTRYINDEX, LUA_PRELOAD_TABLE));
  lua_newtable(L);
  lua_pushcfunction(L, preload_hook); lua_setfield(L, 2, "__newindex");
  lua_setmetatable(L, 1);
  lua_pushcfunction(L, preload_all);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(preload_writes == 2 && lua_touserdata(L, -1) == &token);
  lua_pop(L, 1);
  assert(lua_getfield(L, 1, "math") == LUA_TFUNCTION);
  assert(lua_getfield(L, 1, "table") == LUA_TNIL);
  assert(lua_getfield(L, 1, "utf8") == LUA_TNIL);
  lua_settop(L, 1);
  lua_pushnil(L); lua_setmetatable(L, 1);
  luaL_openselectedlibs(L, 0, flags(7));
  assert(lua_gettop(L) == 1);
  for (int i = 0; i < 3; ++i) {
    lua_getfield(L, 1, libs[i].name);
    assert(lua_tocfunction(L, -1) == libs[i].open);
    lua_pop(L, 1);
  }
  luaL_openselectedlibs(L, flags(7), flags(7));
  assert(lua_gettop(L) == 1);
  lua_getglobal(L, "math");
  lua_pushnil(L); lua_setglobal(L, "math");
  luaL_openselectedlibs(L, LUA_MATHLIBK, 0);
  assert(lua_gettop(L) == 2);
  lua_getglobal(L, "math");
  assert(lua_rawequal(L, 2, 3));  /* reuse _LOADED even if global was cleared */
  lua_getfield(L, 1, "math");
  assert(lua_tocfunction(L, 4) == luaopen_math);  /* keep earlier preload */
  assert(luaL_dostring(L, "return math.abs(-7),table.concat({1,2}),utf8.len('é')") == LUA_OK);
  number(L, 5, 7); text(L, 6, "12"); number(L, 7, 1);
  lua_close(L); assert(!mem.live && !mem.bytes);
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 23);
  assert(L);
  references(L);
  registration(L);
  metatables(L);
  modules(L);
  lua_close(L); assert(!mem.live && !mem.bytes);
  allocation_failures();
  selected();
  puts("registration, references, metatables, loaders, OOM and 64 library masks OK");
}
