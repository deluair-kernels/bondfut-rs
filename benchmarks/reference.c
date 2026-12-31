#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

enum { LOOKBACK = 256, WORKERS = 4, TENORS = 15 };
typedef struct {
    int n, start, end;
    const double *yield, *delta, *invoice;
    double *out;
} Job;

static inline double price(double y, int periods) {
    double d = 1 / (1 + .5*y), p = d, a = d;
    #pragma clang loop unroll(full)
    for (int bit = 16; bit; bit >>= 1) {
        a *= 1 + p;
        p *= p;
        if (periods & bit) { p *= d; a += p; }
    }
    return 100*p + 2*a;
}

static double basket(const Job *job, int day, int start, int end) {
    double best[LOOKBACK], fixed = -__builtin_inf();
    for (int j=0; j<LOOKBACK; ++j) best[j] = fixed;
    for (int t=start; t<end; ++t) {
        int k = t*job->n + day;
        const double *shocks = job->delta + k + 1 - LOOKBACK;
        double sums[8] = {0};
        for (int i=0; i<LOOKBACK; i+=8) {
            for (int j=0; j<8; ++j) {
                double pnl = job->invoice[k] - price(job->yield[k]+shocks[i+j],2*(16+t));
                best[i+j] = pnl > best[i+j] ? pnl : best[i+j];
                sums[j] += pnl;
            }
        }
        double sum = 0;
        for (int j=0; j<8; ++j) sum += sums[j];
        if (sum>fixed) fixed = sum;
    }
    double sum = 0;
    for (int i=0; i<LOOKBACK; ++i) sum += best[i];
    return sum > fixed ? (sum-fixed)/LOOKBACK : 0;
}

static void *worker(void *arg) {
    const Job *job = arg;
    for (int i=job->start; i<job->end; ++i) {
        job->out[2*i] = basket(job, i+LOOKBACK, 0, 9);
        job->out[2*i+1] = basket(job, i+LOOKBACK, 9, TENORS);
    }
    return NULL;
}

static int64_t now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

int main(void) {
    FILE *f = fopen("target/panel.bin","rb");
    if (!f || fseek(f,0,SEEK_END)) return 1;
    long size = ftell(f);
    if (size<=0 || size>100000000 || size%(3*TENORS*sizeof(double))) return 1;
    rewind(f);
    int n = size/(3*TENORS*sizeof(double)), days = n-LOOKBACK;
    if (days<=0) return 1;
    double *data = malloc(size), *out = malloc(2*days*sizeof(double));
    if (!data || !out || fread(data,1,size,f)!=(size_t)size) return 1;
    fclose(f);
    int chunk = (days+WORKERS-1)/WORKERS;
    for (int run=0; run<11; ++run) {
        int64_t start = now();
        pthread_t threads[WORKERS];
        Job jobs[WORKERS];
        for (int i=0; i<WORKERS; ++i) {
            int end = (i+1)*chunk;
            jobs[i] = (Job){n,i*chunk,end<days?end:days,data,data+n*TENORS,data+2*n*TENORS,out};
            if (pthread_create(&threads[i],NULL,worker,&jobs[i])) return 1;
        }
        for (int i=0; i<WORKERS; ++i) if (pthread_join(threads[i],NULL)) return 1;
        int64_t elapsed = now()-start;
        if (run>=2) fprintf(stderr,"%lld\n",(long long)elapsed);
    }
    fwrite(out,sizeof(double),2*days,stdout);
    free(data);
    free(out);
    return ferror(stdout);
}
