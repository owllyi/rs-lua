/* tools/official.py sends reviewed input on stdin. Each file runs in a
 * fresh process with its standard libraries registered in package.loaded. */
#ifdef OFFICIAL_BENCH
#define _POSIX_C_SOURCE 200809L
#include <stdlib.h>
#include <time.h>
#endif
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
#include <string.h>

#if LUA_VERSION_RELEASE_NUM != 50501
#error "This host is for Lua 5.5.1"
#endif

#ifdef WHOLE_SCRIPTS
extern int install_test_helpers(lua_State *);
extern lua_State *new_test_state(void);
extern int finish_test_state(lua_State *);
#endif

static int install(lua_State *L) {
  luaL_openselectedlibs(L, (int)lua_tointeger(L, 1), 0);
#ifdef WHOLE_SCRIPTS
  install_test_helpers(L);
#endif
  return 0;
}

/* Only code.lua sees the two bytecode readers. Keep T out of the global
 * table and out of the environment used by its dynamically loaded code. */
static int run_code(lua_State *L) {
  lua_createtable(L, 0, 1);
  if (luaL_loadfilex(L, "prototype.lua", "t") != LUA_OK) return lua_error(L);
  lua_call(L, 0, 1);
  luaL_checktype(L, -1, LUA_TTABLE);
  lua_setfield(L, -2, "T");
  lua_createtable(L, 0, 1);
  lua_pushglobaltable(L);
  lua_setfield(L, -2, "__index");
  lua_setmetatable(L, -2);
  const char *name = lua_setupvalue(L, 1, 1);
#ifdef OFFICIAL_CROSS
  /* Like all.lua, the cross-run strips debug names from code.lua. */
  if (!name || strcmp(name, "(no name)")) return luaL_error(L, "expected unnamed environment");
#else
  if (!name || strcmp(name, "_ENV")) return luaL_error(L, "missing code.lua environment");
#endif
  lua_call(L, 0, LUA_MULTRET);
  return lua_gettop(L);
}

/* all.lua:179-182 wraps the unmodified chunk, checks the yielded value,
 * then resumes it and checks its return value. */
static int run_big(lua_State *L) {
  lua_getglobal(L, "coroutine");
  lua_getfield(L, -1, "wrap");
  lua_pushvalue(L, 1);
  lua_call(L, 1, 1);
  for (const char *p = "ba"; *p; ++p) {
    lua_pushvalue(L, -1);
    lua_call(L, 0, LUA_MULTRET);
    if (lua_gettop(L) != 4 || lua_type(L, -1) != LUA_TSTRING ||
        lua_rawlen(L, -1) != 1 || lua_tostring(L, -1)[0] != *p) {
      lua_pushliteral(L, "big.lua should yield 'b' and return 'a'");
      return lua_error(L);
    }
    lua_pop(L, 1);
  }
  return 0;
}

