/* Only the C callback and its C callers may be skipped. Every call into
 * Rust below has returned before we execute any non-local jump. */
#if defined(__linux__)
#define _DEFAULT_SOURCE
#endif
#include <setjmp.h>
#include <stdlib.h>
#include <string.h>
#include "lua.h"

#ifdef RS_LUA_NATIVE
/* Only used if a C module copies lua_tocfunction's pointer without its
 * owning closure. Normal Rust callbacks dispatch entirely within Rust. */
int rs_native_unbound(lua_State *L) {
  lua_pushliteral(L, "Rust callback requires its original closure");
  return lua_error(L);
}
#endif

#if defined(__linux__)
#define SAVE _setjmp
#define RESTORE _longjmp
#else
#define SAVE setjmp
#define RESTORE longjmp
#endif

enum Boundary { CALLBACK, READER, WRITER };
typedef struct Guard {
  struct Guard *outer;
  lua_State *owner;
  lua_State *resuming;
  int forwarded;
  enum Boundary boundary;
  lua_CFunction entry;  /* single-use, only for a direct callback */
  jmp_buf env;
  volatile int status;
} Guard;

/* A suspended state may have a saved guard below live Rust frames.
 * Only the innermost C callback is a valid non-local jump target. */
static _Thread_local Guard *active;
static void enter(Guard *g, lua_State *L) {
  g->entry=NULL;
  g->owner=L;
  g->outer=active;
  g->resuming=NULL;
  g->forwarded=0;
  g->boundary=CALLBACK;
  g->status=LUA_OK;
  active=g;
}
static void leave(Guard *g) {
  active=g->outer;
}

/* Guards only exist on this OS thread while their C callback is active.
 * Look up a different owner on an exceptional transfer, never on entry.
 * The first match is the innermost guard for that Lua thread. */
static Guard *find_guard(lua_State *L) {
  Guard *g=active;
  while (g && g->owner!=L) g=g->outer;
  return g;
}
extern lua_CFunction rs_prepare_panic(lua_State *L, int status);

/* Internal callback ABI: a count on success, a negated status on a
 * transfer. An invalid negative callback result must never be mistaken
 * for a yield or a private transfer. The public lua_CFunction ABI stays
 * unchanged. Both arms assign result after the return from SAVE. */
int rs_invoke_c(lua_State *L, lua_CFunction f) {
  Guard g;
  int result;
  enter(&g,L);
  g.entry=f;
  if (SAVE(g.env)==0) {
    result=f(L);
    /* Only a cooperating direct entry can set status and return.
     * Ordinary C callbacks cannot encode a transfer in their count. */
    if (g.status!=LUA_OK) result=-g.status;
    else if (result<0) result=-LUA_ERRRUN;
  } else result=-g.status;
  leave(&g);
  return result;
}

static _Noreturn void raise_status(lua_State *L, int status) {
  Guard *g=find_guard(L);
  if (g && g==active) {
    g->status=g->forwarded ? g->forwarded : status;
    RESTORE(g->env,1);
  }
  /* Close this thread first. The callback may longjmp into its C host,
   * so it must run only after the reset has returned to C. */
  lua_CFunction panicf=rs_prepare_panic(L,status);
  extern lua_State *rs_main_thread(lua_State *);
  extern int rs_has_protection(lua_State *);
  lua_State *main=rs_main_thread(L);
  Guard *current=active;
  if (main!=L && current && !g) {
    Guard *target=find_guard(main);
    lua_State *receiver=main;
    /* Validate every live C resume boundary before changing any stack.
     * Never copy an error object into an unrelated Lua heap. */
    extern int rs_resumed_by(lua_State *,lua_State *);
    Guard *frame=current;
    while (frame!=target) {
#ifdef RS_LUA_NATIVE
      extern int rs_native_receiver(lua_State *,lua_State *);
      /* Rust resume has no C caller to jump to. Stop at its outermost
       * callback, and let the private transfer return to the Rust owner. */
      if ((!frame->outer || frame->outer->owner!=frame->owner) &&
          rs_native_receiver(frame->owner,main)) {
        receiver=frame->owner;
        target=frame;
        break;
      }
#endif
      if (!frame->outer || rs_main_thread(frame->owner)!=main ||
          !(frame->outer->owner==frame->owner ||  /* nested call(k)/pcall(k) */
            frame->outer->resuming==frame->owner ||  /* explicit C resume */
            rs_resumed_by(frame->owner,frame->outer->owner))) /* Lua resume */
        break;
      frame=frame->outer;
    }
    /* lua_load protects its reader even without an outer lua_pcall. */
    if (target && frame==target &&
        (receiver!=main || target->boundary==READER || rs_has_protection(main))) {
      extern int rs_copy_failure(lua_State *,lua_State *,int *,int);
      int relay,code=rs_copy_failure(L,receiver,&relay,target->boundary==READER);
      /* Only the receiver gets the error object and its status.
       * Each earlier guard returns a private transfer status. Treating
       * this as a local error would run suspended pcallk continuations,
       * handlers and close methods on unrelated intermediate threads. */
      for (frame=current;frame!=target;frame=frame->outer)
        frame->outer->forwarded=frame->outer==target ? code : relay;
      current->status=current==target ? code : relay;
      RESTORE(current->env,1);
    }
  }
  if (panicf) panicf(L);
  abort();
}

