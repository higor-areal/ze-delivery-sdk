use crate::{Auth, ZeApiError, ZeError};
use reqwest::{Client, Url, header, redirect, retry};
use serde_json::{Value, json};
use std::{net::IpAddr, time::Duration};

pub struct ZeClient {
    http: Client,
    endpoint: Url,
}

impl ZeClient {
    pub fn new() -> Result<Self, ZeError> {
        Self::with_endpoint("https://seller-api.ze.delivery/graphql")
    }

    /// Endereço GraphQL completo. HTTP em texto claro é aceito apenas em loopback.
    pub fn with_endpoint(endpoint: &str) -> Result<Self, ZeError> {
        let endpoint = Url::parse(endpoint).map_err(|_| ZeError::Configuration)?;
        let local = endpoint.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        });
        if !(endpoint.scheme() == "https" || endpoint.scheme() == "http" && local)
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
        {
            return Err(ZeError::Configuration);
        }
        let builder = Client::builder();
        let builder = if local { builder.no_proxy() } else { builder };
        let http = builder
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| ZeError::Configuration)?;
        Ok(Self { http, endpoint })
    }

    pub fn auth(&self) -> Auth<'_> {
        Auth(self)
    }

    pub(crate) async fn request(
        &self,
        operation: &'static str,
        query: &str,
        variables: Value,
        reject: fn(ZeApiError) -> ZeError,
    ) -> Result<Value, ZeError> {
        let response = self
            .http
            .post(self.endpoint.clone())
            .header(header::ORIGIN, "https://seu.ze.delivery")
            .header(header::REFERER, "https://seu.ze.delivery")
            .json(&json!({"operationName":operation, "query":query, "variables":variables}))
            .send()
            .await?;
        let status = response.status().as_u16();
        match status {
            401 | 403 => (),
            429 | 500..=599 => return Err(ZeError::Unavailable { status }),
            200..=299 => (),
            _ => return Err(ZeError::UnexpectedResponse { operation }),
        }
        let denied = matches!(status, 401 | 403);
        let unexpected = || {
            if denied {
                ZeError::HttpStatus { status }
            } else {
                ZeError::UnexpectedResponse { operation }
            }
        };
        let bytes = response.bytes().await?;
        let mut envelope: Value = serde_json::from_slice(&bytes).map_err(|_| unexpected())?;
        if !envelope["errors"].is_null() {
            let errors = envelope["errors"].as_array().ok_or_else(unexpected)?;
            if !errors.is_empty() {
                return Err(ZeError::Api(errors.iter().map(ZeApiError::parse).collect()));
            }
        }
        if denied {
            let error = ZeApiError::parse(&envelope["data"]["error"]);
            if error.code.is_none()
                && error.kind.is_none()
                && error.title.is_none()
                && error.messages.is_empty()
            {
                return Err(unexpected());
            }
            return Err(error.classify(reject));
        }
        if !envelope["data"].is_object() {
            return Err(unexpected());
        }
        Ok(envelope["data"].take())
    }
}
