#include <stdlib.h>
#include <stdio.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
static void *alloc(void *u,void *p,size_t old,size_t n){
 (void)u;(void)old;if(n)return realloc(p,n);free(p);return NULL;
}
int main(int argc,char **argv){
 if(argc!=2)return 1;
 lua_State *L=lua_newstate(alloc,NULL,strtoul(argv[1],NULL,10));
 if(!L)return 2;
 luaL_openlibs(L);
 int rc=luaL_dofile(L,NULL);
 if(rc)fprintf(stderr,"%s\n",lua_tostring(L,-1));
 lua_close(L);return rc;
}