extern int rs_resume(lua_State *,lua_State *,int,int *);
int lua_resume(lua_State *L,lua_State *from,int nargs,int *results) {
  Guard *caller=active;
  /* A host may omit the source thread. Keep NULL for Rust's call
   * accounting, but still record the physical C resume boundary.
   * raise_status validates the entire chain against the protected main. */
  if (!caller || (from && caller->owner!=from))
    return rs_resume(L,from,nargs,results);
  caller->resuming=L;
  int status=rs_resume(L,from,nargs,results);
  caller->resuming=NULL;
  if (caller->forwarded) {
    caller->status=caller->forwarded;
    RESTORE(caller->env,1);
  }
  return status;
}

int lua_error(lua_State *L) {
  extern int rs_error_status(const lua_State *);
  raise_status(L,rs_error_status(L));
}

/* The host may call back into Lua. No Rust borrow or frame spans the call. */
extern lua_WarnFunction rs_getwarnf(lua_State *, void **);
void lua_warning(lua_State *L, const char *msg, int tocont) {
  void *ud;
  lua_WarnFunction f=rs_getwarnf(L,&ud);
  if (f) f(ud,msg,tocont);
}

/* Invoked via rs_invoke_c. The warning callback can re-enter the C API. */
int rs_gc_warn(lua_State *L) {
  const char *msg=lua_type(L,-1)==LUA_TSTRING ? lua_tostring(L,-1) :
                   "error object is not a string";
  lua_warning(L,"error in ",1);
  lua_warning(L,"__gc",1);
  lua_warning(L," (",1);
  lua_warning(L,msg,1);
  lua_warning(L,")",0);
  return 0;
}

extern int rs_call(lua_State *,int,int,lua_KContext,lua_KFunction);
void lua_callk(lua_State *L, int nargs, int nresults, lua_KContext ctx, lua_KFunction k) {
  int status=rs_call(L,nargs,nresults,ctx,k);
  if (status!=LUA_OK) raise_status(L,status);
}

extern const char *rs_pushstring(lua_State *, const char *);
extern const char *rs_pushlstring(lua_State *, const char *, size_t);
extern const char *rs_pushexternalstring(lua_State *, const char *, size_t, lua_Alloc, void *);

const char *lua_pushlstring(lua_State *L, const char *p, size_t n) {
  const char *out=rs_pushlstring(L,p,n);
  if (!out) raise_status(L,LUA_ERRMEM);
  return out;
}
const char *lua_pushstring(lua_State *L, const char *p) {
  const char *out=rs_pushstring(L,p);
  if (p && !out) raise_status(L,LUA_ERRMEM);
  return out;
}
const char *lua_pushexternalstring(lua_State *L, const char *p, size_t n,
                                    lua_Alloc owner, void *ud) {
  const char *out=rs_pushexternalstring(L,p,n,owner,ud);
  if (!out) raise_status(L,LUA_ERRMEM);
  return out;
}

extern int rs_pushcclosure(lua_State *,lua_CFunction,int);
void lua_pushcclosure(lua_State *L,lua_CFunction f,int n) {
  int status=rs_pushcclosure(L,f,n);
  if (status) raise_status(L,status);
}

/* Success and failure both return to C before a possible jump. */
#define CHECK(call) do { int rc=(call); if (rc) raise_status(L,rc); } while (0)
extern int rs_createtable(lua_State *,int,int);
extern int rs_rawset(lua_State *,int);
extern int rs_rawseti(lua_State *,int,lua_Integer);
extern int rs_rawsetp(lua_State *,int,const void *);
extern int rs_getfield(lua_State *,int,const char *,int *);
extern int rs_setfield(lua_State *,int,const char *);
void lua_createtable(lua_State *L,int a,int h) { CHECK(rs_createtable(L,a,h)); }
void lua_rawset(lua_State *L,int idx) { CHECK(rs_rawset(L,idx)); }
void lua_rawseti(lua_State *L,int idx,lua_Integer k) { CHECK(rs_rawseti(L,idx,k)); }
void lua_rawsetp(lua_State *L,int idx,const void *p) { CHECK(rs_rawsetp(L,idx,p)); }
extern int rs_next(lua_State *, int);
int lua_next(lua_State *L, int idx) {
  int more = rs_next(L, idx);
  if (more < 0) raise_status(L, -more);
  return more;
}
int lua_getfield(lua_State *L,int idx,const char *k) {
  int ty;
  CHECK(rs_getfield(L,idx,k,&ty));
  return ty;
}
void lua_setfield(lua_State *L,int idx,const char *k) { CHECK(rs_setfield(L,idx,k)); }

