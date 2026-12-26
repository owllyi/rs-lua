#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static const char *names[]={"nil","boolean","userdata","number","string","table","function","userdata","thread","unknown"};
static const unsigned lens[]={3,7,8,6,6,5,8,8,6,7};

__attribute__((noinline,noipa))
static uint64_t kernel(const unsigned char *tags,uint32_t seed){
    uint64_t sum=0;
    for(unsigned i=0;i<4096;i++){
        unsigned t=tags[i]<9?tags[i]:9;
        unsigned n=lens[t];
        uint32_t h=seed^n;
        while(n) h^=(h<<5)+(h>>2)+(unsigned char)names[t][--n];
        sum+=h;
    }
    return sum;
}
int main(int argc,char **argv){
    if(argc!=4) return 1;
    uint32_t seed=strtoul(argv[1],NULL,10),x=seed;
    unsigned char tags[4096];
    for(int i=0;i<4096;i++){
        x=x*1664525u+1013904223u;
        tags[i]=!strcmp(argv[2],"fixed")?3:!strcmp(argv[2],"all")?x>>24:(x>>16)%9;
    }
    unsigned n=strtoul(argv[3],NULL,10);
    struct timespec a,b;
    uint64_t sum=0;
    clock_gettime(CLOCK_MONOTONIC,&a);
    for(unsigned i=0;i<n;i++) sum+=kernel(tags,seed);
    clock_gettime(CLOCK_MONOTONIC,&b);
    printf("%llu %lld\n",(unsigned long long)sum,(b.tv_sec-a.tv_sec)*1000000000LL+b.tv_nsec-a.tv_nsec);
}
