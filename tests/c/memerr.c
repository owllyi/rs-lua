/* Public-API equivalents of the bounded fault tests in Lua 5.5.1 memerr.lua.
 * tools/memerr.py supplies original Lua callback bodies from reviewed input.
 * No private headers, testC emulation, file handles or external Lua modules. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

#define LENGTH(a) (sizeof(a)/sizeof((a)[0]))
#define MEMERR "not enough memory"
#define LIVE_LIMIT (8u << 20)
#define MAX_POINTS 256

typedef enum {
  BASEOPEN, PKGOPEN, PKGEXPAND,
  COOPEN, STROPEN, TABOPEN, UTFOPEN, DBOPEN, MATHOPEN,
  OSDATE, OSLONG, OSINLINE, OSBOX, OSGROW, OSBADFMT,
  OSTABLE, OSTIME, OSNUM, OSBAD, AUXBAD, DBLOCAL, DBUP, DBTEMP,
  DBCHILD, NAMEDBAD, PKGNUM, IODEFAULT, OSOPEN, IOOPEN,
  PATHLONG, IOLONG, PATHMISS, PATHHIT, PREMISS, PREHIT,
  REQINLINE, REQPREFIX, REQBOX, REQGROW, REQMISS, IOBYTES, IOLINE, IOALL, HOOKSET, HOOKCALL,
  DBINFO, DBLINES, DBFULL, DBMASK, DBTEXT, IOTEXT, MATHINT, MATHFLOAT, FILEERR,
  CALL, COSTATE, FMTMT, PAIRSMT, PAIRSCUSTOM, STRMT, STRPLAIN, PROTECTED,
  STRNIL, STRFALSE, STRBOOL, TYPEBOOL, TYPETAB, STRNUM, STRFLOAT,
  EMPTY, CONCAT, THREAD, VARARG, OPT, TBC, LOAD, GSUB, DUMP, MIXED,
  CTOR, CLOSURE, WRAP, BUFFER, STACK,
  STATE, WORKER, PACK, REP, REPEDGE, REPBOX, REPSEP, REVERSE, LOWER, UPPER, RUNTIME, CLOSE, REPLACE, PARSE, READER, REHASH,
  CAPTURE, WEAKKEY, SUSPENDED, UNPACKED
} Test;
typedef struct { Test id; const char *name, *source; } Case;
#include "memerr.inc"

typedef enum { NORMAL, ONCE, COUNT, BYTES, RECLAIM } Mode;
static const char *const modes[] = {"normal", "once", "count", "bytes", "reclaim"};
typedef struct {
  Ledger ledger;
  Mode mode;
  size_t limit, start, calls, rejected, old, size;
  int active, finalized, swept, closed, closing_error, replace, handled;
} Budget;

/* Like ltests.c:211-259, count only changed nonzero sizes. The byte limit
 * applies only to growth. The unarmed host still has a hard ledger cap. */
static void *allocate(void *ud, void *p, size_t old, size_t size) {
  Budget *b = ud;
  size_t before = p ? old : 0;
  assert(before <= b->ledger.bytes && size <= LIVE_LIMIT);
  size_t used = b->ledger.bytes - before + size;
  if (b->active && size && before != size) {
    ++b->calls;
    int fail = b->mode == ONCE ? b->calls == b->limit
             : b->mode == COUNT ? b->calls > b->limit
             : b->mode == BYTES || b->mode == RECLAIM
             ? size > before && used > b->start + b->limit : 0;
    if (fail) {
      if (!b->rejected++) { b->old = old; b->size = size; }
      return NULL;
    }
  }
  assert(used <= LIVE_LIMIT);
  return tracked_alloc(&b->ledger, p, old, size);
}

static Budget *budget(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == allocate);
  return ud;
}

static const char marker[] = "unreachable external string to distinguish emergency GC from cleanup";
static void *release(void *ud, void *p, size_t old, size_t n) {
  Budget *b = ud;
  assert(p == marker && old == sizeof marker && !n);
  ++b->swept;
  return NULL;
}

static int finalize(lua_State *L) {
  ++budget(L)->finalized;
  return 0;
}