static int execute(lua_State *L, const char *name, const char *buf, size_t size) {
  const char *stage = "library initialization";
  int mask = LUA_GLIBK | LUA_TABLIBK | LUA_STRLIBK | LUA_UTF8LIBK | LUA_MATHLIBK;
  if (!strcmp(name, "@gc.lua") || !strcmp(name, "@gengc.lua"))
    mask |= LUA_LOADLIBK | LUA_DBLIBK | LUA_COLIBK;
  if (!strcmp(name, "@gc.lua")) mask |= LUA_OSLIBK;  /* exit(1) failure sentinel */
  if (!strcmp(name, "@utf8.lua") || !strcmp(name, "@bitwise.lua") || !strcmp(name, "@math.lua"))
    mask |= LUA_LOADLIBK;
  if (!strcmp(name, "@verybig.lua")) mask |= LUA_IOLIBK | LUA_OSLIBK;
  if (!strcmp(name, "@sort.lua"))
    mask |= LUA_LOADLIBK | LUA_DBLIBK | LUA_OSLIBK;  /* os.clock only */
  if (!strcmp(name, "@big.lua") || !strcmp(name, "@calls.lua"))
    mask |= LUA_LOADLIBK | LUA_DBLIBK | LUA_COLIBK;
  if (!strcmp(name, "@constructs.lua") || !strcmp(name, "@goto.lua") ||
      !strcmp(name, "@closure.lua"))
    mask |= LUA_LOADLIBK | LUA_DBLIBK;
  /* Both use io.stdin only as an example of a full userdata. */
  if (!strcmp(name, "@events.lua") || !strcmp(name, "@nextvar.lua"))
    mask |= LUA_LOADLIBK | LUA_DBLIBK | LUA_IOLIBK;
  if (!strcmp(name, "@nextvar.lua")) mask |= LUA_COLIBK;
  if (!strcmp(name, "@db.lua") || !strcmp(name, "@coroutine.lua")) {
    mask = LUA_GLIBK | LUA_LOADLIBK | LUA_COLIBK | LUA_DBLIBK |
           LUA_MATHLIBK | LUA_STRLIBK | LUA_TABLIBK;
    /* db.lua inspects io.stdin. coroutine.lua has an os.exit(false)
     * sentinel after a close that must never return. */
    mask |= !strcmp(name, "@db.lua") ? LUA_IOLIBK : LUA_OSLIBK;
  }
  if (!strcmp(name, "@cstack.lua") || !strcmp(name, "@tracegc.lua")) {
    mask = LUA_GLIBK | LUA_LOADLIBK | LUA_DBLIBK | LUA_IOLIBK;
    if (!strcmp(name, "@cstack.lua")) mask |= LUA_COLIBK | LUA_STRLIBK;
  }
  if (!strcmp(name, "@strings.lua")) mask |= LUA_COLIBK | LUA_IOLIBK | LUA_OSLIBK;
  if (!strcmp(name, "@literals.lua")) mask |= LUA_LOADLIBK | LUA_DBLIBK | LUA_COLIBK | LUA_OSLIBK;
  if (!strcmp(name, "@locals.lua") || !strcmp(name, "@errors.lua") ||
      !strcmp(name, "@attrib.lua")) {
    mask = LUA_GLIBK | LUA_LOADLIBK | LUA_COLIBK | LUA_IOLIBK |
           LUA_MATHLIBK | LUA_STRLIBK | LUA_TABLIBK;
    if (strcmp(name, "@errors.lua")) mask |= LUA_OSLIBK;
    if (strcmp(name, "@attrib.lua")) mask |= LUA_DBLIBK;
  }
  lua_pushcfunction(L, install);
  lua_pushinteger(L, mask);
  int rc = lua_pcall(L, 1, 0, 0);
  if (rc == LUA_OK) {
    stage = "compile";
#ifdef OFFICIAL_CROSS
    rc = luaL_loadbufferx(L, buf, size, name, "b");
#else
    rc = luaL_loadbufferx(L, buf, size, name, "t");
#endif
  }
  if (rc == LUA_OK) {
    stage = "execute";
    if (!strcmp(name, "@big.lua") || !strcmp(name, "@code.lua")) {
      lua_pushcfunction(L, !strcmp(name, "@big.lua") ? run_big : run_code);
      lua_insert(L, 1);
      rc = lua_pcall(L, 1, LUA_MULTRET, 0);
    } else rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  }
  if (rc != LUA_OK) {
    fprintf(stderr, "%s failed, status %d: ", stage, rc);
    if (lua_type(L, -1) == LUA_TSTRING) {
      size_t len;
      const char *p = lua_tolstring(L, -1, &len);
      fwrite(p, 1, len, stderr);
    } else fprintf(stderr, "error object type %d", lua_type(L, -1));
    fputc('\n', stderr);
    return 1;
  }
  if (!strcmp(name, "@locals.lua")) {
    if (lua_gettop(L) != 2 || !lua_isinteger(L, 1) || lua_tointeger(L, 1) != 5 ||
        lua_type(L, 2) != LUA_TFUNCTION) {
      fprintf(stderr, "expected 5 and a function as the only results\n");
      return 1;
    }
    return 0;
  }
  if (!strcmp(name, "@verybig.lua")) {
    if (lua_gettop(L) != 1 || !lua_isinteger(L, 1) || lua_tointeger(L, 1) != 10) {
      fprintf(stderr, "expected 10 as the only result\n");
      return 1;
    }
    return 0;
  }
  if (!strcmp(name, "@attrib.lua")) {
    if (lua_gettop(L) != 1 || !lua_isinteger(L, 1) || lua_tointeger(L, 1) != 27) {
      fprintf(stderr, "expected 27 as the only result\n");
      return 1;
    }
    return 0;
  }
  if (!strcmp(name, "@tracegc.lua")) {
    if (lua_gettop(L) != 1 || !lua_istable(L, 1) ||
        lua_getfield(L, 1, "start") != LUA_TFUNCTION ||
        lua_getfield(L, 1, "stop") != LUA_TFUNCTION) {
      fprintf(stderr, "expected a table with tracegc.start and tracegc.stop\n");
      return 1;
    }
    return 0;
  }
  if (!strcmp(name, "@calls.lua")) {
    if (lua_gettop(L) != 1 || lua_type(L, 1) != LUA_TFUNCTION ||
        lua_getglobal(L, "deep") != LUA_TFUNCTION || !lua_rawequal(L, 1, 2)) {
      fprintf(stderr, "expected the global deep function as the only result\n");
      return 1;
    }
    return 0;
  }
  if (!strcmp(name, "@events.lua")) {
    if (lua_gettop(L) != 1 || !lua_isinteger(L, 1) || lua_tointeger(L, 1) != 12) {
      fprintf(stderr, "expected 12 as the only result\n");
      return 1;
    }
    return 0;
  }
  if (lua_gettop(L) != 0) {
    fprintf(stderr, "unexpected result count %d\n", lua_gettop(L));
    return 1;
  }
  return 0;
}

