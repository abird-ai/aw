//! A device is one cookie-bearing browser profile, not a hardware identity.
//! Public IDs are unrelated to cookie verifiers. Publish changes before
//! replacing the live roster under the same Auth lock.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::web) struct Device {
    id: u64,
    name: String,
    cookie_hash: [u8; 32],
    issued: u64,
    last_active: u64,
    #[serde(skip)]
    deadline: Option<Instant>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Saved<D = Vec<Device>> {
    Roster {
        scope: [u8; 32],
        devices: D,
    },
    Single {
        scope: [u8; 32],
        cookie_hash: [u8; 32],
        issued: u64,
    },
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
}

impl Device {
    fn new(name: String, cookie_hash: [u8; 32], issued: u64) -> Result<Self> {
        Ok(Self {
            id: getrandom::u64().map_err(|_| Error::Unavailable("device identity randomness"))?,
            name,
            cookie_hash,
            issued,
            last_active: issued,
            deadline: Some(Instant::now() + Duration::from_secs(TTL)),
        })
    }

    fn active(&self) -> bool {
        self.deadline.is_some_and(|end| Instant::now() < end)
            && now().ok().and_then(|t| remaining(self.issued, t)).is_some()
    }
}

impl Auth {
    pub(in crate::web) fn active_devices(&self) -> usize {
        self.devices.iter().filter(|d| d.active()).count()
    }

    pub(in crate::web) fn expires_for(&self, authority: Authority) -> Option<Instant> {
        match authority {
            Authority::Trusted(id) => {
                self.devices
                    .iter()
                    .find(|d| d.id == id && d.active())?
                    .deadline
            }
            Authority::Browser => self.session_expires,
            _ => None,
        }
    }

    pub(in crate::web) fn live_invite(&self) -> Option<&PendingInvite> {
        self.invite.as_ref().filter(|invite| {
            Instant::now() < invite.expires && self.expires_for(invite.issuer).is_some()
        })
    }
}

impl Trust {
    pub(in crate::web) fn restore(&self, auth: &mut Auth) -> Result<()> {
        let file = match aw_platform::open_private_existing(&self.path, false) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            other => other?,
        };
        let invalid =
            || Error::Denied("invalid browser trust; restart once with --web-reset-trust");
        const LIMIT: u64 = 16 * 1024;
        if file.metadata()?.len() > LIMIT {
            return Err(invalid());
        }
        let Some(saved) = serde_json::from_reader::<_, Option<Saved>>(file.take(LIMIT + 1))
            .map_err(|_| invalid())?
        else {
            return Ok(());
        };
        let (scope, mut devices) = match saved {
            Saved::Roster { scope, devices } => (scope, devices),
            Saved::Single {
                scope,
                cookie_hash,
                issued,
            } => (
                scope,
                vec![Device::new("Original browser".into(), cookie_hash, issued)?],
            ),
        };
        if devices.is_empty() || devices.len() > MAX_OWNER_BROWSER_SESSIONS {
            return Err(invalid());
        }
        let current = now()?;
        for i in 0..devices.len() {
            let d = &devices[i];
            if !valid_name(&d.name)
                || d.issued > current
                || d.last_active < d.issued
                || devices[..i]
                    .iter()
                    .any(|prev| prev.id == d.id || prev.cookie_hash == d.cookie_hash)
            {
                return Err(invalid());
            }
            devices[i].deadline = remaining(d.issued, current).map(|left| Instant::now() + left);
        }
        devices.retain(Device::active);
        if devices.is_empty() {
            return self.forget();
        }
        if scope != self.scope {
            return Err(Error::Denied("trusted browser origin or owner scope changed; restore the previous launch options or restart once with --web-reset-trust"));
        }
        auth.used = true;
        auth.devices = devices;
        Ok(())
    }

    fn save(&self, devices: &[Device]) -> ApiResult<()> {
        let saved = (!devices.is_empty()).then_some(Saved::Roster {
            scope: self.scope,
            devices,
        });
        let bytes = serde_json::to_vec(&saved).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "cannot encode browser trust",
            )
        })?;
        aw_platform::atomic_write_user_metadata(&self.path, &bytes).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not save device changes; check owner state or restart with --web-reset-trust",
            )
        })
    }

    fn commit(&self, auth: &mut Auth, mut devices: Vec<Device>) -> ApiResult<()> {
        devices.retain(Device::active);
        self.save(&devices)?;
        auth.devices = devices;
        Ok(())
    }

    pub(in crate::web) fn enroll(
        &self,
        auth: &mut Auth,
        name: Option<String>,
        digest: [u8; 32],
    ) -> ApiResult<()> {
        let name = name.unwrap_or_else(|| "Trusted browser".into());
        if !valid_name(name.trim()) {
            return Err(bad_name());
        }
        if auth.active_devices() >= MAX_OWNER_BROWSER_SESSIONS {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "trusted browser limit reached",
            ));
        }
        let device = now()
            .and_then(|t| Device::new(name.trim().to_owned(), digest, t))
            .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "cannot enroll browser"))?;
        let mut devices = auth.devices.clone();
        if devices
            .iter()
            .any(|d| d.id == device.id || d.cookie_hash == digest)
        {
            return Err(ApiError(StatusCode::CONFLICT, "device identity conflict"));
        }
        devices.push(device);
        self.commit(auth, devices)?;
        auth.used = true;
        auth.invite = None;
        Ok(())
    }

    pub(in crate::web) fn authenticate(
        &self,
        auth: &mut Auth,
        digest: &[u8; 32],
    ) -> Option<Authority> {
        let mut found = None;
        for (i, device) in auth.devices.iter().enumerate() {
            if bool::from(device.cookie_hash.ct_eq(digest)) && device.active() {
                found = Some(i);
            }
        }
        let i = found?;
        let id = auth.devices[i].id;
        let current = now().ok()?;
        // Bound metadata writes for chatty clients. Activity never extends TTL.
        if current.saturating_sub(auth.devices[i].last_active) >= 60 {
            auth.devices[i].last_active = current;
            // Leave the last seen time in memory if persistence is temporarily unavailable.
            let _ = self.save(&auth.devices);
        }
        Some(Authority::Trusted(id))
    }
}

