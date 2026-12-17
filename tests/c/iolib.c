#define _GNU_SOURCE
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <sys/wait.h>
#include <unistd.h>

static int dump, checks, errors, nums, blocks;
static const char pipe_command[]="printf 'pipe-line\\n'";

#ifdef __GLIBC__
/* Route libc's anonymous file API to an unlinked temporary file in the
 * test directory. The library under test still calls the real ABI. */
static int temp_calls, temp_fail;
static FILE *local_temp(void) {
  ++temp_calls;
  if (temp_fail) { errno=EMFILE; return NULL; }
  char path[]="temp-XXXXXX";
  int fd=mkstemp(path);
  assert(fd>=0 && !unlink(path));
  FILE *f=fdopen(fd,"w+b");
  assert(f);
  return f;
}
#ifndef __USE_FILE_OFFSET64
FILE *tmpfile(void) { return local_temp(); }
#endif
FILE *tmpfile64(void) { return local_temp(); }
#endif

static void getfn(lua_State *L, const char *name) {
  assert(lua_getglobal(L,LUA_IOLIBNAME)==LUA_TTABLE);
  assert(lua_getfield(L,-1,name)==LUA_TFUNCTION);
  lua_remove(L,-2);
}

static void method(lua_State *L, int index, const char *name) {
  assert(index>0 && lua_getfield(L,index,name)==LUA_TFUNCTION);
  lua_pushvalue(L,index);
}

static void call(lua_State *L, int nargs, int wanted) {
  int rc=lua_pcall(L,nargs,wanted,0);
  if (rc) fprintf(stderr,"unexpected error %d: %s\n",rc,lua_tostring(L,-1));
  assert(rc==LUA_OK);
}

static void open_file(lua_State *L, const char *name, const char *mode) {
  getfn(L,"open");
  lua_pushstring(L,name);
  lua_pushstring(L,mode);
  call(L,2,LUA_MULTRET);
  assert(lua_type(L,-1)==LUA_TUSERDATA);
}

static void close_file(lua_State *L, int index) {
  int n=lua_gettop(L);
  method(L,index,"close"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==n+1 && lua_isboolean(L,-1) && lua_toboolean(L,-1));
  lua_pop(L,1);
}

static void bytes(lua_State *L, int index, const char *data, size_t len) {
  assert(lua_type(L,index)==LUA_TSTRING);
  size_t n;
  const char *s=lua_tolstring(L,index,&n);
  assert(n==len && !memcmp(s,data,len));
}

