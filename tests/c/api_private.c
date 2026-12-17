/* Test-only views for the two no-argument calls in api.lua:1320-1348.
 * Keep private reference headers separate from the generated driver. */
#include "lua.h"
#include <assert.h>
#include <stdbool.h>
#ifdef REFERENCE_PRIVATE
#include "lstate.h"
#else
extern size_t rs_test_stacklevel(const lua_State *, bool);
extern size_t rs_test_querystr(const lua_State *, bool);
#endif

int api_querystr(lua_State *L) {
  assert(lua_gettop(L) == 0);
#ifdef REFERENCE_PRIVATE
  size_t size = G(L)->strt.size;
  size_t used = G(L)->strt.nuse;
#else
  size_t size = rs_test_querystr(L, true);
  size_t used = rs_test_querystr(L, false);
#endif
  assert(size > 0 && used > 0);
  lua_pushinteger(L, (lua_Integer)size);
  lua_pushinteger(L, (lua_Integer)used);
  return 2;
}

/* The excerpt consumes only the first two stacklevel results. */
int api_stacklevel(lua_State *L) {
  assert(lua_gettop(L) == 0);
#ifdef REFERENCE_PRIVATE
  size_t top = L->top.p - L->stack.p;
  size_t size = stacksize(L);
#else
  size_t top = rs_test_stacklevel(L, false);
  size_t size = rs_test_stacklevel(L, true);
#endif
  assert(top > 0 && top <= size);
  lua_pushinteger(L, (lua_Integer)top);
  lua_pushinteger(L, (lua_Integer)size);
#ifdef WHOLE_ALL
#ifdef REFERENCE_PRIVATE
  lua_pushinteger(L, L->nCcalls);
#else
  extern int rs_test_ncalls(const lua_State *);
  lua_pushinteger(L, rs_test_ncalls(L));
#endif
  return 3;
#else
  return 2;
#endif
}

#include "lauxlib.h"
#include <string.h>
#ifdef REFERENCE_PRIVATE
#include "lgc.h"
#else
extern bool rs_test_gcstate(lua_State *, bool);
extern bool rs_test_black_userdata(const lua_State *);
#endif

#ifdef WHOLE_GC
#ifndef REFERENCE_PRIVATE
extern int rs_test_gcphase(lua_State *, int);
extern int rs_test_gccolor(const lua_State *);
#endif

/* gc.lua only requests these states. Keep probe IDs independent of lgc.h. */
int api_gcstate(lua_State *L) {
  static const char *const phases[] = {"pause", "propagate", "enteratomic", "sweepallgc", NULL};
  int request = lua_gettop(L) ? luaL_checkoption(L, 1, NULL, phases) : -1;
#ifdef REFERENCE_PRIVATE
  static const int states[] = {GCSpause, GCSpropagate, GCSenteratomic, GCSswpallgc};
  if (request >= 0) {
    int target = states[request];
    assert(G(L)->gckind == KGC_INC);
    if (target < G(L)->gcstate) luaC_runtilstate(L, GCSpause, 1);
    luaC_runtilstate(L, target, 0);
  }
  int result = -1;
  for (int i = 0; i < 4; ++i)
    if (states[i] == G(L)->gcstate) result = i;
#else
  int result = rs_test_gcphase(L, request);
#endif
  if (result < 0 || result >= 4 || (request >= 0 && result != request))
    return luaL_error(L, "GC phase %d failed, got %d", request, result);
  if (request >= 0) return 0;
  lua_pushstring(L, phases[result]);
  return 1;
}

int api_gccolor(lua_State *L) {
  static const char *const colors[] = {"white", "gray", "black", "dead"};
  assert(lua_gettop(L) == 1);
#ifdef REFERENCE_PRIVATE
  TValue *value = s2v(L->top.p - 1);
  assert(iscollectable(value));
  GCObject *obj = gcvalue(value);
  int result = isdead(G(L), obj) ? 3 : iswhite(obj) ? 0 : isblack(obj) ? 2 : 1;
#else
  int result = rs_test_gccolor(L);
#endif
  if (result < 0 || result >= 4) return luaL_error(L, "unknown GC color");
  lua_pushstring(L, colors[result]);
  return 1;
}
#else
/* Only the phases used by api.lua:812-820. No synthetic color or step. */
int api_gcstate(lua_State *L) {
  const char *phase = luaL_checkstring(L, 1);
  bool enter = !strcmp(phase, "enteratomic");
  assert(enter || !strcmp(phase, "pause"));
#ifdef REFERENCE_PRIVATE
  int target = enter ? GCSenteratomic : GCSpause;
  assert(G(L)->gckind == KGC_INC);
  if (target < G(L)->gcstate) luaC_runtilstate(L, GCSpause, 1);
  luaC_runtilstate(L, target, 0);
  assert(G(L)->gcstate == target);
#else
  assert(rs_test_gcstate(L, enter));
#endif
  return 0;
}