fn bad_name() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "use a browser name of 1–64 printable characters",
    )
}

fn current<'a>(app: &'a AppState, auth: &Auth) -> ApiResult<(&'a Trust, u64)> {
    match (&app.0.trust, app.1) {
        (Some(trust), Authority::Trusted(id)) if auth.expires_for(app.1).is_some() => {
            Ok((trust, id))
        }
        _ => Err(ApiError(
            StatusCode::FORBIDDEN,
            "trusted owner browser required",
        )),
    }
}

pub(in crate::web) fn changed(app: &AppState) {
    let _ = app.0.session.events.send(WireEvent {
        sequence: 0,
        kind: "devices_changed",
        data: serde_json::json!({}),
    });
}

pub(in crate::web) async fn list(
    Extension(app): Extension<AppState>,
) -> ApiResult<Json<serde_json::Value>> {
    let auth = lock(&app.0.auth);
    let (_, me) = current(&app, &auth)?;
    let devices: Vec<_> = auth
        .devices
        .iter()
        .filter(|d| d.active())
        .map(|d| {
            serde_json::json!({
                "id":d.id.to_string(), "name":d.name, "current":d.id==me,
                "last_active":d.last_active,"expires":d.issued+TTL,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "devices":devices, "limit":MAX_OWNER_BROWSER_SESSIONS, "invite_id":auth.live_invite().map(|i| i.id.to_string()),
    })))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::web) enum Change {
    Rename { id: String, name: String },
    Revoke { id: String },
}

pub(in crate::web) async fn change(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<Change>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(cmd) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid device change"))?;
    let mut auth = lock(&app.0.auth);
    let (trust, me) = current(&app, &auth)?;
    let id = match &cmd {
        Change::Rename { id, .. } | Change::Revoke { id } => id,
    };
    let mut devices = auth.devices.clone();
    let i = devices
        .iter()
        .position(|d| d.id.to_string() == *id && d.active())
        .ok_or(ApiError(
            StatusCode::NOT_FOUND,
            "device is no longer trusted",
        ))?;
    match cmd {
        Change::Rename { name, .. } => {
            if !valid_name(name.trim()) {
                return Err(bad_name());
            }
            devices[i].name = name.trim().to_owned();
        }
        Change::Revoke { .. } => {
            if devices[i].id == me {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "use Forget this browser to sign out",
                ));
            }
            devices.remove(i);
        }
    }
    trust.commit(&mut auth, devices)?;
    changed(&app);
    Ok(Json(serde_json::json!({"changed":true})))
}

pub(in crate::web) fn logout(app: &AppState, auth: &mut Auth) -> ApiResult<bool> {
    let (trust, me) = current(app, auth)?;
    let mut devices = auth.devices.clone();
    devices.retain(|d| d.id != me);
    trust.commit(auth, devices)?;
    changed(app);
    Ok(auth.active_devices() == 0)
}
