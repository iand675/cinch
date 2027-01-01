// Public ABI driver. One call builds a Cinch Bytes and returns its length or one byte.
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <inttypes.h>
extern int64_t cost_sample(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t);
static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}
static uint64_t state=38639;
static uint32_t random32(void) {
    state=state*6364136223846793005ULL+1;
    return state>>32;
}
typedef struct { int n,m; } Row;
static int size(Row r) { return r.n + (r.m<0 ? 0 : r.m+7); }
static int64_t sample(Row r, int alg, int v, int pos) {
    return cost_sample(alg, size(r), v, r.n, r.m, pos);
}
static void check(Row r, int alg, int v) {
    unsigned char hdr[]={0x78,0x56,0x34,0x12};
    if (sample(r,alg,v,-1)!=size(r)) abort();
    for (int i=0;i<size(r);i++) {
        int want=r.m<0?v:i<4?hdr[i]:i<4+r.n?v:i==4+r.n?46:
                 i<5+r.m+r.n?32:i==5+r.m+r.n?13:10;
        if(sample(r,alg,v,i)!=want) abort();
    }
}
static volatile uint64_t sink;
static uint64_t batch(Row r,int alg,int reps,int phase) {
    uint64_t sum=0;
    uint64_t start=now();
    for(int j=0;j<reps;j++){
        sum+=sample(r,alg,(phase+j)&255,-1);
    }
    uint64_t elapsed=now()-start;
    sink=sum;
    if(sum!=(uint64_t)size(r)*reps) abort();
    return elapsed;
}
int main(int argc,char **argv){
    if(argc>1) state=strtoull(argv[1],NULL,10);
    Row rows[256]; int count=0;
    while(count<256 && scanf("%d %d",&rows[count].n,&rows[count].m)==2){
        Row r=rows[count++];
        if(r.n<0 || r.n>8192 || r.m< -1 || r.m>8192) abort();
        for(int a=0;a<3;a++)for(int j=0;j<4;j++)check(r,a,j*85);
    }
    if(!count) abort();
    puts("round,n,m,alg,reps,cpu_ns");
    for(int round=-2;round<11;round++){
        for(int i=count-1;i>0;i--){
            int j=random32()%(i+1); Row t=rows[i];rows[i]=rows[j];rows[j]=t;
        }
        for(int k=0;k<count;k++){
            Row r=rows[k];
            int a=random32()%3, step=1+random32()%2;
            for(int j=0;j<3;j++,a=(a+step)%3){
                int reps=80+12000/(8+(a==0?size(r):a==1?size(r)/8:10));
                uint64_t t=batch(r,a,reps,round+2);
                if(round>=0)printf("%d,%d,%d,%d,%d,%"PRIu64"\n",round,r.n,r.m,a,reps,t);
            }
        }
    }
}
