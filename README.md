# editors_desk

A full-stack starter: a **Rust (axum)** API backend and a **React + TypeScript**
frontend built and served with **Bun**.

> **Product docs:** see [docs/](docs/README.md) for the vision, functional and
> non-functional requirements, architecture, and roadmap.

## Layout

```
editors_desk/
├── backend/            # Rust crate (axum + tokio)
│   ├── Cargo.toml
│   ├── Dockerfile
│   └── src/main.rs     # GET /api/health
├── frontend/           # React + TypeScript + Vite (Bun)
│   ├── src/
│   ├── Dockerfile
│   ├── nginx.conf      # serves the SPA, proxies /api to the backend
│   └── vite.config.ts  # /api proxied to the backend
├── compose.yaml        # backend + frontend containers
├── Makefile            # common dev/check/docker tasks
├── .gitignore
└── README.md
```

## Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain, 2024 edition)
- [Bun](https://bun.sh/) 1.4+
- Docker + Docker Compose (optional, for the container workflow)

## Development

```sh
make dev            # backend on :8080 and frontend on :5173 together
```

Or run each side separately:

```sh
cd backend && cargo run       # :8080
cd frontend && bun install && bun run dev   # :5173
```

Open <http://localhost:5173>. The Vite dev server proxies `/api/*` to
`http://127.0.0.1:8080`, so `fetch('/api/health')` works without CORS setup.

### Configuration

| Variable | Default     | Used by  |
| -------- | ----------- | -------- |
| `HOST`   | `127.0.0.1` | backend  |
| `PORT`   | `8080`      | backend  |
| `RUST_LOG` | `info,...` | backend  |

Example:

```sh
cd backend
HOST=0.0.0.0 PORT=3000 cargo run
```

## Make targets

Run `make` (or `make help`) to list everything. The most useful:

| Target         | Description                                          |
| -------------- | ---------------------------------------------------- |
| `make dev`     | Run backend and frontend together                     |
| `make check`   | `cargo check` + TypeScript type-check                 |
| `make build`   | Release backend binary + production frontend bundle   |
| `make test`    | Backend tests                                         |
| `make lint`    | Clippy (warnings denied) + oxlint                     |
| `make fmt`     | `cargo fmt`                                           |
| `make clean`   | Remove build artifacts and `node_modules`             |
| `make docker-up` | Build and start the stack in Docker                 |

## Docker

```sh
make docker-up      # or: docker compose up -d --build
```

- Frontend: <http://localhost:3000> (nginx serves the built SPA and proxies `/api` to `backend:8080`)
- Backend: <http://localhost:8080/api/health>

The backend image is a multi-stage Rust build on `debian:bookworm-slim` running
as a non-root user with a health check; the frontend image builds with Bun and
serves static files from nginx.

Stop with `make docker-down`.