static int handler(lua_State *L) {
  ++budget(L)->handled;
  assert(lua_gettop(L) == 1);
  return 1;
}

static int same(lua_State *L, int i, const char *expected) {
  size_t n;
  return lua_type(L, i) == LUA_TSTRING
      && !strcmp(lua_tolstring(L, i, &n), expected) && n == strlen(expected);
}

static int on_close(lua_State *L) {
  Budget *b = budget(L);
  ++b->closed;
  assert((lua_gettop(L) == 1 || lua_gettop(L) == 2) && lua_isuserdata(L, 1));
  b->closing_error = lua_gettop(L) == 2;
  if (b->closing_error) {
    assert(same(L, 2, MEMERR));
    if (b->replace) {
      lua_pushvalue(L, 1); /* distinct, already-rooted replacement object */
      return lua_error(L);
    }
  }
  return 0;
}

static void object(lua_State *L, const char *method, lua_CFunction f) {
  lua_newuserdatauv(L, 1, 0);
  lua_createtable(L, 0, 1);
  lua_pushcfunction(L, f);
  lua_setfield(L, -2, method);
  lua_setmetatable(L, -2);
}

static int openlibs(lua_State *L) {
  Test id = (Test)lua_tointeger(L, 1);
  if (id == BASEOPEN || id == PKGOPEN || id == PKGEXPAND) return 0;
  if (id >= COOPEN && id <= MATHOPEN) {
    luaL_openselectedlibs(L, LUA_GLIBK, 0);
    return 0;
  }
  int extra = 0;
  if (id >= OSDATE && id <= OSBAD) extra = LUA_OSLIBK;
  if (id == DBCHILD || id == DBLOCAL || id == DBUP || id == DBTEMP) extra = LUA_DBLIBK;
  if (id == PKGNUM) extra = LUA_LOADLIBK;
  if (id == IODEFAULT) extra = LUA_IOLIBK;
  if (id == DBINFO || id == DBLINES || id == DBFULL || id == DBMASK || id == DBTEXT) extra = LUA_DBLIBK;
  if (id == HOOKSET || id == HOOKCALL) extra = LUA_DBLIBK;
  if (id == PATHLONG || id == PATHMISS || id == PATHHIT || id == PREMISS || id == PREHIT) extra = LUA_LOADLIBK;
  if (id >= REQINLINE && id <= REQMISS) extra = LUA_LOADLIBK;
  if (id == IOLONG || id == IOTEXT || id == IOBYTES || id == IOLINE || id == IOALL) extra = LUA_IOLIBK;
  if (id == MATHINT || id == MATHFLOAT) extra = LUA_MATHLIBK;
  luaL_openselectedlibs(L, extra | LUA_GLIBK | LUA_STRLIBK | LUA_TABLIBK | LUA_COLIBK, 0);
  return 0;
}

/* Equivalents of memerr.lua:110-114 and :174-176. A failed child reports
 * false instead of propagating an error through the parent state. */
static int child_state(lua_State *L) {
  lua_State *child = lua_newstate(allocate, budget(L), 0);
  int ok = child != NULL;
  if (child) lua_close(child);
  lua_pushboolean(L, ok);
  return 1;
}

static int worker(lua_State *L) {
  lua_State *co = lua_newthread(L);
  int rc = luaL_loadbufferx(co, "local x=1", 9, "local x=1", "t");
  if (!rc) rc = lua_pcall(co, 0, 0, 0);
  if (rc) assert(rc == LUA_ERRMEM && same(co, -1, MEMERR));
  lua_pushboolean(L, rc == LUA_OK);
  return 1;
}

