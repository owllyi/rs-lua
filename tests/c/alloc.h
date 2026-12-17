#ifndef TEST_ALLOC_H
#define TEST_ALLOC_H
#include "lua.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  size_t allocations, fail_at, bytes, live;
  struct { void *p; size_t n; } blocks[512];
} Ledger;

/* All nonzero requests from fail_at onwards fail, including any retries. */
static void *tracked_alloc(void *ud, void *ptr, size_t old, size_t size) {
  Ledger *l = ud;
  size_t i;
  if (ptr) {
    for (i=0; i < l->live && l->blocks[i].p != ptr; ++i) {}
    assert(i < l->live && l->blocks[i].n == old);
    if (!size) {
      l->bytes -= old;
      l->blocks[i] = l->blocks[--l->live];
      free(ptr);
      return NULL;
    }
  } else {
    if (!l->allocations) assert(old == LUA_TTHREAD);
    if (!size) return NULL;
    i = l->live;
    assert(i < sizeof(l->blocks)/sizeof(l->blocks[0]));
    old = 0; /* object kind for new blocks */
  }
  ++l->allocations;
  if (l->fail_at && l->allocations >= l->fail_at && size > old) return NULL;
  /* Allocate before freeing so growth always relocates. */
  void *p = malloc(size);
  assert(p);
  if (ptr) {
    memcpy(p, ptr, old < size ? old : size);
    free(ptr);
  } else ++l->live;
  l->blocks[i].p = p;
  l->blocks[i].n = size;
  l->bytes += size;
  l->bytes -= old;
  return p;
}
#endif
