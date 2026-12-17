#define _POSIX_C_SOURCE 200809L
/* Built only by tools/official_api.py. The generated include contains the
 * reviewed parts of Lua 5.5.1's ltests.c and Lua tests. The optional
 * state tests create their own child states. No runtime source files,
 * plugins or caller-supplied C instruction strings are accepted.
 */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <ctype.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if LUA_VERSION_RELEASE_NUM != 50501 || defined(NDEBUG)
#error "The API excerpts require Lua 5.5.1 and active assertions"
#endif

/* The driver needs these scalar conversions, not the internal VM headers.
 * Keep the long assertions in the original instructions active too. */
#define cast(t,e) ((t)(e))
#define cast_charp(e) cast(char *,e)
#define cast_voidp(e) cast(void *,e)
#define cast_void(e) cast(void,e)
#define cast_uchar(e) cast(unsigned char,e)
#define cast_int(e) cast(int,e)
#define cast_Integer(e) cast(lua_Integer,e)
#define cast_num(e) cast(lua_Number,e)
#define cast_sizet(e) cast(size_t,e)
#define cast_st2S(e) cast(lua_Integer,e)
#define l_castU2S(e) cast(lua_Integer,e)
#define lisdigit(c) isdigit(c)
#define lua_assert(c) assert(c)
#define lua_longassert(c) assert(c)
#define MEMERRMSG "not enough memory"

struct script {
  const char *name;
  const char *file;
  const char *source;
};

/* Python checks every event, in order, including instructions whose
 * errors are caught inside the reviewed Lua code. */
/* Check the entire alternating sequence online instead of buffering
 * two million diagnostic lines. Keep a summary for the parent. */
#ifdef WHOLE_ALL
/* all.lua and its child CLIs own their output streams. Count calls
 * without emitting a line for each stack operation. */
static void observe(const char *event) {
  static size_t count;
  assert(event && ++count < 10000000);
}
#elif defined(WHOLE_SCRIPTS)
static void observe(const char *event) {
  static unsigned count;
  assert(++count <= 100000);
  fprintf(stderr, "@event %s\n", event);
}
#else
static int alternating;
static unsigned pushes;
static void observe(const char *event) {
  if (alternating && (!strcmp(event, "pushnil") || !strcmp(event, "checkstack"))) {
    assert(pushes < 2000000);
    assert(!strcmp(event, pushes % 2 ? "checkstack" : "pushnil"));
    pushes++;
    return;
  }
  static size_t n;
#ifdef WHOLE_API
  const size_t limit = 250000;
#else
  const size_t limit = 100000;
#endif
  if (n < limit) fprintf(stderr, "%s\n", event);
  else if (n == limit) fputs("trace limit exceeded\n", stderr);
  ++n;
}

#endif
#define UNUSED(x) ((void)(x))
#include <api-driver.inc>

#ifdef WHOLE_SCRIPTS
extern int api_listk(lua_State *);
static int list_constants(lua_State *L) {
  observe("T.listk");
  return api_listk(L);
}
lua_State *new_test_state(void) {
  return lua_newstate(debug_realloc, &l_memcontrol, luaL_makeseed(NULL));
}
int install_test_helpers(lua_State *L) {
  regcodes(L);
  luaL_newlib(L, tests_funcs);
  lua_pushcfunction(L, list_constants);
  lua_setfield(L, -2, "listk");
  lua_setglobal(L, "T");
  return 0;
}
int finish_test_state(lua_State *L) {
  lua_close(L);
  checkfinalmem();
  return l_memcontrol.failnext != 0;
}
#elif defined(TEST_CLI)
/* Standalone test build only. Like ltests.h:126-131, create the state
 * using the official allocator and install its warning callback and T.
 * Both CLIs use the same link-time state factory. */
lua_State *__wrap_luaL_newstate(void) {
  lua_State *L = lua_newstate(debug_realloc, &l_memcontrol, luaL_makeseed(NULL));
  if (!L) return NULL;
  luaB_opentests(L);
#ifdef WHOLE_ALL
  extern void register_genprobes(lua_State *);
  extern int api_listcode(lua_State *);
  extern int api_listk(lua_State *);
  register_genprobes(L);
  lua_pushcfunction(L, api_listcode);
  lua_setfield(L, -2, "listcode");
  lua_pushcfunction(L, api_listk);
  lua_setfield(L, -2, "listk");
#endif
  lua_setglobal(L, "T");
  return L;
}
#else
static void warning(void *ud, const char *message, int cont) {
  (void)ud;
  printf("%d[%s]\n", cont, message);
}

