#define _POSIX_C_SOURCE 200809L
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>

#define LOCAL_PATH "?.lua;?/init.lua"
static int token, handled;

static void text(lua_State *L, int i, const char *s) {
  size_t n;
  assert(lua_type(L, i) == LUA_TSTRING);
  const char *actual = lua_tolstring(L, i, &n);
  if (n != strlen(s) || memcmp(actual, s, n)) {
    fprintf(stderr, "expected [%s], got [%s]\n", s, actual);
    abort();
  }
}

static void number(lua_State *L, int i, lua_Integer expected) {
  assert(lua_isinteger(L, i) && lua_tointeger(L, i) == expected);
}

static void run(lua_State *L, const char *code, int n) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  if (luaL_loadstring(L, code) || lua_pcall(L, 0, LUA_MULTRET, 0)) {
    fprintf(stderr, "%s\n%s\n", code, lua_tostring(L, -1));
    abort();
  }
  assert(lua_gettop(L) == n);
}

static void fails(lua_State *L, const char *code, const char *detail) {
  lua_settop(L, 0);
  assert(luaL_loadstring(L, code) == LUA_OK);
  assert(lua_pcall(L, 0, LUA_MULTRET, 0) == LUA_ERRRUN);
  assert(lua_isstring(L, -1) && strstr(lua_tostring(L, -1), detail));
}

static void missing(lua_State *L, const char *name, const char *message) {
  lua_settop(L, 0);
  lua_getglobal(L, "require"); lua_pushstring(L, name);
  assert(lua_pcall(L, 1, LUA_MULTRET, 0) == LUA_ERRRUN);
  text(L, 1, message);
}

static void file(const char *name, const char *contents) {
  FILE *f = fopen(name, "wb");
  assert(f && fputs(contents, f) >= 0 && !fclose(f));
}

static int dump(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  return n && fwrite(p, 1, n, ud) != n;
}

static void paths(int noenv, const char *path, const char *cpath) {
  lua_State *L = luaL_newstate();
  assert(L);
  if (noenv) {
    lua_pushboolean(L, 1);
    lua_setfield(L, LUA_REGISTRYINDEX, "LUA_NOENV");
  }
  lua_pushinteger(L, 91);
  assert(luaopen_package(L) == 1 && lua_gettop(L) == 2);
  number(L, 1, 91);
  lua_getfield(L, 2, "path"); text(L, 3, path);
  lua_getfield(L, 2, "cpath"); text(L, 4, cpath);
  lua_getfield(L, 2, "config"); text(L, 5, "/\n;\n?\n!\n-\n");
  assert(lua_getglobal(L, "require") == LUA_TFUNCTION);
  assert(lua_getupvalue(L, -1, 1) && lua_rawequal(L, -1, 2));
  assert(lua_getglobal(L, "package") == LUA_TNIL);
  lua_close(L);
}

static void environment(void) {
  assert(!unsetenv("LUA_PATH_5_5") && !unsetenv("LUA_CPATH_5_5"));
  assert(!unsetenv("LUA_PATH") && !unsetenv("LUA_CPATH"));
  paths(0, LUA_PATH_DEFAULT, LUA_CPATH_DEFAULT);
  assert(!setenv("LUA_PATH", "generic;;after;;last", 1));
  assert(!setenv("LUA_CPATH", ";;suffix", 1));
  paths(0, "generic;" LUA_PATH_DEFAULT ";after;;last", LUA_CPATH_DEFAULT ";suffix");
  assert(!setenv("LUA_PATH_5_5", "prefix;;", 1));
  assert(!setenv("LUA_CPATH_5_5", "", 1));
  paths(0, "prefix;" LUA_PATH_DEFAULT, "");
  assert(!setenv("LUA_PATH_5_5", LOCAL_PATH, 1));
  assert(!setenv("LUA_CPATH_5_5", "?.so", 1));
  paths(1, LUA_PATH_DEFAULT, LUA_CPATH_DEFAULT);
  paths(0, LOCAL_PATH, "?.so");
}

