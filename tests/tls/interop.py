"""Exercise the published v1 ABI against Python's independent OpenSSL peer."""

import ctypes as C
from contextlib import contextmanager
import errno
import os
from pathlib import Path
import socket
import ssl
import threading
import unittest

LIB = C.CDLL(os.environ["WINCE_TEST_LIB"])
FIXTURES = Path(os.environ["WINCE_TEST_FIXTURES"])
EMBEDDED = Path("examples/wince-tls-test/fixtures")

I = C.c_int32
U = C.c_uint32
P = C.c_void_p
B = C.c_char_p
PU = C.POINTER(U)


class Error(C.Structure):
    _fields_ = [("backend", I), ("os_error", U), ("flags", U), ("message", C.c_char * 160)]

    def describe(self):
        return self.backend, self.os_error, self.flags, self.message.decode("ascii", "replace")


class Memory(C.Structure):
    _fields_ = [("live", U), ("peak", U)]


class Info(C.Structure):
    _fields_ = [
        ("protocol", U), ("suite", U), ("flags", U), ("verified", U),
        ("cipher", C.c_char * 64),
    ]


E = C.POINTER(Error)
SEND = C.CFUNCTYPE(I, P, P, U, PU)
RECV = C.CFUNCTYPE(I, P, P, U, PU)


class Transport(C.Structure):
    _fields_ = [("user", P), ("send", SEND), ("recv", RECV)]


F = C.CFUNCTYPE


class Api(C.Structure):
    _fields_ = [
        ("size", U),
        ("initialize", F(I, E)), ("shutdown", F(I, E)),
        ("entropy", F(I, E)), ("kat", F(I, E)),
        ("create", F(I, U, U, C.POINTER(P), E)), ("destroy", F(None, P)),
        ("ca", F(I, P, B, U, E)), ("identity", F(I, P, B, U, B, U, E)),
        ("name", F(I, P, B, U, E)), ("attach", F(I, P, C.POINTER(Transport), E)),
        ("handshake", F(I, P, E)), ("read", F(I, P, P, U, PU, E)),
        ("write", F(I, P, B, U, PU, E)), ("close", F(I, P, E)),
        ("info", F(I, P, C.POINTER(Info), E)),
        ("verify", F(I, B, U, B, U, B, U, E)),
        ("memory", F(I, C.POINTER(Memory), E)),
    ]


LIB.WinceTlsVersion.restype = U
LIB.WinceTlsGetApi.argtypes = [U]
LIB.WinceTlsGetApi.restype = C.POINTER(Api)
LIB.test_fail.argtypes = [I, I, I, I]
LIB.test_fail.restype = None
API = LIB.WinceTlsGetApi(1).contents
VERSIONS = {12: ssl.TLSVersion.TLSv1_2, 13: ssl.TLSVersion.TLSv1_3}
HOST = b"tls.example.test"


def blob(data):
    return data, len(data)


def pem(name, folder=FIXTURES):
    return (folder / f"{name}.pem").read_bytes()


