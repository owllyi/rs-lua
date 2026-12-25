extern int rs_co_run(lua_State *,int);
/* A C caller of a detached library function must never continue past
 * a yield. Only the actual first callee of rs_invoke_c may return a
 * suspension through its own guard. Consume entry before any reentry.
 * Errors and cross-thread transfers still use the full guard chain. */
static int coroutine_entry(lua_State *L,lua_CFunction self,int op) {
  Guard *g=active;
  int direct=g && g->owner==L && g->boundary==CALLBACK && g->entry==self;
  if (direct) g->entry=NULL;
  int rc=rs_co_run(L,op);
  if (rc>=0) return rc;
  if (rc==-LUA_YIELD && direct && active==g && !g->forwarded) {
    g->status=LUA_YIELD;
    return 0;
  }
  raise_status(L,-rc);
}
#define CO_ENTRY(name,op) \
  int name(lua_State *L) { return coroutine_entry(L,name,op); }
CO_ENTRY(luaopen_coroutine,0)
CO_ENTRY(rs_co_create,1)
CO_ENTRY(rs_co_resume,2)
CO_ENTRY(rs_co_running,3)
CO_ENTRY(rs_co_status,4)
CO_ENTRY(rs_co_wrap,5)
CO_ENTRY(rs_co_yield,6)
CO_ENTRY(rs_co_isyieldable,7)
CO_ENTRY(rs_co_close,8)
CO_ENTRY(rs_co_auxwrap,9)
#undef CO_ENTRY
