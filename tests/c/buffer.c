/* Identical host for Lua 5.5.1 and librs_lua. Track the actual
 * reallocating data block separately from the VM's other allocations. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

#define BIG ((size_t)(3 * LUAL_BUFFERSIZE + 41))

typedef struct {
  Ledger heap;
  size_t target, capacity, moves, frees;
  void *block;
} Probe;

static void watch(Probe *p, size_t target) {
  assert(!p->block);
  p->target = target;
  p->capacity = p->moves = p->frees = 0;
}

static void *observe(void *ud, void *ptr, size_t old, size_t size) {
  Probe *p = ud;
  int watched = ptr && ptr == p->block;
  int start = !ptr && !old && size && size == p->target;
  void *next = tracked_alloc(&p->heap, ptr, old, size);
  if (start && next) {
    assert(!p->block);
    p->target = 0;
    p->block = next;
    p->capacity = size;
  } else if (watched) {
    assert(old == p->capacity);
    if (next || !size) {
      if (!size) ++p->frees;
      else ++p->moves;
      p->block = next;
      p->capacity = size;
    }
  }
  return next;
}

static Probe *probe(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == observe);
  return ud;
}

static void released(const Probe *p) {
  assert(!p->target && !p->block && !p->capacity && p->frees == 1);
}

static void small(lua_State *L) {
  luaL_Buffer b;
  Probe *p = probe(L);
  size_t start = p->heap.allocations;
  luaL_buffinit(L, &b);
  assert(lua_gettop(L) == 2 && lua_islightuserdata(L, -1));
  assert(lua_touserdata(L, -1) == &b && b.L == L);
  assert(b.size == LUAL_BUFFERSIZE && luaL_bufflen(&b) == 0);
  assert(luaL_buffaddr(&b) == b.init.b);
  assert((uintptr_t)b.b % _Alignof(union { LUAI_MAXALIGN; }) == 0);
  luaL_addlstring(&b, NULL, 0);
  luaL_addstring(&b, "a");
  luaL_addlstring(&b, "\0b", 2);
  luaL_addchar(&b, '!');
  luaL_buffsub(&b, 1);
  char *dst = luaL_prepbuffsize(&b, 2);
  assert(dst == b.init.b + 3);
  memcpy(dst, "-X", 2);
  luaL_addsize(&b, 2);
  assert(start == p->heap.allocations);
  lua_pushinteger(L, -192);
  luaL_addvalue(&b);
  lua_pushlstring(L, "\0Z", 2);
  luaL_addvalue(&b);
  assert(lua_gettop(L) == 2 && luaL_bufflen(&b) == 11);
  luaL_pushresult(&b);
  assert(lua_gettop(L) == 2 && lua_rawlen(L, -1) == 11);
  assert(!memcmp(lua_tostring(L, -1), "a\0b-X-192\0Z", 12));
  lua_pop(L, 1);

  dst = luaL_buffinitsize(L, &b, LUAL_BUFFERSIZE);
  assert(dst == b.init.b && lua_islightuserdata(L, -1));
  memset(dst, 'i', LUAL_BUFFERSIZE);
  luaL_pushresultsize(&b, LUAL_BUFFERSIZE);
  assert(lua_rawlen(L, -1) == LUAL_BUFFERSIZE && lua_tostring(L, -1) != dst);
  lua_pop(L, 1);
}

static void box_info(lua_State *L) {
  struct {void *ptr; size_t len;} data;
  assert(lua_type(L, -1) == LUA_TUSERDATA && lua_rawlen(L, -1) == sizeof data);
  assert(lua_getiuservalue(L, -1, 1) == LUA_TNONE);
  lua_pop(L, 1);
  assert(lua_getmetatable(L, -1));
  assert(luaL_getmetatable(L, "_UBOX*") == LUA_TTABLE);
  assert(lua_rawequal(L, -1, -2));
  lua_getfield(L, -1, "__gc");
  lua_getfield(L, -2, "__close");
  assert(lua_iscfunction(L, -1) && lua_rawequal(L, -1, -2));
  lua_pop(L, 4);
}

static void promote(lua_State *L) {
  luaL_Buffer b;
  Probe *p = probe(L);
  luaL_buffinit(L, &b);
  memset(luaL_prepbuffer(&b), 'x', LUAL_BUFFERSIZE - 1);
  luaL_addsize(&b, LUAL_BUFFERSIZE - 1);
  watch(p, LUAL_BUFFERSIZE * 3 / 2);
  lua_pushlstring(L, "A\0B", 3);
  luaL_addvalue(&b); /* the user value must survive replacing the placeholder */
  assert(lua_gettop(L) == 2 && b.b == p->block && b.size == p->capacity);
  box_info(L);
  lua_pushvalue(L, -1);
  lua_setfield(L, LUA_REGISTRYINDEX, "saved_box");
  assert(lua_checkstack(L, 8192));
  lua_gc(L, LUA_GCCOLLECT);
  assert(luaL_bufflen(&b) == LUAL_BUFFERSIZE + 2 && b.b[0] == 'x');
  assert(!memcmp(b.b + LUAL_BUFFERSIZE - 1, "A\0B", 3));
  char tail[BIG];
  memset(tail, 'y', sizeof tail);
  lua_pushlstring(L, tail, sizeof tail);
  luaL_addvalue(&b); /* existing box at -2 grows and moves */
  assert(p->moves == 1 && p->block == b.b && p->capacity == b.n + 1);
  const char *data = b.b;
  size_t len = b.n;
  luaL_pushresult(&b);
  assert(lua_gettop(L) == 2 && lua_rawlen(L, -1) == len);
  assert(p->moves == 1 && lua_tostring(L, -1) == data);
  assert(data[len] == 0 && !memcmp(data + len - BIG, tail, BIG));

  /* Repeated finalization of the emptied box must not free the string. */
  lua_getfield(L, LUA_REGISTRYINDEX, "saved_box");
  for (int i = 0; i < 2; ++i) {
    assert(lua_getmetatable(L, -1));
    lua_getfield(L, -1, "__gc");
    lua_pushvalue(L, -3);
    assert(lua_pcall(L, 1, 0, 0) == LUA_OK);
    lua_pop(L, 1);
  }
  lua_pop(L, 1);
  lua_pushnil(L);
  lua_setfield(L, LUA_REGISTRYINDEX, "saved_box");
  lua_gc(L, LUA_GCCOLLECT);
  assert(p->block == data && lua_tostring(L, -1) == data);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  released(p);
}