static void run(lua_State *L, const char *src, const char *reason) {
  assert(!lua_gettop(L));
  int rc=luaL_loadbufferx(L,src,strlen(src),"=iolib","t");
  if (rc) fprintf(stderr,"load %s: %s\n",src,lua_tostring(L,-1));
  assert(rc==LUA_OK);
  rc=lua_pcall(L,0,LUA_MULTRET,0);
  if (reason) {
    if (rc!=LUA_ERRRUN || !lua_isstring(L,-1) || !strstr(lua_tostring(L,-1),reason))
      fprintf(stderr,"%s: expected '%s', got %s\n",src,reason,rc ? lua_tostring(L,-1) : "success");
    assert(rc==LUA_ERRRUN && lua_gettop(L)==1 && lua_isstring(L,-1));
    assert(strstr(lua_tostring(L,1),reason));
    if (dump) printf("error %s\n",lua_tostring(L,1));
    ++errors;
  } else {
    if (rc || lua_gettop(L)!=1 || !lua_toboolean(L,1))
      fprintf(stderr,"%s: %s\n",src,rc ? lua_tostring(L,-1) : "false");
    assert(rc==LUA_OK && lua_gettop(L)==1 && lua_isboolean(L,1) && lua_toboolean(L,1));
    ++checks;
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
}
#define CHECK(src) run(L,"local i=io; " src,NULL)
#define BAD(src,msg) run(L,"local i=io; return " src,msg)

static void streams(lua_State *L) {
  CHECK("return i.input()==i.stdin and i.output()==i.stdout and i.output(nil)==i.stdout");
  CHECK("return i.type(nil)==nil and i.type({})==nil and i.type(i)==nil and "
        "i.type(i.stdin)=='file' and i.type(i.stdout)=='file' and i.type(i.stderr)=='file'");
  CHECK("local ok,msg=i.close(); return ok==nil and msg=='cannot close standard file' "
        "and i.type(i.stdout)=='file'");
  CHECK("local ok,msg=i.stderr:close(); return ok==nil and msg=='cannot close standard file' "
        "and i.type(i.stderr)=='file' and i.write()==i.stdout");
  CHECK("local ok,msg=i.stdin:close(); return ok==nil and msg=='cannot close standard file' "
        "and i.type(i.stdin)=='file'");
  FILE *stds[]={stdin,stdout,stderr};
  const char *names[]={"stdin","stdout","stderr"};
  assert(lua_getglobal(L,"io")==LUA_TTABLE);
  for (int k=0;k<3;++k) {
    assert(lua_getfield(L,1,names[k])==LUA_TUSERDATA);
    assert(lua_rawlen(L,2)==sizeof(luaL_Stream));
    luaL_Stream *p=luaL_checkudata(L,2,LUA_FILEHANDLE);
    assert((void *)p==lua_touserdata(L,2) && p->f==stds[k] && p->closef);
    assert(lua_getiuservalue(L,2,1)==LUA_TNONE && lua_isnil(L,3));
    lua_pop(L,1);
    assert(lua_getmetatable(L,2));
    luaL_getmetatable(L,LUA_FILEHANDLE);
    assert(lua_rawequal(L,3,4));
    lua_pop(L,1);
    lua_getfield(L,3,"__name");
    assert(!strcmp(lua_tostring(L,4),LUA_FILEHANDLE));
    lua_pop(L,1);
    assert(lua_getfield(L,3,"__gc")==LUA_TFUNCTION);
    assert(lua_getfield(L,3,"__close")==LUA_TFUNCTION && lua_rawequal(L,4,5));
    lua_pop(L,2);
    assert(lua_getfield(L,3,"__tostring")==LUA_TFUNCTION);
    lua_pushvalue(L,2); call(L,1,1);
    char expected[64];
    snprintf(expected,sizeof expected,"file (%p)",(void *)stds[k]);
    assert(!strcmp(lua_tostring(L,4),expected));
    if (k<2) {
      assert(lua_getfield(L,LUA_REGISTRYINDEX,k ? "_IO_output" : "_IO_input")==LUA_TUSERDATA);
      assert(lua_rawequal(L,2,5));
    }
    lua_settop(L,1);
  }
  lua_settop(L,0);
  BAD("i.type()", "value expected");
  BAD("i.close(nil)", "FILE* expected, got nil");
  BAD("i.open(false)", "string expected, got boolean");
  BAD("i.output({})", "FILE* expected, got table");
  BAD("i.open('unused','')", "invalid mode");
  BAD("i.open('unused','rb+')", "invalid mode");
  BAD("i.open('unused','r++')", "invalid mode");
  BAD("i.open('unused','wt')", "invalid mode");
  BAD("i.open('unused','br')", "invalid mode");
  BAD("i.popen('printf','rb')", "invalid mode");
  BAD("i.input('missing')", "cannot open file 'missing'");
  BAD("i.lines('missing')", "cannot open file 'missing'");
  BAD("i.output('missing/path')", "cannot open file 'missing/path'");
}

static void text(lua_State *L) {
  CHECK("local f=i.open('data','w+b'); return f:setvbuf('full',512) and f:write()==f "
        "and f:write('first\\n\\r',7,1.0,-0.0,'\\0\\255')==f and f:flush() "
        "and f:seek('set')==0 and f:read(0)=='' and f:read(2)=='fi' "
        "and f:read('*L')=='rst\\n' and f:read('*a')=='\\r71.0-0.0\\0\\255' "
        "and f:read(0)==nil and f:read()==nil and f:read('a')=='' and f:close()");
  CHECK("local f=i.open('data','a+bb'); local n=f:seek('end'); "
        "return f:write('tail')==f and f:seek('cur')==n+4 and f:seek('end','-4')==n "
        "and f:read('line')=='tail' and i.close(f)");
  CHECK("local f=i.open('data\\0ignored','r\\0+'); local a,b,c,d=f:read('l',2,'a',3); "
        "return a=='first' and b=='\\r7' and c=='1.0-0.0\\0\\255tail' and d==nil "
        "and f:seek()==21 and f:close() and tostring(f)=='file (closed)' and i.type(f)=='closed file'");
  CHECK("local f=i.open('data','rb'); return f:setvbuf('no') and f:read(1.0)=='f' and f:close()");
  CHECK("local f=i.open('data','r'); return f:setvbuf('line',0) and f:read('*l')=='first' and f:close()");
  CHECK("local t=i.open(123,'w'); t:write(10,':',0xffffffffffffffff); t:close(); "
        "t=i.open('123'); return t:read('all')=='10:-1' and t:close()");
  CHECK("local f=i.output('defaults'); return i.output()==f and i.write('ab\\n','xyz')==f "
        "and i.flush() and i.close() and i.type(i.output())=='closed file'");
  BAD("i.write('x')", "default output file is closed");
  BAD("i.flush()", "default output file is closed");
  BAD("i.close()", "attempt to use a closed file");
  CHECK("local f=i.input('defaults'); local a,b,c=i.read('L',1,20); "
        "return i.output(i.stdout)==i.stdout and i.input()==f and a=='ab\\n' and b=='x' "
        "and c=='yz' and i.read()==nil and f:close()");
  BAD("i.read()", "default input file is closed");
  BAD("i.lines()", "attempt to use a closed file");
  CHECK("local f=i.open('defaults','r'); i.input(f); local iter=i.lines(nil,'*l'); "
        "return iter()=='ab' and iter()=='xyz' and iter()==nil and i.type(f)=='file' "
        "and i.input(i.stdin)==i.stdin and f:close()");
  CHECK("saved=i.open('data','r+'); return i.type(saved)=='file'");
  BAD("saved:read(1.5)", "number has no integer representation");
  BAD("saved:read(-1)", "resulting string too large");
  BAD("saved:read('')", "invalid format");
  BAD("saved:read('*')", "invalid format");
  BAD("saved:read('12')", "invalid format");
  BAD("saved:read(false)", "string expected, got boolean");
  BAD("saved:write({})", "string expected, got table");
  BAD("saved:seek('begin',0)", "invalid option 'begin'");
  BAD("saved:seek(nil,1.25)", "number has no integer representation");
  BAD("saved:setvbuf('bad')", "invalid option 'bad'");
  BAD("saved:setvbuf()", "string expected, got no value");
  CHECK("local mt=getmetatable(saved); mt.__close(saved); mt.__gc(saved); "
        "return i.type(saved)=='closed file' and tostring(saved)=='file (closed)'");
  BAD("saved:read()", "attempt to use a closed file");
  BAD("saved:write()", "attempt to use a closed file");
  BAD("saved:seek()", "attempt to use a closed file");
  BAD("saved:flush()", "attempt to use a closed file");
  BAD("saved:lines()", "attempt to use a closed file");
  BAD("saved:close()", "attempt to use a closed file");
  BAD("i.input(saved)", "attempt to use a closed file");
  CHECK("saved=nil; return true");
}

static void iterators(lua_State *L) {
  CHECK("local f=i.open('lines','w'); f:write('a\\n\\nbb\\nlast'); return f:close()");
  CHECK("local gen,state,control,f=i.lines('lines','L'); "
        "return state==nil and control==nil and i.type(f)=='file' "
        "and gen()=='a\\n' and gen()=='\\n' and gen()=='bb\\n' and gen()=='last' "
        "and gen()==nil and i.type(f)=='closed file'");
  CHECK("local f=i.open('lines'); local gen=f:lines(); return gen()=='a' and gen()=='' "
        "and gen()=='bb' and gen()=='last' and gen()==nil and f:seek('set')==0 "
        "and gen()=='a' and f:close()");
  CHECK("local t=''; for line in i.lines('lines') do t=t..'['..line..']' end "
        "return t=='[a][][bb][last]'");
  CHECK("local f=i.open('nums','w+'); f:write('1 2\\n3'); f:seek('set'); "
        "local g=f:lines('*n','n'); local a,b=g(); local c,d=g(); "
        "return a==1 and b==2 and c==3 and d==nil and g()==nil and f:close()");
  CHECK("local f=i.open('nums'); dead=f:lines(); return f:close()");
  BAD("dead()", "file is already closed");
  CHECK("dead=nil; return true");
  getfn(L,"lines");
  lua_pushliteral(L,"lines"); lua_pushliteral(L,"l"); lua_pushinteger(L,1);
  call(L,3,LUA_MULTRET);
  assert(lua_gettop(L)==4 && lua_isfunction(L,1) && lua_isnil(L,2) && lua_isnil(L,3));
  assert(lua_getupvalue(L,1,1) && lua_rawequal(L,4,5));
  assert(lua_getupvalue(L,1,2) && lua_tointeger(L,6)==2);
  assert(lua_getupvalue(L,1,3) && lua_isboolean(L,7) && lua_toboolean(L,7));
  assert(lua_getupvalue(L,1,4) && !strcmp(lua_tostring(L,8),"l"));
  assert(lua_getupvalue(L,1,5) && lua_tointeger(L,9)==1);
  assert(!lua_getupvalue(L,1,6));
  lua_settop(L,4);
  lua_pushvalue(L,1); call(L,0,LUA_MULTRET);
  assert(lua_gettop(L)==6);
  bytes(L,5,"a",1); bytes(L,6,"\n",1);
  close_file(L,4);
  lua_settop(L,0);
  assert(lua_checkstack(L,512));
  open_file(L,"lines","r");
  method(L,1,"lines");
  for (int n=0;n<250;++n) lua_pushinteger(L,0);
  call(L,251,LUA_MULTRET);
  assert(lua_gettop(L)==2 && lua_isfunction(L,2));
  lua_pushvalue(L,2); call(L,0,LUA_MULTRET);
  assert(lua_gettop(L)==252);
  for (int k=3;k<=252;++k) bytes(L,k,"",0);
  lua_settop(L,1);
  method(L,1,"lines");
  for (int n=0;n<251;++n) lua_pushinteger(L,0);
  assert(lua_pcall(L,252,LUA_MULTRET,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,2),"too many arguments"));
  lua_pop(L,1);
  close_file(L,1);
  lua_settop(L,0);
}

