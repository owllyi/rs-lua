/* A short external string is interned only for a new raw table key.
 * Its old owner can then be released without invalidating that entry. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

enum { SHORT_LIMIT = 40, LONGEST = 81 };
typedef enum { RAW, SET, CALLBACK, CHAIN, REPLACE, REMOVE, ALIAS } Op;
typedef struct {
  Op op;
  int length, managed;
} Case;
typedef struct {
  char data[LONGEST + 1];
  size_t len;
  int released;
} External;
typedef struct {
  Fault fault;
  Case test;
  size_t at;
  int budget, attempt, callbacks;
  External keys[2];
  const char *original;
} State;

static State *state(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  return ud;
}

static void *release_key(void *ud, void *p, size_t old, size_t n) {
  External *key = ud;
  assert(p == key->data && !n && old == key->len + 1 && !key->released);
  ++key->released;
  return NULL;
}

static int callback(lua_State *L) {
  State *s = state(L);
  External *key = &s->keys[s->attempt];
  ++s->callbacks;
  assert(!s->fault.active && lua_gettop(L) == 3);
  /* The Lua-facing operation sees the exact original, even for short keys. */
  assert(lua_tostring(L, 2) == key->data && lua_rawlen(L, 2) == key->len);
  lua_pushvalue(L, 2);
  lua_pushvalue(L, 3);
  arm(L, &s->fault, s->at, s->budget);
  lua_rawset(L, 1);
  s->fault.active = 0;
  return 0;
}

static void setup(lua_State *L, State *s, int gen) {
  assert(!lua_gc(L, LUA_GCSTOP));
  lua_newtable(L);
  if (s->test.op == CHAIN || s->test.op == CALLBACK) {
    lua_newtable(L);
    if (s->test.op == CHAIN) {
      lua_newtable(L);
      lua_pushliteral(L, "v");
      lua_setfield(L, -2, "__mode");
      lua_setmetatable(L, -2);
    } else {
      lua_pushcfunction(L, callback);
      lua_setfield(L, -2, "__newindex");
    }
    lua_setmetatable(L, 1);
  }
  if (gen) {
    lua_gc(L, LUA_GCPARAM, LUA_GCPMINORMAJOR, 0);
    assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  } else assert(!lua_gc(L, LUA_GCCOLLECT));
  if (s->test.op == CHAIN) {
    assert(lua_getmetatable(L, 1));
    lua_newtable(L);
    lua_setfield(L, -2, "__newindex");
    lua_pop(L, 1);
  }
  if (s->test.op == REPLACE) {
    s->original = lua_pushlstring(L, s->keys[0].data, s->keys[0].len);
    lua_pushinteger(L, 115);
    lua_rawset(L, 1);
  }
}

static int write_key(lua_State *L) {
  State *s = state(L);
  Op op = s->test.op;
  External *key = &s->keys[s->attempt];
  const char *p = lua_pushexternalstring(L, key->data, key->len,
                                         s->test.managed ? release_key : NULL, key);
  assert(p == key->data);
  if (op == ALIAS) lua_pushvalue(L, -1);
  else if (op == REMOVE) lua_pushnil(L);
  else lua_pushinteger(L, 227);
  if (op != CALLBACK) arm(L, &s->fault, s->at, s->budget);
  if (op == SET || op == CHAIN || op == CALLBACK) lua_settable(L, 1);
  else lua_rawset(L, 1);
  s->fault.active = 0;
  assert(lua_gettop(L) == 1);
  return 0;
}

static void check(lua_State *L, State *s, int failed, int collected) {
  Op op = s->test.op;
  External *key = &s->keys[s->attempt];
  int table = 1;
  assert(lua_gettop(L) == 1 && !lua_gc(L, LUA_GCISRUNNING));
  if (op == CHAIN) {
    lua_pushnil(L); assert(!lua_next(L, 1));
    assert(lua_getmetatable(L, 1));
    int type = lua_getfield(L, 2, "__newindex");
    if (collected) {
      assert(type == LUA_TNIL);
      lua_settop(L, 1);
      return;
    }
    assert(type == LUA_TTABLE);
    table = 3;
  }
  lua_pushnil(L);
  if (failed || op == REMOVE) {
    assert(!lua_next(L, table));
  } else {
    assert(lua_next(L, table) && lua_type(L, -2) == LUA_TSTRING);
    size_t len;
    const char *p = lua_tolstring(L, -2, &len);
    assert(len == key->len && !memcmp(p, key->data, len));
    if (op == REPLACE) assert(p == s->original);
    else if (len <= SHORT_LIMIT) assert(p != key->data);
    else assert(p == key->data);
    if (op == ALIAS) assert(lua_tostring(L, -1) == key->data);
    else assert(lua_tointeger(L, -1) == 227);
    if (len <= SHORT_LIMIT) {
      assert(lua_pushlstring(L, key->data, len) == p);
      lua_pop(L, 1);
    }
    lua_pop(L, 1);
    assert(!lua_next(L, table));
    lua_pushlstring(L, key->data, key->len);
    lua_rawget(L, table);
    if (op == ALIAS) assert(lua_tostring(L, -1) == key->data);
    else assert(lua_tointeger(L, -1) == 227);
  }
  lua_settop(L, 1);
}

