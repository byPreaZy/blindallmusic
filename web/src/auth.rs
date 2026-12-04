use crate::api;
use crate::types::{AuthResponse, User};
use leptos::prelude::*;
use serde::Serialize;

#[derive(Clone, Copy)]
pub struct Auth {
    pub user: RwSignal<Option<User>>,
    pub ready: RwSignal<bool>,
}

impl Auth {
    pub fn provide() -> Self {
        let auth = Self {
            user: RwSignal::new(None),
            ready: RwSignal::new(false),
        };
        if api::stored_token().is_some() {
            leptos::task::spawn_local(async move {
                match api::get::<User>("/api/v1/auth/me").await {
                    Ok(u) => auth.user.set(Some(u)),
                    Err(e) => {
                        if e.status == 401 {
                            api::store_token(None);
                        } else if e.body["error"].as_str() == Some("banned") {
                            if let Some(w) = web_sys::window() {
                                if w.location().pathname().ok().as_deref() != Some("/user/banned") {
                                    let _ = w.location().set_href("/user/banned");
                                }
                            }
                        }
                        auth.user.set(None);
                    }
                }
                auth.ready.set(true);
            });
        } else {
            auth.ready.set(true);
        }
        provide_context(auth);
        auth
    }

    pub fn is_authed(&self) -> bool {
        self.user.get().is_some()
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        remember: bool,
    ) -> Result<(), api::ApiError> {
        #[derive(Serialize)]
        struct Body<'a> {
            email: &'a str,
            password: &'a str,
            remember: bool,
        }
        let resp: AuthResponse = api::post(
            "/api/v1/auth/login",
            &Body {
                email,
                password,
                remember,
            },
        )
        .await?;
        api::store_token(Some(&resp.token));
        self.user.set(Some(resp.user));
        Ok(())
    }

    pub async fn register(
        &self,
        name: &str,
        email: &str,
        password: &str,
        password_confirmation: &str,
    ) -> Result<(), api::ApiError> {
        #[derive(Serialize)]
        struct Body<'a> {
            name: &'a str,
            email: &'a str,
            password: &'a str,
            password_confirmation: &'a str,
        }
        let resp: AuthResponse = api::post(
            "/api/v1/auth/register",
            &Body {
                name,
                email,
                password,
                password_confirmation,
            },
        )
        .await?;
        api::store_token(Some(&resp.token));
        self.user.set(Some(resp.user));
        Ok(())
    }

    pub fn complete_oauth(&self, resp: crate::types::AuthResponse) {
        api::store_token(Some(&resp.token));
        self.user.set(Some(resp.user));
    }

    pub fn logout(&self) {
        let user_sig = self.user;
        leptos::task::spawn_local(async move {
            let _ = api::post_empty::<serde_json::Value>("/api/v1/auth/logout").await;
            api::store_token(None);
            user_sig.set(None);
        });
    }

    pub fn guest_to(&self, target: &'static str) {
        let user_sig = self.user;
        leptos::task::spawn_local(async move {
            let _ = api::post_empty::<serde_json::Value>("/api/v1/auth/logout").await;
            api::store_token(None);
            user_sig.set(None);
            if let Some(win) = web_sys::window() {
                // Keep the page the guest was converting from as the
                // post-auth destination, unless they already are on an
                // auth page.
                let here = current_path();
                let next = if here.starts_with("/login") || here.starts_with("/register") {
                    None
                } else {
                    Some(here.as_str())
                };
                let dest = auth_link(target, next);
                let _ = win.location().set_href(&dest);
            }
        });
    }
}

pub fn use_auth() -> Auth {
    expect_context::<Auth>()
}

pub fn require_registered(auth: Auth) {
    Effect::new(move |_| {
        if !auth.ready.get() {
            return;
        }
        let nav = leptos_router::hooks::use_navigate();
        let next = current_path();
        match auth.user.get() {
            None => nav(&auth_link("/login", Some(&next)), Default::default()),
            // Guests register to convert their account, stats and XP are
            // kept server-side when the bearer token belongs to a guest.
            Some(u) if u.is_guest => nav(&auth_link("/register", Some(&next)), Default::default()),
            _ => {}
        }
    });
}

/// Validate a post-auth redirect target: internal absolute paths only,
/// never external URLs or protocol-relative ones.
pub fn safe_next(next: Option<String>) -> Option<String> {
    next.filter(|p| p.starts_with('/') && !p.starts_with("//") && !p.contains(':'))
}

/// Current path plus query string, used as the post-auth destination.
pub fn current_path() -> String {
    let Some(w) = web_sys::window() else {
        return "/".to_string();
    };
    let path = w.location().pathname().unwrap_or_else(|_| "/".to_string());
    let search = w.location().search().unwrap_or_default();
    format!("{path}{search}")
}

/// `/login` or `/register` href carrying the post-auth destination.
pub fn auth_link(base: &str, next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains(':') && n != "/" => {
            format!("{}?next={}", base, String::from(js_sys::encode_uri_component(n)))
        }
        _ => base.to_string(),
    }
}

/// True once the session is resolved and belongs to a registered user
/// (not anonymous, not guest).
pub fn is_member(auth: Auth) -> bool {
    auth.ready.get() && auth.user.get().map(|u| !u.is_guest).unwrap_or(false)
}

/// Run `f` as soon as the session is known, but only for registered
/// users. Pages behind a `MemberGate` use this to avoid firing doomed
/// 401/403 requests for anonymous/guest visitors.
pub fn on_member<F: Fn() + 'static>(auth: Auth, f: F) {
    let f = std::rc::Rc::new(f);
    let done = RwSignal::new(false);
    Effect::new(move |_| {
        if done.get() || !auth.ready.get() {
            return;
        }
        done.set(true);
        if auth.user.get().map(|u| !u.is_guest).unwrap_or(false) {
            (f)();
        }
        // else: session known and not a member, it cannot change without
        // a full page navigation (login/register routes remount anyway).
    });
}