static void save(const char *path, const char *data, size_t n) {
  FILE *f=fopen(path,"wb");
  assert(f && fwrite(data,1,n,f)==n && !fclose(f));
}

static void number(lua_State *L, const char *data, size_t n) {
  save("number",data,n);
  open_file(L,"number","rb");
  method(L,1,"read");
  lua_pushliteral(L,"*n");
  call(L,2,LUA_MULTRET);
  assert(lua_gettop(L)==2 && (lua_isnil(L,2) || lua_type(L,2)==LUA_TNUMBER));
  method(L,1,"seek");
  call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==3 && lua_isinteger(L,3));
  size_t pos=(size_t)lua_tointeger(L,3);
  assert(pos<=n);
  method(L,1,"read"); lua_pushliteral(L,"a"); call(L,2,1);
  bytes(L,4,data+pos,n-pos);
  if (dump) {
    printf("number %d %zu ",nums,pos);
    if (lua_isnil(L,2)) puts("nil");
    else if (lua_isinteger(L,2)) printf("i%lld\n",(long long)lua_tointeger(L,2));
    else printf("f%a\n",lua_tonumber(L,2));
  }
  close_file(L,1);
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
  ++nums;
}

static void numbers(lua_State *L) {
  static const char *const cases[]={""," ","x","+",".","-.",".e10","0","-0","-0.0","+.25E-3x",
    "9.0","  +42!","\n\v\f-92.3e+11end","1e","1e-","-05e++2","4.3.2","1+-5","nan","inf",
    "0xe","0x","0xg","0x.p","0x.9","0XABcdP-1x","0x1.8p+1.","0xff.0+","0x10p","0x1p-",
    "-0x1p-1074","0xffffffffffffffff","0x10000000000000000","9223372036854775807",
    "9223372036854775808","-9223372036854775808","-9223372036854775809",
    "0.000001e9999999","2.345e-9000","-0.000e+101","-0x01.7fp200tail"};
  for (size_t i=0;i<sizeof cases/sizeof cases[0];++i)
    number(L,cases[i],strlen(cases[i]));
  number(L,"10\0after",8);
  number(L,"\xff" "123",4);
  char longnum[207];
  memset(longnum,'1',sizeof longnum);
  for (size_t n=198;n<=202;++n) number(L,longnum,n);
  longnum[200]='e'; longnum[201]='0';
  number(L,longnum,sizeof longnum);
  longnum[200]='.';
  number(L,longnum,sizeof longnum);
}

