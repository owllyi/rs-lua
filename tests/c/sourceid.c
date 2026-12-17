/* Compare public API addresses. Only a text load keeps the debug source
 * separate from the lexical strings of the same spelling. A dump encodes
 * equal strings as references, including the debug source. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

#define NAME "@this-is-a-long-source-name-with-the-same-address-in-each-closure.lua"
#define CAPTURE "a_long_capture_name_shared_by_multiple_nested_closures"
#define OTHER   "a_long_capture_name_shared_by_multiple_unrelated_locals"
static const char source[] =
  "local " CAPTURE "=42\n"
  "return function() return function() return '" NAME "'," CAPTURE ",'" CAPTURE "' end end, "
  "function() return '" NAME "'," CAPTURE " end, "
  "function(" CAPTURE "," OTHER ") return '" CAPTURE "','" OTHER "' end";

static _Alignas(uint32_t) char binary[2048];
static size_t length;
static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L; (void)ud;
  assert(n <= sizeof binary - length);
  if (n) memcpy(binary + length, p, n);
  length += n;
  return 0;
}

static const char *debug_source(lua_State *L, int index) {
  lua_Debug ar;
  lua_pushvalue(L, index);
  assert(lua_getinfo(L, ">S", &ar));
  assert(ar.srclen == sizeof NAME - 1 && !memcmp(ar.source, NAME, sizeof NAME));
  return ar.source;
}

static const char *capture(lua_State *L, int index) {
  const char *name = lua_getupvalue(L, index, 1);
  assert(name && !strcmp(name, CAPTURE) && lua_tointeger(L, -1) == 42);
  lua_pop(L, 1);
  return name;
}

static void run(int gen, const char *mode) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 17);
  assert(L);
  if (gen) assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  int text = *mode == 't';
  assert(luaL_loadbufferx(L, text ? source : binary, text ? sizeof source - 1 : length,
                          NAME, mode) == LUA_OK);
  lua_gc(L, LUA_GCCOLLECT);
  const char *root = debug_source(L, 1);
  lua_pushvalue(L, 1);
  assert(lua_pcall(L, 0, 3, 0) == LUA_OK);
  assert(debug_source(L, 2) == root && debug_source(L, 3) == root);
  const char *name = capture(L, 2);
  assert(capture(L, 3) == name && lua_getlocal(L, NULL, 1) == name);
  const char *other = lua_getlocal(L, NULL, 2);
  assert(other && other != name && !strcmp(other, OTHER));
  lua_pushvalue(L, 4);
  assert(lua_pcall(L, 0, 2, 0) == LUA_OK);
  assert(lua_tostring(L, 5) == name && lua_tostring(L, 6) == other);
  lua_pop(L, 2);
  if (text) {
    assert(luaL_loadbufferx(L, source, sizeof source - 1, NAME, mode) == LUA_OK);
    assert(lua_pcall(L, 0, 1, 0) == LUA_OK && capture(L, 5) != name);
    lua_pop(L, 1);
  }
  lua_pushvalue(L, 2);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && debug_source(L, 5) == root);
  /* Only the innermost closure now keeps the source and name alive. */
  lua_replace(L, 1);
  lua_settop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(debug_source(L, 1) == root && capture(L, 1) == name);
  lua_pushvalue(L, 1);
  assert(lua_pcall(L, 0, 3, 0) == LUA_OK);
  assert(!strcmp(lua_tostring(L, 2), NAME) && (lua_tostring(L, 2) != root) == text);
  assert(lua_tointeger(L, 3) == 42 && lua_tostring(L, 4) == name);
  assert(lua_pushlstring(L, CAPTURE, sizeof CAPTURE - 1) != name);
  lua_close(L);
  assert(!ledger.bytes && !ledger.live);
}

/* Exercise the larger scratch area with many distinct spellings and two
 * names reused across prototypes, with locals from expired scopes. */
static void many_names(lua_State *L) {
  static char input[65536];
  size_t used = 0;
  for (int i = 0; i < 540; ++i) {
    size_t space = sizeof input - used;
    int n = snprintf(input + used, space, "do local " CAPTURE "_%d = %d end\n", i, i);
    assert(n > 0 && (size_t)n < space);
    used += (size_t)n;
  }
  static const char tail[] =
    "return function(" CAPTURE "_0," CAPTURE "_539) "
    "return '" CAPTURE "_0','" CAPTURE "_539' end";
  assert(sizeof tail <= sizeof input - used);
  memcpy(input + used, tail, sizeof tail);
  assert(luaL_loadbufferx(L, input, used + sizeof tail - 1, NAME, "t") == LUA_OK);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  lua_gc(L, LUA_GCCOLLECT);
  const char *first = lua_getlocal(L, NULL, 1);
  const char *last = lua_getlocal(L, NULL, 2);
  assert(first && last && first != last);
  lua_pushvalue(L, -1);
  assert(lua_pcall(L, 0, 2, 0) == LUA_OK);
  assert(lua_tostring(L, -2) == first && lua_tostring(L, -1) == last);
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L && luaL_loadbufferx(L, source, sizeof source - 1, NAME, "t") == LUA_OK);
  assert(!lua_dump(L, writer, NULL, 0) && length > 0);
  lua_pop(L, 1);
  many_names(L);
  lua_close(L);
  for (int gen = 0; gen < 2; ++gen) {
    run(gen, "t");
    run(gen, "b");
    run(gen, "B");
  }
  puts("source identity: locals, captures, literals, t/b/B and GC OK");
}
