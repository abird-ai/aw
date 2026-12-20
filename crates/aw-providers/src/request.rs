//! Common request envelope for inference and explicit model discovery.
use crate::{
    config::{Adapter, CatalogRoute, CredentialHeader, Protocol, RequestHeaders},
    Error, Result,
};
use reqwest::{header::HeaderValue, RequestBuilder};

fn request_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Unavailable("no provider request entropy"))?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

impl Adapter {
    pub(crate) fn authorize_http(
        &self,
        mut request: RequestBuilder,
        key: Option<&str>,
    ) -> Result<RequestBuilder> {
        if matches!(self.protocol, Protocol::Messages) {
            request = request.header("anthropic-version", "2023-06-01");
        }
        if self.endpoint.headers == RequestHeaders::Copilot {
            // Identify this application, not a different editor or extension.
            request = request
                .header("copilot-integration-id", "aw")
                .header("editor-version", concat!("aw/", env!("CARGO_PKG_VERSION")))
                .header("openai-intent", "conversation-panel")
                .header("x-github-api-version", "2025-04-01")
                .header("x-request-id", request_id()?);
        }
        let Some(key) = key else {
            if self.endpoint.credential != CredentialHeader::Bearer
                || self.endpoint.headers == RequestHeaders::Copilot
            {
                return Err(Error::Config(
                    "provider requires an explicit credential".into(),
                ));
            }
            return Ok(request);
        };
        let header = match self.endpoint.credential {
            CredentialHeader::AzureKey => "api-key",
            CredentialHeader::GoogleKey => "x-goog-api-key",
            CredentialHeader::ApiKey => "x-api-key",
            CredentialHeader::Bearer => return Ok(request.bearer_auth(key)),
        };
        let mut value =
            HeaderValue::from_str(key).map_err(|_| Error::Denied("invalid provider credential"))?;
        value.set_sensitive(true);
        Ok(request.header(header, value))
    }

    /// Public listings receive no key, even when the local cache is account-scoped.
    pub(crate) fn catalog_request(
        &self,
        request: RequestBuilder,
        secret: &[u8],
    ) -> Result<RequestBuilder> {
        if matches!(self.endpoint.catalog, CatalogRoute::Public(_)) {
            return Ok(request);
        }
        let key = if secret.is_empty() {
            None
        } else {
            Some(
                std::str::from_utf8(secret)
                    .map_err(|_| Error::Denied("invalid selected discovery credential"))?,
            )
        };
        self.authorize_http(request, key)
    }

    pub(crate) fn inference_headers(
        &self,
        mut request: RequestBuilder,
        agent: bool,
        vision: bool,
    ) -> Result<RequestBuilder> {
        match self.endpoint.headers {
            RequestHeaders::Session => {
                // Never forward AW Session, Actor or Store identifiers.
                request = request.header("x-opencode-session", request_id()?);
            }
            RequestHeaders::Copilot => {
                request = request.header("x-initiator", if agent { "agent" } else { "user" });
                if vision {
                    request = request.header("copilot-vision-request", "true");
                }
            }
            RequestHeaders::Standard => {}
        }
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{builtins, validate_profile_name, Preset, PRESETS};
    use crate::discovery::discovery_endpoint;

    #[test]
    fn presets_round_trip_without_credentials_or_network() {
        let profiles = builtins();
        assert_eq!(profiles.len(), PRESETS.len());
        for preset in PRESETS {
            let p = &profiles[preset.name];
            validate_profile_name(preset.name).unwrap();
            p.validate().unwrap();
            assert_eq!(p.preset(), Some(preset));
            assert_eq!(p.adapter().endpoint, preset.endpoint);
            assert_eq!(p.adapter().dialect, preset.dialect);
            let custom = crate::config::Profile::for_endpoint(p.kind, &p.base_url);
            assert_eq!(custom.adapter(), p.adapter());
            assert!(custom.api_key_env.is_none());
            assert_eq!(
                p.inference_endpoint("fixture").unwrap().origin(),
                discovery_endpoint(p).unwrap().origin()
            );
            assert!(p.effective_models().is_empty());
            assert!(!p.allow_insecure_http);
        }
    }

    #[test]
    fn inference_and_catalog_use_selected_destinations_and_headers() {
        let client = reqwest::Client::new();
        let request = |name| {
            let profile = Preset::named(name).unwrap().profile();
            let adapter = profile.adapter();
            let req = client.post(profile.inference_endpoint("fixture").unwrap());
            let req = adapter.inference_headers(req, true, true).unwrap();
            adapter
                .authorize_http(req, Some("test"))
                .unwrap()
                .build()
                .unwrap()
        };
        let go = request("opencode-go-anthropic");
        assert_eq!(go.url().path(), "/inference/go/anthropic/v1/messages");
        assert_eq!(go.headers()["x-api-key"], "test");
        assert!(go.headers()["x-api-key"].is_sensitive());
        assert!(!go.headers().contains_key("authorization"));
        assert_ne!(
            go.headers()["x-opencode-session"],
            request("opencode-go").headers()["x-opencode-session"]
        );
        let mut profile = Preset::named("opencode-go-anthropic").unwrap().profile();
        assert_eq!(
            discovery_endpoint(&profile).unwrap().path(),
            "/inference/go/v1/models"
        );
        let public = profile
            .adapter()
            .catalog_request(
                client.get(discovery_endpoint(&profile).unwrap()),
                b"fixture",
            )
            .unwrap()
            .build()
            .unwrap();
        assert!(!public.headers().contains_key("x-api-key"));
        assert!(!public.headers().contains_key("authorization"));
        profile.allow_insecure_http = true;
        profile.ca_file = Some("private-ca.pem".into());
        profile.model = Some("default-model".into());
        profile.models.push("private-model".into());
        profile
            .apply_api_overrides(None, Some("https://opencode.ai.example.org/v1"), None)
            .unwrap();
        assert!(profile.api_key_env.is_none());
        assert!(!profile.allow_insecure_http && profile.ca_file.is_none());
        assert!(profile.models.is_empty() && profile.model.is_none());
        assert_eq!(profile.adapter().endpoint.headers, RequestHeaders::Standard);
        assert_eq!(
            profile.adapter().endpoint.credential,
            CredentialHeader::Bearer
        );
        assert_eq!(discovery_endpoint(&profile).unwrap().path(), "/v1/models");
        let copilot = request("copilot-responses");
        assert_eq!(copilot.headers()["x-initiator"], "agent");
        assert_eq!(copilot.headers()["copilot-vision-request"], "true");
        assert_eq!(copilot.headers()["authorization"], "Bearer test");
        assert_eq!(request("gemini").headers()["x-goog-api-key"], "test");
    }
}