static void read_blocks(lua_State *L) {
  static const size_t sizes[]={0,1,1023,1024,1025,2047,2048,8192,65539};
  char data[65541];
  for (size_t i=0;i<sizeof data;++i)
    data[i]=(char)(i%7==1 ? 0 : i%11==4 ? 255 : 'A'+(i%26));
  for (size_t i=0;i<sizeof sizes/sizeof sizes[0];++i) {
    size_t n=sizes[i];
    char last=data[n];
    data[n]='\n';
    save("blob",data,n+1);
    open_file(L,"blob","rb");
    for (int keep=0;keep<=1;++keep) {
      method(L,1,"seek"); lua_pushliteral(L,"set"); call(L,2,0);
      method(L,1,"read");
      lua_pushstring(L,keep ? "L" : "l");
      lua_pushinteger(L,0);
      lua_pushliteral(L,"a");
      call(L,4,LUA_MULTRET);
      assert(lua_gettop(L)==3 && lua_isnil(L,3)); /* stops at first failure */
      bytes(L,2,data,n+keep);
      lua_settop(L,1);
    }
    method(L,1,"seek"); lua_pushliteral(L,"set"); call(L,2,0);
    method(L,1,"read"); lua_pushinteger(L,(lua_Integer)n+200); call(L,2,1);
    bytes(L,2,data,n+1);
    method(L,1,"seek"); lua_pushliteral(L,"set"); call(L,2,0);
    method(L,1,"read"); lua_pushliteral(L,"a"); call(L,2,1);
    bytes(L,3,data,n+1);
    method(L,1,"read"); lua_pushliteral(L,"a"); call(L,2,1);
    bytes(L,4,"",0);
    close_file(L,1);
    lua_settop(L,0);
    lua_gc(L,LUA_GCCOLLECT);
    data[n]=last;
    ++blocks;
  }
}