int api_gccolor(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TUSERDATA);
#ifdef REFERENCE_PRIVATE
  GCObject *obj = gcvalue(s2v(L->top.p - 1));
  bool black = !isdead(G(L), obj) && isblack(obj);
#else
  bool black = rs_test_black_userdata(L);
#endif
  if (!black) return luaL_error(L, "userdata has not been marked black");
  lua_pushliteral(L, "black");
  return 1;
}

#endif

#ifdef REFERENCE_PRIVATE
#include "ldo.h"
#include "lmem.h"
#else
extern bool rs_test_resetci(lua_State *);
extern bool rs_test_reallocstack(lua_State *, size_t);

/* Both runtimes recognize their interned OOM string in lua_error. */
static int oom(lua_State *L) {
  lua_pushliteral(L, "not enough memory");
  return lua_error(L);
}
#endif

int api_resetCI(lua_State *L) {
  assert(lua_gettop(L) == 0);
#ifdef REFERENCE_PRIVATE
  CallInfo *ci = L->ci;
  while (ci->next) {
    CallInfo *unused = ci->next;
    ci->next = unused->next;
    luaM_free(L, unused);
    L->nci--;
  }
#else
  if (!rs_test_resetci(L)) return oom(L);
#endif
  return 0;
}

int api_reallocstack(lua_State *L) {
  lua_Integer n = luaL_checkinteger(L, 1);
  assert(n == 18 || n == 0);
#ifdef REFERENCE_PRIVATE
  luaD_reallocstack(L, (int)(L->top.p - L->stack.p) + (int)n, 1);
#else
  if (!rs_test_reallocstack(L, (size_t)n)) return oom(L);
#endif
  return 0;
}

/* ltests.c:965-971 stores a non-rooting pointer for debugger inspection.
 * This excerpt passes the io table. Nothing dereferences the pointer. */
const void *volatile api_trick_pointer;
int api_trick(lua_State *L) {
  assert(lua_istable(L, 1));
  api_trick_pointer = lua_topointer(L, 1);
  assert(api_trick_pointer);
  return 0;
}

#ifdef REFERENCE_PRIVATE
#include "ltable.h"
#include "lstring.h"
#else
extern size_t rs_test_querytab(const lua_State *, bool);
extern unsigned rs_test_strhash(const lua_State *);
#endif

/* Tests consume only the two physical capacities, never a length hint. */
int api_querytab(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_istable(L, 1));
#ifdef REFERENCE_PRIVATE
  const Table *t = hvalue(s2v(L->top.p - 1));
  size_t array = t->asize;
  size_t hash = allocsizenode(t);
#else
  size_t array = rs_test_querytab(L, true);
  size_t hash = rs_test_querytab(L, false);
#endif
  lua_pushinteger(L, (lua_Integer)array);
  lua_pushinteger(L, (lua_Integer)hash);
  return 2;
}

int api_hash(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
#ifdef REFERENCE_PRIVATE
  TString *ts = tsvalue(s2v(L->top.p - 1));
  if (ts->tt == LUA_VLNGSTR) luaS_hashlongstr(ts);
  unsigned hash = ts->hash;
#else
  unsigned hash = rs_test_strhash(L);
#endif
  lua_pushinteger(L, (int)hash);
  return 1;
}

#ifdef WHOLE_API
#ifdef REFERENCE_PRIVATE
/* Reference uses the original ltests.c verifier. */
extern int lua_checkmemory(lua_State *);
#else
extern bool rs_test_checkmemory(const lua_State *);
#endif
int api_checkmemory(lua_State *L) {
#ifdef REFERENCE_PRIVATE
  return lua_checkmemory(L);
#else
  assert(rs_test_checkmemory(L));
  return 0;
#endif
}
#endif

#if defined(WHOLE_SCRIPTS) || defined(WHOLE_ALL)
#ifndef REFERENCE_PRIVATE
extern int rs_test_constant(lua_State *, int);
#endif
int api_listk(lua_State *L) {
  assert(lua_isfunction(L, 1) && !lua_iscfunction(L, 1));
#ifdef REFERENCE_PRIVATE
  const Proto *p = ((const LClosure *)lua_topointer(L, 1))->p;
  int n = p->sizek;
#else
  int n = rs_test_constant(L, -1);
#endif
  assert(n >= 0);
  lua_createtable(L, n, 0);
  for (int i = 0; i < n; i++) {
#ifdef REFERENCE_PRIVATE
    setobj2s(L, L->top.p, p->k + i);
    L->top.p++;
#else
    assert(rs_test_constant(L, i) == 1);
#endif
    lua_rawseti(L, -2, i + 1);
  }
  return 1;
}
#endif