static void searchpath(lua_State *L) {
  run(L, "return package.searchpath('P.mod','missing;?.lua')", 1);
  text(L, 1, "P/mod.lua");
  run(L, "return package.searchpath('P::mod','?.lua','::','/')", 1);
  text(L, 1, "P/mod.lua");
  run(L, "return package.searchpath('a.a','?.lua','.','lph')", 1);
  text(L, 1, "alpha.lua");
  run(L, "return package.searchpath('P.mod','?.lua','')", 2);
  assert(lua_isnil(L, 1)); text(L, 2, "no file 'P.mod.lua'");
  run(L, "return package.searchpath('X',';??x?')", 1); text(L, 1, "XXxX");
  run(L, "return package.searchpath('missing;alpha','?.lua')", 1);
  text(L, 1, "alpha.lua");
  run(L, "return package.searchpath('alpha\\0x','?.lua\\0more')", 1);
  text(L, 1, "alpha.lua");
  run(L, "return package.searchpath(12, 'a?;;b?;')", 2);
  assert(lua_isnil(L, 1)); text(L, 2, "no file 'a12'\n\tno file ''\n\tno file 'b12'\n\tno file ''");
  run(L, "return package.searchpath('x', '')", 2);
  assert(lua_isnil(L, 1)); text(L, 2, "no file ''");
  fails(L, "return package.searchpath({},'')", "string expected, got table");
  fails(L, "return package.searchpath('x')", "string expected, got no value");
  fails(L, "return package.searchpath('x','?',nil,false)", "string expected, got boolean");
  fails(L, "return require()", "string expected, got no value");
  lua_newtable(L); lua_newtable(L);
  lua_pushliteral(L, "module-name"); lua_setfield(L, -2, "__name");
  lua_setmetatable(L, -2); lua_setglobal(L, "invalid");
  fails(L, "return require(invalid)", "string expected, got module-name");

  /* More substitutions than fit in a Lua auxiliary buffer. */
  char markers[4096]; memset(markers, '?', sizeof(markers));
  lua_settop(L, 0);
  lua_getglobal(L, "package"); lua_getfield(L, 1, "searchpath");
  lua_pushliteral(L, "abc"); lua_pushlstring(L, markers, sizeof(markers));
  assert(lua_pcall(L, 2, LUA_MULTRET, 0) == LUA_OK && lua_gettop(L) == 3);
  assert(lua_isnil(L, 2));
  size_t n;
  const char *msg = lua_tolstring(L, 3, &n);
  assert(n == 3*sizeof(markers)+10 && !memcmp(msg, "no file '", 9) && msg[n-1] == '\'');
  for (size_t i=0; i<sizeof(markers); ++i) assert(!memcmp(msg+9+3*i, "abc", 3));
}

static int collect(lua_State *L) {
  assert(lua_checkstack(L, 8000));
  lua_gc(L, LUA_GCCOLLECT);
  return 0;
}

static int error_object(lua_State *L) {
  lua_pushlightuserdata(L, &token);
  return lua_error(L);
}

static int handler(lua_State *L) {
  assert(lua_touserdata(L, 1) == &token);
  ++handled;
  return 1;
}

