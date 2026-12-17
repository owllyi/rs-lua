/* Fixed binary chunks are immutable until every derived object is gone.
 * Generate only our own trusted input. No file or native module is loaded. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

#define NAME "@fixed-buffer-test-with-a-long-debug-source-name.lua"
#define SHORT "0123456789012345678901234567890123456789"
#define LONG "xy\0" "01234567890123456789012345678901234567"
#define LITERAL "'xy\\x00" "01234567890123456789012345678901234567'"
#define STEP "count=count+1\n"
#define TEN STEP STEP STEP STEP STEP STEP STEP STEP STEP STEP
static const char source[] =
  "local count=0\n" TEN TEN TEN TEN TEN TEN TEN TEN
  "return function(delta)\n"
  "  return count+delta, " LITERAL ", '" SHORT "', 1.125\n"
  "end, " LITERAL "\n";
_Static_assert(sizeof SHORT == 41 && sizeof LONG == 42, "short string boundary");

typedef struct {
  _Alignas(uint32_t) char bytes[4096];
  size_t n;
} Dump;

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  Dump *d = ud;
  assert(n <= sizeof d->bytes - d->n);
  if (n) memcpy(d->bytes + d->n, p, n);
  d->n += n;
  return 0;
}

static int inside(const Dump *d, const void *p) {
  return (uintptr_t)p - (uintptr_t)d->bytes < d->n;
}

static void run(lua_State *L, const Dump *d, int fixed, int stripped) {
  lua_Debug ar;
  assert(lua_gettop(L) == 2 && lua_isfunction(L, 2));
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushvalue(L, 2);
  assert(lua_getinfo(L, ">SL", &ar) && lua_istable(L, -1));
  if (!stripped) {
    assert(ar.srclen == sizeof NAME - 1 && !memcmp(ar.source, NAME, sizeof NAME));
    assert(inside(d, ar.source) == fixed);
    assert(lua_rawgeti(L, -1, 80) == LUA_TBOOLEAN);
    lua_pop(L, 1);
  }
  lua_pop(L, 1);
  assert(lua_pcall(L, 0, 2, 0) == LUA_OK);
  size_t n;
  const char *longstr = lua_tolstring(L, 3, &n);
  assert(n == sizeof LONG - 1 && !memcmp(longstr, LONG, sizeof LONG));
  assert(inside(d, longstr) == fixed);
  lua_insert(L, 2);  /* Retain the symbol, invoking the nested closure. */
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushinteger(L, 5);
  assert(lua_pcall(L, 1, 4, 0) == LUA_OK);
  assert(lua_tointeger(L, 3) == 85 && lua_tonumber(L, 6) == 1.125);
  assert(lua_tostring(L, 4) == longstr);
  assert(!strcmp(lua_tostring(L, 5), SHORT) && !inside(d, lua_tostring(L, 5)));
  lua_settop(L, 2);
  lua_gc(L, LUA_GCCOLLECT);  /* The string alone outlives both closures. */
  assert(lua_tostring(L, 2) == longstr && !memcmp(longstr, LONG, sizeof LONG));
  lua_pop(L, 1);
  assert(lua_tointeger(L, 1) == 71);
}

/* 'B' takes precedence over 'b'. PF_FIXED is dumped for each prototype
 * and is always cleared by a subsequent ordinary binary load. */
static void roundtrip(lua_State *L, const Dump *d) {
  Dump fixed = {0}, back = {0};
  assert(luaL_loadbufferx(L, d->bytes, d->n, "=round", "btB") == LUA_OK);
  assert(lua_dump(L, writer, &fixed, 0) == 0 && fixed.n == d->n);
  int changed = 0;
  for (size_t i = 0; i < d->n; ++i) {
    if (d->bytes[i] == fixed.bytes[i]) continue;
    assert((d->bytes[i] ^ fixed.bytes[i]) == 4 && (fixed.bytes[i] & 4));
    ++changed;
  }
  assert(changed == 2);
  run(L, d, 1, 0);
  assert(luaL_loadbufferx(L, fixed.bytes, fixed.n, "=back", "b") == LUA_OK);
  memset(fixed.bytes, 0, sizeof fixed.bytes);  /* Owned input is disposable. */
  assert(lua_dump(L, writer, &back, 0) == 0);
  assert(back.n == d->n && !memcmp(back.bytes, d->bytes, d->n));
  run(L, &fixed, 0, 0);
}

