use anyhow::{Context, Result};
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;

use super::parse_json;
use crate::image::detect_format;

pub const API_URL: &str = "https://beeimg.com/api/upload/file/json/";

#[derive(Deserialize)]
struct Response {
    files: Files,
}

#[derive(Deserialize)]
struct Files {
    url: String,
}

/// Upload image bytes to beeimg.com.
///
/// No authentication required.
pub async fn upload(client: &Client, data: Vec<u8>, url: &str) -> Result<String> {
    let format = detect_format(&data)?;
    let name = format!("img.{}", format.extensions_str()[0]);
    let content_type = format.to_mime_type();

    let form = Form::new().part(
        "file",
        Part::bytes(data)
            .file_name(name)
            .mime_str(content_type)
            .context("invalid mime type")?,
    );

    let resp = client.post(url).multipart(form).send().await?;

    let resp: Response = parse_json(resp, "beeimg").await?;
    Ok(resp.files.url)
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[tokio::test]
    async fn test_upload_success() {
        let mock_server = MockServer::start().await;

        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "files": {
                    "name": "x8078479702",
                    "size": "91",
                    "url": "https://beeimg.com/images/x80784797021.png",
                    "thumbnail_url": "https://i.beeimg.com/images/thumb/x80784797021-xs.png",
                    "status": "OK",
                    "code": "200"
                }
            })))
            .mount(&mock_server)
            .await;

        let png = crate::image::create_test_png();

        let client = Client::new();
        let url = upload(&client, png, &mock_server.uri()).await.unwrap();
        assert_eq!(url, "https://beeimg.com/images/x80784797021.png");
    }
}