static int reviewed(const char *name) {
  static const char *const files[] = {
    "@code.lua",
    "@gc.lua", "@gengc.lua",
    "@tpack.lua", "@pm.lua", "@vararg.lua", "@bwcoercion.lua", "@library_mix.lua",
    "@utf8.lua", "@bitwise.lua", "@sort.lua", "@math.lua",
    "@big.lua", "@verybig.lua", "@events.lua", "@nextvar.lua", "@calls.lua", "@constructs.lua",
    "@goto.lua", "@closure.lua", "@strings.lua", "@literals.lua", "@db.lua", "@coroutine.lua", "@cstack.lua",
    "@tracegc.lua", "@locals.lua", "@errors.lua", "@attrib.lua"
  };
  for (size_t i = 0; i < sizeof files / sizeof *files; ++i) {
    if (strcmp(name, files[i]) == 0) return 1;
  }
  return 0;
}

static int run_once(const char *name, const char *buf, size_t n) {
#ifdef WHOLE_SCRIPTS
  lua_State *L = new_test_state();
#else
  lua_State *L = luaL_newstate();
#endif
  if (!L) {
    fprintf(stderr, "cannot allocate Lua state\n");
    return 2;
  }
  int result = execute(L, name, buf, n);
#ifdef WHOLE_SCRIPTS
  result |= finish_test_state(L);
#else
  lua_close(L);
#endif
  return result;
}

int main(int argc, char **argv) {
#ifdef OFFICIAL_BENCH
  if (argc != 3 || !reviewed(argv[1])) return 2;
  char *end;
  long states = strtol(argv[2], &end, 10);
  if (*end || states < 1 || states > 128) return 2;
#else
  if (argc != 2 || !reviewed(argv[1])) {
    fprintf(stderr, "use tools/official.py with a reviewed test\n");
    return 2;
  }
#endif
#ifdef OFFICIAL_CROSS
  static char buf[1 << 20];
#else
  char buf[65536];
#endif
  size_t n = fread(buf, 1, sizeof buf, stdin);
  if (!n || n == sizeof buf || ferror(stdin)) {
    fprintf(stderr, "missing or invalid test input\n");
    return 2;
  }
#ifdef OFFICIAL_BENCH
  /* The clock includes state creation, libraries, Lua source compilation,
   * execution, result checks and close. Input and framing are outside it.
   * These reviewed scripts never print a NUL. Validate each frame in Python. */
  long long total = 0;
  for (long i = 0; i < states; ++i) {
    struct timespec begin, finish;
    if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &begin)) return 2;
    int rc = run_once(argv[1], buf, n);
    if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &finish)) return 2;
    if (rc) return rc;
    total += (finish.tv_sec - begin.tv_sec) * 1000000000LL +
             finish.tv_nsec - begin.tv_nsec;
    if (putchar(0) == EOF || fflush(stdout)) return 2;
  }
  fprintf(stderr, "cpu_ns %lld\n", total);
  return 0;
#else
  return run_once(argv[1], buf, n);
#endif
}
