extern int rs_co_run(lua_State *,int);
#define CO_ENTRY(name,op) \
  int name(lua_State *L) { \
    int rc = rs_co_run(L,op); \
    if (rc<0) raise_status(L,-rc); \
    return rc; \
  }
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
