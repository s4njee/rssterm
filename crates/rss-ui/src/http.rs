//! Bounded HTTPS downloads for GPUI's image loader.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use gpui::http_client::http::{HeaderValue, Method};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
const USER_AGENT: &str = concat!("rssterm/", env!("CARGO_PKG_VERSION"));

type ResponseFuture = Pin<Box<dyn Future<Output = Result<Response<AsyncBody>>> + Send>>;

pub(crate) struct ImageClient {
    runtime: Handle,
    client: reqwest::Client,
    permits: Arc<Semaphore>,
    user_agent: HeaderValue,
}

impl ImageClient {
    pub fn new(runtime: Handle) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if allowed(attempt.url()) && attempt.previous().len() < 5 {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()?;
        Ok(Self {
            runtime,
            client,
            permits: Arc::new(Semaphore::new(4)),
            user_agent: HeaderValue::from_static(USER_AGENT),
        })
    }
}

fn allowed(url: &Url) -> bool {
    url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
}

impl HttpClient for ImageClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, request: Request<AsyncBody>) -> ResponseFuture {
        let client = self.client.clone();
        let permits = self.permits.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            let url = Url::parse(&request.uri().to_string())?;
            ensure!(
                request.method() == Method::GET && allowed(&url),
                "invalid image request"
            );
            runtime
                .spawn(async move {
                    let _permit = permits.acquire().await?;
                    let mut response = client.get(url).send().await?;
                    let status = response.status();
                    ensure!(status.is_success(), "image request returned {status}");
                    ensure!(
                        response.content_length().unwrap_or(0) <= IMAGE_LIMIT as u64,
                        "image is too large"
                    );

                    let avif = response
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|value| value.to_str().ok())
                        .is_some_and(|value| {
                            value
                                .split(';')
                                .next()
                                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("image/avif"))
                        });
                    let mut bytes = Vec::new();
                    while let Some(chunk) = response.chunk().await? {
                        ensure!(
                            bytes.len() + chunk.len() <= IMAGE_LIMIT,
                            "image is too large"
                        );
                        bytes.extend_from_slice(&chunk);
                    }
                    if avif || matches!(image::guess_format(&bytes), Ok(image::ImageFormat::Avif)) {
                        bytes = tokio::task::spawn_blocking(move || avif_to_png(&bytes)).await??;
                    }
                    Ok(Response::builder().status(status).body(bytes.into())?)
                })
                .await?
        })
    }
}

fn avif_to_png(bytes: &[u8]) -> Result<Vec<u8>> {
    use avif_rust::{NativeDecodeLimits, decode_frame_bytes_strict_with_limits};
    use image::ImageEncoder as _;

    // GPUI's image cache recognizes PNG, but its image crate lacks AVIF decoding.
    let limits = NativeDecodeLimits::new(
        IMAGE_LIMIT,
        4096,
        4096,
        8 * 1024 * 1024,
        16 * 1024 * 1024,
        1024 * 1024,
        256 * 1024,
        256,
        1024,
        64,
        2,
        1,
    );
    let decoded = decode_frame_bytes_strict_with_limits(bytes, &limits)?
        .frame()
        .to_rgba8()?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(
        &decoded.rgba,
        decoded.width.try_into()?,
        decoded.height.try_into()?,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avif_is_converted_to_a_png_for_gpui() {
        let bytes = include_bytes!("../tests/fixtures/red-square.avif");
        let png = avif_to_png(bytes).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (64, 64));
        let [red, green, blue, alpha] = image.get_pixel(0, 0).0;
        assert!(red > 200 && green < 30 && blue < 30 && alpha == 255);
    }
}
