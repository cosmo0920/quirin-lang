# Monkey Resource-Custody Findings (Maintainer Reference)

**Audited source:** vendored `lib/monkey/` in Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`  
**Analyzer revision:** `quirin-lang` `d66b04d14` (`resource-custody.v1`, `qcore-provider-libevent` + `quirin-provider-libc`)  
**Audience:** Monkey maintainers reviewing resource-custody defects surfaced by QCore-C's `quirin-audit`.

> [!NOTE]
> Under QCore-C's verdict contract, an automated `Unsafe` diagnostic is **provisional** until its path is confirmed against the C source. Every entry below pairs the analyzer's custody rule with a direct reading of the pinned C body at `1a9b0d532ff372562f215e69d83555599bbaa06e`, separating confirmed leak paths from analyzer-level provisional warnings.

---

## 1. Custody Contract ↔ Monkey Code Correspondence

| QCore-C Custody Contract | Provider Module | Custody Obligation | Monkey Function & Site | Status in Source |
|---|---|---|---|---|
| `mk_rconf_open` → `resource_return_owned(nullable)`<br>`mk_rconf_free` → `resource_released(conf, nonnull)`<br>`mk_rconf_section_get` → `resource_return_borrowed_from(conf, nullable)` | `qcore-provider-libevent`<br>`monkey/rconf_file_header.qv` | Non-NULL `struct mk_rconf *` must be released by `mk_rconf_free` or transferred to an owning field on every exit. | `mk_mimetype_read_config`<br>`mk_server/mk_mimetype.c:166-191` | **Confirmed leak** on two error returns (`:176`, `:187`). |
| `mk_rconf_open` / `mk_rconf_free` / `mk_rconf_section_get` | `qcore-provider-libevent`<br>`monkey/rconf_file_header.qv` | Same `struct mk_rconf *` ownership obligation before `host->config = cnf` (`:378`). | `mk_vhost_read`<br>`mk_server/mk_vhost.c:363-374` | **Confirmed leak** on missing `[HOST]` section (`:373`), plus secondary error-path leak at `:531`. |
| `open` → `resource_return_owned(sentinel)` (`descriptor`)<br>`close` → `resource_released(fd, sentinel)` (`descriptor`) | `quirin-provider-libc`<br>`libc/unistd.qv` | Non-negative file descriptor returned by `open()` must be closed or handed to an owning stream on every exit. | `mk_http_error`<br>`mk_server/mk_http.c:1301-1315` | **Confirmed fd leak** (`:1301`): `fd` is never assigned to `sr->file_fd` and never closed (commented in source). |
| `mk_mem_alloc` / `mk_mem_alloc_z` → `resource_return_owned(nullable)`<br>`mk_list_init` → `resource_borrowed(list)`<br>`mk_list_add` → `resource_published(entry, head)` | `qcore-provider-libevent`<br>`monkey/memory.qv`, `monkey/intrusive_list.qv`, `monkey/rconf_file_header.qv` | Allocated list head `listeners` and published `listener` nodes must be returned or freed on every exit. | `mk_server_listen_init`<br>`mk_server/mk_server.c:184-254` | **Provisional `Unsafe`** (`UnknownAlias` on `listener`); **confirmed leak** at `:253` (`listeners`, prior `listener` nodes, and their `server_fd`s are not cleaned up on bind failure). |
| `mk_mem_alloc` / `mk_mem_free`, `close` | `qcore-provider-libevent`, `quirin-provider-libc` | Allocated `conn` and created socket `fd` must be returned or released on every exit. | `mk_net_conn_create`<br>`mk_server/mk_net.c:237-321` | **Provisional `Unsafe`** (`UnknownAlias` on `fd` due to uncontracted `mk_socket_create`); **confirmed leak** at `:320` when `mk_net_fd_connect` succeeds synchronously (`ret != -1`). |
| *(Omitted fail-closed — unexpressible double-alias / partial-error ownership)* | `monkey/rconf_file_header.qv` (omission note) | Out-parameter `*buffer` allocated inside callee must be freed and reset to `NULL` before returning `NULL` on error. | `mk_string_build`<br>`mk_core/mk_string.c:407-451` | **Confirmed error-path leak** at `:430` (`vsnprintf < 0`) and `:436` (`mk_mem_realloc` failure): `*buffer` remains allocated while returning `NULL`. |

---

## 2. Detailed Findings for Monkey Maintainers

### Finding 1: `mk_mimetype_read_config` leaks `cnf` on error returns

- **File:** `lib/monkey/mk_server/mk_mimetype.c:166-191`
- **Analyzer diagnostic:** `Unsafe ...::mk_mimetype_read_config (Leak { acquisition_line: 5399 })`
- **Code:**
  ```c
  cnf = mk_rconf_open(path);
  if (!cnf) {
      mk_warn("[mime] skipping mimetype configuration file");
      return -1;
  }

  section = mk_rconf_section_get(cnf, "MIMETYPES");
  if (!section) {
      mk_err("[mime] Invalid mime type file");
      return -1;                       // <-- leaks `cnf`
  }

  mk_list_foreach(head, &section->entries) {
      ...
      if (mk_mimetype_add(server, entry->key, entry->val) != 0) {
          mk_err("[mime] Error loading Mime Types");
          return -1;                   // <-- leaks `cnf`
      }
  }

  mk_rconf_free(cnf);
  ```
- **Suggested fix:** Call `mk_rconf_free(cnf);` before both early `return -1;` statements (lines 176 and 187).

---

### Finding 2: `mk_vhost_read` leaks `cnf` when `[HOST]` section is absent

- **File:** `lib/monkey/mk_server/mk_vhost.c:363-374` (and `:531`)
- **Analyzer diagnostic:** `Unsafe ...::mk_vhost_read (Leak { acquisition_line: 5695 })`
- **Code:**
  ```c
  cnf = mk_rconf_open(path);
  if (!cnf) {
      mk_err("Configuration error, aborting.");
      exit(EXIT_FAILURE);
  }

  section_host = mk_rconf_section_get(cnf, "HOST");
  if (!section_host) {
      mk_err("Invalid config file %s", path);
      return NULL;                     // <-- leaks `cnf`
  }

  host = mk_mem_alloc_z(sizeof(struct mk_vhost));
  host->config = cnf;
  ```
- **Context:** Later error paths in the same function (`:424` for missing `DocumentRoot`, `:441` for empty `server_names`) explicitly call `mk_rconf_free(cnf);` before returning `NULL`, confirming `cnf` is owned locally until stored in `host->config` at `:378`.
- **Secondary note (`:531`):** Inside the `[HANDLERS]` loop, if `str_to_regex(entry->val, h_handler->match) == -1`, the function returns `NULL` without freeing `line`, `h_handler->match`, `h_handler`, or `host` (including `host->config`).
- **Suggested fix:** Add `mk_rconf_free(cnf);` before `return NULL;` at `:373`, and clean up allocated state before returning `NULL` at `:531`.

---

### Finding 3: `mk_http_error` leaks `fd` on the custom error-page path

- **File:** `lib/monkey/mk_server/mk_http.c:1300-1315`
- **Analyzer diagnostic:** `Unsafe ...::mk_http_error (Leak { acquisition_line: 6447 })`
- **Code:**
  ```c
  fd = open(entry->real_path, server->open_flags);
  if (fd == -1) {
      break;
  }
  /* This fd seems to be leaked, we need to verify this logic */

  sr->headers.content_length = finfo.size;
  sr->headers.real_length    = finfo.size;
  mk_header_prepare(cs, sr, server);

  mk_stream_in_file(&sr->stream, &sr->in_file, sr->file_fd,
                    finfo.size, 0, NULL, NULL);
  return MK_EXIT_OK;
  ```
- **What fails:** `fd` is opened at `:1301`, never stored into `sr->file_fd` (line 1313 passes `sr->file_fd` instead of `fd`), and never closed on return. Even if `sr->file_fd = fd;` is intended, any previously open `sr->file_fd` would need to be closed first.
- **Suggested fix:** Assign `fd` to `sr->file_fd` (closing any prior open `sr->file_fd` first) and pass `fd` to `mk_stream_in_file`, or close `fd` if the stream setup does not take ownership.

---

### Finding 4: `mk_server_listen_init` leaks `listeners` and prior nodes on bind failure

- **File:** `lib/monkey/mk_server/mk_server.c:184-254`
- **Analyzer diagnostic:** `Unsafe ...::mk_server_listen_init (UnknownAlias { variable: "listener" })` (provisional)
- **Code:**
  ```c
  listeners = mk_mem_alloc(sizeof(struct mk_list));
  mk_list_init(listeners);
  ...
  mk_list_foreach(head, &server->listeners) {
      ...
      server_fd = mk_socket_server(...);
      if (server_fd >= 0) {
          listener = mk_mem_alloc_z(sizeof(struct mk_server_listen));
          ...
          mk_list_add(&listener->_head, listeners);
      }
      else {
          mk_err("[server] Failed to bind server socket to %s:%s.", ...);
          return NULL;                 // <-- leaks `listeners`, prior `listener` nodes, and their `server_fd`s
      }
  }
  ```
- **What fails:** If `server->listeners` contains multiple entries and a bind fails after one or more earlier entries succeeded (or even on the first entry), `return NULL;` at `:253` leaks `listeners` (`:184`) plus every previously allocated `struct mk_server_listen` node and its open `server_fd`. (`mk_mem_alloc` at `:184` and `mk_mem_alloc_z` at `:205` also lack `NULL` checks.)
- **Suggested fix:** Before returning `NULL` at `:253`, iterate `listeners` with `mk_list_foreach_safe`, close each `listener->server_fd`, unlink and `mk_mem_free(listener)`, and `mk_mem_free(listeners)`.

---

### Finding 5: `mk_net_conn_create` leaks `conn` and `fd` on synchronous connect success

- **File:** `lib/monkey/mk_server/mk_net.c:237-321`
- **Analyzer diagnostic:** `Unsafe ...::mk_net_conn_create (UnknownAlias { variable: "fd" })` (provisional)
- **Code:**
  ```c
  conn = mk_mem_alloc(sizeof(struct mk_net_connection));
  if (!conn) {
      return NULL;
  }

  fd = mk_socket_create(AF_INET, SOCK_STREAM, 0);
  if (fd == -1) {
      mk_mem_free(conn);
      return NULL;
  }

  mk_socket_set_nonblocking(fd);
  conn->fd = fd;

  ret = mk_net_fd_connect(conn->fd, addr, port);
  if (ret == -1) {
      ...
      if (conn->event.mask & MK_EVENT_WRITE) {
          ...
          return conn;
      }
      else {
          close(fd);
          mk_mem_free(conn);
          return NULL;
      }
  }

  return NULL;                         // <-- reached when `ret == 0`: leaks `conn` and `fd`
  ```
- **What fails:** When `connect()` completes immediately (`mk_net_fd_connect` returns `0`, common on loopback), execution skips `if (ret == -1)` and hits `return NULL;` at `:320`, leaking both `conn` and `fd`.
- **Suggested fix:** Return `conn` (after initializing `&conn->event` if required) when `ret == 0`, or release `fd` and `conn` before returning `NULL`.

---

### Finding 6 (Omitted from `resource_view`): `mk_string_build` leaks `*buffer` on formatting/realloc failure

- **File:** `lib/monkey/mk_core/mk_string.c:407-451`
- **Analyzer status:** Deliberately omitted fail-closed from `monkey/rconf_file_header.qv` because its error paths violate clean out-parameter custody.
- **Code:**
  ```c
  *buffer = (char *) mk_mem_alloc(_mem_alloc);
  if (!*buffer) {
      return NULL;
  }
  ...
  length = vsnprintf(*buffer, alloc, format, ap);
  ...
  if (length < 0) {
      return NULL;                     // <-- `*buffer` still allocated!
  }

  if ((unsigned int) length >= alloc) {
      ptr = mk_mem_realloc(*buffer, length + 1);
      if (!ptr) {
          return NULL;                 // <-- `*buffer` still allocated!
      }
      *buffer = ptr;
      ...
  }
  ```
- **What fails:** On both error returns (`:430` and `:436`), `mk_string_build` returns `NULL` while leaving the 64-byte heap allocation in `*buffer`. Callers that check only the return value (or treat a `NULL` return as "nothing allocated") leak `*buffer`.
- **Suggested fix:** On both error paths, `mk_mem_free(*buffer); *buffer = NULL; return NULL;`.

---

## 3. Reproducing with `quirin-audit`

The contracts that surface Findings 1–4 are pinned in `providers/qcore-provider-libevent/contracts/monkey/rconf_file_header.qv` and `providers/quirin-provider-libc/contracts/libc/unistd.qv` at Fluent Bit revision `1a9b0d532ff372562f215e69d83555599bbaa06e`. Running the Cycle 19 Clang source audit on the 187-unit corpus reproduces all 5 `Unsafe` diagnostics in `monkey/lib/monkey/mk_server/{mk_http,mk_mimetype,mk_net,mk_server,mk_vhost}.c`.
