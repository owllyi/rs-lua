#include <stdio.h>
#include "lstate.h"
int main(void) {
    printf("CallInfo %zu StackValue %zu TValue %zu Table %zu Node %zu\n",
           sizeof(CallInfo), sizeof(StackValue), sizeof(TValue), sizeof(Table), sizeof(Node));
    return 0;
}