static void failed(lua_State *L, int index, int code, const char *filename) {
  assert(lua_isnil(L,index) && lua_type(L,index+1)==LUA_TSTRING);
  assert(lua_isinteger(L,index+2) && lua_tointeger(L,index+2)==code);
  char message[512];
  if (filename) snprintf(message,sizeof message,"%s: %s",filename,strerror(code));
  else snprintf(message,sizeof message,"%s",strerror(code));
  assert(!strcmp(lua_tostring(L,index+1),message));
  if (dump) printf("failure %s %d\n",lua_tostring(L,index+1),code);
}

static void file_errors(lua_State *L) {
  getfn(L,"open"); lua_pushliteral(L,"missing"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==3);
  failed(L,1,ENOENT,"missing");
  lua_settop(L,0);
  open_file(L,"data","rb");
  method(L,1,"seek"); lua_pushliteral(L,"set"); lua_pushinteger(L,-1);
  call(L,3,LUA_MULTRET);
  assert(lua_gettop(L)==4);
  failed(L,2,EINVAL,NULL);
  lua_settop(L,1);
  method(L,1,"write"); lua_pushliteral(L,"abc"); call(L,2,LUA_MULTRET);
  assert(lua_gettop(L)==5 && lua_isinteger(L,5) && lua_tointeger(L,5)==0);
  failed(L,2,EBADF,NULL);
  lua_settop(L,1);
  close_file(L,1);
  lua_settop(L,0);
  open_file(L,"write-only","w");
  method(L,1,"read"); lua_pushliteral(L,"a"); call(L,2,LUA_MULTRET);
  assert(lua_gettop(L)==4);
  failed(L,2,EBADF,NULL);
  lua_settop(L,1);
  method(L,1,"lines"); call(L,1,1);
  assert(lua_pcall(L,0,LUA_MULTRET,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,2),strerror(EBADF)));
  lua_settop(L,1);
  close_file(L,1);
  lua_settop(L,0);
}

