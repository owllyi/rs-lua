#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#ifdef REFERENCE_PARAMS
#include "lobject.h"
#define encode luaO_codeparam
#define apply luaO_applyparam
#else
extern uint8_t rs_test_codeparam(uint32_t);
extern intptr_t rs_test_applyparam(uint8_t, intptr_t);
#define encode rs_test_codeparam
#define apply rs_test_applyparam
#endif

static unsigned codes, applications;
static int codeparam(lua_State *L) {
  codes++;
#if defined(WHOLE_GENGC) && !defined(WHOLE_ALL)
  fputs("T.codeparam\n", stderr);
#endif
  lua_pushinteger(L, encode((unsigned)luaL_checkinteger(L, 1)));
  return 1;
}

static int applyparam(lua_State *L) {
  applications++;
#if defined(WHOLE_GENGC) && !defined(WHOLE_ALL)
  fputs("T.applyparam\n", stderr);
#endif
  uint8_t p = (uint8_t)luaL_checkinteger(L, 1);
  lua_pushinteger(L, apply(p, luaL_checkinteger(L, 2)));
  return 1;
}

#ifdef WHOLE_GENGC
#ifdef REFERENCE_PARAMS
#include "lgc.h"
#else
extern int rs_test_gcage(const lua_State *);
#endif

static int gcage(lua_State *L) {
  static const char *const ages[] = {
    "new", "survival", "old0", "old1", "old", "touched1", "touched2"
  };
  luaL_checkany(L, 1);  /* debug.getuservalue returns an extra boolean. */
#ifdef REFERENCE_PARAMS
  TValue *value = s2v(L->top.p - lua_gettop(L));
  assert(iscollectable(value));
  int age = getage(gcvalue(value));
#else
  int age = rs_test_gcage(L);
#endif
  if (age < 0 || age > 6) return luaL_error(L, "unknown GC age");
#ifndef WHOLE_ALL
  fprintf(stderr, "T.gcage %s\n", ages[age]);
#endif
  lua_pushstring(L, ages[age]);
  return 1;
}

void register_genprobes(lua_State *L) {
  lua_pushcfunction(L, gcage);
  lua_setfield(L, -2, "gcage");
  lua_pushcfunction(L, codeparam);
  lua_setfield(L, -2, "codeparam");
  lua_pushcfunction(L, applyparam);
  lua_setfield(L, -2, "applyparam");
}
#else
int main(int argc, char **argv) {
  assert(argc == 2);
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_newtable(L);
  lua_pushcfunction(L, codeparam);
  lua_setfield(L, -2, "codeparam");
  lua_pushcfunction(L, applyparam);
  lua_setfield(L, -2, "applyparam");
  lua_setglobal(L, "T");
  if (luaL_dofile(L, argv[1])) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    return 1;
  }
  assert(codes == 8 && applications == 64);
  lua_close(L);
  /* Compare exact results as well as the suite's approximation tolerance. */
  for (unsigned p = 0; p <= 396801; p++) putchar(encode(p));
  const intptr_t values[] = {0, 1, 127, 128, 129, 1023, 100000,
    INTPTR_MAX/31-1, INTPTR_MAX/31, INTPTR_MAX};
  for (unsigned p = 0; p < 256; p++)
    for (size_t i = 0; i < sizeof values / sizeof *values; i++)
      printf("%lld\n", (long long)apply(p, values[i]));
  return fflush(stdout) || ferror(stdout);
}
#endif
