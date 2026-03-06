// src/http/auth.rs
use axum::{
    extract::Request,
    http::{header, StatusCode},
    middleware::Next,
    response::Response,
};

use base64::{engine::general_purpose::STANDARD, Engine};

#[derive(Clone)]
pub struct AuthConfig {
    pub username: String,
    pub password_hash: String,
}

pub async fn basic_auth_middleware(
    axum::extract::State(auth): axum::extract::State<AuthConfig>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let auth_header = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

     if let Some(value) = auth_header {
        if let Some(encoded) = value.strip_prefix("Basic ") {
            if let Ok(decoded) = STANDARD.decode(encoded) {
                if let Ok(creds) = std::str::from_utf8(&decoded) {
                    if let Some((user, pass)) = creds.split_once(':') {
                        if user == auth.username
                            && bcrypt::verify(pass, &auth.password_hash).unwrap_or(false)
                        {
                            return Ok(next.run(request).await);
                        }
                    }
                }
            }
        }
    }

    let mut resp = Response::new(axum::body::Body::empty());
    *resp.status_mut() = StatusCode::UNAUTHORIZED;
    resp.headers_mut().insert(header::WWW_AUTHENTICATE,r#"Basic realm="s7bridge""#.parse().unwrap(),
    );
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request, middleware, routing::get, Router};
    use tower::ServiceExt;

    fn test_router() -> Router {
        let hash = bcrypt::hash("secret", 4).unwrap();
        let cfg = AuthConfig { username: "admin".into(), password_hash: hash };
        Router::new()
            .route("/", get(|| async { "OK" }))
            .layer(middleware::from_fn_with_state(cfg, basic_auth_middleware))
    }

    fn auth_header(user: &str, pass: &str) -> String {
        format!("Basic {}", STANDARD.encode(format!("{}:{}", user, pass)))
    }

    #[tokio::test]
    async fn valid_credentials_allowed() {
        let resp = test_router()    
                    .oneshot(Request::builder().uri("/")
                    .header("Authorization", auth_header("admin", "secret"))
                    .body(Body::empty()).unwrap())
        .await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn no_credentials_returns_401() {
        let resp = test_router()
                    .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
                    .await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn wrong_password_returns_401() {
        let resp = test_router()
                    .oneshot(Request::builder().uri("/")
                    .header("Authorization", auth_header("admin", "wrong"))
                    .body(Body::empty()).unwrap())
        .await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
}