static void temporary(lua_State *L) {
#ifdef __GLIBC__
  CHECK("local f=i.tmpfile(); return i.type(f)=='file' and f:write('test')==f "
        "and f:seek('set')==0 and f:read('a')=='test' and f:close()");
  temp_fail=1;
  getfn(L,"tmpfile"); call(L,0,LUA_MULTRET);
  assert(temp_calls==2 && lua_gettop(L)==3);
  failed(L,1,EMFILE,NULL);
  lua_settop(L,0);
  temp_fail=0;
#endif
  /* The only command passed to popen is the fixed, side-effect-free printf. */
  getfn(L,"popen"); lua_pushstring(L,pipe_command); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==1 && lua_isuserdata(L,1));
  method(L,1,"seek"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==4);
  failed(L,2,ESPIPE,NULL);
  lua_settop(L,1);
  method(L,1,"read"); lua_pushliteral(L,"L"); call(L,2,1);
  bytes(L,2,"pipe-line\n",10);
  lua_settop(L,1);
  method(L,1,"close"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==4 && lua_isboolean(L,2) && lua_toboolean(L,2));
  assert(!strcmp(lua_tostring(L,3),"exit") && lua_isinteger(L,4) && !lua_tointeger(L,4));
  lua_settop(L,0);
}

/* Emulate a C extension that adds private fields after luaL_Stream. */
typedef struct {
  luaL_Stream stream;
  int marker, throws;
  size_t used;
} Foreign;
static int closed;
static int foreign_close(lua_State *L) {
  Foreign *p=luaL_checkudata(L,1,LUA_FILEHANDLE);
  assert(p->marker==2026 && !p->stream.closef);
  ++closed;
  assert(lua_checkstack(L,32768));
  lua_gc(L,LUA_GCCOLLECT);
  assert(p==lua_touserdata(L,1));
  assert(!fclose(p->stream.f));
  if (p->throws) {
    lua_pushvalue(L,1);
    return lua_error(L);
  }
  lua_pushliteral(L,"custom");
  lua_pushinteger(L,p->marker);
  return 2;
}

static Foreign *foreign(lua_State *L) {
  Foreign *p=lua_newuserdatauv(L,sizeof *p,0);
  *p=(Foreign){.stream={.f=NULL,.closef=foreign_close},.marker=2026};
  luaL_setmetatable(L,LUA_FILEHANDLE);
  return p;
}

#ifdef __GLIBC__
static ssize_t failed_write(void *ud, const char *s, size_t n) {
  (void)ud; (void)s; (void)n;
  errno=EIO;
  return -1;
}
static int failed_close(void *ud) {
  int *called=ud;
  ++*called;
  errno=EIO;
  return -1;
}
static ssize_t limited_write(void *ud, const char *s, size_t n) {
  Foreign *p=ud;
  (void)s;
  size_t used=n<5-p->used ? n : 5-p->used;
  if (used<n) errno=ENOSPC;
  p->used+=used;
  return (ssize_t)used;
}
#endif