static void modules(lua_State *L) {
  run(L, "return require('package')", 1);
  lua_getglobal(L, "package"); assert(lua_rawequal(L, 1, 2));
  run(L, "return require('math')", 2);
  assert(lua_istable(L, 1)); text(L, 2, ":preload:");
  run(L, "return require('math').abs(-8),math", 2);
  number(L, 1, 8); assert(lua_isnil(L, 2));
  run(L, "local s=package.searchers[1]; return s('math')", 2);
  assert(lua_tocfunction(L, 1) == luaopen_math); text(L, 2, ":preload:");
  run(L, "return package.searchers[2]('P.mod')", 2);
  assert(lua_isfunction(L, 1)); text(L, 2, "P/mod.lua");
  run(L, "return require('alpha', 'ignored')", 2);
  text(L, 1, "alpha:alpha.lua"); text(L, 2, "alpha.lua");
  run(L, "return require('alpha')", 1); text(L, 1, "alpha:alpha.lua");
  run(L, "return require('P')", 2);
  number(L, 1, 47); text(L, 2, "P/init.lua");
  run(L, "return require('P.mod')", 1); number(L, 1, 45);
  run(L, "package.preload['4']=function(n,d) return n..d end; return require(4)", 2);
  text(L, 1, "4:preload:"); text(L, 2, ":preload:");
  run(L, "package.preload.empty=function() end; return require('empty')", 2);
  assert(lua_isboolean(L, 1) && lua_toboolean(L, 1)); text(L, 2, ":preload:");
  run(L, "package.preload.recur=function(n) package.loaded[n]=25; "
         "return require(n)+1 end; return require('recur')", 2);
  number(L, 1, 26); text(L, 2, ":preload:");
  run(L, "package.preload.own=function(n) package.loaded[n]=21 end; return require('own')", 2);
  number(L, 1, 21);
  run(L, "counter=0; package.preload.again=function() counter=counter+1; return false end; "
         "require('again'); return require('again')", 2);
  assert(lua_isboolean(L, 1) && !lua_toboolean(L, 1)); text(L, 2, ":preload:");
  run(L, "return counter", 1); number(L, 1, 2);
  run(L, "local p=package; local preload,loaded=p.preload,p.loaded; "
         "preload.real=function() return 6 end; p.preload={}; p.loaded={}; package=nil; "
         "local result=require('real'); package=p; p.preload=preload; p.loaded=loaded; "
         "return result,loaded.real", 2);
  number(L, 1, 6); number(L, 2, 6);
  missing(L, "absent", "module 'absent' not found:\n\tno field package.preload['absent']"
          "\n\tno file 'absent.lua'\n\tno file 'absent/init.lua'");
  fails(L, "return require('bad')", "error loading module 'bad' from file 'bad.lua':\n\t");
  fails(L, "package.path={}; return require('absent')", "'package.path' must be a string");
  run(L, "package.path='" LOCAL_PATH "'; return package.loaded.bad", 1);
  assert(lua_isnil(L, 1));

  assert(luaL_loadstring(L, "local name,data=...; return name..'/'..data") == LUA_OK);
  FILE *f = fopen("binary.lua", "wb");
  assert(f && lua_dump(L, dump, f, 0) == 0 && !fclose(f));
  run(L, "return require('binary')", 2);
  text(L, 1, "binary/binary.lua"); text(L, 2, "binary.lua");
}

static int read_cache(lua_State *L) {
  collect(L);
  if (!strcmp(lua_tostring(L, 2), "virtual")) {
    lua_pushinteger(L, 61);
    return 1;
  }
  return 0;
}

static int write_cache(lua_State *L) {
  collect(L);
  text(L, 2, "dynamic");
  lua_rawset(L, 1);
  return 0;
}

static void metatables(lua_State *L) {
  /* The loaded table can have metamethods. They may collect or move the stack. */
  run(L, "package.preload.dynamic=function(n,d) return {n,d} end; return package.loaded", 1);
  lua_newtable(L);
  lua_pushcfunction(L, read_cache); lua_setfield(L, 2, "__index");
  lua_pushcfunction(L, write_cache); lua_setfield(L, 2, "__newindex");
  lua_setmetatable(L, 1);
  run(L, "return require('virtual')", 1); number(L, 1, 61);
  run(L, "local m,d=require('dynamic'); return m[1],m[2],d,package.loaded", 4);
  text(L, 1, "dynamic"); text(L, 2, ":preload:"); text(L, 3, ":preload:");
  lua_pushnil(L); lua_setmetatable(L, 4);
}

