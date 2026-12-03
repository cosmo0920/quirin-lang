/*
 * W45-MK-HTTP-ERROR-FD-LEAK native observation harness.
 *
 * Links the audited Monkey's own objects (compiled from the prepared tree's
 * compile commands by build_monkey.py) and calls the real mk_http_error()
 * once, counting /proc/self/fd entries immediately before and after the call.
 *
 * Server, vhost, connection, session and request state are produced by
 * Monkey's own constructors wherever one exists:
 *   mk_server_create()          (library-mode server: TLS keys, defaults,
 *                                workers = 1, open_flags = O_RDONLY)
 *   mk_clock_sequential_init()  (headers preset used by mk_header_prepare)
 *   mk_cache_worker_init()      (per-thread header caches)
 *   mk_vhost_read(CONF)         (the site file parser, including the
 *                                [ERROR_PAGES] section)
 *   mk_http_session_init()      (session from a scheduler connection)
 *   mk_http_request_init()      (request bound to the first vhost)
 * Hand-filled: the scheduler connection, set as mk_scheduler.c's
 * connection-add sets its channel, on one end of a socketpair(2); and its
 * network layer, whose write/writev bodies are liana's (plugins/liana/liana.c:
 * send(2) and the core's mk_iov_send), because this build's compile database
 * compiles no network plugin. The session is marked close_now (a client that
 * asked to close), so mk_http_request_end takes its session-remove branch and
 * needs no scheduler worker. The audited arm returns before any of this
 * transport is used; the control arms, which fall through to the built-in
 * page, write the response through it. The socketpair exists before the
 * first count, so it is not part of any delta.
 *
 * Usage: fd_harness MODE WORKDIR
 *   MODE page          [ERROR_PAGES] maps 404 to an existing file (audited arm)
 *   MODE page-absent   [ERROR_PAGES] maps 404 to a file that does not exist
 *   MODE no-page       no [ERROR_PAGES] section
 * Prints one line: mode, fd count before, after, delta, mk_http_error's return,
 * the targets of any descriptor present after but not before, the request's
 * file_fd and in_file.fd after the call, and a third count taken after
 * Monkey's own request teardown (mk_http_request_free).
 */
#include <dirent.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include <monkey/monkey.h>
#include <monkey/mk_server.h>
#include <monkey/mk_clock.h>
#include <monkey/mk_cache.h>
#include <monkey/mk_vhost.h>
#include <monkey/mk_http.h>
#include <monkey/mk_scheduler.h>
#include <monkey/mk_plugin.h>
#include <sys/socket.h>

#define MAX_FDS 1024

static int list_fds(int *out)
{
    int n = 0;
    DIR *d = opendir("/proc/self/fd");
    struct dirent *e;
    int dfd;

    if (!d) {
        return -1;
    }
    dfd = dirfd(d);
    while ((e = readdir(d)) != NULL) {
        if (e->d_name[0] == '.') {
            continue;
        }
        int fd = atoi(e->d_name);
        if (fd == dfd) {
            continue;          /* the directory stream itself */
        }
        if (n < MAX_FDS) {
            out[n++] = fd;
        }
    }
    closedir(d);
    return n;
}

static int contains(const int *a, int n, int v)
{
    int i;
    for (i = 0; i < n; i++) {
        if (a[i] == v) {
            return 1;
        }
    }
    return 0;
}

/* Kept reachable so LeakSanitizer reports only unreachable memory. */
static struct mk_server *g_server;
static struct mk_sched_conn *g_conn;
static struct mk_http_session *g_cs;
static struct mk_http_request *g_sr;
static struct mk_plugin_network *g_net;

/* liana's write and writev bodies (plugins/liana/liana.c). */
static int harness_net_write(struct mk_plugin *plugin, int fd, const void *buf,
                             __SIZE_TYPE__ count)
{
    (void) plugin;
    return send(fd, buf, count, 0);
}

static int harness_net_writev(struct mk_plugin *plugin, int fd,
                              struct mk_iov *mk_io)
{
    (void) plugin;
    return mk_iov_send(fd, mk_io);
}

