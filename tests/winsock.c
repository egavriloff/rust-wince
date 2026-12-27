// Compile against the CE SDK headers with the ARM target and 16-bit wchar_t.
#include <winsock2.h>
#include <stddef.h>

#define CHECK(expr) _Static_assert((expr), #expr)
#define FIELD(type, field, offset) CHECK(offsetof(type, field) == offset)
CHECK(sizeof(SOCKET) == 4 && INVALID_SOCKET == 0xffffffffu && SOCKET_ERROR == -1);
CHECK(AF_INET == 2 && SOCK_STREAM == 1 && IPPROTO_TCP == 6);
CHECK(SD_RECEIVE == 0 && SD_SEND == 1 && SD_BOTH == 2);
CHECK(sizeof(WSADATA) == 400 && _Alignof(WSADATA) == 4);
FIELD(WSADATA, wVersion, 0);
FIELD(WSADATA, wHighVersion, 2);
FIELD(WSADATA, szDescription, 4);
FIELD(WSADATA, szSystemStatus, 261);
FIELD(WSADATA, iMaxSockets, 390);
FIELD(WSADATA, iMaxUdpDg, 392);
FIELD(WSADATA, lpVendorInfo, 396);
CHECK(sizeof(SOCKADDR_IN) == 16 && _Alignof(SOCKADDR_IN) == 4);
FIELD(SOCKADDR_IN, sin_family, 0);
FIELD(SOCKADDR_IN, sin_port, 2);
FIELD(SOCKADDR_IN, sin_addr, 4);
FIELD(SOCKADDR_IN, sin_zero, 8);
CHECK(sizeof(SOCKADDR) == 16 && _Alignof(SOCKADDR) == 2);
FIELD(SOCKADDR, sa_family, 0);
FIELD(SOCKADDR, sa_data, 2);

#define API(name, ret, ...) CHECK(__builtin_types_compatible_p(__typeof__(&name), ret (PASCAL *)(__VA_ARGS__)))
API(WSAStartup, int, unsigned short, WSADATA *);
API(WSACleanup, int, void);
API(WSAGetLastError, int, void);
API(socket, unsigned int, int, int, int);
API(closesocket, int, SOCKET);
API(connect, int, SOCKET, const SOCKADDR *, int);
API(bind, int, SOCKET, const SOCKADDR *, int);
API(listen, int, SOCKET, int);
API(accept, SOCKET, SOCKET, SOCKADDR *, int *);
API(getsockname, int, SOCKET, SOCKADDR *, int *);
API(getpeername, int, SOCKET, SOCKADDR *, int *);
API(recv, int, SOCKET, char *, int, int);
API(send, int, SOCKET, const char *, int, int);
API(shutdown, int, SOCKET, int);

#include <ws2tcpip.h>
CHECK(SOCK_DGRAM == 2 && IPPROTO_UDP == 17 && IPPROTO_IP == 0);
CHECK(WSAENOPROTOOPT == 10042 && WSAEWOULDBLOCK == 10035);
CHECK(sizeof(int) == 4 && sizeof(BOOL) == 4 && sizeof(u_long) == 4);
CHECK(IP_MULTICAST_LOOP == 4);
CHECK(SOL_SOCKET == 0xffff && SO_BROADCAST == 32 && SO_ERROR == 0x1007);
CHECK(SO_SNDTIMEO == 0x1005 && SO_RCVTIMEO == 0x1006);
CHECK(TCP_NODELAY == 1 && IP_TTL == 7 && FIONBIO == 0x8004667eU);
CHECK(sizeof(fd_set) == 260 && _Alignof(fd_set) == 4 && FD_SETSIZE == 64);
FIELD(fd_set, fd_count, 0);
FIELD(fd_set, fd_array, 4);
CHECK(sizeof(struct timeval) == 8 && _Alignof(struct timeval) == 4);
FIELD(struct timeval, tv_sec, 0);
FIELD(struct timeval, tv_usec, 4);
CHECK(sizeof(struct addrinfo) == 32 && _Alignof(struct addrinfo) == 4);
FIELD(struct addrinfo, ai_flags, 0);
FIELD(struct addrinfo, ai_family, 4);
FIELD(struct addrinfo, ai_socktype, 8);
FIELD(struct addrinfo, ai_protocol, 12);
FIELD(struct addrinfo, ai_addrlen, 16);
FIELD(struct addrinfo, ai_canonname, 20);
FIELD(struct addrinfo, ai_addr, 24);
FIELD(struct addrinfo, ai_next, 28);
API(getaddrinfo, int, const char *, const char *, const struct addrinfo *, struct addrinfo **);
API(freeaddrinfo, void, struct addrinfo *);
API(sendto, int, SOCKET, const char *, int, int, const SOCKADDR *, int);
API(recvfrom, int, SOCKET, char *, int, int, SOCKADDR *, int *);
API(ioctlsocket, int, SOCKET, long, unsigned long *);
API(getsockopt, int, SOCKET, int, int, char *, int *);
API(setsockopt, int, SOCKET, int, int, const char *, int);
API(select, int, int, fd_set *, fd_set *, fd_set *, const struct timeval *);