static void prepare(lua_State *L, const Case *c) {
  lua_pushcfunction(L, openlibs);
  lua_pushinteger(L, c->id);
  assert(!lua_pcall(L, 1, 0, 0));
  if (c->id == STATE || c->id == WORKER)
    lua_pushcfunction(L, c->id == STATE ? child_state : worker);
  else if (c->id == BASEOPEN) lua_pushcfunction(L, luaopen_base);
  else if (c->id == PKGOPEN || c->id == PKGEXPAND) lua_pushcfunction(L, luaopen_package);
  else if (c->id == COOPEN) lua_pushcfunction(L, luaopen_coroutine);
  else if (c->id == STROPEN) lua_pushcfunction(L, luaopen_string);
  else if (c->id == TABOPEN) lua_pushcfunction(L, luaopen_table);
  else if (c->id == UTFOPEN) lua_pushcfunction(L, luaopen_utf8);
  else if (c->id == DBOPEN) lua_pushcfunction(L, luaopen_debug);
  else if (c->id == MATHOPEN) lua_pushcfunction(L, luaopen_math);
  else if (c->id == IOOPEN) lua_pushcfunction(L, luaopen_io);
  else if (c->id == OSOPEN) lua_pushcfunction(L, luaopen_os);
  else if (c->id == PARSE) lua_pushnil(L);
  else {
    assert(!luaL_loadbufferx(L, c->source, strlen(c->source), "@memerr.lua", "t"));
    assert(!lua_pcall(L, 0, 1, 0) && lua_isfunction(L, 1));
  }
  if (c->id == RUNTIME) lua_pushcfunction(L, handler);
  else object(L, "__close", on_close);     /* argument and error-identity anchor */
  lua_pushinteger(L, 31679);              /* stack sentinel */
  assert(!luaL_loadstring(L, "local function deep(n) if n>0 then deep(n-1) end end deep(4)"));
  lua_gc(L, LUA_GCSTOP);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_checkstack(L, 64));
  assert(!lua_pcall(L, 0, 0, 0));           /* memerr.lua:45, pre-warm CallInfos */
  object(L, "__gc", finalize);
  lua_pop(L, 1);
  lua_pushexternalstring(L, marker, sizeof marker - 1, release, budget(L));
  lua_pop(L, 1);
  if (budget(L)->mode == RECLAIM) {
    lua_newuserdatauv(L, 64 << 10, 0);
    lua_pop(L, 1); /* recoverable space, counted in the live-byte limit */
  }
}

static int result(lua_State *L, Test id) {
  switch (id) {
    case BASEOPEN:
      return lua_istable(L, 4) && lua_getfield(L, 4, "_G") == LUA_TTABLE &&
             lua_rawequal(L, 4, -1) && lua_getfield(L, 4, "_VERSION") == LUA_TSTRING &&
             same(L, -1, LUA_VERSION) && lua_getfield(L, 4, "pcall") == LUA_TFUNCTION;
    case PKGOPEN: case PKGEXPAND: {
      if (!lua_istable(L, 4) || lua_getfield(L, 4, "path") != LUA_TSTRING) return 0;
      if (id == PKGEXPAND && !same(L, -1, "first;" LUA_PATH_DEFAULT ";last")) return 0;
      if (id == PKGOPEN && !same(L, -1, "")) return 0;
      if (lua_getfield(L, 4, "searchers") != LUA_TTABLE || lua_rawlen(L, -1) != 4) return 0;
      for (int i = 1; i <= 4; i++) {
        if (lua_rawgeti(L, -1, i) != LUA_TFUNCTION || !lua_getupvalue(L, -1, 1) ||
            !lua_rawequal(L, 4, -1)) return 0;
        lua_pop(L, 2);
      }
      if (lua_getglobal(L, "require") != LUA_TFUNCTION || !lua_getupvalue(L, -1, 1)) return 0;
      return lua_rawequal(L, 4, -1);
    }
    case COOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "resume") == LUA_TFUNCTION;
    case STROPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "find") == LUA_TFUNCTION;
    case TABOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "pack") == LUA_TFUNCTION;
    case UTFOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "codes") == LUA_TFUNCTION;
    case DBOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "getinfo") == LUA_TFUNCTION;
    case MATHOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "random") == LUA_TFUNCTION;
    case IOOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "read") == LUA_TFUNCTION;
    case OSOPEN: return lua_istable(L, 4) && lua_getfield(L, 4, "date") == LUA_TFUNCTION;
    case CALL: return lua_isinteger(L, 4) && lua_tointeger(L, 4) == 10;
    case STACK: return lua_isinteger(L, 4) && lua_tointeger(L, 4) == 101;
    case OPT: return lua_isinteger(L, 4) && lua_tointeger(L, 4) == 32;
    case EMPTY: case WRAP: case CLOSE: case REPLACE:
      return lua_istable(L, 4) && !lua_rawlen(L, 4);
    case CONCAT: return same(L, 4, "XXXYYY");
    case THREAD: return lua_isthread(L, 4);
    case VARARG: case PACK: {
      int n = id == VARARG ? 5 : 3;
      if (!lua_istable(L, 4) || lua_rawlen(L, 4) != (size_t)n) return 0;
      lua_getfield(L, 4, "n");
      if (lua_tointeger(L, -1) != n) return 0;
      for (int i = 1; i <= n; ++i) {
        lua_rawgeti(L, 4, i);
        if (i == 5 ? !same(L, -1, "hello") : lua_tointeger(L, -1) != 10 * i)
          return 0;
      }
      return 1;
    }
    case REP: {
      char s[301];
      memset(s, 'a', sizeof s - 1);
      s[sizeof s - 1] = '\0';
      return same(L, 4, s);
    }
    case LOAD: case READER:
      if (!lua_isfunction(L, 4) || !lua_isnil(L, 5)) return 0;
      lua_pushvalue(L, 4);
      if (lua_pcall(L, 0, id == READER, 0)) return 0;
      if (id == LOAD) lua_getglobal(L, "x");
      return lua_isinteger(L, -1) && lua_tointeger(L, -1) == (id == LOAD ? 1 : 42);
    case DUMP:
      lua_getglobal(L, "AA");
      if (!same(L, -1, "aaax")) return 0;
      break;
    default: break;
  }
  return lua_isboolean(L, 4) && lua_toboolean(L, 4);
}

