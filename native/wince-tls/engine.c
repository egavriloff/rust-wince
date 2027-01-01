#include "wince_tls.h"
#include "runtime_version.h"
#include "platform.h"

#include <string.h>

#include "mbedtls/error.h"
#include "mbedtls/gcm.h"
#include "mbedtls/oid.h"
#include "mbedtls/net_sockets.h" /* Error numbers only. */
#include "mbedtls/platform.h"
#include "mbedtls/platform_util.h"
#include "mbedtls/sha256.h"
#include "mbedtls/ssl.h"
#include "psa/crypto.h"
#include "psa/crypto_extra.h"

_Static_assert(sizeof(wince_tls_error) == 172, "error ABI");
_Static_assert(sizeof(wince_tls_info) == 80, "info ABI");
_Static_assert(WINCE_TLS_CERT_EXPIRED == MBEDTLS_X509_BADCERT_EXPIRED, "expired flag");
_Static_assert(WINCE_TLS_CERT_HOSTNAME == MBEDTLS_X509_BADCERT_CN_MISMATCH, "hostname flag");
_Static_assert(WINCE_TLS_CERT_UNTRUSTED == MBEDTLS_X509_BADCERT_NOT_TRUSTED, "trust flag");
_Static_assert(WINCE_TLS_CERT_FUTURE == MBEDTLS_X509_BADCERT_FUTURE, "future flag");
#ifdef WINCE_TLS_CE
_Static_assert(sizeof(wince_tls_api) == 72, "ARM API table");
_Static_assert(sizeof(wince_tls_transport) == 12, "ARM transport ABI");
#endif

struct wince_tls_context {
    mbedtls_ssl_context ssl;
    mbedtls_ssl_config config;
    mbedtls_x509_crt ca, chain;
    mbedtls_pk_context key;
    wince_tls_transport transport;
    char hostname[254];
    uint32_t mode, os_error;
    int transport_status;
    enum { CONFIGURING, HANDSHAKING, OPEN, FAILED } state;
    unsigned have_ca : 1, have_identity : 1, sent_close : 1, peer_closed : 1;
};

static int initialized, entropy_failed;
static uint32_t contexts, entropy_error;

static void copy_text(char *dst, size_t capacity, const char *src)
{
    size_t n = strlen(src);
    if (n >= capacity)
        n = capacity - 1;
    memcpy(dst, src, n);
    dst[n] = '\0';
}

static int finish(wince_tls_error *err, int status, int backend, uint32_t os,
                  uint32_t flags, const char *message)
{
    if (err) {
        memset(err, 0, sizeof(*err));
        err->backend_code = backend;
        err->os_error = os;
        err->verify_flags = flags;
        if (message)
            copy_text(err->message, sizeof(err->message), message);
        else if (backend)
            mbedtls_strerror(backend, err->message, sizeof(err->message));
    }
    return status;
}

#define OK(err) finish(err, WINCE_TLS_OK, 0, 0, 0, NULL)
#define ERROR(err, status, message) finish(err, status, 0, 0, 0, message)

static int random_bytes(void *unused, unsigned char *out, size_t size)
{
    (void)unused;
    if (!size)
        return 0;
    if (entropy_failed || !wince_entropy_fill(out, size, &entropy_error)) {
        entropy_failed = 1;
        mbedtls_platform_zeroize(out, size);
        return MBEDTLS_ERR_SSL_NO_RNG;
    }
    return 0;
}

psa_status_t mbedtls_psa_external_get_random(mbedtls_psa_external_random_context_t *unused,
                                             uint8_t *out, size_t size, size_t *written)
{
    (void)unused;
    *written = 0;
    if (random_bytes(NULL, out, size))
        return PSA_ERROR_INSUFFICIENT_ENTROPY;
    *written = size;
    return PSA_SUCCESS;
}

static int32_t entropy_check(wince_tls_error *err)
{
    unsigned char sample[32];
    int result;
    if (!initialized)
        return ERROR(err, WINCE_TLS_STATE, "runtime is not initialized");
    result = random_bytes(NULL, sample, sizeof(sample));
    mbedtls_platform_zeroize(sample, sizeof(sample));
    if (result)
        return finish(err, WINCE_TLS_ENTROPY, result, entropy_error, 0, "system RNG failed");
    return OK(err);
}

