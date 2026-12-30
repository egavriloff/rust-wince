#include <windows.h>
#include <wincrypt.h>
#include <stddef.h>

_Static_assert(sizeof(CERT_CONTEXT) == 20 && _Alignof(CERT_CONTEXT) == 4, "CERT_CONTEXT");
_Static_assert(offsetof(CERT_CONTEXT, dwCertEncodingType) == 0, "encoding");
_Static_assert(offsetof(CERT_CONTEXT, pbCertEncoded) == 4, "encoded pointer");
_Static_assert(offsetof(CERT_CONTEXT, cbCertEncoded) == 8, "encoded length");
_Static_assert(offsetof(CERT_CONTEXT, pCertInfo) == 12, "info pointer");
_Static_assert(offsetof(CERT_CONTEXT, hCertStore) == 16, "store handle");
_Static_assert(sizeof(HCRYPTPROV) == 4, "provider handle");
_Static_assert(CERT_STORE_PROV_SYSTEM == 10, "Unicode system provider");
_Static_assert(CERT_SYSTEM_STORE_LOCAL_MACHINE == 0x20000, "machine store flag");

typedef HCERTSTORE (WINAPI *Open)(LPCSTR, DWORD, HCRYPTPROV, DWORD, const void *);
typedef BOOL (WINAPI *Close)(HCERTSTORE, DWORD);
typedef PCCERT_CONTEXT (WINAPI *Enumerate)(HCERTSTORE, PCCERT_CONTEXT);
typedef BOOL (WINAPI *Free)(PCCERT_CONTEXT);
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertOpenStore), Open), "open ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertCloseStore), Close), "close ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertEnumCertificatesInStore), Enumerate), "enumerate ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertFreeCertificateContext), Free), "free ABI");

typedef BOOL (WINAPI *Delete)(PCCERT_CONTEXT);
typedef DWORD (WINAPI *Name)(PCCERT_CONTEXT,DWORD,DWORD,void *,LPWSTR,DWORD);
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertDeleteCertificateFromStore), Delete), "delete ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CertGetNameStringW), Name), "name ABI");
_Static_assert(CERT_NAME_SIMPLE_DISPLAY_TYPE == 4, "display name type");

// The trust runner reads only DWORD policy values and owns the opened key.
typedef LONG (WINAPI *OpenRegistry)(HKEY, LPCWSTR, DWORD, REGSAM, PHKEY);
typedef LONG (WINAPI *QueryRegistry)(HKEY, LPCWSTR, LPDWORD, LPDWORD, LPBYTE, LPDWORD);
typedef LONG (WINAPI *CloseRegistry)(HKEY);
_Static_assert(sizeof(HKEY) == 4 && sizeof(LONG) == 4, "registry ARM layout");
_Static_assert(__builtin_types_compatible_p(__typeof__(&RegOpenKeyExW), OpenRegistry), "registry open ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&RegQueryValueExW), QueryRegistry), "registry query ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&RegCloseKey), CloseRegistry), "registry close ABI");
