use std::fmt::Write;

use application::{FileStorage, StorageError, UploadTarget};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

const VALID_SECONDS: u32 = 300;

#[derive(Clone)]
pub struct S3Settings {
    /// Such as `https://s3.ap-southeast-1.amazonaws.com`, without the bucket.
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// Where diners load photos from, without a trailing slash.
    pub public_url: String,
}

/// Any S3-compatible store. The browser uploads straight to it with a link
/// that works for five minutes, so photos never pass through the API.
pub struct S3Storage {
    http: reqwest::Client,
    settings: S3Settings,
}

impl S3Storage {
    pub fn new(http: reqwest::Client, settings: S3Settings) -> Self {
        Self { http, settings }
    }

    /// AWS Signature Version 4 in the query string. `content-type` is signed,
    /// so the link can't be used to upload something else.
    fn signed_put(&self, name: &str, content_type: &str, now: DateTime<Utc>) -> String {
        let s = &self.settings;
        let host = s.endpoint.split_once("://").map_or(s.endpoint.as_str(), |(_, host)| host);
        let path = format!("/{}/{}", encode(&s.bucket), encode(name));
        let date = now.format("%Y%m%d").to_string();
        let time = now.format("%Y%m%dT%H%M%SZ").to_string();
        let scope = format!("{date}/{}/s3/aws4_request", s.region);
        let query = format!(
            "X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential={}&X-Amz-Date={time}&X-Amz-Expires={VALID_SECONDS}&X-Amz-SignedHeaders=content-type%3Bhost",
            encode(&format!("{}/{scope}", s.access_key)),
        );
        let request = format!(
            "PUT\n{path}\n{query}\ncontent-type:{content_type}\nhost:{host}\n\ncontent-type;host\nUNSIGNED-PAYLOAD"
        );
        let signature = sign(&s.secret_key, &date, &s.region, &time, &scope, &request);
        format!("{}{path}?{query}&X-Amz-Signature={signature}", s.endpoint)
    }
}

fn sign(secret: &str, date: &str, region: &str, time: &str, scope: &str, request: &str) -> String {
    let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", hex(&Sha256::digest(request)));
    let mut key = hmac(format!("AWS4{secret}").as_bytes(), date);
    for part in [region, "s3", "aws4_request"] {
        key = hmac(&key, part);
    }
    hex(&hmac(&key, &text))
}

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    // HMAC accepts a key of any length, so this can't fail.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else { return vec![] };
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn encode(raw: &str) -> String {
    raw.bytes().fold(String::new(), |mut text, byte| {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
        text
    })
}

#[async_trait]
impl FileStorage for S3Storage {
    fn upload_target(
        &self,
        name: &str,
        content_type: &str,
        now: DateTime<Utc>,
    ) -> Result<UploadTarget, StorageError> {
        Ok(UploadTarget {
            upload_url: self.signed_put(name, content_type, now),
            public_url: format!("{}/{name}", self.settings.public_url),
        })
    }

    async fn put(
        &self,
        name: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, StorageError> {
        let target = self.upload_target(name, content_type, Utc::now())?;
        let response = self
            .http
            .put(target.upload_url)
            .header("content-type", content_type)
            .body(bytes)
            .send()
            .await
            .map_err(|e| StorageError(e.without_url().to_string()))?;
        if response.status().is_success() {
            Ok(target.public_url)
        } else {
            Err(StorageError(format!("HTTP {}", response.status().as_u16())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worked example in Amazon's Signature Version 4 documentation for
    /// signed links (GET test.txt from examplebucket, 24 May 2013).
    #[test]
    fn the_signature_matches_amazons_published_example() {
        let request = "GET\n/test.txt\nX-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host\nhost:examplebucket.s3.amazonaws.com\n\nhost\nUNSIGNED-PAYLOAD";
        let signature = sign(
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "20130524",
            "us-east-1",
            "20130524T000000Z",
            "20130524/us-east-1/s3/aws4_request",
            request,
        );
        assert_eq!(signature, "aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404");
    }

    #[test]
    fn a_link_names_the_file_but_never_the_secret() {
        let storage = S3Storage::new(
            crate::http::client().unwrap(),
            S3Settings {
                endpoint: "https://s3.example.com".into(),
                region: "auto".into(),
                bucket: "photos".into(),
                access_key: "KEY".into(),
                secret_key: "TOP-SECRET".into(),
                public_url: "https://img.example.com".into(),
            },
        );
        let target = storage.upload_target("a-640.webp", "image/webp", Utc::now()).unwrap();
        assert!(target.upload_url.starts_with("https://s3.example.com/photos/a-640.webp?"));
        assert!(!target.upload_url.contains("TOP-SECRET"));
        assert_eq!(target.public_url, "https://img.example.com/a-640.webp");
    }
}