static void shrink(lua_State *L) {
  Probe *p = probe(L);
  for (int n = 0; n <= 2; n += 2) {
    luaL_Buffer b;
    watch(p, BIG + 1);
    char *dst = luaL_buffinitsize(L, &b, BIG);
    assert(p->block == dst && b.size == BIG + 1);
    memcpy(dst, "ok", 2);
    luaL_pushresultsize(&b, n);
    assert(p->moves == 1 && p->capacity == (size_t)n + 1);
    assert(lua_tostring(L, -1) == p->block && lua_rawlen(L, -1) == (size_t)n);
    assert(!memcmp(p->block, "ok", n) && ((char *)p->block)[n] == 0);
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
    released(p);
  }
}

static void substitutions(lua_State *L) {
  luaL_Buffer outer;
  luaL_buffinitsize(L, &outer, BIG);
  luaL_addchar(&outer, '[');
  char text[LUAL_BUFFERSIZE + 1];
  memset(text, 'v', sizeof text - 1);
  text[sizeof text - 1] = 0;
  const char *s = luaL_gsub(L, "ab/ab", "ab", text);
  assert(lua_gettop(L) == 3 && lua_tostring(L, -1) == s);
  assert(strlen(s) == 2 * LUAL_BUFFERSIZE + 1 && s[LUAL_BUFFERSIZE] == '/');
  luaL_addvalue(&outer);
  luaL_addgsub(&outer, "--aaa aa", "aa", "%0");
  luaL_addchar(&outer, ']');
  luaL_pushresult(&outer);
  s = lua_tostring(L, -1);
  assert(lua_gettop(L) == 2 && s[0] == '[' && s[1] == 'v');
  assert(!strcmp(s + 2 * LUAL_BUFFERSIZE + 2, "--%0a %0]"));
  lua_pop(L, 1);
  assert(!strcmp(luaL_gsub(L, "a.b..", ".", ""), "ab"));
  assert(!strcmp(luaL_gsub(L, "a.b..", "b.", "xy"), "a.xy."));
  assert(!strcmp(luaL_gsub(L, "abc", "d", "z"), "abc"));
  lua_pop(L, 3);
}

static int fail_after_growth(lua_State *L) {
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  lua_pushvalue(L, 1);
  return lua_error(L);
}

static int suspend(lua_State *L) {
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  return lua_yield(L, 0);
}

static int abandon(lua_State *L) {
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  lua_pushinteger(L, 321);
  return 1;
}

static int too_big(lua_State *L) {
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  luaL_addchar(&b, 'x');
  luaL_prepbuffsize(&b, (size_t)LUA_MAXINTEGER - 1);
  assert(0);
  return 0;
}

static int build(lua_State *L);

static int second_error(lua_State *L) {
  Probe *p = probe(L);
  int n = lua_gettop(L);
  assert(n == 1 || (n == 2 && lua_touserdata(L, 2) == p));
  assert(p->block && !p->frees);
  lua_pushvalue(L, lua_upvalueindex(1));
  lua_pushvalue(L, 1);
  lua_call(L, 1, 0);
  /* On a normal finish the string owns the data already. */
  if (n == 1) assert(p->block && !p->frees);
  else released(p);
  lua_pushlightuserdata(L, &p->moves);
  return lua_error(L);
}