static void extensions(lua_State *L) {
  for (int throws=0;throws<=1;++throws) {
    Foreign *p=foreign(L);
    p->throws=throws;
    p->stream.f=fopen("data","rb");
    assert(p->stream.f);
    getfn(L,"type"); lua_pushvalue(L,1); call(L,1,1);
    bytes(L,2,"file",4);
    lua_pop(L,1);
    method(L,1,"read"); lua_pushliteral(L,"l"); call(L,2,1);
    bytes(L,2,"first",5);
    lua_pop(L,1);
    getfn(L,"close"); lua_pushvalue(L,1);
    int rc=lua_pcall(L,1,LUA_MULTRET,0);
    assert(!p->stream.closef && closed==throws+1);
    if (throws) {
      assert(rc==LUA_ERRRUN && lua_gettop(L)==2 && lua_rawequal(L,1,2));
    } else {
      assert(rc==LUA_OK && lua_gettop(L)==3 && lua_tointeger(L,3)==2026);
      bytes(L,2,"custom",6);
    }
    lua_settop(L,1);
    getfn(L,"type"); lua_pushvalue(L,1); call(L,1,1);
    bytes(L,2,"closed file",11);
    lua_settop(L,0);
    lua_gc(L,LUA_GCCOLLECT);
  }
#ifdef __GLIBC__
  Foreign *p=foreign(L);
  p->stream.f=fopencookie(p,"w",(cookie_io_functions_t){.write=limited_write});
  assert(p->stream.f && !setvbuf(p->stream.f,NULL,_IONBF,0));
  method(L,1,"write");
  lua_pushliteral(L,"abc"); lua_pushliteral(L,"defgh"); lua_pushliteral(L,"unwritten");
  call(L,4,LUA_MULTRET);
  assert(lua_gettop(L)==5 && p->used==5);
  failed(L,2,ENOSPC,NULL);
  assert(lua_isinteger(L,5) && lua_tointeger(L,5)==5);
  lua_settop(L,1);
  method(L,1,"close"); call(L,1,0);
  assert(closed==3);
  lua_settop(L,0);

  /* Keep Lua's own closef but use a FILE that reports two host errors. */
  int called=0;
  open_file(L,"data","rb");
  luaL_Stream *q=luaL_checkudata(L,1,LUA_FILEHANDLE);
  assert(!fclose(q->f));
  q->f=fopencookie(&called,"w",(cookie_io_functions_t){.write=failed_write,.close=failed_close});
  char storage[256];
  assert(q->f && !setvbuf(q->f,storage,_IOFBF,sizeof storage) && fputc('a',q->f)=='a');
  method(L,1,"flush"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==4);
  failed(L,2,EIO,NULL);
  lua_settop(L,1);
  method(L,1,"close"); call(L,1,LUA_MULTRET);
  assert(lua_gettop(L)==4 && called==1 && !q->closef);
  failed(L,2,EIO,NULL);
  lua_settop(L,1);
  method(L,1,"close");
  assert(lua_pcall(L,1,0,0)==LUA_ERRRUN && called==1);
  assert(strstr(lua_tostring(L,-1),"attempt to use a closed file"));
  lua_settop(L,0);
#endif
}

static void verify_file(const char *name, const char *expected) {
  char buf[128];
  FILE *f=fopen(name,"rb");
  assert(f && fread(buf,1,sizeof buf,f)==strlen(expected));
  assert(!memcmp(buf,expected,strlen(expected)) && !fclose(f));
}

/* Only the child redirects stdin, stdout and stderr, all to local files. */
static void standard_io(void) {
  save("standard-in","input\n",6);
  assert(!fflush(NULL));
  pid_t child=fork();
  assert(child>=0);
  if (child==0) {
    if (!freopen("standard-in","rb",stdin) || !freopen("standard-out","wb",stdout) ||
        !freopen("standard-err","wb",stderr)) _exit(2);
    lua_State *L=luaL_newstate();
    if (!L || luaopen_io(L)!=1) _exit(3);
    lua_setglobal(L,LUA_IOLIBNAME);
    const char *script="local a,b=io.read(1,'a'); return io.write(a,b,42)==io.stdout and "
                       "io.flush() and io.stderr:write('diagnostic')==io.stderr and io.stderr:flush()";
    if (luaL_loadstring(L,script) || lua_pcall(L,0,1,0) || !lua_toboolean(L,-1)) _exit(4);
    lua_close(L);
    _exit(0);
  }
  int status;
  assert(waitpid(child,&status,0)==child && WIFEXITED(status) && WEXITSTATUS(status)==0);
  verify_file("standard-out","input\n42");
  verify_file("standard-err","diagnostic");
}

static int available_fd(void) {
  int fd=open("data",O_RDONLY);
  assert(fd>=0 && !close(fd));
  return fd;
}

