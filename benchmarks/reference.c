#include <stdio.h>
#include <time.h>
#include <stdint.h>

enum { N = 256 * 256 };
static double futures[N], rates[N], net[N], irr[N];

static int64_t now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

int main(void) {
    const double ai = 3.75 * 52 / 365;
    const double income = 3.75 * 68 / 365 - ai;
    const double exposure = (96.30 + ai) * 16 / 360;
    for (int i = 0; i < N; ++i) {
        futures[i] = 113.31 + (i % 256 - 128) / 100.;
        rates[i] = .021 + (i / 256 - 128) / 10000.;
    }
    for (int run = 0; run < 11; ++run) {
        int64_t start = now();
        for (int pass = 0; pass < 1024; ++pass) {
            for (int i = 0; i < N; ++i) {
                double gross = 96.30 - futures[i] * .849220;
                net[i] = gross - (income - rates[i] * exposure);
                irr[i] = (income - gross) * (1.0 / exposure);
            }
            __asm__ volatile("" : : "r"(net), "r"(irr) : "memory");
        }
        int64_t elapsed = now() - start;
        if (run >= 2) fprintf(stderr, "%lld\n", (long long)elapsed);
    }
    fwrite(net, sizeof(double), N, stdout);
    fwrite(irr, sizeof(double), N, stdout);
    return ferror(stdout);
}