static int32_t initialize(wince_tls_error *err)
{
    uint32_t cleanup_error = 0;
    int result;
    if (!wince_claim())
        return ERROR(err, WINCE_TLS_STATE, "runtime already owned");
    entropy_failed = 0;
    entropy_error = 0;
    wince_heap_reset();
    if (!wince_entropy_open(&entropy_error)) {
        uint32_t os = entropy_error;
        wince_release();
        return finish(err, WINCE_TLS_ENTROPY, 0, os, 0, "cannot acquire system RNG");
    }
    result = psa_crypto_init();
    if (result != PSA_SUCCESS) {
        int entropy = entropy_failed;
        uint32_t os = entropy_error;
        mbedtls_psa_crypto_free();
        wince_entropy_close(&cleanup_error);
        wince_release();
        return finish(err, entropy ? WINCE_TLS_ENTROPY : WINCE_TLS_BACKEND,
                      result, os ? os : cleanup_error, 0, "PSA initialization failed");
    }
    initialized = 1;
    return OK(err);
}

static int32_t shutdown_runtime(wince_tls_error *err)
{
    uint32_t os = 0;
    if (!initialized || contexts)
        return ERROR(err, WINCE_TLS_STATE, "shutdown requires an initialized runtime without contexts");
    initialized = 0;
    mbedtls_psa_crypto_free();
    int closed = wince_entropy_close(&os);
    wince_release();
    if (!closed)
        return finish(err, WINCE_TLS_ENTROPY, 0, os, 0, "cannot release system RNG");
    return OK(err);
}

static int32_t self_test(wince_tls_error *err)
{
    static const unsigned char digest[32] = {
        0xba,0x78,0x16,0xbf,0x8f,0x01,0xcf,0xea,0x41,0x41,0x40,0xde,0x5d,0xae,0x22,0x23,
        0xb0,0x03,0x61,0xa3,0x96,0x17,0x7a,0x9c,0xb4,0x10,0xff,0x61,0xf2,0x00,0x15,0xad
    };
    static const unsigned char ciphertext[16] = {
        0x03,0x88,0xda,0xce,0x60,0xb6,0xa3,0x92,0xf3,0x28,0xc2,0xb9,0x71,0xb2,0xfe,0x78
    };
    static const unsigned char tag[16] = {
        0xab,0x6e,0x47,0xd4,0x2c,0xec,0x13,0xbd,0xf5,0x3a,0x67,0xb2,0x12,0x57,0xbd,0xdf
    };
    static const unsigned char zero[16] = {0};
    unsigned char output[32], auth[16];
    mbedtls_gcm_context gcm;
    int rc;
    if (!initialized)
        return ERROR(err, WINCE_TLS_STATE, "runtime is not initialized");
    rc = mbedtls_sha256((const unsigned char *)"abc", 3, output, 0);
    if (rc || memcmp(output, digest, sizeof(digest)))
        return finish(err, WINCE_TLS_BACKEND, rc, 0, 0, "SHA-256 known-answer test failed");
    mbedtls_gcm_init(&gcm);
    rc = mbedtls_gcm_setkey(&gcm, MBEDTLS_CIPHER_ID_AES, zero, 128);
    if (!rc)
        rc = mbedtls_gcm_crypt_and_tag(&gcm, MBEDTLS_GCM_ENCRYPT, 16, zero, 12,
                                      NULL, 0, zero, output, sizeof(auth), auth);
    mbedtls_gcm_free(&gcm);
    if (rc || memcmp(output, ciphertext, sizeof(ciphertext)) || memcmp(auth, tag, sizeof(tag)))
        return finish(err, WINCE_TLS_BACKEND, rc, 0, 0, "AES-128-GCM known-answer test failed");
    return OK(err);
}

