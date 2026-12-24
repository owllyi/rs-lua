#include <stdint.h>
#include <stdio.h>
#include <time.h>
#include <stdlib.h>
typedef struct {uint64_t v,tag;} Slot;
enum {N=4096, REPS=1024};
static struct {uint64_t v[N]; uint32_t pad; unsigned char tag[N];} array;
static struct {uint32_t pad[3], size; void *data;} table={.size=N,.data=&array};
extern void replay(Slot *, const uint32_t *);
static const uint32_t sum[]={34+(3<<7)+(3<<16)+(2<<24),0,73+(3<<15)};
static const uint32_t get[]={12+(5<<7)+(4<<16)+(2<<24),34+(3<<7)+(3<<16)+(5<<24),0,73+(4<<15)};
int main(int argc,char **argv){
    if(argc!=2) return 2;
    int read=atoi(argv[1]);
    for(int i=0;i<N;i++){array.v[i]=i+1;array.tag[i]=3;}
    Slot slots[6]={{0,3},{1,3},{1,3},{0,3},{(uintptr_t)&table,0x45},{0,3}};
    clock_t start=clock();
    for(int i=0;i<REPS;i++){
        slots[0].v=N-1; slots[2].v=1;
        replay(slots,read?get:sum);
        if(slots[2].v!=N || slots[0].v || slots[3].v!=(uint64_t)(i+1)*N*(N+1)/2) return 3;
    }
    printf("%.6f\n",1e3*(clock()-start)/CLOCKS_PER_SEC);
}
