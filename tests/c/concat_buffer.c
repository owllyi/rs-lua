#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

#if LUA_VERSION_RELEASE_NUM != 50501 || defined(NDEBUG)
#error "This host requires Lua 5.5.1 and active assertions"
#endif

/* The first value fills all but one byte, the separator consumes that last
 * byte, and the second value forces one realloc with another allocator.
 * No assumptions about the sizes or offsets of VM objects are needed. */
enum { PART = 6001, FIRST = PART + 1, LAST = 2 * FIRST };
enum Mode { SUCCESS, THROW, GROW_FAILURE, HEADER_ONCE, HEADER_FAILURE };
typedef struct {
  Ledger mem;
  enum Mode mode;
  unsigned char data[PART];
  void *payload;
  size_t capacity;
  int lengths, reads, creates, growths, denied, headers, releases;
} Probe;

static void *allocate(Probe *s, int second, void *p, size_t old, size_t n) {
  if (p && p == s->payload) {
    assert(second && old == s->capacity);
    if (!n) {
      ++s->releases;
      s->payload = NULL;
    } else {
      assert(old == FIRST && n == LAST && !s->growths);
      ++s->growths;
      if (s->mode == GROW_FAILURE) {
        ++s->denied;
        return NULL;
      }
      s->capacity = n;
      s->payload = tracked_alloc(&s->mem, p, old, n);
      return s->payload;
    }
  } else if (!p && !old && n == FIRST) {
    assert(!second && !s->payload);
    ++s->creates;
    s->capacity = n;
    s->payload = tracked_alloc(&s->mem, p, old, n);
    return s->payload;
  } else if (s->payload && s->capacity == LAST && !p && old == LUA_TSTRING) {
    assert(second);
    ++s->headers;
    if (s->mode == HEADER_FAILURE || (s->mode == HEADER_ONCE && !s->denied)) {
      ++s->denied;
      return NULL;
    }
  }
  return tracked_alloc(&s->mem, p, old, n);
}
static void *initial(void *ud, void *p, size_t old, size_t n) {
  return allocate(ud, 0, p, old, n);
}
static void *replacement(void *ud, void *p, size_t old, size_t n) {
  return allocate(ud, 1, p, old, n);
}

static Probe *initial_probe(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == initial);
  return ud;
}
static int length(lua_State *L) {
  Probe *s = initial_probe(L);
  ++s->lengths;
  lua_pushinteger(L, 2);
  return 1;
}

static int item(lua_State *L) {
  Probe *s = initial_probe(L);
  ++s->reads;
  assert(s->reads <= 2 && lua_tointeger(L, 2) == s->reads);
  lua_Debug parent;
  assert(lua_getstack(L, 1, &parent) && lua_getlocal(L, &parent, 2));
  assert(lua_type(L, -1) == LUA_TSTRING);
  lua_pop(L, 1);
  assert(lua_getlocal(L, &parent, 3));
  assert(lua_type(L, -1) == (s->reads == 1 ? LUA_TLIGHTUSERDATA : LUA_TUSERDATA));
  lua_pop(L, 1);
  if (s->reads == 2) {
    assert(s->payload && s->capacity == FIRST);
    lua_setallocf(L, replacement, s);
    assert(lua_checkstack(L, 4096));
    lua_gc(L, LUA_GCCOLLECT);
    assert(!s->releases);
    if (s->mode == THROW) {
      lua_pushlightuserdata(L, s);
      return lua_error(L);
    }
  }
  lua_pushlstring(L, (const char *)s->data, PART);
  return 1;
}

static void run(enum Mode mode) {
  Probe s = {.mode = mode};
  for (size_t i = 0; i < PART; ++i) s.data[i] = (unsigned char)(i * 17 + 13);
  lua_State *L = lua_newstate(initial, &s, 99);
  assert(L && luaopen_table(L) == 1);
  lua_getfield(L, 1, "concat");
  lua_remove(L, 1);
  lua_newtable(L);
  lua_newtable(L);
  lua_pushcfunction(L, length); lua_setfield(L, -2, "__len");
  lua_pushcfunction(L, item); lua_setfield(L, -2, "__index");
  lua_setmetatable(L, -2);
  if (mode == HEADER_ONCE) lua_pushinteger(L, 4);
  else lua_pushlstring(L, "\0", 1);
  int rc = lua_pcall(L, 2, 1, 0);
  assert(lua_gettop(L) == 1 && s.reads == 2 && s.lengths == 1 && s.creates == 1);
  assert(s.growths == (mode != THROW));
  if (mode == SUCCESS || mode == HEADER_ONCE) {
    assert(rc == LUA_OK && s.headers == 1 + (mode == HEADER_ONCE));
    assert(s.denied == (mode == HEADER_ONCE));
    size_t n;
    const char *p = lua_tolstring(L, 1, &n);
    assert(p == s.payload && n == LAST - 1 && !p[n]);
    assert(p[PART] == (mode == HEADER_ONCE ? '4' : '\0'));
    assert(!memcmp(p, s.data, PART) && !memcmp(p + FIRST, s.data, PART));
    lua_gc(L, LUA_GCCOLLECT);
    assert(!s.releases);
  } else {
    if (mode == THROW) {
      assert(rc == LUA_ERRRUN && lua_touserdata(L, 1) == &s);
    } else {
      assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, 1), "not enough memory"));
      assert(s.denied == 1 + (mode == HEADER_FAILURE));
    }
    assert(!s.payload && s.releases == 1);
  }
  /* Change the state back. A transferred block must still go to the
   * allocator that owned it at luaL_pushresult. */
  lua_setallocf(L, initial, &s);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCCOLLECT);
  assert(!s.payload && s.releases == 1);
  lua_close(L);
  assert(!s.mem.live && !s.mem.bytes);
}

int main(void) {
  for (int i = SUCCESS; i <= HEADER_FAILURE; ++i) run((enum Mode)i);
  puts("table.concat buffer ownership, allocation errors and proxy calls OK");
  return 0;
}
