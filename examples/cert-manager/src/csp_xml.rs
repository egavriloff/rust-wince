use alloc::{format, string::String};
use core::fmt::Write as _;

pub const STORE: &str = "Privileged Execution Trust Authorities";

#[derive(Clone, Copy)]
pub enum Request<'a> {
    Query,
    Install(&'a [u8]),
    Remove,
}

pub fn thumbprint(digest: &[u8; 20]) -> String {
    let mut output = String::with_capacity(40);
    for byte in digest {
        let _ = write!(output, "{byte:02X}");
    }
    output
}

pub fn document(digest: &[u8; 20], request: Request<'_>) -> String {
    let key = thumbprint(digest);
    let entry = match request {
        Request::Query => format!("<characteristic-query type=\"{key}\"/>"),
        Request::Install(der) => {
            let encoded = base64(der);
            format!(
                "<characteristic type=\"{key}\"><parm name=\"EncodedCertificate\" value=\"{encoded}\"/></characteristic>"
            )
        }
        Request::Remove => format!("<nocharacteristic type=\"{key}\"/>"),
    };
    format!(
        "<wap-provisioningdoc><characteristic type=\"CertificateStore\"><characteristic type=\"{STORE}\">{entry}</characteristic></characteristic></wap-provisioningdoc>"
    )
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = usize::from(chunk[0]);
        let b = usize::from(*chunk.get(1).unwrap_or(&0));
        let c = usize::from(*chunk.get(2).unwrap_or(&0));
        output.push(ALPHABET[a >> 2] as char);
        output.push(ALPHABET[((a & 3) << 4) | (b >> 4)] as char);
        output.push(if chunk.len() > 1 {
            ALPHABET[((b & 15) << 2) | (c >> 6)] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            ALPHABET[c & 63] as char
        } else {
            '='
        });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_requested_thumbprint_and_privileged_store_are_addressed() {
        let digest = [0xab; 20];
        let key = "AB".repeat(20);
        assert_eq!(thumbprint(&digest), key);
        for (request, node) in [
            (
                Request::Query,
                format!("<characteristic-query type=\"{key}\"/>"),
            ),
            (
                Request::Install(b"abcde"),
                format!(
                    "<characteristic type=\"{key}\"><parm name=\"EncodedCertificate\" value=\"YWJjZGU=\"/></characteristic>"
                ),
            ),
            (
                Request::Remove,
                format!("<nocharacteristic type=\"{key}\"/>"),
            ),
        ] {
            assert_eq!(
                document(&digest, request),
                format!(
                    "<wap-provisioningdoc><characteristic type=\"CertificateStore\"><characteristic type=\"Privileged Execution Trust Authorities\">{node}</characteristic></characteristic></wap-provisioningdoc>"
                )
            );
        }
        assert_eq!(base64(&[0xff]), "/w==");
        assert_eq!(base64(&[0xff, 0xee, 0xdd]), "/+7d");
    }
}
