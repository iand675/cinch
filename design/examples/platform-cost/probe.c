// POSIX x86-64/Linux pilot, linked with the Cinch recurrence workers.
// Memory kernels and IO controls are C. No PMU or elevated access needed.
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <fcntl.h>
#include <time.h>
#include <string.h>
#include <unistd.h>
#include <sys/syscall.h>

typedef uint64_t U;
typedef int64_t (*worker)(int64_t,int64_t);
#define DECL(k) extern int64_t pipeline_##k(int64_t,int64_t)
DECL(1); DECL(2); DECL(3); DECL(4); DECL(6); DECL(8);
static worker work[]={0,pipeline_1,pipeline_2,pipeline_3,pipeline_4,0,pipeline_6,0,pipeline_8};
static volatile U sink;
static U seed=1234567;
static unsigned random32(void){ seed=seed*6364136223846793005ULL+1;return seed>>32; }
static void shuffle(size_t *a,size_t n){
    for(size_t i=n-1;i>0;i--){size_t j=random32()%(i+1),t=a[i];a[i]=a[j];a[j]=t;}
}
static U ns(clockid_t clock){
    struct timespec t;
    if(clock_gettime(clock,&t)) abort();
    return (U)t.tv_sec*1000000000+t.tv_nsec;
}
#define START U w0=ns(CLOCK_MONOTONIC),c0=ns(CLOCK_THREAD_CPUTIME_ID)
#define SAVE(test,bytes,arg,count) do { \
    U dc=ns(CLOCK_THREAD_CPUTIME_ID)-c0,dw=ns(CLOCK_MONOTONIC)-w0;\
    if(r>=0)printf("%s,%zu,%zu,%d,%zu,%llu,%llu\n",test,(size_t)(bytes),(size_t)(arg),r,\
      (size_t)(count),(unsigned long long)dc,(unsigned long long)dw); }while(0)
static void compute(void){
    size_t ks[]={1,2,3,4,6,8};
    for(int r=-2;r<11;r++){
        shuffle(ks,6);
        for(int i=0;i<6;i++){
            int k=ks[i], n=2400000/k;
            U ref=0;
            for(int j=0;j<k;j++){
                U x=51+j;
                for(int l=0;l<29;l++)x=x*x+j+1;
                ref+=x;
            }
            if((U)work[k](29,51)!=ref)abort();
            START;
            sink=(U)work[k](n,51+r);
            SAVE("pipeline",0,k,k*n);
        }
    }
}

