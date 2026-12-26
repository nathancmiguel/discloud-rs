//! Files of the CDN add-on (`/cdn`).
//!
//! Remote paths are relative to the root of your CDN: no user ID and no
//! leading slash, for example `images/logo.png`.

use std::path::Path;

use reqwest::{
    Method,
    multipart::{Form, Part},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{Discloud, Error};

/// Usage and quota of the CDN add-on.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnUsage {
    /// Whether the account has an active `cdn` add-on.
    pub has_addon: bool,
    /// Quota in gigabytes.
    pub quota_gb: f64,
    /// Quota in bytes.
    pub quota_bytes: u64,
    /// Bytes in use.
    pub used_bytes: u64,
    /// Bytes still available.
    pub remaining_bytes: u64,
    /// Used space, formatted for display.
    pub used_human: String,
    /// Quota, formatted for display.
    pub quota_human: String,
}

/// Filters and pagination for [`Discloud::list_cdn`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CdnListQuery {
    /// Folder prefix, for example `images/`.
    pub prefix: Option<String>,
    /// Page size.
    pub max_keys: Option<u32>,
    /// Token of the page to read.
    pub continuation_token: Option<String>,
}

/// A file in a [`CdnListing`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct CdnEntry {
    /// Path of the file.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// Public URL.
    pub url: String,
}

/// A folder in a [`CdnListing`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct CdnFolder {
    /// Path of the folder.
    pub path: String,
}

/// Result of [`Discloud::list_cdn`].
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct CdnListing {
    /// Listed prefix.
    pub prefix: String,
    /// Files under the prefix.
    pub files: Vec<CdnEntry>,
    /// Folders under the prefix.
    pub folders: Vec<CdnFolder>,
    /// Fields the specification does not document, such as the token of the
    /// next page.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Metadata of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnFile {
    /// Whether the file exists.
    pub exists: bool,
    /// Path of the file.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// MIME type.
    pub content_type: String,
    /// Public URL, downloadable without a token.
    pub url: String,
}

/// Result of [`Discloud::delete_cdn_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnDeletedFile {
    /// Whether the file was deleted.
    pub deleted: bool,
    /// Bytes released from the quota.
    pub freed_bytes: u64,
}

/// A file stored by a simple or multipart upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnUpload {
    /// Storage key (only returned by simple uploads).
    pub key: Option<String>,
    /// Path of the file (only returned by multipart uploads).
    pub path: Option<String>,
    /// Public URL.
    pub url: String,
    /// Size in bytes.
    pub size: u64,
    /// MIME type (only returned by simple uploads).
    pub content_type: Option<String>,
}

/// Result of [`Discloud::delete_cdn_folder`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnDeletedFolder {
    /// Number of objects deleted.
    pub deleted_count: u64,
    /// Bytes released from the quota.
    pub freed_bytes: u64,
}

/// A large file to upload in parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CdnMultipart {
    /// Destination path.
    pub path: String,
    /// Total size in bytes.
    pub size: u64,
    /// MIME type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// Overwrite an existing file (the API default is `true`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upsert: Option<bool>,
}

/// A started multipart upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnMultipartUpload {
    /// Identifier used to send the parts and complete the upload.
    pub upload_id: String,
    /// Destination path.
    pub path: String,
    /// Total size in bytes.
    pub size: u64,
    /// Suggested size of each part, in bytes.
    pub part_size_hint: u64,
}

/// An uploaded part. Keep it to complete the upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CdnPart {
    /// Part number, starting at 1.
    pub part_number: u32,
    /// Entity tag returned by the API.
    pub etag: String,
    /// Size in bytes.
    #[serde(skip_serializing)]
    pub size: u64,
}

#[derive(Deserialize)]
struct FolderResponse {
    path: String,
}

fn not_blank<'a>(value: &'a str, what: &str) -> Result<&'a str, Error> {
    if value.trim().is_empty() {
        Err(Error::invalid(format!("the {what} must not be empty")))
    } else {
        Ok(value)
    }
}

impl Discloud {
    /// Returns the CDN usage and quota. `GET /cdn/usage`
    pub async fn get_cdn_usage(&self) -> Result<CdnUsage, Error> {
        self.get(&["cdn", "usage"]).await
    }

    /// Lists files and folders. `GET /cdn/list`
    pub async fn list_cdn(&self, query: &CdnListQuery) -> Result<CdnListing, Error> {
        let mut params = Vec::new();
        if let Some(prefix) = &query.prefix {
            params.push(("prefix", prefix.clone()));
        }
        if let Some(max_keys) = query.max_keys {
            params.push(("maxKeys", max_keys.to_string()));
        }
        if let Some(token) = &query.continuation_token {
            params.push(("continuationToken", token.clone()));
        }
        self.execute(self.request(Method::GET, &["cdn", "list"], &params)?)
            .await
    }

    /// Returns the metadata of a file. `GET /cdn/file`
    pub async fn get_cdn_file(&self, path: &str) -> Result<CdnFile, Error> {
        self.cdn_query(Method::GET, "file", "path", path).await
    }

