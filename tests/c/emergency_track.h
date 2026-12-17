#ifndef TEST_EMERGENCY_TRACK_H
#define TEST_EMERGENCY_TRACK_H
#include "alloc.h"
#include <stdint.h>

/* A selected nonzero call may fail once or twice, leaving its input block
 * intact. Every successful reallocation moves through alloc.h. A separate
 * external string lets us observe collection before, not just after, retry. */
typedef struct {
  size_t target, requests, reallocs, shrinks;
  uintptr_t address;
  size_t old, size;
  int budget, denied, waiting, retries, different, collected_first;
} Request;
typedef struct {
  Ledger ledger;
  Request req;
  int active, discarded, prior;
} Fault;
static const char discardable[] = "unreachable external witness for a single allocation attempt";

static void *discard(void *ud, void *p, size_t old, size_t n) {
  Fault *f = ud;
  assert(p == discardable && old == sizeof discardable && n == 0);
  ++f->discarded;
  return NULL;
}

static void *fault_alloc(void *ud, void *p, size_t old, size_t n) {
  Fault *f = ud;
  Request *r = &f->req;
  if (f->active && n) {
    ++r->requests;
    r->reallocs += p != NULL;
    r->shrinks += p && old > n;
    if (r->requests == r->target && r->budget) {
      r->address = (uintptr_t)p;
      r->old = old;
      r->size = n;
      r->waiting = 1;
      r->denied = 1;
      return NULL;
    }
    if (r->waiting) {
      r->waiting = 0;
      if (r->address == (uintptr_t)p && r->old == old && r->size == n) {
        ++r->retries;
        r->collected_first = f->discarded - f->prior;
        if (r->denied < r->budget) {
          ++r->denied;
          r->waiting = 1;
          return NULL;
        }
      } else if (r->denied == 1) {
        r->different = 1;
      }
    }
  }
  return tracked_alloc(&f->ledger, p, old, n);
}

static void arm(lua_State *L, Fault *f, size_t at, int budget) {
  assert(!f->active && budget >= 0 && budget <= 2);
  lua_pushexternalstring(L, discardable, sizeof discardable - 1, discard, f);
  lua_pop(L, 1);
  f->prior = f->discarded;
  f->req = (Request){.target = at, .budget = budget};
  f->active = 1;
}

static int observed_retry(const Fault *f) {
  const Request *r = &f->req;
  return r->denied == r->budget && r->retries == 1 && !r->different
      && r->collected_first == 1 && f->discarded == f->prior + 1;
}
#endif
