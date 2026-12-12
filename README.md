# 🛡️ Rust API Gateway & Distributed Rate Limiter

🇺🇸 English | [🇧🇷 Português](./README.pt-BR.md)

A high-performance **Reverse Proxy** and **Distributed Rate Limiter** built with **Rust (Axum 0.8)** and **Redis (Lua Scripting)**. Designed to sit at the edge of microservices, SaaS backends, and AI APIs to prevent abuse, control token costs, and guarantee high availability through a **Fail-Open** resilience strategy.

---

## 🏗️ Architecture & Request Lifecycle

![Architecture Diagram](./architecture.jpeg)

### How It Works

1. **Client Identification:** Incoming requests are identified via the `x-api-key` header (defaulting to `"anonimo"` if omitted).
2. **Atomic Token Bucket Evaluation (Redis + Lua):** The gateway executes an atomic Lua script inside Redis to calculate elapsed time, refill tokens based on `RATE_LIMIT_REFILL_RATE`, and deduct `1` token—eliminating race conditions under high concurrency.
3. **Approved Flow (`HTTP 200/201`):** If `tokens >= 1.0`, the request is proxied to `UPSTREAM_URL` with standard rate-limit headers injected (`x-ratelimit-limit`, `x-ratelimit-remaining`).
4. **Throttled Flow (`HTTP 429 Too Many Requests`):** If the bucket is empty, the gateway blocks the request immediately at the edge without touching the upstream service, returning `retry-after` in seconds.
5. **Fail-Open Resilience:** If Redis becomes unreachable or experiences network timeouts, the gateway logs a `[WARN]` alert and allows traffic through so the rate limiter never becomes a single point of failure.

---

## 🛠️ Tech Stack

* **Language:** Rust (2021 Edition)
* **Web Framework & Proxy:** Axum `0.8` + Tokio + Reqwest
* **Distributed State:** Redis `7` (Alpine) + Atomic Lua Scripts
* **Containerization:** Docker (Multi-stage build with `debian:bookworm-slim`) & Docker Compose
* **CI/CD:** GitHub Actions (Gitleaks secret scanning, `cargo fmt`, `cargo clippy`, `cargo test`, and Docker image build verification)

---

## ⚙️ Environment Variables

Configure the gateway dynamically via `docker-compose.yml` or a `.env` file (see `.env.example`):

| Variable | Description | Default |
| :--- | :--- | :--- |
| `REDIS_URL` | Redis connection string | `redis://redis:6379` |
| `UPSTREAM_URL` | Target internal microservice or external API URL | `https://jsonplaceholder.typicode.com` |
| `RATE_LIMIT_CAPACITY` | Maximum burst capacity of tokens per bucket | `5.0` |
| `RATE_LIMIT_REFILL_RATE` | Tokens refilled per second (`0.5` = 1 token every 2s) | `0.5` |

---

## 🚀 Quick Start

### Prerequisites
* Docker & Docker Compose installed (no local Rust toolchain required).

### Running the Stack

```bash
git clone <your-repository-url>
cd <repository-folder>
docker compose up -d --build
```

Verify startup logs:

```bash
docker logs rust-gateway
```

---

## 🧪 Testing & Verification

### 1. Standard Proxied Request (`GET`)
```bash
curl -i -H "x-api-key: test-client" http://localhost:3000/users/1
```
Expected response headers:
```http
HTTP/1.1 200 OK
x-ratelimit-limit: 5
x-ratelimit-remaining: 4
```

### 2. Burst Limit & `HTTP 429` Enforcement
Send 6 rapid requests to exhaust the default bucket (`capacity: 5.0`):

**Linux / macOS (Bash):**
```bash
for i in {1..6}; do curl -s -D - -o /dev/null -H "x-api-key: burst-test" http://localhost:3000/users/1 | grep -iE "HTTP/|x-ratelimit|retry-after"; done
```
* **fish shell**
  ```fish shell
  for i in (seq 1 10)
    curl -s -o /dev/null -w "%{http_code}\n" -H "x-api-key: teste" http:// localhost:3000/posts/1
  end

  ```

**Windows (CMD):**
```cmd
for /L %i in (1,1,6) do @curl -s -D - -o nul -H "x-api-key: burst-test" http://localhost:3000/users/1 | findstr /I "HTTP/ x-ratelimit retry-after"
```

### 3. Fail-Open Resilience Test
Stop the Redis container and confirm the gateway continues forwarding requests safely:
```bash
docker compose stop redis
curl -i -H "x-api-key: test-client" http://localhost:3000/users/1
docker compose start redis
```

---

## 📁 Project Structure

```text
├── .github/
│   └── workflows/
│       └── ci.yml          # Automated CI/CD pipeline (Security, Lint, Build, Docker)
├── src/
│   └── main.rs             # Axum 0.8 proxy, Lua rate limiter & Fail-Open logic
├── architecture.jpg        # System architecture diagram (English)
├── arquitetura.jpg         # System architecture diagram (Portuguese)
├── Cargo.toml              # Rust dependencies
├── Dockerfile              # Multi-stage production container build
├── docker-compose.yml      # Gateway + Redis orchestration
├── .env.example            # Environment variable template
├── README.md               # English documentation
└── README.pt-BR.md         # Portuguese documentation
```