typedef struct {
  const Dump *first, *second;
  size_t cut;
  int calls, reenter;
} Reader;

static const char *reader(lua_State *L, void *ud, size_t *len) {
  Reader *r = ud;
  ++r->calls;
  if (r->reenter) {
    assert(lua_checkstack(L, 1024 * r->calls));
    lua_pushinteger(L, 900 + r->calls);
    lua_gc(L, LUA_GCCOLLECT);
  }
  if (r->calls == 1) {
    *len = r->cut;
    return r->first->bytes;
  }
  if (r->calls == 2 && r->second) {
    *len = r->second->n - r->cut;
    return r->second->bytes + r->cut;
  }
  lua_pushinteger(L, 811);
  lua_error(L); /* no read past the end of a complete binary */
  abort();
}

/* Unlike fixed chunks a normal reader may overwrite the same short block
 * on every call, even in the middle of a long string or an instruction. */
typedef struct { const Dump *src; Dump scratch; size_t pos; } Reusable;
static const char *recycle(lua_State *L, void *ud, size_t *len) {
  Reusable *r = ud;
  (void)L;
  *len = r->src->n - r->pos;
  if (*len > 7) *len = 7;
  if (!*len) return NULL;
  memcpy(r->scratch.bytes, r->src->bytes + r->pos, *len);
  r->pos += *len;
  return r->scratch.bytes;
}

static void readers(lua_State *L, const Dump *full, const Dump *other) {
  Dump text = {.bytes = "return 42", .n = 9};
  Reader mismatch = {&text, NULL, 1, 0, 1};
  assert(lua_load(L, reader, &mismatch, "=mode", "B") == LUA_ERRSYNTAX);
  assert(mismatch.calls == 1 && lua_gettop(L) == 2);
  assert(!strcmp(lua_tostring(L, 2), "attempt to load a text chunk (mode is 'B')"));
  lua_pop(L, 1);
  Reusable t = {.src = &text};
  assert(lua_load(L, recycle, &t, "=text", "tB") == LUA_OK);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_tointeger(L, 2) == 42);
  lua_pop(L, 1);
  Reader one = {full, NULL, full->n, 0, 1};
  assert(lua_load(L, reader, &one, "=one", "B") == LUA_OK && one.calls == 1);
  run(L, full, 1, 0);
  Reader two = {full, other, 3, 0, 1};
  assert(lua_load(L, reader, &two, "=two", "B") == LUA_OK && two.calls == 2);
  run(L, other, 1, 0);
  size_t cut = 0;
  while (cut + sizeof LONG <= full->n && memcmp(full->bytes + cut, LONG, sizeof LONG)) ++cut;
  assert(cut + sizeof LONG <= full->n);
  Reader late = {full, other, cut, 0, 1};  /* Parent code in a different piece. */
  assert(lua_load(L, reader, &late, "=late", "bB") == LUA_OK && late.calls == 2);
  run(L, other, 1, 0);
  Reader error = {full, NULL, cut, 0, 1};
  assert(lua_load(L, reader, &error, "=error", "B") == LUA_ERRRUN);
  assert(lua_gettop(L) == 2 && lua_tointeger(L, 2) == 811 && error.calls == 2);
  lua_pop(L, 1);
  Reusable r = {.src = full};
  assert(lua_load(L, recycle, &r, "=owned", "b") == LUA_OK && r.pos == full->n);
  memset(r.scratch.bytes, 0, sizeof r.scratch.bytes);
  r.scratch.n = sizeof r.scratch.bytes;
  run(L, &r.scratch, 0, 0);
}

#define TRUNCATED "split: bad binary format (truncated chunk)"
#define FIXED "split: bad binary format (truncated fixed buffer)"
/* Lua recommends one read. Its ZIO can stitch scalar fields, but cannot
 * stitch code, line arrays or long strings, even across adjacent pieces. */
