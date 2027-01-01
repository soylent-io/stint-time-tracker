//! Fetching the manifest and an installer, with minisign verification.

use std::io::Write;
use std::path::{Path, PathBuf};

pub use minisign_verify::PublicKey;
use minisign_verify::Signature;
use reqwest::{Client, Response, StatusCode};

use super::{Artifact, MANIFEST, Manifest, Offer, SIGNATURE_SUFFIX};

/// Told to the user when a signature or size is wrong.
pub const UNVERIFIED: &str = "The update could not be verified, so it was not installed.";
/// Larger answers are no manifest.
const MANIFEST_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No answer, an error status, or an unreadable answer.
    Failed(String),
    /// The signature or size is wrong; the reason is for the log.
    Unverified(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(e) => f.write_str(e),
            Self::Unverified(_) => f.write_str(UNVERIFIED),
        }
    }
}

fn unverified(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Unverified(format!("{what}: {e}"))
}

fn network(e: &reqwest::Error) -> Error {
    tracing::info!(error = ?e, "update request failed");
    Error::Failed("The update server could not be reached".into())
}

/// The client for [`manifest`] and [`download`].
pub fn client() -> Result<Client, Error> {
    crate::http::download_client().map_err(|e| {
        tracing::warn!(error = ?e, "no HTTP client");
        Error::Failed("A secure connection cannot be set up on this system".into())
    })
}

fn file_error(e: &std::io::Error) -> Error {
    Error::Failed(format!("Saving the update failed: {e}"))
}

/// The key in a minisign public key file (or its second line alone).
pub fn public_key(text: &str) -> Result<PublicKey, String> {
    let key = text.lines().last().unwrap_or_default().trim();
    PublicKey::from_base64(key).map_err(|e| format!("unreadable update key: {e}"))
}

/// Checks `bytes` against the text of a minisign signature file, made with
/// any of `keys`.
pub fn verify(keys: &[PublicKey], bytes: &[u8], signature: &str) -> Result<(), String> {
    let signature = Signature::decode(signature).map_err(|e| e.to_string())?;
    with_any(keys, |key| key.verify(bytes, &signature, false))
}

/// The first success of `check`, or else every error.
fn with_any<'a, T>(
    keys: &'a [PublicKey],
    check: impl Fn(&'a PublicKey) -> Result<T, minisign_verify::Error>,
) -> Result<T, String> {
    let mut errors = vec![];
    for key in keys {
        match check(key) {
            Ok(checked) => return Ok(checked),
            Err(e) => errors.push(e.to_string()),
        }
    }
    Err(errors.join(", "))
}

/// `None` when there is nothing at `url`.
async fn get(client: &Client, url: &str) -> Result<Option<Response>, Error> {
    let response = client.get(url).send().await.map_err(|e| network(&e))?;
    match response.status() {
        StatusCode::NOT_FOUND => Ok(None),
        s if s.is_success() => Ok(Some(response)),
        s => Err(Error::Failed(format!("The update server answered {s}"))),
    }
}

/// Passes the body to `sink` in pieces, at most `limit` bytes of it.
async fn read(
    mut response: Response,
    limit: u64,
    mut sink: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut left = limit;
    while let Some(chunk) = response.chunk().await.map_err(|e| network(&e))? {
        left = left
            .checked_sub(chunk.len() as u64)
            .ok_or_else(|| unverified("download", "larger than expected"))?;
        sink(&chunk)?;
    }
    Ok(())
}

async fn small_file(client: &Client, url: &str) -> Result<Option<Vec<u8>>, Error> {
    let Some(response) = get(client, url).await? else {
        return Ok(None);
    };
    let mut bytes = vec![];
    read(response, MANIFEST_LIMIT, |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })
    .await?;
    Ok(Some(bytes))
}

/// The verified manifest at `url`; `None` if there is none (no final
/// release yet, or one without a manifest).
pub async fn manifest(
    client: &Client,
    url: &str,
    keys: &[PublicKey],
) -> Result<Option<Manifest>, Error> {
    let mut signed = signed_file(client, url, keys).await;
    if matches!(signed, Err(Error::Unverified(_))) {
        // A release published between the two requests mixes its files with
        // those of the one before.
        signed = signed_file(client, url, keys).await;
    }
    signed?
        .map(|bytes| serde_json::from_slice(&bytes))
        .transpose()
        .map_err(|e| Error::Failed(format!("Unreadable update manifest: {e}")))
}

async fn signed_file(
    client: &Client,
    url: &str,
    keys: &[PublicKey],
) -> Result<Option<Vec<u8>>, Error> {
    let Some(bytes) = small_file(client, url).await? else {
        return Ok(None);
    };
    let signature = small_file(client, &format!("{url}{SIGNATURE_SUFFIX}"))
        .await?
        .ok_or_else(|| unverified(MANIFEST, "no signature"))?;
    verify(keys, &bytes, &String::from_utf8_lossy(&signature))
        .map_err(|e| unverified(MANIFEST, e))?;
    Ok(Some(bytes))
}

