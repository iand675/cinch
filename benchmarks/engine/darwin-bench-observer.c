// Observe process CPU/wall time without changing the benchmark binary or QoS.
#include <errno.h>
#include <pthread.h>
#include <pthread/qos.h>
#include <stdio.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 2 || (strcmp(argv[1], "probe") && strcmp(argv[1], "run"))) {
        fprintf(stderr, "usage: %s probe | run PROGRAM [ARG ...]\n", argv[0]);
        return 2;
    }
    qos_class_t requested = QOS_CLASS_UNSPECIFIED;
    int relative = 0;
    int err = pthread_get_qos_class_np(pthread_self(), &requested, &relative);
    if (err) {
        fprintf(stderr, "pthread_get_qos_class_np: %s\n", strerror(err));
        return 1;
    }
    fprintf(stderr, "launch_qos_requested=%u relative=%d (observer; no override)\n",
            (unsigned)requested, relative);
    if (!strcmp(argv[1], "probe")) return 0;
    if (argc < 3) return 2;
    struct timespec start, end;
    if (clock_gettime(CLOCK_MONOTONIC, &start)) return 1;
    pid_t pid = fork();
    if (pid < 0) {
        perror("fork");
        return 1;
    }
    if (pid > 0) {
        int status = 0;
        struct rusage usage;
        while (wait4(pid, &status, 0, &usage) < 0) {
            if (errno != EINTR) {
                perror("wait4");
                return 1;
            }
        }
        if (clock_gettime(CLOCK_MONOTONIC, &end)) return 1;
        long long wall_ns = (end.tv_sec - start.tv_sec) * 1000000000LL
                          + end.tv_nsec - start.tv_nsec;
        long long user_ns = usage.ru_utime.tv_sec * 1000000000LL
                          + usage.ru_utime.tv_usec * 1000LL;
        long long system_ns = usage.ru_stime.tv_sec * 1000000000LL
                            + usage.ru_stime.tv_usec * 1000LL;
        fprintf(stderr, "process_rusage wall_ns=%lld user_ns=%lld system_ns=%lld voluntary_switches=%ld involuntary_switches=%ld\n",
                wall_ns, user_ns, system_ns, usage.ru_nvcsw, usage.ru_nivcsw);
        return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    }
    execvp(argv[2], argv + 2);
    fprintf(stderr, "execvp: %s\n", strerror(errno));
    return 1;
}
