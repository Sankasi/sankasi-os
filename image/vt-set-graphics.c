/* BL410: set KD_GRAPHICS + KDSKBMODE K_OFF on the controlling tty.
 *
 * Must run BEFORE setsid detaches the session from the controlling tty,
 * because /dev/ttyN is root:tty 0600 and only the session leader (which
 * owns the tty) can open it. After setsid the compositor no longer owns
 * tty7 and gets EPERM on KDSETMODE/KDSKBMODE.
 *
 * Usage: vt-set-graphics          (uses /dev/tty — the controlling tty)
 *        vt-set-graphics /dev/tty7 (explicit VT device)
 *
 * Exit codes: 0 = success, 1 = usage/open error, 2 = KDSETMODE failed,
 *             3 = KDSKBMODE failed. Prints diagnostics to stderr.
 *
 * Restore: vt-set-graphics --restore [/dev/ttyN]
 *          Sets KD_TEXT + K_XLATE so the console is usable after exit.
 */

#include <errno.h>
#include <fcntl.h>
#include <linux/kd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

static int do_set(int fd, const char *path) {
    if (ioctl(fd, KDSETMODE, KD_GRAPHICS) != 0) {
        fprintf(stderr, "BL410: KDSETMODE KD_GRAPHICS on %s failed: %s\n",
                path, strerror(errno));
        return 2;
    }
    fprintf(stderr, "BL410: KD_GRAPHICS set on %s\n", path);

    if (ioctl(fd, KDSKBMODE, K_OFF) != 0) {
        fprintf(stderr, "BL410: KDSKBMODE K_OFF on %s failed: %s\n",
                path, strerror(errno));
        /* KD_GRAPHICS succeeded but K_OFF didn't — still return error so
         * the caller knows keyboard events may still generate signals. */
        return 3;
    }
    fprintf(stderr, "BL410: K_OFF set on %s\n", path);
    return 0;
}

static int do_restore(int fd, const char *path) {
    int ret = 0;
    if (ioctl(fd, KDSKBMODE, K_XLATE) != 0) {
        fprintf(stderr, "BL410: KDSKBMODE K_XLATE restore on %s failed: %s\n",
                path, strerror(errno));
        ret = 3;
    } else {
        fprintf(stderr, "BL410: K_XLATE restored on %s\n", path);
    }
    if (ioctl(fd, KDSETMODE, KD_TEXT) != 0) {
        fprintf(stderr, "BL410: KDSETMODE KD_TEXT restore on %s failed: %s\n",
                path, strerror(errno));
        ret = 2;
    } else {
        fprintf(stderr, "BL410: KD_TEXT restored on %s\n", path);
    }
    return ret;
}

int main(int argc, char *argv[]) {
    int restore = 0;
    const char *tty_path = "/dev/tty";

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--restore") == 0) {
            restore = 1;
        } else if (argv[i][0] == '/') {
            tty_path = argv[i];
        } else {
            fprintf(stderr, "Usage: vt-set-graphics [--restore] [/dev/ttyN]\n");
            return 1;
        }
    }

    int fd = open(tty_path, O_RDWR);
    if (fd < 0) {
        fprintf(stderr, "BL410: cannot open %s: %s\n", tty_path, strerror(errno));
        return 1;
    }

    int ret = restore ? do_restore(fd, tty_path) : do_set(fd, tty_path);
    close(fd);
    return ret;
}