/* A clock that stands still, on Thursday 24 December 2026 at 18:00 UTC. The
 * tests that draw the screens (src/fits_check.rs) load it with LD_PRELOAD: a
 * page that shows a date gives the same picture whatever the day. The
 * monotonic clocks, which measure time that passes, are left alone. */
#include <stddef.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

static const time_t NOW = 1798135200;

int clock_gettime(clockid_t clock, struct timespec *now)
{
    if (clock != CLOCK_REALTIME && clock != CLOCK_REALTIME_COARSE)
        return (int)syscall(SYS_clock_gettime, clock, now);
    now->tv_sec = NOW;
    now->tv_nsec = 0;
    return 0;
}

int gettimeofday(struct timeval *restrict now, void *restrict zone)
{
    (void)zone;
    now->tv_sec = NOW;
    now->tv_usec = 0;
    return 0;
}

time_t time(time_t *now)
{
    if (now != NULL)
        *now = NOW;
    return NOW;
}