typedef struct { lua_Writer writer; void *ud; int result; } DumpWriter;
extern int rs_dump_stream(lua_State *,void *,int);

/* Catch each throw here so no jump crosses the Rust encoder. A refusal
 * suppresses later writes but still permits string registration to fail. */
int rs_write_block(void *state,void *ctx,const unsigned char *p,size_t n) {
  lua_State *L=state;
  DumpWriter *w=ctx;
  if (w->result) return LUA_OK;
  Guard g;
  enter(&g,L);
  g.boundary=WRITER;
  if (SAVE(g.env)==0) {
    w->result=w->writer(L,p,n,w->ud);
  }
  leave(&g);
  return g.status;
}

int lua_dump(lua_State *L,lua_Writer writer,void *ud,int strip) {
  int top=lua_gettop(L);
  DumpWriter w={.writer=writer,.ud=ud};
  int status=rs_dump_stream(L,&w,strip);
  if (status==-1) return 1;
  if (status) raise_status(L,status);
  lua_settop(L,top);
  return w.result;
}

extern int rs_load(lua_State *,lua_Reader,void *,const char *,const char *);
int lua_load(lua_State *L,lua_Reader reader,void *ud,const char *name,const char *mode) {
  Guard *caller=active;
  int status=rs_load(L,reader,ud,name,mode);
  /* Only jump after the Rust reader buffer and parser have returned. */
  if (caller && caller->owner==L && caller->forwarded) {
    caller->status=caller->forwarded;
    RESTORE(caller->env,1);
  }
  return status;
}

int rs_read_piece(lua_State *L,lua_Reader reader,void *ud,const char **buf,size_t *len) {
  Guard g;
  enter(&g,L);
  g.boundary=READER;
  if (SAVE(g.env)==0) *buf=reader(L,ud,len);
  leave(&g);
  return g.status;
}

extern const char *rs_tolstring(lua_State *,int,size_t *,int *);
const char *lua_tolstring(lua_State *L,int idx,size_t *len) {
  int status=0;
  const char *p=rs_tolstring(L,idx,len,&status);
  if (status) raise_status(L,status);
  return p;
}

extern int rs_arith(lua_State *,int);
void lua_arith(lua_State *L,int op) { CHECK(rs_arith(L,op)); }
extern int rs_concat(lua_State *,int);
void lua_concat(lua_State *L,int n) { CHECK(rs_concat(L,n)); }

extern int rs_gettable(lua_State *,int,lua_Integer,_Bool,int *);
extern int rs_settable(lua_State *,int,lua_Integer,_Bool);
int lua_gettable(lua_State *L,int idx){int t; CHECK(rs_gettable(L,idx,0,1,&t));return t;}
int lua_geti(lua_State *L,int idx,lua_Integer n){int t; CHECK(rs_gettable(L,idx,n,0,&t));return t;}
void lua_settable(lua_State *L,int idx){CHECK(rs_settable(L,idx,0,1));}
void lua_seti(lua_State *L,int idx,lua_Integer n){CHECK(rs_settable(L,idx,n,0));}
int lua_getglobal(lua_State *L,const char *name){int t; CHECK(rs_getfield(L,0,name,&t));return t;}
void lua_setglobal(lua_State *L,const char *name){CHECK(rs_setfield(L,0,name));}

extern int rs_compare(lua_State *,int,int,int,int *);
extern int rs_len(lua_State *,int);
int lua_compare(lua_State *L,int a,int b,int op) {
  int result;
  CHECK(rs_compare(L,a,b,op,&result));
  return result;
}
void lua_len(lua_State *L,int idx) { CHECK(rs_len(L,idx)); }

extern int rs_settop(lua_State *,int);
extern int rs_toclose(lua_State *,int);
extern int rs_closeslot(lua_State *,int);
void lua_settop(lua_State *L,int idx) { CHECK(rs_settop(L,idx)); }
void lua_toclose(lua_State *L,int idx) { CHECK(rs_toclose(L,idx)); }
void lua_closeslot(lua_State *L,int idx) { CHECK(rs_closeslot(L,idx)); }
#include "math.inc"
#include "utf8.inc"
#include "hooks.inc"
extern lua_State *rs_newthread(lua_State *);
lua_State *lua_newthread(lua_State *L) {
  lua_State *child = rs_newthread(L);
  if (!child) raise_status(L, LUA_ERRMEM);
  return child;
}
#include "table.inc"
#include "base.inc"
#include "string.inc"
#include "resume.inc"
#include "register.inc"
#include "check.inc"
#include "userdata.inc"
#include "package.inc"
#include "coroutine.inc"
#include "debug.inc"
#include "auxmeta.inc"
#include "os.inc"
#include "buffer.inc"
#include "io.inc"
#include "cli.inc"
