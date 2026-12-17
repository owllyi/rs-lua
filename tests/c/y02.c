#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

/* Each pair is the guard number and the actual second argument.
   '-' means one argument, 'n' the replacement for a nil error, 's' any other string.
   The error tables x, y and z must compare equal by identity. */
static char events[80];
static size_t used;

static char error_id(lua_State *L, int idx) {
  if (lua_type(L, idx) == LUA_TSTRING)
    return !strcmp(lua_tostring(L, idx), "<no error object>") ? 'n' : 's';
  assert(lua_istable(L, idx));
  for (char id = 'x'; id <= 'z'; ++id) {
    char name[] = {id, 0};
    lua_getglobal(L, name);
    int same = lua_rawequal(L, idx, -1);
    lua_pop(L, 1);
    if (same) return id;
  }
  assert(0 && "unexpected error object");
  return '?';
}

static void expect(const char *expected) {
  if (strcmp(events, expected))
    fprintf(stderr, "expected [%s], saw [%s]\n", expected, events);
  assert(!strcmp(events, expected));
}

static int note(lua_State *L) {
  int argc = lua_gettop(L);
  assert((argc == 1 || argc == 2) && lua_istable(L, 1));
  assert(lua_checkstack(L, 4096));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_rawgeti(L, 1, 1) == LUA_TNUMBER);
  lua_Integer id = lua_tointeger(L, -1);
  assert(id > 0 && id < 10 && used + 2 < sizeof events);
  events[used++] = (char)('0' + id);
  events[used++] = argc == 1 ? '-' : error_id(L, 2);
  events[used] = 0;
  if (lua_rawgeti(L, 1, 2) != LUA_TNIL) return lua_error(L);
  return 2;  /* both result slots must be ignored by __close */
}

/* guard(number [, replacement_error [, close_method]]) */
static int guard(lua_State *L) {
  assert(lua_isinteger(L, 1));
  lua_settop(L, 3);
  lua_newtable(L);
  lua_pushvalue(L, 1); lua_rawseti(L, 4, 1);
  lua_pushvalue(L, 2); lua_rawseti(L, 4, 2);
  lua_newtable(L);
  if (lua_isnil(L, 3)) lua_pushcfunction(L, note);
  else lua_pushvalue(L, 3);
  lua_setfield(L, 5, "__close");
  lua_setmetatable(L, 4);
  return 1;
}

static int raise_error(lua_State *L) {
  assert(lua_gettop(L) == 1);
  return lua_error(L);
}

static void mark(lua_State *L, int id, const char *err) {
  lua_pushcfunction(L, guard);
  lua_pushinteger(L, id);
  if (err) lua_getglobal(L, err);
  lua_call(L, err ? 2 : 1, 1);
  lua_toclose(L, -1);
}

static int slots(lua_State *L) {
  lua_pushinteger(L, 101);
  mark(L, 1, NULL);
  lua_pushnil(L); lua_toclose(L, 3);
  lua_pushboolean(L, 0); lua_toclose(L, -1);
  mark(L, 2, NULL);
  lua_pushinteger(L, 202);
  lua_closeslot(L, -2);
  assert(lua_gettop(L) == 6 && lua_isnil(L, 5) && lua_tointeger(L, 6) == 202);
  expect("2-");
  mark(L, 3, NULL);
  mark(L, 4, NULL);
  lua_settop(L, 6);
  expect("2-4-3-");
  lua_settop(L, -6);
  assert(lua_gettop(L) == 1 && lua_tointeger(L, 1) == 101);
  expect("2-4-3-1-");
  mark(L, 5, NULL);  /* reuse the slot, leave it live through C return */
  lua_getglobal(L, "x");
  lua_pushnil(L);
  lua_pushinteger(L, 42);
  return 3;
}

static int slot_error(lua_State *L) {
  int mode = (int)lua_tointeger(L, 1);
  mark(L, 7, "y");
  mark(L, 8, "x");
  switch (mode) {
    case 0: lua_closeslot(L, 3); break;
    case 1: lua_settop(L, 1); break;
    case 2: lua_pushinteger(L, 123); return 1;
    case 3: lua_getglobal(L, "z"); return lua_error(L);
    case 4: lua_newtable(L); lua_toclose(L, -1); break;
  }
  assert(0 && "expected an error");
  return 0;
}

static void start(lua_State *L) {
  lua_settop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  used = 0;
  events[0] = 0;
}

static int bad_slot(lua_State *L) {
  lua_pushinteger(L, 32);
  lua_toclose(L, -1);
  return 0;
}

typedef struct { char bytes[512]; size_t n; } SmallChunk;

static int save(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  SmallChunk *chunk = ud;
  if (n > sizeof chunk->bytes - chunk->n) return 1;
  if (n) memcpy(chunk->bytes + chunk->n, p, n);
  chunk->n += n;
  return 0;
}

static void names(lua_State *L) {
  start(L);
  lua_pushcfunction(L, bad_slot);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(!strcmp(lua_tostring(L, -1), "variable '(C temporary)' got a non-closable value"));

  SmallChunk chunk = {0};
  start(L);
  assert(luaL_loadstring(L, "local resource <close> = 32") == LUA_OK);
  assert(lua_dump(L, save, &chunk, 1) == 0);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(strstr(lua_tostring(L, -1), "variable 'resource' got a non-closable value"));
  start(L);
  assert(luaL_loadbufferx(L, chunk.bytes, chunk.n, "=stripped", "b") == LUA_OK);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(strstr(lua_tostring(L, -1), "variable '(temporary)' got a non-closable value"));
}