static void destroy(wince_tls_context *ctx)
{
    if (!ctx)
        return;
    mbedtls_ssl_free(&ctx->ssl);
    mbedtls_ssl_config_free(&ctx->config);
    mbedtls_x509_crt_free(&ctx->ca);
    mbedtls_x509_crt_free(&ctx->chain);
    mbedtls_pk_free(&ctx->key);
    mbedtls_free(ctx);
    --contexts;
}

static int32_t create(uint32_t mode, uint32_t protocol, wince_tls_context **out, wince_tls_error *err)
{
    wince_tls_context *ctx;
    int rc;
    if (!out)
        return ERROR(err, WINCE_TLS_ARGUMENT, "missing context output");
    *out = NULL;
    if (!initialized)
        return ERROR(err, WINCE_TLS_STATE, "runtime unavailable");
    if (entropy_failed)
        return finish(err, WINCE_TLS_ENTROPY, 0, entropy_error, 0, "system RNG failed");
    if ((mode != WINCE_TLS_CLIENT && mode != WINCE_TLS_SERVER) ||
        (protocol != WINCE_TLS_BOTH && protocol != WINCE_TLS_1_2 && protocol != WINCE_TLS_1_3))
        return ERROR(err, WINCE_TLS_ARGUMENT, "unknown mode or protocol");
    ctx = mbedtls_calloc(1, sizeof(*ctx));
    if (!ctx)
        return ERROR(err, WINCE_TLS_MEMORY, "cannot allocate context");
    ++contexts;

    mbedtls_ssl_init(&ctx->ssl);
    mbedtls_ssl_config_init(&ctx->config);
    mbedtls_x509_crt_init(&ctx->ca);
    mbedtls_x509_crt_init(&ctx->chain);
    mbedtls_pk_init(&ctx->key);
    ctx->mode = mode;
    rc = mbedtls_ssl_config_defaults(&ctx->config,
             mode == WINCE_TLS_CLIENT ? MBEDTLS_SSL_IS_CLIENT : MBEDTLS_SSL_IS_SERVER,
             MBEDTLS_SSL_TRANSPORT_STREAM, MBEDTLS_SSL_PRESET_DEFAULT);
    if (rc) {
        destroy(ctx);
        return finish(err, WINCE_TLS_BACKEND, rc, 0, 0, NULL);
    }
    if (protocol != WINCE_TLS_BOTH) {
        mbedtls_ssl_protocol_version version = protocol == WINCE_TLS_1_2
            ? MBEDTLS_SSL_VERSION_TLS1_2 : MBEDTLS_SSL_VERSION_TLS1_3;
        mbedtls_ssl_conf_min_tls_version(&ctx->config, version);
        mbedtls_ssl_conf_max_tls_version(&ctx->config, version);
    }
    mbedtls_ssl_conf_rng(&ctx->config, random_bytes, NULL);
    mbedtls_ssl_conf_authmode(&ctx->config, mode == WINCE_TLS_CLIENT
                              ? MBEDTLS_SSL_VERIFY_REQUIRED : MBEDTLS_SSL_VERIFY_NONE);
    *out = ctx;
    return OK(err);
}

static int valid_blob(const uint8_t *data, uint32_t size)
{
    return data && size && size <= WINCE_TLS_DATA_MAX;
}

/* Return a terminated temporary PEM copy, or borrow exact binary DER. */
static const uint8_t *credential(const uint8_t *data, size_t *size, uint8_t **copy)
{
    *copy = NULL;
    if (*size < 11 || memcmp(data, "-----BEGIN ", 11))
        return data;
    if (data[*size - 1] == 0)
        return memchr(data, 0, *size - 1) ? NULL : data;
    if (memchr(data, 0, *size))
        return NULL;
    *copy = mbedtls_calloc(*size + 1, 1);
    if (!*copy)
        return NULL;
    memcpy(*copy, data, *size);
    ++*size;
    return *copy;
}

static int parse_chain(mbedtls_x509_crt *chain, const uint8_t *data, size_t size)
{
    uint8_t *copy;
    data = credential(data, &size, &copy);
    int rc = data ? mbedtls_x509_crt_parse(chain, data, size) : MBEDTLS_ERR_X509_BAD_INPUT_DATA;
    mbedtls_free(copy);
    if (rc) {
        mbedtls_x509_crt_free(chain);
        mbedtls_x509_crt_init(chain);
    }
    return rc;
}