static const char *invoke(lua_State *L, Test id, int arm) {
  Budget *b = budget(L);
  b->closed = b->closing_error = b->handled = 0;
  int rc, resource = id == CLOSE || id == REPLACE;
  int loader = id == LOAD || id == READER;
  if (id != PARSE) {
    lua_pushvalue(L, 1);
    if (resource) lua_pushvalue(L, 2);
  }
  b->active = arm;
  rc = id == PARSE ? luaL_loadbufferx(L, "x=", 2, "@memerr.lua", "t")
                   : lua_pcall(L, resource, loader ? 2 : 1, id == RUNTIME ? 2 : 0);
  b->active = 0;
  if (lua_gettop(L) != 4 + (!rc && loader) || lua_tointeger(L, 3) != 31679)
    return "bad-stack";
  if (b->handled != (id == RUNTIME && rc == LUA_ERRRUN)) return "bad-handler";
  if (b->closed != resource || b->closing_error != (resource && rc))
    return "bad-close";
  if (rc == LUA_ERRMEM && same(L, 4, MEMERR) && id != REPLACE) return "oom";
  if (rc == LUA_ERRRUN && id == REPLACE && lua_rawequal(L, 2, 4))
    return "replaced";
  if (id == OSBAD || id == OSBADFMT || id == AUXBAD || id == NAMEDBAD) {
    const char *expected = id == OSBAD ? "number expected, got table"
                         : id == OSBADFMT ? "invalid conversion specifier"
                         : id == NAMEDBAD ? "string expected, got Widget"
                         : "string expected, got table";
    if (rc == LUA_ERRRUN && lua_type(L, 4) == LUA_TSTRING &&
        strstr(lua_tostring(L, 4), expected)) return "ok";
    return "bad-diagnostic";
  }
  if (id == REQMISS) {
    const char *expected = "module 'absent' not found:\n\t";
    if (rc == LUA_ERRRUN && lua_type(L, 4) == LUA_TSTRING) {
      const char *p = strstr(lua_tostring(L, 4), expected);
      if (p && strlen(p + strlen(expected)) == 1025 &&
          strspn(p + strlen(expected), "x") == 1025) return "ok";
    }
    /* The protected formatter can leave the existing search detail and
     * location as the operands of luaL_error's final concatenation. */
    if (rc == LUA_ERRRUN && b->mode == BYTES && b->rejected >= 2 && b->swept &&
        lua_type(L, 4) == LUA_TSTRING) {
      const char *p = lua_tostring(L, 4);
      if (!strncmp(p, "\n\t", 2) && strspn(p + 2, "x") == 1025 &&
          !strcmp(p + 1027, "memerr.lua:1: ")) return "partial";
    }
    return "bad-diagnostic";
  }
  if (id == RUNTIME) {
    if (rc == LUA_ERRRUN && lua_type(L, 4) == LUA_TSTRING &&
        strstr(lua_tostring(L, 4), "attempt to call a nil value (local 'f')")) return "ok";
    return "bad-runtime";
  }
  if (id == PARSE)
    return (rc == LUA_ERRSYNTAX && lua_type(L, 4) == LUA_TSTRING
            && strstr(lua_tostring(L, 4), "near <eof>")) ? "ok" : "bad-syntax";
  if (id == UNPACKED && rc == LUA_ERRRUN && b->rejected && lua_type(L, 4) == LUA_TSTRING &&
      strstr(lua_tostring(L, 4), "too many results to unpack")) return "caught";
  /* With just enough room for the prefix and concatenation, error(msg)
   * rethrows the child's OOM as a runtime exception. See resume_oom.c for
   * the deterministic comparison with error(msg, 0) on both engines. */
  if (id == SUSPENDED && b->mode == BYTES && b->rejected >= 2 && b->swept &&
      rc == LUA_ERRRUN && same(L, 4, "memerr.lua:1: " MEMERR)) return "rethrow";
  if (rc) return "bad-status";
  if (loader && lua_isnil(L, 4) && same(L, 5, MEMERR)) return "caught";
  if (id == DUMP && lua_isnil(L, 4)) return "caught";
  if ((id == STATE || id == WORKER) && lua_isboolean(L, 4) && !lua_toboolean(L, 4))
    return "caught";
  return result(L, id) ? "ok" : "bad-value";
}