static void run(lua_State *L, const char *src, int count, char err,
                const char *expected) {
  start(L);
  int status = luaL_loadstring(L, src);
  if (status != LUA_OK) fprintf(stderr, "load failed: %s\n", src);
  assert(status == LUA_OK);
  status = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (status != (err ? LUA_ERRRUN : LUA_OK) || strcmp(events, expected))
    fprintf(stderr, "status %d for %s\n", status, src);
  assert(status == (err ? LUA_ERRRUN : LUA_OK));
  assert(lua_gettop(L) == 1 + count && lua_tointeger(L, 1) == 1234);
  if (err) assert(count == 1 && error_id(L, 2) == err);
  expect(expected);
}

static void api(lua_State *L) {
  const int wanted[] = {LUA_MULTRET, 0, 1, 5};
  for (size_t i = 0; i < sizeof wanted / sizeof *wanted; ++i) {
    start(L);
    lua_pushcfunction(L, slots);
    assert(lua_pcall(L, 0, wanted[i], 0) == LUA_OK);
    int n = wanted[i] == LUA_MULTRET ? 3 : wanted[i];
    assert(lua_gettop(L) == 1 + n && lua_tointeger(L, 1) == 1234);
    if (n) assert(error_id(L, 2) == 'x');
    if (n >= 3) assert(lua_isnil(L, 3) && lua_tointeger(L, 4) == 42);
    if (n > 3) assert(lua_isnil(L, 5) && lua_isnil(L, 6));
    expect("2-4-3-1-5-");
  }
  const char *order[] = {"8-7x6y", "8-7x6y", "8-7x6y", "8z7x6y", "8s7x6y"};
  for (int i = 0; i < 5; ++i) {
    char src[100];
    snprintf(src, sizeof src, "local g <close> = guard(6); slot_error(%d)", i);
    run(L, src, 1, 'y', order[i]);
  }
}

static void scopes(lua_State *L) {
  run(L, "local a <close> = guard(1); local b <close> = false;"
         "do local c <close> = guard(2); local d <close> = nil end;"
         "local e <close> = guard(3); return 21, nil, x, 42",
      4, 0, "2-3-1-");
  assert(lua_tointeger(L, 2) == 21 && lua_isnil(L, 3));
  assert(error_id(L, 4) == 'x' && lua_tointeger(L, 5) == 42);

  /* The captured cell is closed before the callback mutates it. */
  run(L, "local n = 7; local a <close> = guard(1, nil, function(...)"
         " note(...); n = 99 end); return n, function() return n end",
      2, 0, "1-");
  assert(lua_tointeger(L, 2) == 7);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_tointeger(L, 3) == 99);

  run(L, "local a <close> = guard(1); do local b <close> = guard(2);"
         "goto out end; ::out:: local c <close> = guard(3)", 0, 0, "2-3-1-");
  run(L, "local a <close> = guard(1); local b <close> = {}", 1, 's', "1s");
  run(L, "local a <close> = guard(1); raise(nil)", 1, 'n', "1n");
  run(L, "local a <close> = guard(1); local b <close> = guard(2, y);"
         "local c <close> = guard(3, z); raise(x)", 1, 'y', "3x2z1y");
  run(L, "local a <close> = guard(1); local b <close> = guard(2, y);"
         "local c <close> = guard(3, z); return x", 1, 'y', "3-2z1y");
}

static void loops(lua_State *L) {
#define LOOP "local function iter(n, i) if i < n then return i + 1 end end;" \
             "for i in iter, 3, 0, guard(9) do local g <close> = guard(i); "
  run(L, LOOP "end", 0, 0, "1-2-3-9-");
  run(L, LOOP "if i == 2 then break end end", 0, 0, "1-2-9-");
  run(L, LOOP "return i, x end", 2, 0, "1-9-");
  assert(lua_tointeger(L, 2) == 1 && error_id(L, 3) == 'x');
  run(L, LOOP "if i == 2 then raise(z) end end", 1, 'z', "1-2z9z");
#undef LOOP
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 82);
  assert(L);
  lua_register(L, "guard", guard);
  lua_register(L, "note", note);
  lua_register(L, "raise", raise_error);
  lua_register(L, "slot_error", slot_error);
  lua_newtable(L); lua_setglobal(L, "x");
  lua_newtable(L); lua_setglobal(L, "y");
  lua_newtable(L); lua_setglobal(L, "z");
  lua_pushinteger(L, 1234);
  names(L);
  api(L);
  scopes(L);
  loops(L);
  /* Two dummy links are required for this gap, even after relocation. */
  start(L);
  mark(L, 1, NULL);
  assert(lua_checkstack(L, 140050));
  lua_settop(L, 140000);
  mark(L, 2, NULL);
  assert(lua_checkstack(L, 180000));
  lua_settop(L, 1);
  expect("2-1-");
  start(L);
  mark(L, 1, NULL);
  mark(L, 2, "x");
  lua_close(L);
  expect("2-1x");
  assert(!mem.live && !mem.bytes);
  puts("Y02 close slots, scope and loop exits, arity, errors, results and relocation OK");
}