/// Removes what earlier downloads left in `dir`.
pub fn clean(dir: &Path) {
    if let Err(e) = std::fs::remove_dir_all(dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(dir = %dir.display(), error = %e, "old update files not removed");
    }
}

/// Downloads the offer's installer into `dir` as `stint-<version>.<extension>`
/// and verifies it. On failure or when dropped, nothing stays in `dir`.
/// `progress` gets the number of bytes so far.
pub async fn download(
    client: &Client,
    offer: &Offer,
    keys: &[PublicKey],
    dir: &Path,
    extension: &str,
    mut progress: impl FnMut(u64),
) -> Result<PathBuf, Error> {
    let Artifact {
        url,
        size,
        signature,
    } = &offer.artifact;
    let signature = Signature::decode(signature).map_err(|e| unverified("signature", e))?;
    // Refuses a signature with the id of another key.
    let mut verifier = with_any(keys, |key| key.verify_stream(&signature))
        .map_err(|e| unverified("signature", e))?;
    clean(dir);
    std::fs::create_dir_all(dir).map_err(|e| file_error(&e))?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| file_error(&e))?;

    let response = get(client, url)
        .await?
        .ok_or_else(|| Error::Failed("The update is no longer available".into()))?;
    let mut done = 0;
    read(response, *size, |chunk| {
        file.write_all(chunk).map_err(|e| file_error(&e))?;
        verifier.update(chunk);
        done += chunk.len() as u64;
        progress(done);
        Ok(())
    })
    .await?;
    if done != *size {
        return Err(unverified("download", format!("{done} of {size} bytes")));
    }
    verifier.finalize().map_err(|e| unverified("download", e))?;
    file.as_file().sync_all().map_err(|e| file_error(&e))?;
    let path = dir.join(format!("stint-{}.{extension}", offer.version));
    file.persist(&path).map_err(|e| file_error(&e.error))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use minisign::{KeyAlgorithm, KeyPair};
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    /// A throwaway key. Ed25519: signing with SLH-DSA is slow in debug builds.
    fn key_pair() -> KeyPair {
        KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
    }

    fn public(pair: &KeyPair) -> PublicKey {
        public_key(&pair.pk.to_box().unwrap().into_string()).unwrap()
    }

    fn sign(pair: &KeyPair, bytes: &[u8]) -> String {
        minisign::sign(Some(&pair.pk), &pair.sk, bytes, None, None)
            .unwrap()
            .into_string()
    }

    async fn serve(server: &MockServer, at: &str, body: impl Into<Vec<u8>>) {
        Mock::given(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(server)
            .await;
    }

    const JSON: &str = r#"{"version":"2.0.0","pub_date":"","notes_url":"","platforms":{}}"#;

    async fn fetch(server: &MockServer, key: &PublicKey) -> Result<Option<Manifest>, Error> {
        let url = format!("{}/latest.json", server.uri());
        manifest(&client().unwrap(), &url, std::slice::from_ref(key)).await
    }

    #[test]
    fn fixture_signatures_of_both_key_types_verify() {
        // Made with the minisign 2.0.1 command line and throwaway keys.
        for (key, signature) in [
            (
                include_str!("../../tests/fixtures/update/ed25519.pub"),
                include_str!("../../tests/fixtures/update/ed25519.minisig"),
            ),
            (
                include_str!("../../tests/fixtures/update/slh-dsa.pub"),
                include_str!("../../tests/fixtures/update/slh-dsa.minisig"),
            ),
        ] {
            let key = [public_key(key).unwrap()];
            assert_eq!(verify(&key, b"stint", signature), Ok(()));
            assert!(verify(&key, b"stinT", signature).is_err());
        }
        assert!(public_key("").is_err());
        assert!(public_key("untrusted comment: x\nnonsense").is_err());
    }

    #[tokio::test]
    async fn signed_manifest_is_read() {
        let (server, pair) = (MockServer::start().await, key_pair());
        serve(&server, "/latest.json", JSON).await;
        serve(
            &server,
            "/latest.json.minisig",
            sign(&pair, JSON.as_bytes()),
        )
        .await;
        let manifest = fetch(&server, &public(&pair)).await.unwrap().unwrap();
        assert_eq!(manifest.version.to_string(), "2.0.0");
        // Another key.
        let other = fetch(&server, &public(&key_pair())).await;
        assert!(matches!(other, Err(Error::Unverified(_))), "{other:?}");
    }

    #[tokio::test]
    async fn redirects_are_followed() {
        let (server, pair) = (MockServer::start().await, key_pair());
        for name in ["latest.json", "latest.json.minisig"] {
            Mock::given(path(format!("/{name}")))
                .respond_with(
                    ResponseTemplate::new(302).insert_header("location", format!("/cdn/{name}")),
                )
                .mount(&server)
                .await;
        }
        serve(&server, "/cdn/latest.json", JSON).await;
        serve(
            &server,
            "/cdn/latest.json.minisig",
            sign(&pair, JSON.as_bytes()),
        )
        .await;
        assert!(fetch(&server, &public(&pair)).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn tampered_or_unsigned_manifest_is_refused() {
        let (server, pair) = (MockServer::start().await, key_pair());
        serve(&server, "/latest.json", JSON.replace('2', "3")).await;
        let unsigned = fetch(&server, &public(&pair)).await;
        assert!(
            matches!(unsigned, Err(Error::Unverified(_))),
            "{unsigned:?}"
        );
        serve(
            &server,
            "/latest.json.minisig",
            sign(&pair, JSON.as_bytes()),
        )
        .await;
        let tampered = fetch(&server, &public(&pair)).await;
        assert!(
            matches!(tampered, Err(Error::Unverified(_))),
            "{tampered:?}"
        );
    }

    #[tokio::test]
    async fn release_published_during_a_check_is_read_again() {
        let (server, pair) = (MockServer::start().await, key_pair());
        // The first answer is still the release before.
        Mock::given(path("/latest.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("old"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        serve(&server, "/latest.json", JSON).await;
        let signature = sign(&pair, JSON.as_bytes());
        serve(&server, "/latest.json.minisig", signature).await;
        assert!(fetch(&server, &public(&pair)).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn missing_manifest_is_no_release_and_other_answers_are_errors() {
        let (server, pair) = (MockServer::start().await, key_pair());
        assert_eq!(fetch(&server, &public(&pair)).await, Ok(None));
        Mock::given(path("/latest.json"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let Err(Error::Failed(message)) = fetch(&server, &public(&pair)).await else {
            panic!("503 is an error")
        };
        assert!(message.contains("503"), "{message}");
    }

    async fn try_download(
        body: &'static [u8],
        size: u64,
        signature: String,
        keys: &[PublicKey],
    ) -> (Result<PathBuf, Error>, Vec<u64>, tempfile::TempDir) {
        let server = MockServer::start().await;
        serve(&server, "/app.dmg", body).await;
        let offer = Offer {
            version: "2.0.0".parse().unwrap(),
            notes_url: String::new(),
            artifact: Artifact {
                url: format!("{}/app.dmg", server.uri()),
                size,
                signature,
            },
        };
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        std::fs::create_dir(&updates).unwrap();
        std::fs::write(updates.join("stint-1.9.0.dmg"), "old").unwrap();
        let mut seen = vec![];
        let client = client().unwrap();
        let result = download(&client, &offer, keys, &updates, "dmg", |n| seen.push(n)).await;
        (result, seen, dir)
    }

    #[tokio::test]
    async fn good_installer_is_kept_alone() {
        let pair = key_pair();
        let (file, seen, dir) =
            try_download(b"image", 5, sign(&pair, b"image"), &[public(&pair)]).await;
        let file = file.unwrap();
        assert_eq!(file, dir.path().join("updates/stint-2.0.0.dmg"));
        assert_eq!(std::fs::read(&file).unwrap(), b"image");
        assert_eq!(seen.last(), Some(&5));
        let files = std::fs::read_dir(file.parent().unwrap()).unwrap().count();
        assert_eq!(files, 1, "the old one is gone");
    }

    /// As in the release that brings a new key.
    #[tokio::test]
    async fn any_of_the_keys_verifies() {
        let (new, old) = (key_pair(), key_pair());
        let keys = [public(&new), public(&old)];
        for pair in [&new, &old] {
            let signature = sign(pair, b"image");
            assert_eq!(verify(&keys, b"image", &signature), Ok(()));
            assert!(verify(&keys, b"imagE", &signature).is_err());
            let (file, _, _dir) = try_download(b"image", 5, signature, &keys).await;
            file.unwrap();
        }
        let other = sign(&key_pair(), b"image");
        assert!(verify(&keys, b"image", &other).is_err());
        assert!(verify(&[], b"image", &other).is_err());
    }

    #[tokio::test]
    async fn bad_installers_are_deleted() {
        let pair = key_pair();
        let good = sign(&pair, b"image");
        for (what, size, signature, key) in [
            ("truncated", 6, good.clone(), public(&pair)),
            ("oversized", 4, good.clone(), public(&pair)),
            ("other content", 5, sign(&pair, b"imagE"), public(&pair)),
            ("other key", 5, good, public(&key_pair())),
            ("no signature", 5, String::new(), public(&pair)),
        ] {
            let (result, _, dir) = try_download(b"image", size, signature, &[key]).await;
            let error = result.unwrap_err();
            assert!(matches!(error, Error::Unverified(_)), "{what}: {error:?}");
            assert_eq!(error.to_string(), UNVERIFIED);
            let left: Vec<_> = std::fs::read_dir(dir.path().join("updates"))
                .unwrap()
                .map(|f| f.unwrap().file_name())
                .filter(|f| f != "stint-1.9.0.dmg")
                .collect();
            assert!(left.is_empty(), "{what}: {left:?}");
        }
    }
}