static size_t trial(const Case *c, Mode mode, size_t limit) {
  Budget b = {.mode = mode, .limit = limit, .replace = c->id == REPLACE};
  lua_State *L = lua_newstate(allocate, &b, 121);
  assert(L);
  prepare(L, c);
  b.start = b.ledger.bytes;
  assert(!b.swept && !b.finalized);
  const char *status = invoke(L, c->id, 1);
  int swept = b.swept;
  assert(!b.finalized && !lua_gc(L, LUA_GCISRUNNING));
  lua_settop(L, 3);
  if (c->id == DUMP) { lua_pushnil(L); lua_setglobal(L, "AA"); }
  if (c->id == LOAD) { lua_pushnil(L); lua_setglobal(L, "x"); }
  lua_gc(L, LUA_GCCOLLECT);
  assert(b.finalized == 1 && b.swept == 1);
  const char *again = invoke(L, c->id, 0);
  lua_close(L);
  assert(b.finalized == 1 && b.swept == 1);
  assert(!b.ledger.live && !b.ledger.bytes);
  printf("%s,%zu,%zu,%zu,%zu,%zu,%d,%s,%s\n", modes[mode], limit,
         b.calls, b.rejected, b.old, b.size, swept, status, again);
  return b.calls;
}

int main(int argc, char **argv) {
  static const size_t bytes[] = {0, 7, 64, 256, 1024, 4096, 16384};
  int dense = argc == 3 && !strcmp(argv[2], "--dense-bytes");
  if (argc != 2 && !dense) return 2;
  for (size_t i = 0; i < LENGTH(cases); ++i) {
    const Case *c = &cases[i];
    if (strcmp(argv[1], c->name)) continue;
    setbuf(stdout, NULL);
    size_t n = trial(c, NORMAL, 0);
    assert(n <= MAX_POINTS);
    trial(c, RECLAIM, 0);
    for (size_t j = 0; j <= n; ++j) {
      trial(c, COUNT, j);
      if (j) trial(c, ONCE, j);
    }
    /* A one-byte change in spare space can change whether an error
     * becomes an allocation failure or a prefixed runtime exception. */
    if (dense)
      for (size_t j = 0; j <= 2304; ++j) trial(c, BYTES, j);
    for (size_t j = 0; j < LENGTH(bytes); ++j)
      if (!dense || bytes[j] > 2304) trial(c, BYTES, bytes[j]);
    return 0;
  }
  return 2;
}
