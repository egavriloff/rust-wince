#ifndef WINCE_TLS_H
#define WINCE_TLS_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define WINCE_TLS_ABI 1u
#define WINCE_TLS_DATA_MAX (1024u * 1024u)

enum {
    WINCE_TLS_OK = 0, WINCE_TLS_ARGUMENT = -1, WINCE_TLS_STATE = -2,
    WINCE_TLS_ENTROPY = -3, WINCE_TLS_BACKEND = -4, WINCE_TLS_CERTIFICATE = -5,
    WINCE_TLS_IO = -6, WINCE_TLS_TIMEOUT = -7, WINCE_TLS_MEMORY = -8,
    WINCE_TLS_CLOCK = -9, WINCE_TLS_TRUNCATED = -10
};
enum { WINCE_TLS_CLIENT = 1, WINCE_TLS_SERVER = 2 };
enum { WINCE_TLS_BOTH = 0, WINCE_TLS_1_2 = 12, WINCE_TLS_1_3 = 13 };
enum { WINCE_TLS_TRANSPORT_ERROR = -1, WINCE_TLS_TRANSPORT_TIMEOUT = -2 };
/* Selected Mbed TLS verification flags exposed by ABI 1. */
enum {
    WINCE_TLS_CERT_EXPIRED = 1u, WINCE_TLS_CERT_HOSTNAME = 4u,
    WINCE_TLS_CERT_UNTRUSTED = 8u, WINCE_TLS_CERT_FUTURE = 512u
};

typedef struct wince_tls_context wince_tls_context;
typedef struct {
    int32_t backend_code;
    uint32_t os_error, verify_flags;
    char message[160];
} wince_tls_error;
typedef struct {
    uint32_t live_bytes, peak_bytes;
} wince_tls_memory;
typedef struct {
    uint32_t protocol, cipher_suite, verify_flags, peer_verified;
    char cipher_name[64];
} wince_tls_info;

/* Callbacks return bytes transferred, 0 only for receive EOF, or a negative
 * transport status. Set os_error on failure if available. Calls are synchronous. */
typedef int32_t (*wince_tls_send)(void *, const uint8_t *, uint32_t, uint32_t *);
typedef int32_t (*wince_tls_recv)(void *, uint8_t *, uint32_t, uint32_t *);
typedef struct {
    void *user;
    wince_tls_send send;
    wince_tls_recv recv;
} wince_tls_transport;

/* All calls in an initialized runtime belong to one thread. Never re-enter
 * the API from a transport callback. Destroy every context before shutdown.
 * Optional error outputs are overwritten on every operation. Use fresh,
 * non-overlapping, appropriately aligned arguments valid through each call.
 * The context owns credential copies. PEM lengths may include one final NUL.
 * DER lengths are exact. Server keys are unencrypted. Client hostnames are
 * DNS names in ASCII (IDNs in A-label form), with SNI sent on both versions.
 * A server uses one certificate chain and does not request client certificates.
 * An optional server hostname restricts SNI when the client sends it.
 * The transport table is copied on attach. Its user pointer remains borrowed
 * until destroy. A failed handshake or I/O operation terminates the context.
 * Successful read of zero bytes with nonzero capacity means peer close_notify.
 * close_notify sends the local alert. Read is still allowed after sending it. */
typedef struct {
    uint32_t size;
    int32_t (*initialize)(wince_tls_error *);
    int32_t (*shutdown)(wince_tls_error *);
    int32_t (*entropy_check)(wince_tls_error *);
    int32_t (*self_test)(wince_tls_error *);
    int32_t (*create)(uint32_t mode, uint32_t protocol, wince_tls_context **, wince_tls_error *);
    void (*destroy)(wince_tls_context *);
    int32_t (*load_ca)(wince_tls_context *, const uint8_t *, uint32_t, wince_tls_error *);
    int32_t (*load_identity)(wince_tls_context *, const uint8_t *, uint32_t,
                            const uint8_t *, uint32_t, wince_tls_error *);
    int32_t (*set_hostname)(wince_tls_context *, const uint8_t *, uint32_t, wince_tls_error *);
    int32_t (*attach)(wince_tls_context *, const wince_tls_transport *, wince_tls_error *);
    int32_t (*handshake)(wince_tls_context *, wince_tls_error *);
    int32_t (*read)(wince_tls_context *, uint8_t *, uint32_t, uint32_t *, wince_tls_error *);
    int32_t (*write)(wince_tls_context *, const uint8_t *, uint32_t, uint32_t *, wince_tls_error *);
    int32_t (*close_notify)(wince_tls_context *, wince_tls_error *);
    int32_t (*info)(wince_tls_context *, wince_tls_info *, wince_tls_error *);
    int32_t (*verify_certificate)(const uint8_t *ca, uint32_t ca_len, const uint8_t *chain,
                                  uint32_t chain_len, const uint8_t *hostname, uint32_t host_len,
                                  wince_tls_error *);
    int32_t (*memory_usage)(wince_tls_memory *, wince_tls_error *);
} wince_tls_api;

uint32_t WinceTlsVersion(void);
/* Package version encoded as major:16, minor:8, patch:8. */
uint32_t WinceRuntimeVersion(void);
const wince_tls_api *WinceTlsGetApi(uint32_t version);

#ifdef __cplusplus
}
#endif
#endif