typedef struct Node { struct Node *next; } Node;
// k disjoint cycles over one permutation. One node per cache line.
// Each loop has a fixed dependency graph. Check closure of every cycle.
static void chase(unsigned char *base,size_t *order,size_t line,size_t n,int k,int r){
    size_t len=n/k,steps=len*(1+(262144-1)/n);
    Node *x[8];
    for(int j=0;j<k;j++) {
        x[j]=(Node*)(base+line*order[j*len]);
        Node *a=x[j];
        for(size_t i=1;i<len;i++){
            Node *b=(Node*)(base+line*order[j*len+i]);
            a->next=b;a=b;
        }
        a->next=x[j];
    }
    Node *start[8]; memcpy(start,x,k*sizeof(*x));
    START;
#define ADV(j) x[j]=x[j]->next
#define PAIR ADV(0);ADV(1)
#define FOUR PAIR;ADV(2);ADV(3)
    switch(k){
        case 1:for(size_t i=0;i<steps;i++){ADV(0);}break;
        case 2:for(size_t i=0;i<steps;i++){PAIR;}break;
        case 4:for(size_t i=0;i<steps;i++){FOUR;}break;
        case 8:for(size_t i=0;i<steps;i++){FOUR;ADV(4);ADV(5);ADV(6);ADV(7);}break;
        default:abort();
    }
    SAVE("random",n*line,k,k*steps);
    for(int j=0;j<k;j++){if(x[j]!=start[j])abort();sink=(uintptr_t)x[j];}
}
__attribute__((noinline)) static U read_pattern(const unsigned char *p,size_t stride,size_t count,size_t reps){
    U sum=0;
    for(size_t rep=0;rep<reps;rep++){
        __asm__ volatile("":::"memory");
        for(size_t j=0;j<count;j++){
            U v;memcpy(&v,p+j*stride,sizeof(v));sum+=v;
        }
    }
    return sum;
}
static void memory(size_t bytes,size_t line){
    unsigned char *base=0;
    if(posix_memalign((void**)&base,4096,bytes))abort();
    size_t n=bytes/line;
    size_t *perm=malloc(n*sizeof(size_t));
    if(!perm || n%8)abort();
    memset(base,1,bytes);
    for(size_t j=0;j<n;j++)perm[j]=j;
    shuffle(perm,n);
    size_t offsets[]={0,line-8,line-4},klist[]={1,2,4,8},strides[]={8,16,24,32,48,64,96,128,256};
    for(int r=-1;r<7;r++){
        shuffle(strides,9);
        for(int j=0;j<9;j++){
            size_t stride=strides[j],count=bytes/stride,reps=1+262143/count;
            START;
            sink=read_pattern(base,stride,count,reps);
            SAVE("stride",bytes,stride,count*reps);
            if(sink!=0x0101010101010101ULL*count*reps)abort();
        }
        shuffle(offsets,3);
        for(int j=0;j<3;j++){
            size_t off=offsets[j],count=n/2,reps=1+262143/count;
            START;
            sink=read_pattern(base+off,2*line,count,reps);
            SAVE("offset",bytes,off,count*reps);
            if(sink!=0x0101010101010101ULL*count*reps)abort();
        }
    }
    for(int r=-1;r<7;r++){
        shuffle(klist,4);
        for(int i=0;i<4;i++)chase(base,perm,line,n,klist[i],r);
    }
    free(perm);free(base);
}
static void os(void){
    unsigned char src[4096],dst[4096];
    for(int j=0;j<4096;j++)src[j]=(j*7)&255;
    int fd=open("/dev/null",O_WRONLY), f[2];
    if(fd<0 || pipe(f) || fcntl(f[1],F_GETPIPE_SZ)<4096)abort();
    size_t ks[]={1,2,4,8,16,32,64};
    for(int r=-2;r<11;r++){
        const int trials=8192;
        long pid=getpid(),sum=0;
        {
            START;
            for(int j=0;j<trials;j++)sum+=syscall(SYS_getpid);
            SAVE("getpid",0,1,trials);
            if(sum!=pid*trials)abort();
        }
        shuffle(ks,7);
        for(int i=0;i<7;i++){
            size_t k=ks[i],chunk=4096/k,reps=128+2048/k;
            for(int which=0;which<2;which++){
                int out=which?f[1]:fd;
                START;
                for(size_t j=0;j<reps;j++){
                    for(size_t at=0;at<4096;at+=chunk)
                        if(write(out,src+at,chunk)!=(ssize_t)chunk)abort();
                    if(which && read(f[0],dst,sizeof(dst))!=4096)abort();
                }
                SAVE(which?"pipe":"null",4096,k,reps);
                if(which && memcmp(src,dst,sizeof(src)))abort();
            }
        }
    }
    close(f[0]);close(f[1]);close(fd);
}
int main(int argc,char **argv){
    if(argc>1)seed=strtoull(argv[1],NULL,10);
    if(sizeof(void*)!=8||sysconf(_SC_LEVEL1_DCACHE_LINESIZE)!=64)abort();
    puts("test,bytes,arg,round,operations,cpu_ns,wall_ns");
    compute();os();
    size_t kb[]={16,64,256,512,2048,8192,16384,65536,131072};
    shuffle(kb,9);
    for(int i=0;i<9;i++){memory(1024*kb[i],64); fflush(stdout);}
    return 0;
}
