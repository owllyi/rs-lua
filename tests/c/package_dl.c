/* Linux dlopen host. All candidates are private fixtures built with this test. */
#define _GNU_SOURCE
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <dlfcn.h>
#include <stdio.h>

#define C_PATH "./target/host/?.so"
#define PROBE "./target/host/pkgprobe.so"
#define CONSUMER "./target/host/pkgconsumer.so"

static int resident(const char *file) {
  void *handle = dlopen(file, RTLD_NOLOAD | RTLD_NOW);
  if (!handle) return 0;
  assert(dlclose(handle) == 0);
  return 1;
}

static lua_State *state(Ledger *mem) {
  lua_State *L = lua_newstate(tracked_alloc, mem, 17);
  assert(L);
  lua_pushboolean(L, 1); lua_setfield(L, LUA_REGISTRYINDEX, "LUA_NOENV");
  luaL_openselectedlibs(L, LUA_LOADLIBK, 0);
  lua_getglobal(L, "package");
  lua_pushliteral(L, ""); lua_setfield(L, 1, "path");
  lua_pushliteral(L, C_PATH); lua_setfield(L, 1, "cpath");
  assert(lua_getfield(L, 1, "searchers") == LUA_TTABLE);
  for (int i = 3; i <= 4; ++i) {
    assert(lua_rawgeti(L, 2, i) == LUA_TFUNCTION);
    assert(lua_getupvalue(L, -1, 1) && lua_rawequal(L, 1, -1));
    lua_pop(L, 2);
  }
  assert(lua_rawgeti(L, 2, 5) == LUA_TNIL);
  lua_settop(L, 0);
  return L;
}

static void close_state(lua_State *L, Ledger *mem) {
  lua_close(L);
  assert(!mem->bytes && !mem->live);
}

static void text(lua_State *L, int slot, const char *expected) {
  assert(lua_type(L, slot) == LUA_TSTRING);
  assert(!strcmp(lua_tostring(L, slot), expected));
}

static void run(lua_State *L, const char *code, int expected) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  if (luaL_loadstring(L, code) || lua_pcall(L, 0, LUA_MULTRET, 0)) {
    fprintf(stderr, "%s\n%s\n", code, lua_tostring(L, -1));
    abort();
  }
  assert(lua_gettop(L) == expected);
}

static void fails(lua_State *L, const char *code, const char *fragment) {
  lua_settop(L, 0);
  assert(luaL_loadstring(L, code) == LUA_OK);
  assert(lua_pcall(L, 0, LUA_MULTRET, 0) == LUA_ERRRUN);
  assert(lua_isstring(L, -1) && strstr(lua_tostring(L, -1), fragment));
}

static void module(lua_State *L, const char *name, const char *implementation) {
  lua_settop(L, 0);
  lua_getglobal(L, "require");
  lua_pushstring(L, name);
  assert(lua_pcall(L, 1, LUA_MULTRET, 0) == LUA_OK);
  assert(lua_gettop(L) == 2 && lua_istable(L, 1)); text(L, 2, PROBE);
  lua_rawgeti(L, 1, 1); text(L, 3, implementation);
  lua_rawgeti(L, 1, 2); text(L, 4, name);
  lua_rawgeti(L, 1, 3); text(L, 5, PROBE);
}