static void invoke(lua_State *L, State *s) {
  lua_pushcfunction(L, write_key);
  lua_pushvalue(L, 1);
  int rc = lua_pcall(L, 1, 0, 0);
  s->fault.active = 0;
  if (s->budget) assert(observed_retry(&s->fault));
  assert(s->callbacks == (s->test.op == CALLBACK ? s->attempt + 1 : 0));
  assert(!s->keys[s->attempt].released);
  if (s->budget == 2) {
    assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, -1), "not enough memory"));
    lua_pop(L, 1);
  } else assert(rc == LUA_OK);
  check(L, s, s->budget == 2, 0);
}

static size_t trial(Case test, int gen, size_t at, int budget) {
  State s = {.test = test, .at = at, .budget = budget};
  for (int i = 0; i < 2; ++i) {
    External *key = &s.keys[i];
    key->len = test.length;
    memset(key->data, 0xbe, key->len);
    if (key->len > 3) key->data[2] = 0;  /* embedded NUL */
  }
  lua_State *L = lua_newstate(fault_alloc, &s.fault, 91);
  assert(L);
  setup(L, &s, gen);
  invoke(L, &s);
  size_t count = s.fault.req.requests;
  if (budget == 2) {
    s.attempt = 1;
    s.at = s.budget = 0;
    invoke(L, &s);
  }
  assert(!lua_gc(L, LUA_GCCOLLECT));
  if (s.attempt) assert(s.keys[0].released == test.managed);
  int kept = test.op == ALIAS || (test.length > SHORT_LIMIT && test.op != REMOVE &&
             test.op != CHAIN && test.op != REPLACE);
  assert(s.keys[s.attempt].released == (test.managed && !kept));
  check(L, &s, 0, 1);
  if (test.op != CHAIN) {
    lua_pushlstring(L, s.keys[0].data, s.keys[0].len);
    lua_pushnil(L);
    lua_rawset(L, 1);
    lua_pushnil(L); assert(!lua_next(L, 1));
    assert(!lua_gc(L, LUA_GCCOLLECT));
    assert(s.keys[s.attempt].released == test.managed);
  }
  lua_close(L);
  assert(s.fault.discarded == s.attempt + 1);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
  for (int i = 0; i <= s.attempt; ++i) assert(s.keys[i].released == test.managed);
  return count;
}

int main(int argc, char **argv) {
  static const Case cases[] = {
    {RAW, 0, 1}, {RAW, 1, 1}, {RAW, 4, 1}, {RAW, 40, 0}, {RAW, 40, 1},
    {RAW, 41, 1}, {SET, 40, 1}, {SET, 41, 0}, {SET, 81, 1},
    {CALLBACK, 40, 1}, {CHAIN, 40, 1}, {CHAIN, 41, 1}, {ALIAS, 40, 1},
    {REPLACE, 40, 1}, {REPLACE, 41, 1}, {REMOVE, 40, 1}, {REMOVE, 41, 1}
  };
  static const char *const ops[] = {"raw", "set", "callback", "chain", "replace", "remove", "alias"};
  int total = 0;
  int dump = argc > 1 && !strcmp(argv[1], "--dump");
  if (dump) setvbuf(stdout, NULL, _IONBF, 0);
  for (int gen = 0; gen <= 1; ++gen) {
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
      Case c = cases[i];
      if (dump) printf("%s %s len=%d owner=%d", gen ? "gen" : "inc",
                       ops[c.op], c.length, c.managed);
      size_t count = trial(c, gen, 0, 0);
      assert(count < 8);
      if (c.op == REPLACE || (c.op == REMOVE && c.length > SHORT_LIMIT)) assert(!count);
      else if (c.length == SHORT_LIMIT && c.op != REMOVE) assert(count >= 2);
      else assert(count);
      ++total;
      for (size_t at = 1; at <= count; ++at)
        for (int budget = 1; budget <= 2; ++budget) {
          if (dump) printf(" #%zu/%d", at, budget);
          trial(c, gen, at, budget);
          ++total;
        }
      if (dump) puts(" ok");
    }
  }
  printf("external table keys: %d trials passed\n", total);
}
