//! Calls to the restaurant's server. The program only ever calls out; nothing
//! on the network can call it.

use std::time::Duration;

use print_protocol::agent::{
    AddPrinter, Approval, Awake, ClaimInput, ConnectInput, Connected, Job, Jobs, Managers, Problem,
    Report, ResultInput,
};
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use rustls::crypto::ring;
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::{engine::Fault, sse::LiveStream};

/// The server and the credential for it.
#[derive(Clone)]
pub(crate) struct Server {
    http: Client,
    address: String,
    credential: String,
}

/// People type "kopi.example.com", or paste the page they have open.
pub(crate) fn address(typed: &str) -> Result<String, Fault> {
    let bad = || Fault::new("bad_address");
    let typed = typed.trim();
    let with_scheme =
        if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
    let url = reqwest::Url::parse(&with_scheme).map_err(|_| bad())?;
    let host = url.host_str().filter(|host| !host.is_empty()).ok_or_else(bad)?;
    let is_near = host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback());
    // The credential must not cross the internet in the open.
    if url.scheme() != "https" && !(url.scheme() == "http" && is_near) {
        return Err(bad());
    }
    let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
    Ok(format!("{}://{host}{port}", url.scheme()))
}

impl Server {
    pub fn new(address: &str, credential: &str) -> Result<Self, Fault> {
        // A second call finds it set already, which is fine.
        #[allow(deprecated)]
        let _ = ring::default_provider().install_default();
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .read_timeout(Duration::from_secs(45))
            .user_agent(concat!("kopi-print/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| {
                tracing::error!(%error, "no HTTPS on this computer");
                Fault::new("offline")
            })?;
        Ok(Self { http, address: address.to_owned(), credential: credential.to_owned() })
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let request = self.http.request(method, format!("{}/api/agent/{path}", self.address));
        if self.credential.is_empty() { request } else { request.bearer_auth(&self.credential) }
    }

    async fn send(request: RequestBuilder) -> Result<reqwest::Response, Fault> {
        let response = request.send().await.map_err(|error| {
            tracing::debug!(%error, "the server can't be reached");
            Fault::new("offline")
        })?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let problem: Problem = response.json().await.unwrap_or_default();
        Err(match problem.code.as_str() {
            // A page that isn't ours, or a proxy in front of a server that is down.
            "" if status == StatusCode::NOT_FOUND => Fault::new("not_our_server"),
            "" => Fault::new("offline"),
            code => Fault { code: code.to_owned(), tries_left: problem.tries_left },
        })
    }

    async fn read<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Fault> {
        let request = request.timeout(Duration::from_secs(20));
        let response = Self::send(request).await?;
        // A web page instead of an answer: somebody else's address.
        response.json().await.map_err(|_| Fault::new("not_our_server"))
    }

    async fn post(&self, path: &str, body: &impl Serialize) -> Result<(), Fault> {
        let request = self.request(Method::POST, path).json(body);
        Self::send(request.timeout(Duration::from_secs(20))).await.map(|_| ())
    }

    pub async fn connect(&self, input: &ConnectInput) -> Result<Connected, Fault> {
        Self::read(self.request(Method::POST, "connect").json(input)).await
    }

    pub async fn is_awake(&self) -> Result<bool, Fault> {
        let reply: Awake = Self::read(self.request(Method::GET, "awake")).await?;
        Ok(reply.is_awake)
    }

    pub async fn report(&self, report: &Report) -> Result<bool, Fault> {
        let reply: Awake = Self::read(self.request(Method::POST, "report").json(report)).await?;
        Ok(reply.is_awake)
    }

    pub async fn events(&self) -> Result<LiveStream, Fault> {
        let request = self.request(Method::GET, "events").header("accept", "text/event-stream");
        Ok(LiveStream::new(Self::send(request).await?.bytes_stream()))
    }

    pub async fn jobs(&self) -> Result<Vec<Job>, Fault> {
        let reply: Jobs = Self::read(self.request(Method::GET, "jobs")).await?;
        Ok(reply.jobs)
    }

    pub async fn claim(&self, job: &Job) -> Result<Job, Fault> {
        let input = ClaimInput { version: job.version };
        let path = format!("jobs/{}/claim", job.id);
        Self::read(self.request(Method::POST, &path).json(&input)).await
    }

    pub async fn finish(&self, job: Uuid, result: &ResultInput) -> Result<(), Fault> {
        self.post(&format!("jobs/{job}/result"), result).await
    }

    pub async fn again(&self, job: Uuid) -> Result<(), Fault> {
        self.post(&format!("jobs/{job}/again"), &()).await
    }

    pub async fn managers(&self) -> Result<Managers, Fault> {
        Self::read(self.request(Method::GET, "managers")).await
    }

    pub async fn add_printer(&self, input: &AddPrinter) -> Result<(), Fault> {
        self.post("printers", input).await
    }

    pub async fn remove_printer(&self, id: Uuid, approval: &Approval) -> Result<(), Fault> {
        self.post(&format!("printers/{id}/remove"), approval).await
    }

    pub async fn leave(&self, approval: &Approval) -> Result<(), Fault> {
        self.post("disconnect", approval).await
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn addresses_as_people_type_them() {
        for (typed, wanted) in [
            (" kopi.example.com ", "https://kopi.example.com"),
            ("https://kopi.example.com/admin/printing?x=1", "https://kopi.example.com"),
            ("http://localhost:5173", "http://localhost:5173"),
            ("http://192.168.1.20:8080/", "http://192.168.1.20:8080"),
        ] {
            assert_eq!(address(typed).unwrap(), wanted);
        }
        for bad in ["", "  ", "http://kopi.example.com", "ftp://kopi.example.com", "a b"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
