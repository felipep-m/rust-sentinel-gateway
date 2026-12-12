use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use redis::{aio::ConnectionManager, Script};
use reqwest::Client;
use std::{
    env,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct AppState {
    redis: ConnectionManager,
    http_client: Client,
    upstream_url: String,
    capacity: f64,
    refill_rate: f64,
}

const LUA_SCRIPT: &str = r#"
local key = KEYS[1]
local capacity = tonumber(ARGV[1])
local refill_rate = tonumber(ARGV[2])
local now = tonumber(ARGV[3])

local bucket = redis.call("HMGET", key, "tokens", "last_refill")
local tokens = tonumber(bucket[1])
local last_refill = tonumber(bucket[2])

if not tokens then
    tokens = capacity
    last_refill = now
else
    local elapsed = math.max(0, now - last_refill)
    tokens = math.min(capacity, tokens + (elapsed * refill_rate))
    last_refill = now
end

local allowed = 0
local retry_after = 0

if tokens >= 1.0 then
    tokens = tokens - 1.0
    allowed = 1
else
    local needed = 1.0 - tokens
    retry_after = math.ceil(needed / refill_rate)
end

redis.call("HMSET", key, "tokens", tokens, "last_refill", last_refill)
redis.call("EXPIRE", key, math.ceil(capacity / refill_rate) * 2)

return {allowed, math.floor(tokens), retry_after}
"#;

#[tokio::main]
async fn main() {
    let redis_url = env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());
    let upstream_url = env::var("UPSTREAM_URL")
        .unwrap_or_else(|_| "https://jsonplaceholder.typicode.com".to_string());

    let capacity: f64 = env::var("RATE_LIMIT_CAPACITY")
        .unwrap_or_else(|_| "5.0".to_string())
        .parse()
        .expect("RATE_LIMIT_CAPACITY deve ser um número válido (ex: 5.0)");

    let refill_rate: f64 = env::var("RATE_LIMIT_REFILL_RATE")
        .unwrap_or_else(|_| "0.5".to_string())
        .parse()
        .expect("RATE_LIMIT_REFILL_RATE deve ser um número válido (ex: 0.5)");

    let client = redis::Client::open(redis_url).expect("Falha ao criar cliente Redis");
    let redis_conn = ConnectionManager::new(client)
        .await
        .expect("Falha ao conectar ao Redis na inicialização");

    let state = Arc::new(AppState {
        redis: redis_conn,
        http_client: Client::new(),
        upstream_url: upstream_url.trim_end_matches('/').to_string(),
        capacity,
        refill_rate,
    });

    println!(
        "[INFO] Gateway iniciado | Upstream: {} | Capacity: {} | Refill Rate: {}/s",
        state.upstream_url, state.capacity, state.refill_rate
    );

    let app = Router::new()
        .route("/", any(proxy_handler))
        .route("/{*path}", any(proxy_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .expect("Falha ao vincular porta 3000");

    axum::serve(listener, app).await.unwrap();
}

async fn proxy_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    let api_key = req
        .headers()
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("anonimo")
        .to_string();

    let redis_key = format!("rate_limit:{}", api_key);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();

    let mut conn = state.redis.clone();
    let script = Script::new(LUA_SCRIPT);

    let rate_result: Result<Vec<i64>, redis::RedisError> = script
        .key(&redis_key)
        .arg(state.capacity)
        .arg(state.refill_rate)
        .arg(now)
        .invoke_async(&mut conn)
        .await;

    let (allowed, remaining, retry_after) = match rate_result {
        Ok(res) if res.len() == 3 => (res[0] == 1, res[1], res[2]),
        Ok(_) | Err(_) => {
            eprintln!(
                "[WARN] Falha ao consultar Redis. Aplicando Fail-Open para: {}",
                api_key
            );
            (true, state.capacity as i64, 0)
        }
    };

    if !allowed {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-ratelimit-limit",
            HeaderValue::from_str(&(state.capacity as i64).to_string()).unwrap(),
        );
        headers.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        headers.insert(
            "retry-after",
            HeaderValue::from_str(&retry_after.to_string()).unwrap(),
        );

        return (
            StatusCode::TOO_MANY_REQUESTS,
            headers,
            "Rate limit excedido",
        )
            .into_response();
    }

    // Monta URL de destino preservando path e query string
    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let target_url = format!("{}{}", state.upstream_url, path_and_query);

    let method = req.method().clone();
    let mut forwarded_headers = HeaderMap::new();

    for (name, value) in req.headers() {
        let name_str = name.as_str().to_lowercase();
        if name_str != "host" && name_str != "accept-encoding" && name_str != "connection" {
            forwarded_headers.insert(name.clone(), value.clone());
        }
    }

    let body_bytes = match axum::body::to_bytes(req.into_body(), usize::MAX).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, "Erro ao ler corpo da requisição").into_response()
        }
    };

    let upstream_resp = match state
        .http_client
        .request(method, &target_url)
        .headers(forwarded_headers)
        .body(body_bytes)
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            eprintln!("[ERROR] Erro ao encaminhar para {}: {}", target_url, err);
            return (
                StatusCode::BAD_GATEWAY,
                "Erro ao comunicar com serviço interno",
            )
                .into_response();
        }
    };

    let status = upstream_resp.status();
    let mut resp_headers = upstream_resp.headers().clone();

    resp_headers.insert(
        "x-ratelimit-limit",
        HeaderValue::from_str(&(state.capacity as i64).to_string()).unwrap(),
    );
    resp_headers.insert(
        "x-ratelimit-remaining",
        HeaderValue::from_str(&remaining.to_string()).unwrap(),
    );

    let resp_bytes = upstream_resp.bytes().await.unwrap_or_default();

    (status, resp_headers, Body::from(resp_bytes)).into_response()
}