static void splits(lua_State *L, const Dump *d, int dump) {
  size_t ok = 0, fixed = 0, truncated = 0;
  for (size_t cut = 1; cut < d->n; ++cut) {
    Reader r = {d, d, cut, 0, 0};
    int rc = lua_load(L, reader, &r, "@split", "B");
    assert(lua_gettop(L) == 2);
    if (rc == LUA_OK) {
      assert(r.calls == 2 && lua_isfunction(L, -1));
      ++ok;
    } else {
      assert(r.calls == 1 && rc == LUA_ERRSYNTAX && !strcmp(lua_tostring(L, -1), FIXED));
      ++fixed;
    }
    lua_pop(L, 1);
    assert(luaL_loadbufferx(L, d->bytes, cut, "@split", "B") == LUA_ERRSYNTAX);
    const char *msg = lua_tostring(L, -1);
    int scalar = !strcmp(msg, TRUNCATED);
    assert(scalar || !strcmp(msg, FIXED));
    truncated += scalar;
    if (dump) printf("%zu %d %d %d\n", cut, rc, r.calls, scalar);
    lua_pop(L, 1);
    if (!(cut % 40)) lua_gc(L, LUA_GCCOLLECT);
  }
  assert(ok > 40 && fixed > 600 && truncated > 40 && lua_gettop(L) == 1);
}

/* Check actual host storage saved, as well as allocations and failures
 * after borrowed pointers have already been attached to prototypes. */
static size_t trial(const Dump *d, const char *mode, size_t fail, size_t *bytes) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 12);
  assert(L);
  size_t start = ledger.allocations;
  if (fail) ledger.fail_at = start + fail;
  int rc = luaL_loadbufferx(L, d->bytes, d->n, "=trial", mode);
  size_t n = ledger.allocations - start;
  ledger.fail_at = 0;
  if (rc != LUA_OK) {
    assert(fail && rc == LUA_ERRMEM && lua_gettop(L) == 1);
    lua_pop(L, 1);
    assert(luaL_loadbufferx(L, d->bytes, d->n, "=trial", mode) == LUA_OK);
  }
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  lua_gc(L, LUA_GCCOLLECT);
  if (bytes) *bytes = ledger.bytes;
  lua_close(L);
  assert(!ledger.bytes && !ledger.live);
  return n;
}

int main(int argc, char **argv) {
  lua_State *L = luaL_newstate();
  assert(L);
  lua_pushinteger(L, 71);
  Dump full = {0}, stripped = {0};
  assert(luaL_loadbufferx(L, source, sizeof source - 1, NAME, "B") == LUA_ERRSYNTAX);
  assert(!strcmp(lua_tostring(L, -1), "attempt to load a text chunk (mode is 'B')"));
  lua_pop(L, 1);
  assert(luaL_loadbufferx(L, source, sizeof source - 1, NAME, "tB") == LUA_OK);
  assert(!lua_dump(L, writer, &full, 0) && !lua_dump(L, writer, &stripped, 1));
  lua_pop(L, 1);
  roundtrip(L, &full);
  assert(luaL_loadbufferx(L, stripped.bytes, stripped.n, NAME, "B") == LUA_OK);
  run(L, &stripped, 1, 1);
  Dump other = full, padded = full;
  assert(padded.n < sizeof padded.bytes);
  padded.bytes[padded.n++] = '!';
  assert(luaL_loadbufferx(L, padded.bytes, padded.n, NAME, "B") == LUA_OK);
  run(L, &padded, 1, 0);
  readers(L, &full, &other);
  int dump = argc > 1 && !strcmp(argv[1], "--dump");
  splits(L, &full, dump);
  splits(L, &stripped, dump);  /* Empty line tables still require a piece. */
  assert(!memcmp(full.bytes, other.bytes, full.n));
  lua_close(L);
  size_t owned, borrowed;
  trial(&full, "b", 0, &owned);
  size_t n = trial(&full, "B", 0, &borrowed);
  assert(owned > borrowed + 800);
  for (size_t i = 1; i <= n; ++i) trial(&full, "B", i, NULL);
  puts("fixed binary: borrowed data, debug, reader splits, flags, GC and OOM OK");
}