static int install(lua_State *L) {
  int mask = LUA_GLIBK | LUA_LOADLIBK | LUA_DBLIBK | LUA_MATHLIBK |
             LUA_STRLIBK | LUA_TABLIBK;
#ifdef WHOLE_GC
  mask |= LUA_COLIBK | LUA_OSLIBK;
#endif
  if (lua_toboolean(L, 1)) mask |= LUA_IOLIBK;
  if (lua_toboolean(L, 2)) mask |= LUA_COLIBK;
  if (lua_toboolean(L, 3)) mask |= LUA_OSLIBK | LUA_IOLIBK;
  luaL_openselectedlibs(L, mask, 0);
  regcodes(L);
  luaL_newlib(L, tests_funcs);
#ifdef WHOLE_GENGC
  extern void register_genprobes(lua_State *);
  register_genprobes(L);
#endif
  lua_setglobal(L, "T");
  return 0;
}

#ifdef STORED_WARNINGS
/* Forward every fragment to the original ltests.c warnf, including the
 * fragments emitted during lua_close. Count only completed messages. */
static void stored_warning(void *ud, const char *message, int cont) {
  static int pending;
  if (!cont) observe(!pending && *message == '@' ? "warn.control" : "warn.message");
  pending = cont;
  warnf(ud, message, cont);
}
#endif

static int run(lua_State *L, const struct script *s) {
  /* Observe the public warning callback directly. Unexpected warnings from
   * the userdata finalizers would otherwise be silent. */
  if (!strcmp(s->name, "warnings") || !strcmp(s->name, "gc-userdata"))
    lua_setwarnf(L, warning, NULL);
#ifdef STORED_WARNINGS
  lua_setwarnf(L, stored_warning, L);
  lua_pushboolean(L, 0);
  lua_setglobal(L, "_WARN");
#endif
  lua_pushcfunction(L, install);
  /* File-budget cases and the complete script need os.tmpname and os.remove. */
  lua_pushboolean(L, !strcmp(s->name, "short-write") ||
                     !strcmp(s->name, "finalizers-under-pressure") ||
                     !strcmp(s->name, "api-full-with-private") ||
                     !strcmp(s->name, "types") || !strcmp(s->name, "finalizers"));
  lua_pushboolean(L, !strcmp(s->file, "@coroutine.lua") || !strcmp(s->file, "@locals.lua") ||
                     !strcmp(s->name, "api-full-with-private") ||
                     !strcmp(s->name, "unprotected-overflow") ||
                     !strcmp(s->file, "@memerr.lua") || !strcmp(s->name, "object-counts"));
  lua_pushboolean(L, !strcmp(s->name, "dofile") || !strcmp(s->name, "file-creation") ||
                     !strcmp(s->name, "whole-memerr-with-private"));
  int rc = lua_pcall(L, 3, 0, 0);
  if (rc == LUA_OK)
    rc = luaL_loadbufferx(L, s->source, strlen(s->source), s->file, "t");
  if (rc == LUA_OK) rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (rc != LUA_OK) {
    const char *msg = lua_type(L, -1) == LUA_TSTRING ? lua_tostring(L, -1)
                                                     : luaL_typename(L, -1);
    fprintf(stderr, "status %d: %s\n", rc, msg);
    return 1;
  }
  if (lua_gettop(L) != 0) {
    fprintf(stderr, "unexpected result count %d\n", lua_gettop(L));
    return 1;
  }
  return 0;
}

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  for (size_t i = 0; i < sizeof scripts / sizeof *scripts; ++i) {
    if (strcmp(argv[1], scripts[i].name)) continue;
    static char trace[16384];
    setvbuf(stderr, trace, _IOFBF, sizeof trace);
#ifdef TEST_STATES
    lua_State *L = lua_newstate(debug_realloc, &l_memcontrol, luaL_makeseed(NULL));
#else
    lua_State *L = luaL_newstate();
#endif
    if (!L) return 2;
    alternating = !strcmp(argv[1], "million-stack");
    int rc = run(L, &scripts[i]);
    if (alternating) fprintf(stderr, "alternating=%u\n", pushes);
#ifdef TEST_STATES
    if (l_memcontrol.failnext) {
      fputs("unconsumed allocation failure\n", stderr);
      rc = 1;
    }
#endif
    fflush(stderr);
    lua_close(L);
#ifdef TEST_STATES
    checkfinalmem();
#endif
    return rc;
  }
  return 2;
}
#endif