static void symbols(void) {
  Ledger mem = {0};
  lua_State *L = state(&mem);
  lua_getglobal(L, "package"); lua_getfield(L, 1, "loadlib");
  lua_pushliteral(L, PROBE); lua_pushnil(L);
  assert(lua_pcall(L, 2, LUA_MULTRET, 0) == LUA_ERRRUN);
  text(L, 2, "bad argument #2 to 'package.loadlib' (string expected, got nil)");
  fails(L, "return package.loadlib(false,'*')", "string expected, got boolean");
  fails(L, "return package.loadlib('" PROBE "')", "string expected, got no value");
  run(L, "return package.loadlib('" PROBE "/missing','*')", 3);
  assert(lua_isnil(L, 1) && lua_isstring(L, 2)); text(L, 3, "open");
  run(L, "return package.loadlib('" PROBE "','unavailable_symbol')", 3);
  assert(lua_isnil(L, 1) && strstr(lua_tostring(L, 2), "unavailable_symbol"));
  text(L, 3, "init");
  assert(resident(PROBE));
  run(L, "local swap=package.loadlib('" PROBE "','pkg_swap'); return swap(17,24)", 2);
  assert(lua_tointeger(L, 1) == 24 && lua_tointeger(L, 2) == 17);
  run(L, "return package.loadlib('" PROBE "\\0tail','pkg_swap\\0tail'),"
         "package.loadlib('" PROBE "','pkg_swap')", 2);
  assert(lua_iscfunction(L, 1) && lua_rawequal(L, 1, 2));
  /* Reopening a cached local library with '*' does not promote its symbols. */
  run(L, "return package.loadlib('" PROBE "','*')", 1);
  assert(lua_isboolean(L, 1) && lua_toboolean(L, 1));
  run(L, "return package.loadlib('" CONSUMER "','luaopen_pkgconsumer')", 3);
  assert(lua_isnil(L, 1) && lua_isstring(L, 2)); text(L, 3, "open");
  fails(L, "return require('pkgconsumer')",
        "error loading module 'pkgconsumer' from file '" CONSUMER "':\n\t");
  fails(L, "return package.searchers[4]('pkgconsumer.foo')",
        "error loading module 'pkgconsumer.foo' from file '" CONSUMER "':\n\t");
  lua_settop(L, 0);
  assert(lua_getfield(L, LUA_REGISTRYINDEX, "_CLIBS") == LUA_TTABLE);
  assert(lua_getfield(L, 1, PROBE) == LUA_TLIGHTUSERDATA && lua_touserdata(L, 2));
  assert(lua_rawgeti(L, 1, 2) == LUA_TSTRING);
  assert(lua_rawgeti(L, 1, 3) == LUA_TNIL); /* one owner for this path */
  close_state(L, &mem);
  assert(!resident(PROBE) && !resident(CONSUMER));

  L = state(&mem);
  run(L, "return package.loadlib('" PROBE "','*global')", 1);
  assert(lua_isboolean(L, 1) && lua_toboolean(L, 1));
  run(L, "return require('pkgconsumer')", 2);
  assert(lua_tointeger(L, 1) == 67); text(L, 2, CONSUMER);
  assert(resident(PROBE) && resident(CONSUMER));
  close_state(L, &mem);
  assert(!resident(PROBE) && !resident(CONSUMER));
}

static void searchers(void) {
  Ledger mem = {0};
  lua_State *L = state(&mem);
  run(L, "return package.searchers[4]('pkgprobe')", 0);
  run(L, "return package.searchers[3]('pkgprobe.sub')", 1);
  text(L, 1, "no file './target/host/pkgprobe/sub.so'");
  run(L, "return package.searchers[4]('pkgprobe.absent')", 1);
  text(L, 1, "no module 'pkgprobe.absent' in file '" PROBE "'");
  fails(L, "return require('pkgprobe.absent')",
        "no file './target/host/pkgprobe/absent.so'\n\tno module 'pkgprobe.absent' in file '" PROBE "'");
  module(L, "pkgprobe", "main");
  run(L, "return require('pkgprobe')", 1); assert(lua_istable(L, 1));
  module(L, "pkgprobe.sub", "sub");  /* C root searcher */
  run(L, "package.loaded['pkgprobe.sub']=nil; package.cpath='" PROBE "'", 0);
  module(L, "pkgprobe.sub", "sub");  /* direct C searcher */
  module(L, "pkgprobe-legacy", "main");
  module(L, "missing-legacy", "legacy");
  fails(L, "return require('wrong')", "error loading module 'wrong' from file '" PROBE "':\n\t");
  fails(L, "return require('failure')", "probe raised an error");
  run(L, "return package.loaded.failure", 1); assert(lua_isnil(L, 1));
  fails(L, "package.cpath=false; return require('invalid')", "'package.cpath' must be a string");
  run(L, "return package.searchers[4]('root')", 0);
  close_state(L, &mem);
  assert(!resident(PROBE));
}

static void external_string(lua_State *L, unsigned *released) {
  run(L, "return package.loadlib('" PROBE "','pkg_external')", 1);
  lua_pushlightuserdata(L, released);
  assert(lua_pcall(L, 1, 1, 0) == LUA_OK);
  text(L, 1, "owned by the local package probe");
  lua_setglobal(L, "held_string");
}

static int pause_thread(lua_State *L) {
  return lua_yield(L, 0);
}

/* Only a suspended Lua local retains the external string. The releasing
 * callback lives inside the module, which must outlive the last reference. */
