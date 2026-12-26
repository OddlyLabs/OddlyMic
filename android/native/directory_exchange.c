// Small Android executable used only by the explicit Root installer.
// No privilege escalation or fallback to a non-atomic copy/unlink sequence.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/fs.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc != 4 || (strcmp(argv[1], "exchange") && strcmp(argv[1], "install"))) {
        fputs("Usage: directory-exchange exchange|install ABSOLUTE_SOURCE ABSOLUTE_DESTINATION\n", stderr);
        return 2;
    }
    struct stat source, destination;
    if (argv[2][0] != '/' || argv[3][0] != '/' ||
        lstat(argv[2], &source) || !S_ISDIR(source.st_mode)) {
        fputs("Source must be an existing absolute directory, not a symlink\n", stderr);
        return 2;
    }
    unsigned flags = RENAME_NOREPLACE;
    if (!strcmp(argv[1], "exchange")) {
        if (lstat(argv[3], &destination) || !S_ISDIR(destination.st_mode) ||
            source.st_dev != destination.st_dev || source.st_ino == destination.st_ino) {
            fputs("Exchange requires distinct directories on the same filesystem\n", stderr);
            return 2;
        }
        flags = RENAME_EXCHANGE;
    }
    if (syscall(SYS_renameat2, AT_FDCWD, argv[2], AT_FDCWD, argv[3], flags)) {
        int error = errno;
        fprintf(stderr, "Atomic directory %s failed: %s (errno %d); no copy fallback\n",
                argv[1], strerror(error), error);
        return 1;
    }
    return 0;
}
