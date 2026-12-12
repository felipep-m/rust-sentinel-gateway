# 🛡️ Rust API Gateway & Distributed Rate Limiter

[🇺🇸 English](./README.md) | 🇧🇷 Português

Um **API Gateway** (*Reverse Proxy*) e motor de **Rate Limiting distribuído** de alta performance construído em **Rust** com **Axum 0.8** e **Redis**.

Projetado para atuar como camada de borda na proteção de microsserviços, APIs com LLMs (controle de custos e cotas) e infraestrutura de *Homelab* ou *SaaS*, garantindo baixíssimo consumo de memória RAM, atomicidade contra *race conditions* e alta disponibilidade com estratégia **Fail-Open**.

---

## 🏗️ Arquitetura e Fluxo de Funcionamento

![Diagrama de Arquitetura](./arquitetura.jpeg)

O Gateway intercepta todas as requisições de entrada, identifica o cliente pela chave `x-api-key` (ou agrupa como `anonimo`) e consulta o estado do algoritmo **Token Bucket** diretamente no Redis por meio de um **Lua Script atômico**.

### Principais Características Técnicas

* **Token Bucket Atômico via Lua Script:** Toda a verificação de saldo, cálculo de recarga baseado no tempo decorrido (`elapsed`) e decremento de fichas ocorre em uma única operação atômica dentro do Redis, eliminando *race conditions* sob alta concorrência.
* **Estratégia de Resiliência *Fail-Open*:** Caso o Redis fique indisponível ou sofra instabilidade de rede, o Gateway registra um alerta (`[WARN]`) e libera o tráfego para o serviço interno, evitando que uma falha no limitador derrube toda a aplicação.
* **Cabeçalhos Padrão de Mercado:** Injeta automaticamente `x-ratelimit-limit`, `x-ratelimit-remaining` e `retry-after` (em caso de bloqueio HTTP `429`) nas respostas.
* **Proxy Transparente:** Encaminha métodos (`GET`, `POST`, `PUT`, `DELETE`, etc.), *query strings*, cabeçalhos e corpos JSON/binários, filtrando cabeçalhos exclusivos de transporte local (`host`, `connection`, `accept-encoding`).
* **100% Parametrizável:** Toda a configuração de limites e destino é controlada via variáveis de ambiente, permitindo reutilizar a mesma imagem Docker em múltiplos ambientes.

---

## ⚙️ Variáveis de Ambiente

Configure o gateway dinamicamente via `docker-compose.yml` ou através de um arquivo `.env` (veja `.env.example`):

| Variável | Descrição | Valor Padrão |
| :--- | :--- | :--- |
| `REDIS_URL` | String de conexão com a instância do Redis | `redis://redis:6379` |
| `UPSTREAM_URL` | URL base do microsserviço ou API de destino | `https://jsonplaceholder.typicode.com` |
| `RATE_LIMIT_CAPACITY` | Capacidade máxima de fichas no balde (rajada) | `5.0` |
| `RATE_LIMIT_REFILL_RATE` | Quantidade de fichas recarregadas por segundo | `0.5` *(1 ficha a cada 2s)* |

---

## 🚀 Como Executar (Quick Start)

Não é necessário ter o compilador Rust instalado localmente. Todo o build multi-stage e a orquestração são gerenciados via Docker.

### 1. Clone o repositório
```bash
git clone <url-do-seu-repositorio>
cd <pasta-do-repositorio>
```

### 2. Suba os containers
```bash
docker compose up -d --build
```

Verifique se o Gateway iniciou corretamente:
```bash
docker logs rust-gateway
```

Saída esperada:
```text
[INFO] Gateway iniciado | Upstream: https://jsonplaceholder.typicode.com | Capacity: 5 | Refill Rate: 0.5/s
```

---

## 🧪 Guia de Testes Rápidos (Windows CMD & Linux/macOS)

### 1. Requisição `GET` e verificação dos headers de Rate Limit
```bash
curl -i -H "x-api-key: cliente-teste" http://localhost:3000/users/1
```

### 2. Requisição `POST` com payload JSON

* **Linux / macOS:**
  ```bash
  curl -i -X POST http://localhost:3000/posts \
    -H "x-api-key: cliente-1" \
    -H "Content-Type: application/json" \
    -d '{"title": "teste", "body": "gateway em rust", "userId": 1}'
  ```

* **Windows (CMD):**
  ```cmd
  curl -i -X POST http://localhost:3000/posts -H "x-api-key: cliente-1" -H "Content-Type: application/json" -d "{\"title\": \"teste\", \"body\": \"gateway em rust\", \"userId\": 1}"
  ```

### 3. Testando bloqueio por rajada (HTTP `429` + `retry-after`)
Dispare 6 requisições consecutivas para esgotar o balde padrão (`capacity: 5.0`):

* **Linux / macOS:**
  ```bash
  for i in {1..6}; do curl -s -D - -o /dev/null -H "x-api-key: cliente-teste" http://localhost:3000/users/1 | grep -iE "HTTP/|x-ratelimit|retry-after"; done
  ```
* **fish shell**
  ```fish shell
  for i in (seq 1 10)
    curl -s -o /dev/null -w "%{http_code}\n" -H "x-api-key: teste" http:// localhost:3000/posts/1
  end

  ```

* **Windows (CMD):**
  ```cmd
  for /L %i in (1,1,6) do @curl -s -D - -o nul -H "x-api-key: cliente-teste" http://localhost:3000/users/1 | findstr /I "HTTP/ x-ratelimit retry-after"
  ```

### 4. Testando Resiliência *Fail-Open*
Pare o container do Redis e observe que o Gateway continua atendendo às requisições normalmente sem retornar erro `500`:
```bash
docker compose stop redis
curl -i -H "x-api-key: cliente-teste" http://localhost:3000/users/1
docker compose start redis
```

---

## 🔄 Esteira CI/CD (GitHub Actions)

O repositório conta com integração contínua configurada em `.github/workflows/ci.yml`, executada automaticamente a cada `push` ou `pull_request` na branch principal:

1. **Secret Scanning (Gitleaks):** Bloqueia o vazamento acidental de chaves e credenciais.
2. **Qualidade e Lint Rust:** Valida formatação (`cargo fmt --check`), análise estática (`cargo clippy -D warnings`) e testes (`cargo test`).
3. **Validação de Build Docker:** Testa a construção da imagem de produção multi-stage (`rust:slim` $\rightarrow$ `debian:bookworm-slim`).

---

## 📁 Estrutura do Projeto

```text
├── .github/
│   └── workflows/
│       └── ci.yml          # Pipeline de CI/CD no GitHub Actions
├── src/
│   └── main.rs             # Servidor Axum, Proxy HTTP e integração Redis/Lua
├── architecture.jpg        # Diagrama visual da arquitetura (Inglês)
├── arquitetura.jpg         # Diagrama visual da arquitetura (Português)
├── Cargo.toml              # Dependências do projeto (Axum 0.8, Redis, Reqwest, Tokio)
├── Dockerfile              # Build multi-stage otimizado para produção
├── docker-compose.yml      # Orquestração do Gateway e Redis
├── .env.example            # Modelo de variáveis de ambiente
├── README.md               # Documentação principal em Inglês
└── README.pt-BR.md         # Documentação em Português
```