static void throwing_close(lua_State *L) {
  Probe *p = probe(L);
  assert(luaL_getmetatable(L, "_UBOX*") == LUA_TTABLE);
  lua_getfield(L, -1, "__close");
  lua_pushvalue(L, -1);
  lua_pushcclosure(L, second_error, 1);
  lua_setfield(L, -3, "__close");
  watch(p, BIG + 1);
  lua_pushcfunction(L, fail_after_growth);
  lua_pushlightuserdata(L, p);
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN && lua_touserdata(L, -1) == &p->moves);
  lua_pop(L, 1);
  released(p);
  watch(p, BIG + 1);
  lua_pushcfunction(L, build);
  assert(lua_pcall(L, 0, 1, 0) == LUA_ERRRUN && lua_touserdata(L, -1) == &p->moves);
  lua_pop(L, 1);
  lua_setfield(L, -2, "__close");
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  released(p);
}

static void rollback(lua_State *L) {
  Probe *p = probe(L);
  luaL_Buffer b;
  watch(p, BIG + 1);
  luaL_buffinitsize(L, &b, BIG);
  lua_settop(L, 1);
  released(p);

  watch(p, BIG + 1);
  luaL_buffinitsize(L, &b, BIG);
  lua_closeslot(L, -1);
  assert(lua_isnil(L, -1));
  lua_pop(L, 1);
  released(p);

  watch(p, BIG + 1);
  lua_pushcfunction(L, fail_after_growth);
  lua_pushlightuserdata(L, p);
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN && lua_touserdata(L, -1) == p);
  released(p);
  lua_pop(L, 1);

  watch(p, BIG + 1);
  lua_pushcfunction(L, too_big);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(strstr(lua_tostring(L, -1), "resulting string too large"));
  released(p);
  lua_pop(L, 1);

  watch(p, BIG + 1);
  lua_pushcfunction(L, abandon);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_tointeger(L, -1) == 321);
  released(p);
  lua_pop(L, 1);

  watch(p, BIG + 1);
  lua_State *T = lua_newthread(L);
  lua_pushcfunction(T, suspend);
  int n;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 0);
  assert(p->block && !p->frees);
  assert(lua_closethread(T, L) == LUA_OK);
  released(p);
  lua_pop(L, 1);
}

static int fail_resize(lua_State *L) {
  Probe *p = probe(L);
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  assert(b.b == p->block);
  p->heap.fail_at = p->heap.allocations + 1;
  luaL_prepbuffsize(&b, 3 * BIG);
  assert(0);
  return 0;
}

static int fail_header(lua_State *L) {
  Probe *p = probe(L);
  luaL_Buffer b;
  memset(luaL_buffinitsize(L, &b, BIG), 'q', BIG);
  p->heap.fail_at = p->heap.allocations + 1;
  luaL_pushresultsize(&b, BIG);
  assert(0);
  return 0;
}

static int build(lua_State *L) {
  luaL_Buffer b;
  luaL_buffinit(L, &b);
  luaL_addstring(&b, "hello");
  char *dst = luaL_prepbuffsize(&b, BIG - 5);
  memset(dst, 'w', BIG - 5);
  luaL_pushresultsize(&b, BIG - 5);
  return 1;
}

static void allocation(void) {
  lua_CFunction failures[] = {fail_resize, fail_header};
  for (size_t i = 0; i < sizeof failures / sizeof *failures; ++i) {
    Probe p = {0};
    lua_State *L = lua_newstate(observe, &p, 98);
    assert(L);
    watch(&p, BIG + 1);
    lua_pushcfunction(L, failures[i]);
    assert(lua_pcall(L, 0, 1, 0) == LUA_ERRMEM);
    p.heap.fail_at = 0;
    assert(lua_gettop(L) == 1 && !strcmp(lua_tostring(L, -1), "not enough memory"));
    released(&p);
    lua_close(L);
    assert(!p.heap.live && !p.heap.bytes);
  }

  /* Fail successive allocation points including userdata and registry setup.
   * After each failed attempt the same state must accept a new buffer. */
  for (int i = 1; i <= 24; ++i) {
    Probe p = {0};
    lua_State *L = lua_newstate(observe, &p, 99);
    assert(L);
    lua_pushcfunction(L, build);
    p.heap.fail_at = p.heap.allocations + i;
    int rc = lua_pcall(L, 0, 1, 0);
    p.heap.fail_at = 0;
    assert((rc == LUA_ERRMEM || rc == LUA_OK) && lua_gettop(L) == 1);
    lua_pop(L, 1);
    lua_pushcfunction(L, build);
    assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_rawlen(L, -1) == BIG);
    assert(!memcmp(lua_tostring(L, -1), "hellow", 6));
    lua_close(L);
    assert(!p.heap.live && !p.heap.bytes);
  }
}

int main(void) {
  Probe p = {0};
  lua_State *L = lua_newstate(observe, &p, 97);
  assert(L);
  lua_pushinteger(L, 991);
  small(L);
  promote(L);
  shrink(L);
  substitutions(L);
  rollback(L);
  throwing_close(L);
  assert(lua_gettop(L) == 1 && lua_tointeger(L, 1) == 991);
  watch(&p, BIG + 1);
  luaL_Buffer b;
  luaL_buffinitsize(L, &b, BIG);
  lua_close(L);
  released(&p);
  assert(!p.heap.live && !p.heap.bytes);
  allocation();
  puts("buffer: inline, box, ownership, substitutions, rollback and OOM OK");
}