/* Fail each successive host allocation until that operation completes.
 * A newly opened io.lines file can fail to acquire its iterator closure. */
static void allocations(void) {
  int next=available_fd();
  for (int test=0;test<6;++test) {
    size_t step=1;
    for (;;++step) {
      assert(step<128);
      Ledger mem={0};
      lua_State *L=lua_newstate(tracked_alloc,&mem,2026);
      assert(L && lua_checkstack(L,512));
      int nargs=0, base=0;
      if (!test) {
        lua_pushcfunction(L,luaopen_io);
      } else {
        assert(luaopen_io(L)==1);
        lua_setglobal(L,LUA_IOLIBNAME);
        if (test<=3) {
          open_file(L,"blob","rb");
          base=1;
          method(L,1,"read");
          if (test==3) lua_pushinteger(L,70000);
          else lua_pushstring(L,test==1 ? "a" : "L");
          nargs=2;
        } else {
          getfn(L,test==4 ? "lines" : "open");
          lua_pushliteral(L,"data");
          nargs=1;
        }
      }
      mem.fail_at=mem.allocations+step;
      int rc=lua_pcall(L,nargs,LUA_MULTRET,0);
      mem.fail_at=0;
      if (rc) {
        assert(rc==LUA_ERRMEM && lua_gettop(L)==base+1);
        assert(!strcmp(lua_tostring(L,-1),"not enough memory"));
        lua_pop(L,1);
        lua_gc(L,LUA_GCCOLLECT);
        if (base) close_file(L,1);
        lua_settop(L,0);
        lua_pushcfunction(L,luaopen_io);
        call(L,0,1);
        assert(lua_istable(L,1));
      } else if (!test) {
        assert(lua_istable(L,1));
      } else if (base) {
        assert(lua_gettop(L)==2 && lua_rawlen(L,2)==65540);
        close_file(L,1);
      } else {
        int file=test==4 ? 4 : 1;
        assert(lua_gettop(L)==file && lua_isuserdata(L,file));
        close_file(L,file);
      }
      lua_close(L);
      assert(!mem.live && !mem.bytes && available_fd()==next);
      if (!rc) break;
    }
    assert(step>1);
  }
}

int main(int argc, char **argv) {
  dump=argc==2 && !strcmp(argv[1],"--dump");
  char dir[]="target/iolib-XXXXXX";
  int cwd=open(".",O_RDONLY|O_DIRECTORY);
  assert(cwd>=0 && mkdtemp(dir) && !chdir(dir));
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,2026);
  assert(L);
  luaL_requiref(L,LUA_GNAME,luaopen_base,1); lua_pop(L,1);
  luaL_openselectedlibs(L,0,LUA_IOLIBK);
  assert(lua_getfield(L,LUA_REGISTRYINDEX,LUA_PRELOAD_TABLE)==LUA_TTABLE);
  assert(lua_getfield(L,1,LUA_IOLIBNAME)==LUA_TFUNCTION && lua_tocfunction(L,2)==luaopen_io);
  assert(lua_getglobal(L,LUA_IOLIBNAME)==LUA_TNIL);
  lua_settop(L,0);
  luaL_openselectedlibs(L,LUA_IOLIBK,0);
  assert(lua_getglobal(L,LUA_IOLIBNAME)==LUA_TTABLE);
  luaL_requiref(L,LUA_IOLIBNAME,luaopen_io,1);
  assert(lua_rawequal(L,1,2));
  lua_settop(L,0);
  streams(L);
  text(L);
  iterators(L);
  numbers(L);
  read_blocks(L);
  file_errors(L);
  temporary(L);
  extensions(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  standard_io();
  allocations();
  const char *files[]={"data","123","defaults","lines","nums","number","blob","write-only",
                       "standard-in","standard-out","standard-err"};
  for (size_t i=0;i<sizeof files/sizeof files[0];++i) assert(!unlink(files[i]));
  assert(!fchdir(cwd) && !close(cwd) && !rmdir(dir));
  printf("io: %d checks, %d errors, %d numerals, %d block sizes, streams, closef and OOM recovery OK\n",
         checks,errors,nums,blocks);
}