static void searchers(lua_State *L) {
  run(L, "saved=package.searchers; package.searchers={function() end,"
         "function() return 12,'unused' end, function() return false end,"
         "function() return 'last' end, nil, function() return 'ignored' end}; "
         "return package.searchers", 1);
  /* Stop at the first nil with raw access, ignoring __index. */
  lua_newtable(L);
  lua_pushcfunction(L, error_object); lua_setfield(L, 2, "__index");
  lua_setmetatable(L, 1);
  missing(L, "x", "module 'x' not found:\n\t12\n\tlast");
  run(L, "package.searchers={function() return 'first' end,function(n) "
         "local data={n}; return function(m,d) collect(); return d,m end,data end}; "
         "return require('custom')", 2);
  assert(lua_istable(L, 1) && lua_rawequal(L, 1, 2));
  lua_rawgeti(L, 1, 1); text(L, -1, "custom");
  run(L, "package.searchers={function() return function(n,d) return n end end}; "
         "return require('no-data')", 2);
  text(L, 1, "no-data"); assert(lua_isnil(L, 2));
  fails(L, "package.searchers=0; return require('x')", "'package.searchers' must be a table");
  run(L, "package.searchers={fail}", 0);
  for (int i=1; i<=2; ++i) {
    lua_pushcfunction(L, handler);
    lua_getglobal(L, "require"); lua_pushliteral(L, "failure");
    assert(lua_pcall(L, 1, LUA_MULTRET, 1) == LUA_ERRRUN && handled == i);
    assert(lua_touserdata(L, -1) == &token);
    run(L, "package.searchers=saved; package.preload.failure=fail", 0);
  }
  run(L, "return package.loaded.failure", 1); assert(lua_isnil(L, 1));
}

static int open_package(lua_State *L) {
  luaL_requiref(L, LUA_LOADLIBNAME, luaopen_package, 1);
  return 1;
}

static void allocation_failures(int loading) {
  for (size_t i = 1; i <= 128; ++i) {
    Ledger mem = {0};
    lua_State *L = lua_newstate(tracked_alloc, &mem, 25);
    assert(L);
    if (loading) {
      luaL_openselectedlibs(L, LUA_LOADLIBK, 0);
      lua_getglobal(L, "require"); lua_pushliteral(L, "P.mod");
    } else lua_pushcfunction(L, open_package);
    mem.fail_at = mem.allocations + i;
    int rc = lua_pcall(L, loading, 1, 0);
    mem.fail_at = 0;
    if (rc != LUA_OK) {
      assert(rc == LUA_ERRMEM);
      text(L, 1, "not enough memory");
      lua_pop(L, 1);
      if (loading) { lua_getglobal(L, "require"); lua_pushliteral(L, "P.mod"); }
      else lua_pushcfunction(L, open_package);
      assert(lua_pcall(L, loading, 1, 0) == LUA_OK);
    }
    if (loading) number(L, 1, 45);
    else assert(lua_getglobal(L, "package") == LUA_TTABLE && lua_rawequal(L, 1, 2));
    lua_close(L); assert(!mem.live && !mem.bytes);
    if (rc == LUA_OK) { assert(i > 1); return; }
  }
  assert(0 && "no successful package load");
}

/* A successful search can leave a heap-backed path buffer to close.
 * A miss transfers the path and diagnostic to separate Lua strings.
 * Fail every growth in turn and re-run the same call after collection. */