static int32_t load_ca(wince_tls_context *ctx, const uint8_t *data, uint32_t size, wince_tls_error *err)
{
    if (!ctx || !valid_blob(data, size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "invalid CA buffer");
    if (ctx->state != CONFIGURING || ctx->mode != WINCE_TLS_CLIENT || ctx->have_ca)
        return ERROR(err, WINCE_TLS_STATE, "CA bundle requires an unconfigured client");
    int rc = parse_chain(&ctx->ca, data, size);
    if (rc)
        return finish(err, WINCE_TLS_CERTIFICATE, rc, 0, 0,
                      rc > 0 ? "CA bundle contains an unparseable certificate" : NULL);
    mbedtls_ssl_conf_ca_chain(&ctx->config, &ctx->ca, NULL);
    ctx->have_ca = 1;
    return OK(err);
}

static int32_t load_identity(wince_tls_context *ctx, const uint8_t *cert, uint32_t cert_size,
                             const uint8_t *key, uint32_t key_size, wince_tls_error *err)
{
    uint8_t *copy;
    size_t length = key_size;
    int rc;
    if (!ctx || !valid_blob(cert, cert_size) || !valid_blob(key, key_size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "invalid identity buffers");
    if (ctx->state != CONFIGURING || ctx->mode != WINCE_TLS_SERVER || ctx->have_identity)
        return ERROR(err, WINCE_TLS_STATE, "identity requires an unconfigured server");
    rc = parse_chain(&ctx->chain, cert, cert_size);
    if (rc)
        return finish(err, WINCE_TLS_CERTIFICATE, rc, 0, 0,
                      rc > 0 ? "chain contains an unparseable certificate" : NULL);
    key = credential(key, &length, &copy);
    rc = key ? mbedtls_pk_parse_key(&ctx->key, key, length, NULL, 0, random_bytes, NULL)
             : MBEDTLS_ERR_PK_BAD_INPUT_DATA;
    if (copy) {
        mbedtls_platform_zeroize(copy, length);
        mbedtls_free(copy);
    }
    if (!rc)
        rc = mbedtls_pk_check_pair(&ctx->chain.pk, &ctx->key, random_bytes, NULL);
    if (!rc)
        rc = mbedtls_ssl_conf_own_cert(&ctx->config, &ctx->chain, &ctx->key);
    if (rc) {
        mbedtls_pk_free(&ctx->key);
        mbedtls_pk_init(&ctx->key);
        mbedtls_x509_crt_free(&ctx->chain);
        mbedtls_x509_crt_init(&ctx->chain);
        if (entropy_failed)
            return finish(err, WINCE_TLS_ENTROPY, rc, entropy_error, 0, "system RNG failed");
        return finish(err, WINCE_TLS_CERTIFICATE, rc, 0, 0, NULL);
    }
    ctx->have_identity = 1;
    return OK(err);
}

static unsigned char lower(unsigned char c)
{
    return c >= 'A' && c <= 'Z' ? (unsigned char)(c + ('a' - 'A')) : c;
}

static int dns_name(const uint8_t *host, uint32_t size)
{
    unsigned label = 0;
    int letters = 0;
    if (!host || !size || size > 253)
        return 0;
    for (uint32_t i = 0; i < size; ++i) {
        unsigned char c = lower(host[i]);
        int alpha = c >= 'a' && c <= 'z';
        letters |= alpha;
        if (c == '.') {
            if (!label || host[i - 1] == '-')
                return 0;
            label = 0;
        } else {
            if (!(alpha || (c >= '0' && c <= '9') || (c == '-' && label)))
                return 0;
            if (++label > 63)
                return 0;
        }
    }
    return letters && label && host[size - 1] != '-';
}

static int32_t set_hostname(wince_tls_context *ctx, const uint8_t *host, uint32_t size, wince_tls_error *err)
{
    if (!ctx || !dns_name(host, size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "expected an ASCII DNS hostname");
    if (ctx->state != CONFIGURING)
        return ERROR(err, WINCE_TLS_STATE, "context already started");
    for (uint32_t i = 0; i < size; ++i)
        ctx->hostname[i] = (char)lower(host[i]);
    ctx->hostname[size] = '\0';
    return OK(err);
}

static int sni(void *user, mbedtls_ssl_context *ssl, const unsigned char *name, size_t size)
{
    const wince_tls_context *ctx = user;
    (void)ssl;
    if (strlen(ctx->hostname) != size)
        return MBEDTLS_ERR_SSL_UNRECOGNIZED_NAME;
    for (size_t i = 0; i < size; ++i)
        if ((unsigned char)ctx->hostname[i] != lower(name[i]))
            return MBEDTLS_ERR_SSL_UNRECOGNIZED_NAME;
    return 0;
}

static int transport_result(wince_tls_context *ctx, int result, size_t limit, int sending)
{
    if (result >= 0 && (size_t)result <= limit && (!sending || result > 0))
        return result;
    if (result == WINCE_TLS_TRANSPORT_TIMEOUT) {
        ctx->transport_status = WINCE_TLS_TIMEOUT;
        return MBEDTLS_ERR_SSL_TIMEOUT;
    }
    ctx->transport_status = WINCE_TLS_IO;
    return sending ? MBEDTLS_ERR_NET_SEND_FAILED : MBEDTLS_ERR_NET_RECV_FAILED;
}

static int send_data(void *user, const unsigned char *data, size_t size)
{
    wince_tls_context *ctx = user;
    int rc = ctx->transport.send(ctx->transport.user, data, (uint32_t)size, &ctx->os_error);
    return transport_result(ctx, rc, size, 1);
}

static int recv_data(void *user, unsigned char *data, size_t size)
{
    wince_tls_context *ctx = user;
    int rc = ctx->transport.recv(ctx->transport.user, data, (uint32_t)size, &ctx->os_error);
    return transport_result(ctx, rc, size, 0);
}

static int32_t attach(wince_tls_context *ctx, const wince_tls_transport *transport, wince_tls_error *err)
{
    if (!ctx || !transport || !transport->send || !transport->recv)
        return ERROR(err, WINCE_TLS_ARGUMENT, "missing transport callbacks");
    if (ctx->state != CONFIGURING || ctx->transport.send)
        return ERROR(err, WINCE_TLS_STATE, "context already has a transport or started");
    ctx->transport = *transport;
    return OK(err);
}

static int verify_leaf(void *unused, mbedtls_x509_crt *crt, int depth, uint32_t *flags)
{
    (void)unused;
    /* Require a SAN extension before relying on Mbed TLS DNS verification.
     * With SAN present its verifier requires a matching DNS SAN. */
    if (!depth && !mbedtls_x509_crt_has_ext_type(crt, MBEDTLS_X509_EXT_SUBJECT_ALT_NAME))
        *flags |= MBEDTLS_X509_BADCERT_CN_MISMATCH;
    return 0;
}

static int tls_failure(wince_tls_context *ctx, wince_tls_error *err, int rc)
{
    uint32_t flags = mbedtls_ssl_get_verify_result(&ctx->ssl);
    ctx->state = FAILED;
    if (flags == UINT32_MAX)
        flags = 0;
    if (entropy_failed)
        return finish(err, WINCE_TLS_ENTROPY, rc, entropy_error, flags, "system RNG failed");
    if (ctx->transport_status)
        return finish(err, ctx->transport_status, rc, ctx->os_error, flags, NULL);
    if (flags || rc == MBEDTLS_ERR_X509_CERT_VERIFY_FAILED)
        return finish(err, WINCE_TLS_CERTIFICATE, rc, 0, flags, NULL);
    if (rc == 0 || rc == MBEDTLS_ERR_SSL_CONN_EOF)
        return finish(err, WINCE_TLS_TRUNCATED, rc, 0, 0, "TCP EOF before TLS close_notify");
    return finish(err, WINCE_TLS_BACKEND, rc, 0, 0, NULL);
}

static int32_t handshake(wince_tls_context *ctx, wince_tls_error *err)
{
    int rc;
    if (!ctx || ctx->state != CONFIGURING || !ctx->transport.send ||
        (ctx->mode == WINCE_TLS_CLIENT && (!ctx->have_ca || !ctx->hostname[0])) ||
        (ctx->mode == WINCE_TLS_SERVER && !ctx->have_identity))
        return ERROR(err, WINCE_TLS_STATE, "handshake prerequisites missing");
    if (entropy_failed)
        return finish(err, WINCE_TLS_ENTROPY, 0, entropy_error, 0, "system RNG failed");
    ctx->state = HANDSHAKING;
    uint32_t clock_error = 0;
    if (ctx->mode == WINCE_TLS_CLIENT) {
        if (!wince_clock_valid(&clock_error)) {
            ctx->state = FAILED;
            return finish(err, WINCE_TLS_CLOCK, 0, clock_error, 0, "invalid system UTC clock");
        }
        mbedtls_ssl_conf_verify(&ctx->config, verify_leaf, NULL);
    } else if (ctx->hostname[0])
        mbedtls_ssl_conf_sni(&ctx->config, sni, ctx);
    rc = mbedtls_ssl_setup(&ctx->ssl, &ctx->config);
    if (!rc && ctx->mode == WINCE_TLS_CLIENT)
        rc = mbedtls_ssl_set_hostname(&ctx->ssl, ctx->hostname);
    if (!rc) {
        mbedtls_ssl_set_bio(&ctx->ssl, ctx, send_data, recv_data, NULL);
        rc = mbedtls_ssl_handshake(&ctx->ssl);
    }
    if (rc)
        return tls_failure(ctx, err, rc);
    if (ctx->mode == WINCE_TLS_CLIENT &&
        (mbedtls_ssl_get_verify_result(&ctx->ssl) || !mbedtls_ssl_get_peer_cert(&ctx->ssl))) {
        ctx->state = FAILED;
        return finish(err, WINCE_TLS_CERTIFICATE, 0, 0, mbedtls_ssl_get_verify_result(&ctx->ssl),
                      "peer verification did not complete");
    }
    ctx->state = OPEN;
    return OK(err);
}

static int32_t read_tls(wince_tls_context *ctx, uint8_t *data, uint32_t size,
                        uint32_t *count, wince_tls_error *err)
{
    if (!count || !valid_blob(data, size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "invalid read buffer");
    *count = 0;
    if (!ctx || ctx->state != OPEN)
        return ERROR(err, WINCE_TLS_STATE, "context is not open");
    if (ctx->peer_closed)
        return OK(err);
    int rc = mbedtls_ssl_read(&ctx->ssl, data, size);
    if (rc == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY) {
        ctx->peer_closed = 1;
        return OK(err);
    }
    if (rc <= 0)
        return tls_failure(ctx, err, rc);
    *count = (uint32_t)rc;
    return OK(err);
}

static int32_t write_tls(wince_tls_context *ctx, const uint8_t *data, uint32_t size,
                         uint32_t *count, wince_tls_error *err)
{
    if (!count || !valid_blob(data, size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "invalid write buffer");
    *count = 0;
    if (!ctx || ctx->state != OPEN || ctx->sent_close || ctx->peer_closed)
        return ERROR(err, WINCE_TLS_STATE, "write requires an open session");
    int rc = mbedtls_ssl_write(&ctx->ssl, data, size);
    if (rc <= 0)
        return tls_failure(ctx, err, rc);
    *count = (uint32_t)rc;
    return OK(err);
}

static int32_t close_notify(wince_tls_context *ctx, wince_tls_error *err)
{
    if (!ctx || ctx->state != OPEN)
        return ERROR(err, WINCE_TLS_STATE, "context is not open");
    if (!ctx->sent_close) {
        int rc = mbedtls_ssl_close_notify(&ctx->ssl);
        if (rc)
            return tls_failure(ctx, err, rc);
        ctx->sent_close = 1;
    }
    return OK(err);
}

static int32_t info(wince_tls_context *ctx, wince_tls_info *out, wince_tls_error *err)
{
    if (!ctx || ctx->state != OPEN || !out)
        return ERROR(err, WINCE_TLS_STATE, "no negotiated session");
    memset(out, 0, sizeof(*out));
    out->protocol = mbedtls_ssl_get_version_number(&ctx->ssl) == MBEDTLS_SSL_VERSION_TLS1_3
                    ? WINCE_TLS_1_3 : WINCE_TLS_1_2;
    out->cipher_suite = (uint32_t)mbedtls_ssl_get_ciphersuite_id_from_ssl(&ctx->ssl);
    out->verify_flags = mbedtls_ssl_get_verify_result(&ctx->ssl);
    out->peer_verified = ctx->mode == WINCE_TLS_CLIENT && out->verify_flags == 0;
    copy_text(out->cipher_name, sizeof(out->cipher_name), mbedtls_ssl_get_ciphersuite(&ctx->ssl));
    return OK(err);
}

static int32_t verify_certificate(const uint8_t *ca, uint32_t ca_size, const uint8_t *chain,
                                  uint32_t chain_size, const uint8_t *hostname, uint32_t host_size,
                                  wince_tls_error *err)
{
    mbedtls_x509_crt trust, peer;
    uint32_t flags = 0, os = 0;
    char host[254];
    int rc;
    if (!initialized)
        return ERROR(err, WINCE_TLS_STATE, "runtime is not initialized");
    if (!valid_blob(ca, ca_size) || !valid_blob(chain, chain_size) || !dns_name(hostname, host_size))
        return ERROR(err, WINCE_TLS_ARGUMENT, "invalid certificate, trust bundle, or hostname");
    if (!wince_clock_valid(&os))
        return finish(err, WINCE_TLS_CLOCK, 0, os, 0, "invalid system UTC clock");
    for (uint32_t i = 0; i < host_size; ++i)
        host[i] = (char)lower(hostname[i]);
    host[host_size] = '\0';
    mbedtls_x509_crt_init(&trust);
    mbedtls_x509_crt_init(&peer);
    rc = parse_chain(&trust, ca, ca_size);
    if (!rc)
        rc = parse_chain(&peer, chain, chain_size);
    if (!rc) {
        rc = mbedtls_x509_crt_verify(&peer, &trust, NULL, host, &flags, verify_leaf, NULL);
        if (!rc)
            rc = mbedtls_x509_crt_check_extended_key_usage(&peer,
                 MBEDTLS_OID_SERVER_AUTH, MBEDTLS_OID_SIZE(MBEDTLS_OID_SERVER_AUTH));
    }
    mbedtls_x509_crt_free(&peer);
    mbedtls_x509_crt_free(&trust);
    if (rc)
        return finish(err, WINCE_TLS_CERTIFICATE, rc, 0, flags,
                      rc > 0 ? "bundle contains an unparseable certificate" : NULL);
    return OK(err);
}

static int32_t memory_usage(wince_tls_memory *out, wince_tls_error *err)
{
    if (!initialized)
        return ERROR(err, WINCE_TLS_STATE, "runtime is not initialized");
    if (!out)
        return ERROR(err, WINCE_TLS_ARGUMENT, "missing memory output");
    wince_heap_usage(&out->live_bytes, &out->peak_bytes);
    return OK(err);
}

static const wince_tls_api api = {
    sizeof(wince_tls_api), initialize, shutdown_runtime, entropy_check, self_test,
    create, destroy, load_ca, load_identity, set_hostname, attach, handshake,
    read_tls, write_tls, close_notify, info, verify_certificate, memory_usage
};

uint32_t WinceTlsVersion(void)
{
    return WINCE_TLS_ABI;
}

const wince_tls_api *WinceTlsGetApi(uint32_t version)
{
    return version == WINCE_TLS_ABI ? &api : NULL;
}

uint32_t WinceRuntimeVersion(void)
{
    return WINCE_RUNTIME_VERSION;
}
