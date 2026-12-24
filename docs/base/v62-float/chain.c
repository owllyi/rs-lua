#include <stdio.h>
#include <stdlib.h>
#include <time.h>
typedef void step(double*,unsigned,unsigned);
extern step gpr,xmm,regin,regboth;
int main(int argc,char **argv){
    step *variants[]={gpr,xmm,regin,regboth};
    if(argc!=3) return 1;
    unsigned k=atoi(argv[1]),mask=atoi(argv[2]),n=8000000;
    if(k>3 || (mask!=0 && mask!=3)) return 2;
    _Alignas(64) double a[4]={0};
    clock_t t=clock();
    variants[k](a,n,mask);
    double ns=(clock()-t)*1e9/CLOCKS_PER_SEC/n;
    for(unsigned i=0;i<4;i++) if(a[i]!=(i<=mask?n/(mask+1):0)) return 3;
    printf("%.6f\n",ns);
}
