/* The reader's external strings have no other Lua references. A first
 * denial is armed only after the chosen result has been pushed. This
 * observes rooting during the retry as well as reader call counts. */
#include "emergency_track.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

typedef struct {
  char text[512];
  size_t len;
  int released;
} Part;

typedef enum { TEXT, BAD_MODE, NUMBER } Kind;

typedef struct {
  Fault fault;
  Part parts[2];
  Kind kind;
  int at, budget, calls;
} Reader;

static void *release(void *ud, void *p, size_t old, size_t size) {
  Part *part = ud;
  assert(p == part->text && !size && old == part->len + 1);
  ++part->released;
  assert(part->released == 1);
  /* Reuse the storage immediately. A stale read after GC changes the text. */
  memset(part->text, '#', part->len);
  return NULL;
}

/* Long local names exercise the reference lexer's allocator between
 * reader calls. Our contiguous loader grows its buffer on each part. */
static int feed(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  Reader *r = ud;
  r->fault.active = 0;
  ++r->calls;
  assert(!lua_gettop(L) && r->calls <= 3);
  if (r->calls == 3) return 0;  /* EOF */
  if (r->calls == 2 && r->kind == NUMBER) lua_pushinteger(L, 427153);
  else {
    Part *p = &r->parts[r->calls - 1];
    const char *tail = r->kind == NUMBER ? "return "
                     : r->calls == 1 ? "local keep=40; " : "return keep+2";
    int n = snprintf(p->text, sizeof p->text, "local k%0*d=2; %s",
                     r->calls == 1 ? 100 : 300, 1, tail);
    assert(n > 40 && (size_t)n < sizeof p->text);
    p->len = (size_t)n;
    lua_pushexternalstring(L, p->text, p->len, release, p);
  }
  if (r->calls == r->at)
    arm(L, &r->fault, 1, r->budget);
  return 1;
}

static int openlibs(lua_State *L) {
  luaL_openselectedlibs(L, LUA_GLIBK, 0);
  return 0;
}

static void load(lua_State *L, Reader *r, int nargs) {
  assert(!lua_gettop(L));
  lua_getglobal(L, "load");
  lua_pushcfunction(L, feed);
  if (nargs >= 2) lua_pushliteral(L, "@reader");
  if (nargs >= 3) lua_pushstring(L, r->kind == BAD_MODE ? "b" : "t");
  int rc = lua_pcall(L, nargs, 2, 0);
  r->fault.active = 0;
  assert(rc == LUA_OK && lua_gettop(L) == 2);
  if (r->at) {
    assert(observed_retry(&r->fault));
    assert(!r->parts[r->at - 1].released);
  }
  if (r->budget == 2) {
    assert(r->calls == r->at && lua_isnil(L, 1));
    assert(lua_type(L, 2) == LUA_TSTRING && !strcmp(lua_tostring(L, 2), "not enough memory"));
  } else if (r->kind == BAD_MODE) {
    assert(r->calls == 1 && lua_isnil(L, 1));
    assert(lua_type(L, 2) == LUA_TSTRING && strstr(lua_tostring(L, 2), "mode is 'b'"));
  } else {
    assert(r->calls == 3 && lua_isfunction(L, 1) && lua_isnil(L, 2));
    lua_pop(L, 1);
    assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
    assert(lua_tointeger(L, 1) == (r->kind == NUMBER ? 427153 : 42));
  }
  lua_settop(L, 0);
  assert(!lua_gc(L, LUA_GCISRUNNING));
  lua_gc(L, LUA_GCCOLLECT);
  for (int i = 0; i < 2; ++i) assert(r->parts[i].released == (r->parts[i].len != 0));
}

static void scenario(int gen, int nargs, Kind kind, int at, int budget) {
  Reader r = {.kind = kind, .at = at, .budget = budget};
  lua_State *L = lua_newstate(fault_alloc, &r, 147);
  assert(L);
  lua_pushcfunction(L, openlibs);
  assert(!lua_pcall(L, 0, 0, 0));
  lua_gc(L, LUA_GCSTOP);
  if (gen) assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  else lua_gc(L, LUA_GCCOLLECT);
  assert(lua_checkstack(L, 64));
  load(L, &r, nargs);
  r.at = r.budget = r.calls = 0;
  memset(r.parts, 0, sizeof r.parts);
  load(L, &r, nargs);  /* clean retry on the same state */
  lua_close(L);
  assert(!r.fault.ledger.live && !r.fault.ledger.bytes);
}

typedef struct {
  char bytes[4096], scratch[4096];
  size_t len, pos, width;
} Binary;

static int save_binary(lua_State *L, const void *p, size_t len, void *ud) {
  (void)L;
  Binary *b = ud;
  assert(len <= sizeof b->bytes - b->len);
  if (len) memcpy(b->bytes + b->len, p, len);
  b->len += len;
  return 0;
}

static const char *piece(lua_State *L, void *ud, size_t *len) {
  Binary *b = ud;
  if (b->pos >= b->len) luaL_error(L, "read past complete binary");
  *len = b->len - b->pos;
  if (*len > b->width) *len = b->width;
  memcpy(b->scratch, b->bytes + b->pos, *len);
  b->pos += *len;
  return b->scratch;
}

static void binary_reader(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  for (int strip = 0; strip <= 1; ++strip) {
    Binary b = {0};
    assert(luaL_loadstring(L, "local function f(x) return x+1 end; return f(41)") == LUA_OK);
    assert(lua_dump(L, save_binary, &b, strip) == 0);
    lua_pop(L, 1);
    for (b.width = 1; b.width <= sizeof b.bytes; b.width *= 2) {
      b.pos = 0;
      assert(lua_load(L, piece, &b, "=piece", "b") == LUA_OK);
      assert(b.pos == b.len);
      lua_call(L, 0, 1);
      assert(lua_tointeger(L, -1) == 42);
      lua_pop(L, 1);
    }
    assert(b.len + 4 <= sizeof b.bytes);
    memcpy(b.bytes + b.len, "tail", 4);
    b.len += 4;
    b.pos = 0;
    b.width = b.len;
    assert(lua_load(L, piece, &b, "=joined", "b") == LUA_OK);
    assert(b.pos == b.len);
    lua_call(L, 0, 1);
    assert(lua_tointeger(L, -1) == 42);
    lua_pop(L, 1);
    assert(luaL_loadbufferx(L, b.bytes, b.len, "=joined", "b") == LUA_OK);
    lua_call(L, 0, 1);
    assert(lua_tointeger(L, -1) == 42);
    lua_pop(L, 1);
  }
  lua_close(L);
}

int main(void) {
  binary_reader();
  for (int gen = 0; gen <= 1; ++gen)
    for (int budget = 1; budget <= 2; ++budget) {
      for (int nargs = 1; nargs <= 3; ++nargs)
        for (int at = 1; at <= 2; ++at)
          scenario(gen, nargs, TEXT, at, budget);
      scenario(gen, 3, BAD_MODE, 1, budget);
      scenario(gen, 3, NUMBER, 2, budget);
    }
  puts("reader retries, rooted results, call counts and cleanup OK");
}