class Tests(unittest.TestCase):
    def tearDown(self):
        LIB.test_fail(0, 0, 0, 0)

    def call(self, operation, *args, status=0):
        error = Error()
        actual = operation(*args, C.byref(error))
        self.assertEqual(actual, status, error.describe())
        return error

    @contextmanager
    def runtime(self):
        self.call(API.initialize)
        try:
            yield
        finally:
            self.call(API.shutdown)

    @contextmanager
    def context(self, mode, version):
        ctx = P()
        self.call(API.create, mode, version, C.byref(ctx))
        self.assertTrue(ctx.value)
        try:
            yield ctx
        finally:
            API.destroy(ctx)

    def attach(self, ctx, sock):
        def transfer(operation, os_error):
            try:
                return operation()
            except TimeoutError:
                os_error[0] = errno.ETIMEDOUT
                return -2
            except OSError as error:
                os_error[0] = error.errno or errno.EIO
                return -1

        @SEND
        def send(_, data, length, error):
            # Force short writes even on a writable socket.
            return transfer(lambda: sock.send(C.string_at(data, min(length, 173))), error)

        @RECV
        def recv(_, data, length, error):
            def read():
                received = sock.recv(min(length, 113))
                if received:
                    C.memmove(data, received, len(received))
                return len(received)

            return transfer(read, error)

        transport = Transport(None, send, recv)
        self.call(API.attach, ctx, C.byref(transport))
        return transport

    def test_api_lifecycle_and_kats(self):
        self.assertEqual(LIB.WinceTlsVersion(), 1)
        self.assertFalse(LIB.WinceTlsGetApi(0))
        self.assertEqual(API.size, C.sizeof(Api))
        self.call(API.kat, status=-2)
        with self.runtime():
            self.call(API.initialize, status=-2)
            self.call(API.entropy)
            self.call(API.kat)
            with self.context(1, 0) as ctx:
                self.call(API.shutdown, status=-2)
                self.call(API.handshake, ctx, status=-2)
                self.call(API.name, ctx, *blob(b"127.0.0.1"), status=-1)
                self.call(API.ca, ctx, *blob(b"bad"), status=-5)
                self.call(API.ca, ctx, *blob(pem("ca")))
                self.call(API.ca, ctx, *blob(pem("ca")), status=-2)
        with self.runtime():
            self.call(API.kat)

    def test_heap_accounting(self):
        with self.runtime():
            memory = Memory()
            self.call(API.memory, C.byref(memory))
            baseline = memory.live
            with self.context(1, 13) as ctx:
                self.call(API.ca, ctx, *blob(pem("ca")))
                self.call(API.memory, C.byref(memory))
                self.assertGreater(memory.live, baseline)
                self.assertGreaterEqual(memory.peak, memory.live)
                peak = memory.peak
            self.call(API.memory, C.byref(memory))
            self.assertEqual(memory.live, baseline)
            self.assertEqual(memory.peak, peak)

    def test_entropy_and_clock_fail_closed(self):
        LIB.test_fail(1, 0, 0, 0)
        self.assertEqual(self.call(API.initialize, status=-3).os_error, errno.EACCES)
        LIB.test_fail(0, 0, 0, 0)
        with self.runtime(), self.context(1, 13) as ctx:
            left, right = socket.socketpair()
            with left, right:
                connection = self.attach(ctx, left)
                self.call(API.ca, ctx, *blob(pem("ca")))
                self.call(API.name, ctx, *blob(HOST))
                LIB.test_fail(0, 0, 0, 1)
                self.assertEqual(self.call(API.handshake, ctx, status=-9).os_error, errno.EIO)
                self.assertIsNotNone(connection)

        LIB.test_fail(0, 0, 0, 0)
        with self.runtime(), self.context(1, 13) as ctx:
            left, right = socket.socketpair()
            with left, right:
                connection = self.attach(ctx, left)
                self.call(API.ca, ctx, *blob(pem("ca")))
                self.call(API.name, ctx, *blob(HOST))
                LIB.test_fail(0, 1, 0, 0)
                self.assertEqual(self.call(API.handshake, ctx, status=-3).os_error, errno.EIO)
                LIB.test_fail(0, 0, 0, 0)
                self.call(API.entropy, status=-3)
                self.assertIsNotNone(connection)

        self.call(API.initialize)
        LIB.test_fail(0, 0, 1, 0)
        self.assertEqual(self.call(API.shutdown, status=-3).os_error, errno.EIO)
        LIB.test_fail(0, 0, 0, 0)
        with self.runtime():
            self.call(API.entropy)

    def test_offline_embedded_fixtures(self):
        with self.runtime():
            for ca, leaf, host, flags in [
                ("ca", "server", HOST, 0), ("other-ca", "server", HOST, 8),
                ("ca", "expired", HOST, 1), ("ca", "server", b"wrong.example.test", 4),
            ]:
                with self.subTest(ca=ca, leaf=leaf, host=host):
                    error = self.call(API.verify, *blob(pem(ca, EMBEDDED)), *blob(pem(leaf, EMBEDDED)),
                                      *blob(host), status=-5 if flags else 0)
                    self.assertEqual(error.flags, flags, error.describe())

    def interop(self, mode, version, *, ca="ca", leaf="server", host=HOST, flags=0,
                truncate=False, wanted_sni=HOST):
        sent = b"payload from client"
        reply = b"payload from server"
        peer = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER if mode == 1 else ssl.PROTOCOL_TLS_CLIENT)
        peer.minimum_version = peer.maximum_version = VERSIONS[version]
        seen_sni = []
        if mode == 1:
            peer.load_cert_chain(FIXTURES / f"{leaf}.pem", FIXTURES / "server.key")
            peer.set_servername_callback(lambda _sock, servername, _context: seen_sni.append(servername))
        else:
            peer.load_verify_locations(FIXTURES / "ca.pem")

        left, right = socket.socketpair()
        left.settimeout(4)
        right.settimeout(4)
        peer_errors = []

        def exchange():
            try:
                wrap = peer.wrap_socket(right, server_side=mode == 1,
                                        server_hostname=HOST.decode() if mode == 2 else None)
                with wrap:
                    if mode == 1:
                        self.assertEqual(wrap.recv(1024), sent)
                        wrap.sendall(reply)
                    else:
                        wrap.sendall(sent)
                        self.assertEqual(wrap.recv(1024), reply)
                    if truncate:
                        return
                    with wrap.unwrap():
                        pass
            except ssl.SSLError as error:
                if not flags:
                    peer_errors.append(error)
            except Exception as error:
                peer_errors.append(error)
            finally:
                right.close()

        with left, right, self.runtime(), self.context(mode, version) as ctx:
            io = self.attach(ctx, left)
            if mode == 1:
                self.call(API.ca, ctx, *blob(pem(ca)))
                self.call(API.name, ctx, *blob(host))
            else:
                key = (FIXTURES / "server.key").read_bytes()
                self.call(API.identity, ctx, *blob(b"bad"), *blob(key), status=-5)
                self.call(API.identity, ctx, *blob(pem(leaf)), *blob(key))
                self.call(API.name, ctx, *blob(wanted_sni))
            thread = threading.Thread(target=exchange)
            thread.start()
            try:
                bad_sni = mode == 2 and wanted_sni != HOST
                error = self.call(API.handshake, ctx, status=-5 if flags else -4 if bad_sni else 0)
                if flags:
                    self.assertEqual(error.flags, flags, error.describe())
                    return
                if bad_sni:
                    return

                info = Info()
                self.call(API.info, ctx, C.byref(info))
                self.assertEqual(info.protocol, version)
                self.assertEqual(info.verified, int(mode == 1))
                self.assertTrue(info.cipher)
                self.assertGreater(info.suite, 0)
                count = U()
                buf = C.create_string_buffer(1024)
                if mode == 1:
                    self.call(API.write, ctx, *blob(sent), C.byref(count))
                    self.assertEqual(count.value, len(sent))
                    self.call(API.read, ctx, buf, len(buf), C.byref(count))
                    self.assertEqual(buf.raw[:count.value], reply)
                else:
                    self.call(API.read, ctx, buf, len(buf), C.byref(count))
                    self.assertEqual(buf.raw[:count.value], sent)
                    self.call(API.write, ctx, *blob(reply), C.byref(count))
                    self.assertEqual(count.value, len(reply))
                if truncate:
                    self.call(API.read, ctx, buf, len(buf), C.byref(count), status=-10)
                else:
                    self.call(API.read, ctx, buf, len(buf), C.byref(count))
                    self.assertEqual(count.value, 0)
                    self.call(API.close, ctx)
                    self.call(API.close, ctx)
                self.assertIsNotNone(io)
            finally:
                thread.join(6)
                self.assertFalse(thread.is_alive(), "OpenSSL peer timed out")
                if not (mode == 2 and wanted_sni != HOST):
                    self.assertEqual(peer_errors, [])
                if mode == 1:
                    self.assertEqual(seen_sni, [host.decode()])

    def test_tls12_client(self):
        self.interop(1, 12)

    def test_tls13_client(self):
        self.interop(1, 13)

    def test_tls12_server(self):
        self.interop(2, 12)

    def test_tls13_server(self):
        self.interop(2, 13)

    def test_negative_handshakes(self):
        for version in (12, 13):
            for options in [
                {"ca": "other-ca", "flags": 8}, {"host": b"wrong.example.test", "flags": 4},
                {"leaf": "expired", "flags": 1}, {"leaf": "cn-only", "flags": 4},
            ]:
                with self.subTest(version=version, **options):
                    self.interop(1, version, **options)

    def test_server_rejects_mismatched_sni(self):
        self.interop(2, 13, wanted_sni=b"wrong.example.test")

    def test_truncated_record_stream(self):
        self.interop(1, 13, truncate=True)

    def test_transport_timeout(self):
        with self.runtime(), self.context(1, 13) as ctx:
            left, right = socket.socketpair()
            with left, right:
                left.settimeout(0.1)
                io = self.attach(ctx, left)
                self.call(API.ca, ctx, *blob(pem("ca")))
                self.call(API.name, ctx, *blob(HOST))
                error = self.call(API.handshake, ctx, status=-7)
                self.assertEqual(error.os_error, errno.ETIMEDOUT)
                self.assertIsNotNone(io)


if __name__ == "__main__":
    print(f"TLS peer: {ssl.OPENSSL_VERSION}", flush=True)
    unittest.main(verbosity=2)