    /// Deletes a file. `DELETE /cdn/file`
    pub async fn delete_cdn_file(&self, path: &str) -> Result<CdnDeletedFile, Error> {
        self.cdn_query(Method::DELETE, "file", "path", path).await
    }

    /// Creates an empty folder and returns its path. `POST /cdn/folder`
    pub async fn create_cdn_folder(&self, path: &str) -> Result<String, Error> {
        let body = serde_json::json!({ "path": not_blank(path, "folder path")? });
        let r: FolderResponse = self
            .send_json(Method::POST, &["cdn", "folder"], &body)
            .await?;
        Ok(r.path)
    }

    /// Deletes every object under a prefix. `DELETE /cdn/folder`
    pub async fn delete_cdn_folder(&self, prefix: &str) -> Result<CdnDeletedFolder, Error> {
        // A blank prefix could match every object, so it is rejected here.
        self.cdn_query(Method::DELETE, "folder", "prefix", prefix)
            .await
    }

    /// Uploads a local file of up to about 100 MB to `path`. Use
    /// [`start_cdn_multipart`](Self::start_cdn_multipart) for larger files.
    /// `upsert` overwrites an existing file (the API default is `true`).
    /// `PUT /cdn/upload`
    pub async fn upload_cdn_file(
        &self,
        path: &str,
        file: impl AsRef<Path>,
        upsert: Option<bool>,
    ) -> Result<CdnUpload, Error> {
        // Open the file once: the part carries the length of what it streams.
        let size = std::fs::metadata(file.as_ref())?.len();
        let part = Part::file(file.as_ref()).await?;
        self.upload_cdn_part_form(path, part, size, upsert).await
    }

    /// Like [`upload_cdn_file`](Self::upload_cdn_file), from memory.
    /// `content_type` defaults to `application/octet-stream`. `PUT /cdn/upload`
    pub async fn upload_cdn_bytes(
        &self,
        path: &str,
        bytes: Vec<u8>,
        content_type: Option<&str>,
        upsert: Option<bool>,
    ) -> Result<CdnUpload, Error> {
        let size = bytes.len() as u64;
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        let part = Part::bytes(bytes)
            .file_name(name)
            .mime_str(content_type.unwrap_or("application/octet-stream"))?;
        self.upload_cdn_part_form(path, part, size, upsert).await
    }

    /// Starts an upload in parts, for files larger than about 100 MB.
    /// `POST /cdn/multipart`
    pub async fn start_cdn_multipart(
        &self,
        upload: &CdnMultipart,
    ) -> Result<CdnMultipartUpload, Error> {
        not_blank(&upload.path, "destination path")?;
        self.send_json(Method::POST, &["cdn", "multipart"], upload)
            .await
    }

    /// Uploads one part. Every part but the last needs at least 5 MB, and
    /// each request at most about 100 MB.
    /// `PUT /cdn/multipart/{uploadId}/parts/{partNumber}`
    pub async fn upload_cdn_part(
        &self,
        upload_id: &str,
        part_number: u32,
        bytes: Vec<u8>,
    ) -> Result<CdnPart, Error> {
        if part_number == 0 {
            return Err(Error::invalid("part numbers start at 1"));
        }
        let size = bytes.len().to_string();
        let number = part_number.to_string();
        let part = Part::bytes(bytes).file_name(format!("part-{number}"));
        let request = self
            .request(
                Method::PUT,
                &["cdn", "multipart", upload_id, "parts", &number],
                &[("size", size)],
            )?
            .multipart(Form::new().part("file", part));
        self.execute(request).await
    }

    /// Finishes an upload in parts. With an empty `parts` slice no body is
    /// sent. `POST /cdn/multipart/{uploadId}/complete`
    pub async fn complete_cdn_multipart(
        &self,
        upload_id: &str,
        parts: &[CdnPart],
    ) -> Result<CdnUpload, Error> {
        let mut request = self.request(
            Method::POST,
            &["cdn", "multipart", upload_id, "complete"],
            &[],
        )?;
        if !parts.is_empty() {
            request = request.json(&serde_json::json!({ "parts": parts }));
        }
        self.execute(request).await
    }

    async fn upload_cdn_part_form(
        &self,
        path: &str,
        part: Part,
        size: u64,
        upsert: Option<bool>,
    ) -> Result<CdnUpload, Error> {
        let mut params = vec![
            ("path", not_blank(path, "destination path")?.to_owned()),
            ("size", size.to_string()),
        ];
        if let Some(upsert) = upsert {
            params.push(("upsert", upsert.to_string()));
        }
        let request = self
            .request(Method::PUT, &["cdn", "upload"], &params)?
            .multipart(Form::new().part("file", part));
        self.execute(request).await
    }

    async fn cdn_query<T: DeserializeOwned>(
        &self,
        method: Method,
        route: &str,
        name: &str,
        value: &str,
    ) -> Result<T, Error> {
        let params = [(name, not_blank(value, name)?.to_owned())];
        self.execute(self.request(method, &["cdn", route], &params)?)
            .await
    }
}