static void suspended_owner(void) {
  for (int i = 0; i < 256; ++i) {
    Ledger mem = {0};
    unsigned released = 0;
    lua_State *L = state(&mem);
    lua_gc(L, i % 2 ? LUA_GCGEN : LUA_GCINC);
    external_string(L, &released);
    lua_State *T = lua_newthread(L);
    assert(luaL_loadstring(T, "local pause=...; local s=held_string; "
                             "held_string=nil; pause(); return s") == LUA_OK);
    lua_pushcfunction(T, pause_thread);
    int n = 0;
    assert(lua_resume(T, L, 1, &n) == LUA_YIELD && n == 0);
    assert(lua_checkstack(T, 2048));
    /* Switch collectors while the suspended frame is the only owner. */
    if (i % 8 >= 4) lua_gc(L, i % 2 ? LUA_GCINC : LUA_GCGEN);
    lua_gc(L, LUA_GCCOLLECT);
    assert(!released && resident(PROBE));
    if (i % 4 < 2) {
      assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1);
      text(T, -1, "owned by the local package probe");
    }
    assert(lua_closethread(T, L) == LUA_OK);
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
    lua_gc(L, LUA_GCCOLLECT);
    assert(released == 1 && resident(PROBE));
    close_state(L, &mem);
    assert(released == 1 && !resident(PROBE));
  }
}

static void lifetime(void) {
  for (int passes = 0; passes < 4; ++passes) {
    Ledger mem = {0};
    unsigned released = 0;
    lua_State *L = state(&mem);
    external_string(L, &released);
    for (int i = 0; i < passes; ++i) lua_gc(L, LUA_GCCOLLECT);
    assert(!released && resident(PROBE));
    close_state(L, &mem);
    assert(released == 1 && !resident(PROBE));
  }
  /* One OS reference per state. A coroutine shares its main state's cache. */
  Ledger first = {0}, second = {0};
  lua_State *L = state(&first), *other = state(&second);
  lua_State *child = lua_newthread(L);
  run(child, "return package.loadlib('" PROBE "','pkg_swap')", 1);
  module(L, "pkgprobe", "main");
  module(other, "pkgprobe", "main");
  close_state(L, &first);
  assert(resident(PROBE));
  run(other, "local f=package.loadlib('" PROBE "','pkg_swap'); return f(9,8)", 2);
  assert(lua_tointeger(other, 1) == 8 && lua_tointeger(other, 2) == 9);
  close_state(other, &second);
  assert(!resident(PROBE));
}

/* Implementation-specific checks. Run package_dl-rs --deferred separately.
 * Deliberately removing _CLIBS is outside the normal package protocol. The
 * Rust collector may reorder survivors and defers dlclose until heap teardown. */
static void deferred(void) {
  Ledger mem = {0};
  unsigned released = 0;
  lua_State *L = state(&mem);
  external_string(L, &released);
  lua_pushnil(L); lua_setfield(L, LUA_REGISTRYINDEX, "_CLIBS");
  lua_gc(L, LUA_GCCOLLECT); lua_gc(L, LUA_GCCOLLECT);
  assert(!released && resident(PROBE));
  close_state(L, &mem);
  assert(released == 1 && !resident(PROBE));
}

static void allocation_failures(void) {
  for (size_t i = 1; i <= 64; ++i) {
    Ledger mem = {0};
    lua_State *L = state(&mem);
    lua_getglobal(L, "package"); lua_getfield(L, 1, "loadlib");
    lua_pushliteral(L, PROBE); lua_pushliteral(L, "pkg_swap");
    mem.fail_at = mem.allocations + i;
    int status = lua_pcall(L, 2, 1, 0);
    mem.fail_at = 0;
    if (status == LUA_OK) assert(lua_iscfunction(L, 2));
    else {
      assert(status == LUA_ERRMEM);
      text(L, 2, "not enough memory");
      run(L, "return package.loadlib('" PROBE "','pkg_swap')", 1);
      assert(lua_iscfunction(L, 1));
    }
    close_state(L, &mem);
    assert(!resident(PROBE));
    if (status == LUA_OK) { assert(i > 1); return; }
  }
  assert(0 && "no successful native load");
}

int main(int argc, char **argv) {
  assert(!resident(PROBE) && !resident(CONSUMER));
  if (argc == 2 && !strcmp(argv[1], "--deferred")) {
    deferred();
    allocation_failures();
    puts("retired library references and native loader OOM OK");
    return 0;
  }
  assert(argc == 1);
  symbols();
  searchers();
  lifetime();
  suspended_owner();
  puts("package.loadlib, native searchers, symbol scope and delayed unload OK");
}