int main(int argc, char **argv)
{
    char conf[PATH_MAX];
    char page[PATH_MAX];
    const char *mode;
    const char *dir;
    FILE *f;
    struct mk_vhost *host;
    int before[MAX_FDS], after[MAX_FDS], freed[MAX_FDS];
    int nb, na, nf, i, ret;
    int sv[2];

    if (argc != 3) {
        fprintf(stderr, "usage: %s page|page-absent|no-page WORKDIR\n", argv[0]);
        return 2;
    }
    mode = argv[1];
    dir = argv[2];
    if (strcmp(mode, "page") && strcmp(mode, "page-absent") &&
        strcmp(mode, "no-page")) {
        fprintf(stderr, "unknown mode %s\n", mode);
        return 2;
    }

    /* Site files: the document root holds 404.html except in page-absent. */
    snprintf(page, sizeof(page), "%s/404.html", dir);
    if (strcmp(mode, "page-absent") == 0) {
        unlink(page);
    }
    else {
        f = fopen(page, "w");
        if (!f) {
            perror("fopen page");
            return 2;
        }
        fputs("<html><body>custom 404</body></html>\n", f);
        fclose(f);
    }
    snprintf(conf, sizeof(conf), "%s/site.conf", dir);
    f = fopen(conf, "w");
    if (!f) {
        perror("fopen conf");
        return 2;
    }
    fprintf(f, "[HOST]\n    Servername 127.0.0.1\n    DocumentRoot %s\n", dir);
    if (strcmp(mode, "no-page") != 0) {
        fprintf(f, "\n[ERROR_PAGES]\n    404 404.html\n");
    }
    fclose(f);

    g_server = mk_server_create();
    if (!g_server) {
        fprintf(stderr, "mk_server_create failed\n");
        return 2;
    }
    mk_clock_sequential_init(g_server);
    mk_cache_worker_init();

    mk_list_init(&g_server->hosts);
    host = mk_vhost_read(conf);
    if (!host) {
        fprintf(stderr, "mk_vhost_read failed\n");
        return 2;
    }
    mk_list_add(&host->_head, &g_server->hosts);

    g_net = calloc(1, sizeof(*g_net));
    g_conn = calloc(1, sizeof(*g_conn));
    g_cs = calloc(1, sizeof(*g_cs));
    g_sr = calloc(1, sizeof(*g_sr));
    if (!g_net || !g_conn || !g_cs || !g_sr) {
        return 2;
    }
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) {
        perror("socketpair");
        return 2;
    }
    g_net->write = harness_net_write;
    g_net->writev = harness_net_writev;
    g_conn->event.fd = sv[0];
    g_conn->net = g_net;
    g_conn->channel.type = MK_CHANNEL_SOCKET;
    g_conn->channel.fd = sv[0];
    g_conn->channel.io = g_net;
    g_conn->channel.event = &g_conn->event;
    mk_list_init(&g_conn->channel.streams);

    mk_http_session_init(g_cs, g_conn, g_server);
    g_cs->close_now = MK_TRUE;
    mk_http_request_init(g_cs, g_sr, g_server);
    g_sr->method = MK_METHOD_GET;
    g_sr->protocol = MK_HTTP_PROTOCOL_11;

    nb = list_fds(before);
    ret = mk_http_error(MK_CLIENT_NOT_FOUND, g_cs, g_sr, g_server);
    na = list_fds(after);

    printf("mode=%s workers=%d fds_before=%d fds_after=%d delta=%d ret=%d new=[",
           mode, g_server->workers, nb, na, na - nb, ret);
    for (i = 0; i < na; i++) {
        if (!contains(before, nb, after[i])) {
            char link[64], target[PATH_MAX];
            ssize_t len;
            snprintf(link, sizeof(link), "/proc/self/fd/%d", after[i]);
            len = readlink(link, target, sizeof(target) - 1);
            target[len > 0 ? len : 0] = '\0';
            printf("%d->%s ", after[i], target);
        }
    }
    printf("] sr_file_fd=%d sr_in_file_fd=%d", g_sr->file_fd, g_sr->in_file.fd);
    fflush(stdout);

    /* Then Monkey's own request teardown, and a third count. */
    mk_http_request_free(g_sr, g_server);
    nf = list_fds(freed);
    printf(" fds_after_request_free=%d delta_after_request_free=%d\n",
           nf, nf - nb);
    return 0;
}
