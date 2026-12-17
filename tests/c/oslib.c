#define _GNU_SOURCE
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int dump, checks, errors, samples, exits;
static Ledger mem;

#if defined(__GLIBC__)
/* Interpose both spellings used by glibc and the large-file build.
 * Verify Lua's actual template, then keep all test files inside the
 * mkdtemp directory. No redirection is part of the runtime library. */
static int tmp_failure, tmp_count;
static int test_mkstemp(char *path) {
  assert(!strcmp(path, "/tmp/lua_XXXXXX"));
  ++tmp_count;
  if (tmp_failure) { errno = EMFILE; return -1; }
  memcpy(path, "lua_XXXXXX", sizeof "lua_XXXXXX");
  return mkostemp(path, O_CLOEXEC);
}
#ifndef __USE_FILE_OFFSET64
int mkstemp(char *path) { return test_mkstemp(path); }
#endif
int mkstemp64(char *path) { return test_mkstemp(path); }
#endif

static void run(lua_State *L, const char *src, const char *reason) {
  assert(lua_gettop(L) == 0);
  int rc = luaL_loadbufferx(L, src, strlen(src), "=oslib", "t");
  if (rc) fprintf(stderr, "load %s: %s\n", src, lua_tostring(L,-1));
  assert(rc == LUA_OK);
  rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (reason) {
    if (rc != LUA_ERRRUN || !lua_isstring(L,-1) || !strstr(lua_tostring(L,-1),reason))
      fprintf(stderr, "%s: expected '%s', got %s\n",src,reason,rc ? lua_tostring(L,-1) : "success");
    assert(rc == LUA_ERRRUN && lua_gettop(L) == 1 && lua_isstring(L,-1));
    assert(strstr(lua_tostring(L,-1), reason));
    ++errors;
  } else {
    if (rc || lua_gettop(L) != 1 || !lua_toboolean(L,1))
      fprintf(stderr, "%s: %s\n",src,rc ? lua_tostring(L,-1) : "false");
    assert(rc == LUA_OK && lua_gettop(L) == 1 && lua_isboolean(L,1) && lua_toboolean(L,1));
    ++checks;
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
}
#define CHECK(script) run(L,"local o=os; " script,NULL)
#define BAD(script,reason) run(L,"local o=os; return " script,reason)

static void getfn(lua_State *L, const char *name) {
  assert(lua_getglobal(L,LUA_OSLIBNAME) == LUA_TTABLE);
  assert(lua_getfield(L,-1,name) == LUA_TFUNCTION);
  lua_remove(L,-2);
}

static void basic(lua_State *L) {
  static const char *const names[] = {"clock","date","difftime","execute","exit","getenv",
                                      "remove","rename","setlocale","time","tmpname"};
  for (unsigned i=0; i < sizeof names/sizeof names[0]; ++i) {
    getfn(L,names[i]);
    assert(lua_iscfunction(L,-1));
    for (unsigned j=1; j<=i; ++j) assert(!lua_rawequal(L,(int)j,-1));
  }
  lua_settop(L,0);
  getfn(L,"clock");
  assert(lua_pcall(L,0,LUA_MULTRET,0) == LUA_OK && lua_gettop(L)==1);
  assert(lua_type(L,1)==LUA_TNUMBER && !lua_isinteger(L,1));
  lua_pop(L,1);
  getfn(L,"time");
  lua_pushnil(L);
  assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK && lua_isinteger(L,1));
  lua_pop(L,1);
  getfn(L,"difftime");
  lua_pushinteger(L,LUA_MAXINTEGER);
  lua_pushinteger(L,LUA_MAXINTEGER-1);
  assert(lua_pcall(L,2,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==1);
  assert(!lua_isinteger(L,1) && lua_tonumber(L,1)==1.0);
  lua_pop(L,1);
  CHECK("return o.difftime('12', -3.0)==15 and o.difftime(8,'17')==-9");
  CHECK("return o.date('')=='' and o.date('!')=='' and o.date(123,0)=='123'");
  CHECK("return o.date('!%F %T',0)=='1970-01-01 00:00:00' and "
        "o.date('!%Y\\0%%\\255',0)=='1970\\0%\\255' and o.date('\\0\\0')=='\\0\\0'");
  CHECK("local t=o.date('!*t\\0ignore',-1); return t.year==1969 and t.sec==59 and "
        "t.month==12 and t.day==31 and t.isdst==false");
  CHECK("local t=o.date('!*t','0'); return t.year==1970 and t.yday==1 and t.wday==5 and "
        "t.hour==0 and t.min==0 and t.sec==0 and t.isdst==false");
  CHECK("return #o.date()>0 and o.date(nil,0)==o.date('%c',0)");
  CHECK("local t={year='2000',month=3,day=0}; local x=o.time(t,42); "
        "return t.year==2000 and t.day==29 and t.month==2 and t.hour==12 and "
        "t.min==0 and t.sec==0 and t.yday==60 and t.wday==3 and o.time(t)==x");
  CHECK("local t={year=2001,month=0,day=32,hour=25,min=-1,sec=61}; o.time(t); "
        "return t.year==2001 and t.month==1 and t.day==2 and t.hour==1 and t.min==0 and t.sec==1");
  CHECK("local t={year=2000,month=5,day=1,sec=-2147483648}; "
        "local n=o.time(t); return o.time(o.date('*t',n))==n");
  CHECK("local t=o.time(); return o.time(o.date('*t',t))==t");
  CHECK("return o.setlocale()=='C' and o.setlocale(nil,'all')=='C' and "
        "o.setlocale(nil,'collate')=='C' and o.setlocale(nil,'ctype')=='C' and "
        "o.setlocale(nil,'monetary')=='C' and o.setlocale(nil,'numeric')=='C' and "
        "o.setlocale(nil,'time\\0x')=='C'");
  CHECK("return o.getenv('RS_LUA_OSLIB_MISSING_870301')==nil");
  getfn(L,"getenv");
  lua_pushlstring(L,"PATH\0ignored",12);
  assert(lua_pcall(L,1,1,0)==LUA_OK);
  const char *path=getenv("PATH");
  assert(path ? !strcmp(lua_tostring(L,1),path) : lua_isnil(L,1));
  lua_pop(L,1);
  BAD("o.getenv()", "string expected, got no value");
  BAD("o.rename('a',false)", "string expected, got boolean");
  BAD("o.remove(nil)", "string expected, got nil");
  BAD("o.setlocale(nil,'other')", "invalid option 'other'");
  BAD("o.setlocale(false)", "string expected, got boolean");
  BAD("o.execute({})", "string expected, got table");
  BAD("o.date(false)", "string expected, got boolean");
  BAD("o.date('!',1.5)", "number has no integer representation");
  BAD("o.date('%Y',1<<60)", "date result cannot be represented");
  BAD("o.date('!%')", "invalid conversion specifier '%'");
  BAD("o.date('%9more')", "invalid conversion specifier '%9more'");
  BAD("o.date('%O')", "invalid conversion specifier '%O'");
  BAD("o.date('%E')", "invalid conversion specifier '%E'");
  BAD("o.date('%Ea')", "invalid conversion specifier '%Ea'");
  BAD("o.date('%OY')", "invalid conversion specifier '%OY'");
  BAD("o.date('%X%q\\0x')", "invalid conversion specifier '%q'");
  BAD("o.time(1)", "table expected, got number");
  BAD("o.time({})", "field 'year' missing in date table");
  BAD("o.time({year=1997})", "field 'month' missing in date table");
  BAD("o.time({year=1997,month=1})", "field 'day' missing in date table");
  BAD("o.time({year=1000,month=1,day=1,hour=1.5})", "field 'hour' is not an integer");
  BAD("o.time({year=1000,month='x'})", "field 'month' is not an integer");
  BAD("o.time({year=1<<63})", "field 'year' is out-of-bound");
  BAD("o.time({year=2147485548})", "field 'year' is out-of-bound");
  BAD("o.time({year=1000,month=-2147483648})", "field 'month' is out-of-bound");
  BAD("o.time({year=1000,month=1,day=1<<31})", "field 'day' is out-of-bound");
  BAD("o.time({year=1000,month=1,day=1,sec=1<<32})", "field 'sec' is out-of-bound");
  BAD("o.difftime(0)", "number expected, got no value");
  BAD("o.difftime('2.5',1)", "number has no integer representation");
}

static void dates(lua_State *L) {
  static const char formats[] =
    "!%a|%A|%b|%B|%c|%C|%d|%D|%e|%F|%g|%G|%h|%H|%I|%j|%m|%M|%n|%p|%r|%R|%S|"
    "%t|%T|%u|%U|%V|%w|%W|%x|%X|%y|%Y|%z|%Z|%%|%Ec|%EC|%Ex|%EX|%Ey|%EY|"
    "%Od|%Oe|%OH|%OI|%Om|%OM|%OS|%Ou|%OU|%OV|%Ow|%OW|%Oy";
  static const time_t times[] = {
    -2208988800LL, -2147483648LL, -1, 0, 1, 951782400, 978307199,
    1582934400, 2147483647, 2147483648LL, 4102444800LL, 253402300799LL, 1LL<<40
  };
  for (unsigned j=0; j<sizeof times/sizeof times[0]; ++j) {
    for (int local=0; local<=1; ++local) {
      struct tm t;
      time_t stamp=times[j];
      assert(local ? localtime_r(&stamp,&t) : gmtime_r(&stamp,&t));
      char expected[2048];
      size_t n=strftime(expected,sizeof expected,formats+1,&t);
      assert(n>0);
      getfn(L,"date");
      lua_pushstring(L,formats+local);
      lua_pushinteger(L,stamp);
      assert(lua_pcall(L,2,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==1);
      size_t len;
      const char *s=lua_tolstring(L,1,&len);
      assert(s && len==n && !memcmp(s,expected,n));
      if (dump) printf("%s %lld %s\n",local ? "local" : "UTC",(long long)stamp,s);
      lua_pop(L,1);
      getfn(L,"date");
      lua_pushstring(L,local ? "*t" : "!*t");
      lua_pushinteger(L,stamp);
      assert(lua_pcall(L,2,1,0)==LUA_OK && lua_istable(L,1));
      const char *keys[]={"year","month","day","hour","min","sec","yday","wday"};
      const int vals[]={t.tm_year+1900,t.tm_mon+1,t.tm_mday,t.tm_hour,t.tm_min,t.tm_sec,
                        t.tm_yday+1,t.tm_wday+1};
      for (unsigned i=0; i<sizeof keys/sizeof keys[0]; ++i) {
        lua_getfield(L,1,keys[i]);
        assert(lua_isinteger(L,2) && lua_tointeger(L,2)==vals[i]);
        lua_pop(L,1);
      }
      lua_getfield(L,1,"isdst");
      assert(t.tm_isdst<0 ? lua_isnil(L,2)
             : (lua_isboolean(L,2) && lua_toboolean(L,2)==!!t.tm_isdst));
      lua_pop(L,1);
      if (local) {
        getfn(L,"time");
        lua_pushvalue(L,1);
        int rc=lua_pcall(L,1,LUA_MULTRET,0);
        if (stamp==-1) {
          assert(rc==LUA_ERRRUN && strstr(lua_tostring(L,2),"time result cannot be represented"));
        } else {
          assert(rc==LUA_OK && lua_isinteger(L,2) && lua_tointeger(L,2)==stamp);
        }
      }
      lua_settop(L,0);
      lua_gc(L,LUA_GCCOLLECT);
      ++samples;
    }
  }
}

/* Sweep option bytes, including incomplete modifiers and non-UTF-8 input.
 * Invalid options report the remainder of the format up to its first NUL. */
static void options(lua_State *L) {
  const char *const allowed[]={"aAbBcCdDeFgGhHIjmMnprRStTuUVwWxXyYzZ%",
                                "cCxXyY","deHImMSuUVwWy"};
  const char modifiers[]={'\0','E','O'};
  for (int m=0; m<=2; ++m) {
    for (int i=0; i<=255; ++i) {
      char input[]="!%___";
      int end=2;
      if (m) input[end++]=modifiers[m];
      input[end++]=(char)i;
      input[end]=0;
      getfn(L,"date");
      lua_pushlstring(L,input,(size_t)end);
      lua_pushinteger(L,0);
      int rc=lua_pcall(L,2,LUA_MULTRET,0);
      assert(lua_gettop(L)==1 && lua_type(L,1)==LUA_TSTRING);
      if (i && strchr(allowed[m],i)) {
        assert(rc==LUA_OK);
      } else {
        char message[128];
        snprintf(message,sizeof message,"invalid conversion specifier '%s'",input+1);
        assert(rc==LUA_ERRRUN && strstr(lua_tostring(L,1),message));
      }
      lua_pop(L,1);
      lua_gc(L,LUA_GCCOLLECT);
    }
  }
}

static void files(lua_State *L) {
  FILE *file=fopen("source-\xff","wb");
  assert(file && fputs("data",file)>=0 && !fclose(file));
  CHECK("return o.rename('source-\\255','dest\\0trailing')==true");
  struct stat st;
  assert(!stat("dest",&st) && st.st_size==4);
  CHECK("return o.remove('dest\\0trailing')==true");
  assert(stat("dest",&st)<0 && errno==ENOENT);
  getfn(L,"remove");
  lua_pushliteral(L,"dest");
  assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==3);
  assert(lua_isnil(L,1) && lua_isinteger(L,3) && lua_tointeger(L,3)==ENOENT);
  char msg[512];
  snprintf(msg,sizeof msg,"dest: %s",strerror(ENOENT));
  assert(!strcmp(lua_tostring(L,2),msg));
  lua_settop(L,0);
  getfn(L,"rename");
  lua_pushliteral(L,"dest"); lua_pushliteral(L,"no-file");
  assert(lua_pcall(L,2,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==3);
  assert(lua_isnil(L,1) && lua_isinteger(L,3) && lua_tointeger(L,3)==ENOENT);
  assert(!strcmp(lua_tostring(L,2),strerror(ENOENT)));
  lua_settop(L,0);
#if defined(__GLIBC__)
  for (int i=1; i<=2; ++i) {
    getfn(L,"tmpname");
    assert(lua_pcall(L,0,1,0)==LUA_OK && tmp_count==i);
    const char *p=lua_tostring(L,i);
    assert(p && !strncmp(p,"lua_",4) && !strchr(p,'/'));
    assert(!stat(p,&st) && S_ISREG(st.st_mode) && !st.st_size);
  }
  assert(!lua_rawequal(L,1,2));
  assert(!unlink(lua_tostring(L,1)) && !unlink(lua_tostring(L,2)));
  lua_settop(L,0);
  tmp_failure=1;
  BAD("o.tmpname()", "unable to generate a unique filename");
  tmp_failure=0;
  assert(tmp_count==3);
#endif
}

static void triple(lua_State *L, int ok, const char *what, int code) {
  assert(lua_gettop(L)==4 && lua_tointeger(L,1)==41);
  assert(ok ? (lua_isboolean(L,2) && lua_toboolean(L,2)) : lua_isnil(L,2));
  assert(lua_type(L,3)==LUA_TSTRING && !strcmp(lua_tostring(L,3),what));
  assert(lua_isinteger(L,4) && lua_tointeger(L,4)==code);
  if (dump) printf("result %d %s %d\n",ok,lua_tostring(L,3),code);
  lua_settop(L,1);
}

static void results(lua_State *L) {
  lua_pushinteger(L,41);
  errno=EIO;
  assert(luaL_fileresult(L,-1,NULL)==1);
  assert(lua_gettop(L)==2 && lua_isboolean(L,2) && lua_toboolean(L,2));
  lua_pop(L,1);
  errno=0;
  assert(luaL_fileresult(L,0,NULL)==3);
  triple(L,0,"(no extra info)",0);
  errno=0;
  assert(luaL_fileresult(L,0,"name")==3);
  triple(L,0,"name: (no extra info)",0);
  errno=ENOENT;
  assert(luaL_fileresult(L,0,NULL)==3);
  triple(L,0,strerror(ENOENT),ENOENT);
  errno=EIO;
  assert(luaL_execresult(L,-1)==3);
  triple(L,0,strerror(EIO),EIO);
  errno=EIO;
  assert(luaL_execresult(L,0)==3);
  triple(L,1,"exit",0);
  errno=0;
  assert(luaL_execresult(L,42<<8)==3);
  triple(L,0,"exit",42);
  errno=0;
  assert(luaL_execresult(L,0x80|11)==3);
  triple(L,0,"signal",11);
  errno=0;
  assert(luaL_execresult(L,0x137f)==3);
  triple(L,0,"exit",0x137f);
  lua_settop(L,0);
  for (int i=0; i<=255; ++i) {
    int value=(131<<8)|i;
    int code=WIFSIGNALED(value) ? WTERMSIG(value)
             : WIFEXITED(value) ? WEXITSTATUS(value) : value;
    errno=0;
    assert(luaL_execresult(L,value)==3);
    assert(lua_gettop(L)==3 && lua_isnil(L,1));
    assert(!strcmp(lua_tostring(L,2),WIFSIGNALED(value) ? "signal" : "exit"));
    assert(lua_isinteger(L,3) && lua_tointeger(L,3)==code);
    lua_settop(L,0);
  }
  CHECK("local a,b,c=o.execute('true'); return a==true and b=='exit' and c==0");
  /* system can set errno even when the command ran successfully, for
   * example when libc switches to an older process creation API. */
  errno=0;
  int status=system("false");
  int code=errno;
  assert(WIFEXITED(status) && WEXITSTATUS(status)==1);
  lua_pushinteger(L,41);
  getfn(L,"execute");
  lua_pushliteral(L,"false");
  assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK);
  triple(L,0,code ? strerror(code) : "exit",code ? code : 1);
  lua_pop(L,1);
}

static int reads, writes;
static int date_get(lua_State *L) {
  static const char *const keys[]={"year","month","day","hour","min","sec","isdst"};
  assert(lua_gettop(L)==2 && reads<7 && !strcmp(lua_tostring(L,2),keys[reads]));
  assert(lua_checkstack(L,4096<<reads));
  lua_gc(L,LUA_GCCOLLECT);
  switch (++reads) {
    case 1: lua_pushliteral(L,"2000"); break;
    case 2: lua_pushinteger(L,2); break;
    case 3: lua_pushinteger(L,29); break;
    default: lua_pushnil(L);
  }
  return 1;
}

static int date_set(lua_State *L) {
  static const char *const keys[]={"year","month","day","hour","min","sec","yday","wday","isdst"};
  assert(lua_gettop(L)==3 && writes<9 && !strcmp(lua_tostring(L,2),keys[writes]));
  ++writes;
  lua_gc(L,LUA_GCCOLLECT);
  lua_rawset(L,1);
  return 0;
}

static int raise_table(lua_State *L) {
  lua_pushvalue(L,1);
  return lua_error(L);
}

static void callbacks(lua_State *L) {
  lua_newtable(L);
  lua_newtable(L);
  lua_pushcfunction(L,date_get); lua_setfield(L,2,"__index");
  lua_pushcfunction(L,date_set); lua_setfield(L,2,"__newindex");
  lua_pushliteral(L,"Calendar"); lua_setfield(L,2,"__name");
  assert(lua_setmetatable(L,1));
  lua_setglobal(L,"calendar");
  BAD("o.getenv(calendar)", "string expected, got Calendar");
  CHECK("local t=calendar; o.time(t); return t.year==2000 and t.month==2 and t.day==29 and "
        "t.hour==12 and t.min==0 and t.sec==0 and t.yday==60 and t.wday==3");
  assert(reads==7 && writes==9);
  for (int write=0; write<=1; ++write) {
    lua_newtable(L);
    if (write) {
      lua_pushinteger(L,2024); lua_setfield(L,1,"year");
      lua_pushinteger(L,5); lua_setfield(L,1,"month");
      lua_pushinteger(L,1); lua_setfield(L,1,"day");
    }
    lua_newtable(L);
    lua_pushcfunction(L,raise_table); lua_setfield(L,2,write ? "__newindex" : "__index");
    assert(lua_setmetatable(L,1));
    getfn(L,"time");
    lua_pushvalue(L,1);
    assert(lua_pcall(L,1,1,0)==LUA_ERRRUN && lua_rawequal(L,1,2));
    lua_settop(L,0);
  }
}

/* A child may only execute the fixed os.exit cases below.  Use its exit
 * code to check both status conversion and the optional state close. */
static int expect_closed;
static void verify_close(void) {
  if (expect_closed != (!mem.live && !mem.bytes)) _exit(250);
}
static void exit_checks(lua_State *L) {
  static const struct { const char *args; int status, close; } cases[] = {
    {"",0,0}, {"nil, 0",0,1}, {"true",0,0}, {"false, true",1,1},
    {"'23', true",23,1}, {"-2, false",254,0}, {"0x100000007",7,0},
  };
  for (unsigned i=0; i<sizeof cases/sizeof cases[0]; ++i) {
    assert(!fflush(NULL));
    pid_t pid=fork();
    assert(pid>=0);
    if (!pid) {
      char script[64];
      snprintf(script,sizeof script,"os.exit(%s)",cases[i].args);
      expect_closed=cases[i].close;
      if (atexit(verify_close) || luaL_loadstring(L,script)!=LUA_OK) _exit(251);
      (void)lua_pcall(L,0,0,0);
      _exit(252);
    }
    int status;
    assert(waitpid(pid,&status,0)==pid);
    assert(WIFEXITED(status) && WEXITSTATUS(status)==cases[i].status);
    ++exits;
  }
}

static int long_file_error(lua_State *L) {
  char name[2049];
  memset(name,'a',sizeof name-1); name[sizeof name-1]=0;
  errno=ENOENT;
  return luaL_fileresult(L,0,name);
}

static void allocations(void) {
  for (int test=0; test<4; ++test) {
    size_t step=1;
    for (;; ++step) {
      assert(step<=128);
      Ledger m={0};
      lua_State *L=lua_newstate(tracked_alloc,&m,502);
      assert(L);
      int nargs=0;
      char fmt[8194]="!";
      if (test==0) {
        lua_pushcfunction(L,luaopen_os);
      } else if (test==1 || test==2) {
        assert(luaopen_os(L)==1);
        lua_setglobal(L,LUA_OSLIBNAME);
        getfn(L,"date");
        for (int i=0; i<4096; ++i) memcpy(fmt+1+2*i,"%Y",2);
        lua_pushstring(L,test==1 ? fmt : "!*t");
        lua_pushinteger(L,0);
        nargs=2;
      } else {
        lua_pushcfunction(L,long_file_error);
      }
      m.fail_at=m.allocations+step;
      int rc=lua_pcall(L,nargs,LUA_MULTRET,0);
      m.fail_at=0;
      if (rc) {
        assert(rc==LUA_ERRMEM && lua_gettop(L)==1);
        assert(!strcmp(lua_tostring(L,-1),"not enough memory"));
        lua_pop(L,1);
        lua_gc(L,LUA_GCCOLLECT);
        lua_pushcfunction(L,luaopen_os);
        assert(lua_pcall(L,0,1,0)==LUA_OK && lua_istable(L,1));
      } else if (test==1) {
        size_t n;
        const char *s=lua_tolstring(L,1,&n);
        assert(s && n==4096*4);
        for (int i=0; i<4096; ++i) assert(!memcmp(s+4*i,"1970",4));
      } else if (test==3) {
        assert(lua_gettop(L)==3 && lua_isnil(L,1) && lua_tointeger(L,3)==ENOENT);
        const char *s=lua_tostring(L,2);
        assert(s && strlen(s)>2050 && !strcmp(s+2050,strerror(ENOENT)));
      } else {
        assert(lua_gettop(L)==1 && lua_istable(L,1));
      }
      lua_close(L);
      assert(!m.live && !m.bytes);
      if (!rc) break;
    }
    assert(step>1);
  }
}

int main(int argc, char **argv) {
  dump=argc==2 && !strcmp(argv[1],"--dump");
  char dir[]="target/oslib-XXXXXX";
  int cwd=open(".",O_RDONLY|O_DIRECTORY);
  assert(cwd>=0 && mkdtemp(dir) && !chdir(dir));
  lua_State *L=lua_newstate(tracked_alloc,&mem,2026);
  assert(L && luaopen_os(L)==1 && lua_gettop(L)==1 && lua_istable(L,1));
  lua_setglobal(L,LUA_OSLIBNAME);
  basic(L);
  dates(L);
  options(L);
  files(L);
  results(L);
  callbacks(L);
  exit_checks(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  allocations();
  assert(!fchdir(cwd) && !close(cwd) && !rmdir(dir));
  printf("os: %d checks, %d errors, %d dates, %d exits, 768 format bytes, 256 wait statuses, callbacks and OOM recovery OK\n",
         checks,errors,samples,exits);
}
