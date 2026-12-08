//! The settings both the server and the commands given on its command line
//! read from the environment, read in one place so the two always agree on
//! where the data is and what this Turtle is.

use crate::{demo, oidc, public_url};
use std::path::PathBuf;

/// Where the data directory is when `TURTLE_DATA` does not say: beside
/// wherever Turtle was started.
pub const DEFAULT_DATA_DIR: &str = "turtle-data";

pub struct Settings {
    /// Everything Turtle keeps lives in this one directory.
    pub data_dir: PathBuf,
    /// Where people and AI clients reach this Turtle from outside, if it is
    /// known; only then is OAuth offered (ADR-0010).
    pub public_url: Option<public_url::PublicUrl>,
    /// A Demo says so on every screen and shows its demo Member on the
    /// sign-in screen; the hosting resets it.
    pub demo: Option<demo::DemoSettings>,
    /// The Workspace's Identity Provider people may sign in through over
    /// OpenID Connect (ADR-0017).
    pub oidc: Option<oidc::OidcSettings>,
}

impl Settings {
    pub fn from_environment() -> anyhow::Result<Settings> {
        let data_dir = PathBuf::from(
            std::env::var_os("TURTLE_DATA")
                .filter(|dir| !dir.is_empty())
                .unwrap_or_else(|| DEFAULT_DATA_DIR.into()),
        );
        let public_url = match std::env::var("TURTLE_PUBLIC_URL") {
            Ok(url) if !url.trim().is_empty() => Some(public_url::PublicUrl::parse(&url)?),
            _ => None,
        };
        let demo_email = std::env::var("TURTLE_DEMO_EMAIL").ok();
        let demo_password = std::env::var("TURTLE_DEMO_PASSWORD").ok();
        let demo_reset_hours = std::env::var("TURTLE_DEMO_RESET_HOURS").ok();
        let demo = demo::from_settings(demo_email.as_deref(), demo_password.as_deref(), demo_reset_hours.as_deref())?;
        // Nothing is asked of the provider until someone signs in, so one
        // that is down does not keep Turtle from starting.
        let oidc = oidc::from_settings(&oidc::OidcEnv::from_environment(), public_url.as_ref())?;
        Ok(Settings { data_dir, public_url, demo, oidc })
    }
}