static void search_failures(int hit, size_t len) {
  char name[4096];
  assert(len <= sizeof name);
  memset(name, 'a', len);
  const char *path = hit ? "alpha.lua;?" : "/dev/null/?";
  for (size_t deny = 1; deny <= 64; ++deny) {
    Ledger mem = {0};
    lua_State *L = lua_newstate(tracked_alloc, &mem, 43);
    assert(L);
    luaL_openselectedlibs(L, LUA_LOADLIBK, 0);
    lua_getglobal(L, "package");
    lua_getfield(L, 1, "searchpath");
    lua_pushlstring(L, name, len);
    lua_pushstring(L, path);
    int rc = LUA_OK;
    for (int attempt = 0; attempt < 2; ++attempt) {
      for (int i = 2; i <= 4; ++i) lua_pushvalue(L, i);
      if (!attempt) mem.fail_at = mem.allocations + deny;
      int status = lua_pcall(L, 2, LUA_MULTRET, 0);
      mem.fail_at = 0;
      if (!attempt) rc = status;
      if (status == LUA_ERRMEM) {
        assert(!attempt && lua_gettop(L) == 5);
        text(L, 5, "not enough memory");
      } else {
        assert(status == LUA_OK);
        if (hit) {
          assert(lua_gettop(L) == 5);
          text(L, 5, "alpha.lua");
        } else {
          assert(lua_gettop(L) == 6 && lua_isnil(L, 5));
          size_t n;
          const char *msg = lua_tolstring(L, 6, &n);
          assert(msg && n == len + strlen("no file '/dev/null/'"));
          assert(!memcmp(msg + strlen("no file '/dev/null/"), name, len));
        }
      }
      lua_settop(L, 4);
      lua_gc(L, LUA_GCCOLLECT);
    }
    lua_close(L);
    assert(!mem.live && !mem.bytes);
    if (rc == LUA_OK) return;
  }
  assert(0 && "no successful path search");
}

int main(void) {
  char dir[] = "package-test-XXXXXX";
  int cwd = open(".", O_RDONLY);
  assert(cwd >= 0 && mkdtemp(dir) && !chdir(dir) && !mkdir("P", 0700));
  file("alpha.lua", "local name,data=...; return name..':'..data,22");
  file("P/init.lua", "return require('P.mod')+2");
  file("P/mod.lua", "return 45");
  file("bad.lua", "return (");
  file("XXxX", "");
  environment();
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openselectedlibs(L, LUA_LOADLIBK, LUA_MATHLIBK);
  lua_pushcfunction(L, collect); lua_setglobal(L, "collect");
  lua_pushcfunction(L, error_object); lua_setglobal(L, "fail");
  lua_getglobal(L, "package");
  lua_getfield(L, 1, "loaded"); lua_getfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  assert(lua_istable(L, 2) && lua_rawequal(L, 2, 3));
  lua_getfield(L, 1, "preload"); lua_getfield(L, LUA_REGISTRYINDEX, LUA_PRELOAD_TABLE);
  assert(lua_istable(L, 4) && lua_rawequal(L, 4, 5));
  assert(lua_getfield(L, 1, "searchers") == LUA_TTABLE);
  for (int i=1; i<=2; ++i) {
    assert(lua_rawgeti(L, 6, i) == LUA_TFUNCTION);
    assert(lua_getupvalue(L, -1, 1) && lua_rawequal(L, -1, 1));
    lua_pop(L, 2);
  }
  /* Exercise only the preload and Lua searchers in both implementations. */
  lua_pushnil(L); lua_rawseti(L, 6, 3);
  lua_pushnil(L); lua_rawseti(L, 6, 4);
  searchpath(L);
  modules(L);
  metatables(L);
  searchers(L);
  lua_close(L);
  allocation_failures(0);
  allocation_failures(1);
  for (int hit = 0; hit < 2; ++hit) {
    search_failures(hit, 200);
    search_failures(hit, 1024);
    search_failures(hit, 4096);
  }
  assert(!remove("alpha.lua") && !remove("P/init.lua") && !remove("P/mod.lua"));
  assert(!remove("bad.lua") && !remove("binary.lua") && !remove("XXxX"));
  assert(!rmdir("P") && !fchdir(cwd) && !close(cwd) && !rmdir(dir));
  puts("package paths, preload, Lua and binary searchers, require, errors and OOM OK");
}
