# editors_desk

A full-stack starter: a **Rust (axum)** API backend and a **React + TypeScript**
frontend built and served with **Bun**.

## Layout

```
editors_desk/
├── backend/            # Rust crate (axum + tokio)
│   ├── Cargo.toml
│   └── src/main.rs     # GET /api/health
├── frontend/           # React + TypeScript + Vite (Bun)
│   ├── src/
│   └── vite.config.ts  # /api proxied to the backend
├── .gitignore
└── README.md
```

## Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain, 2024 edition)
- [Bun](https://bun.sh/) 1.4+

## Development

Run the backend (port 8080):

```sh
cd backend
cargo run
```

Run the frontend (port 5173) in another terminal:

```sh
cd frontend
bun install
bun dev
```

Open <http://localhost:5173>. The Vite dev server proxies `/api/*` to
`http://127.0.0.1:8080`, so `fetch('/api/health')` works without CORS setup.

### Configuration

| Variable | Default | Used by  |
| -------- | ------- | -------- |
| `PORT`   | `8080`  | backend  |

Example:

```sh
cd backend
PORT=3000 cargo run
```

## Checks and builds

```sh
# Backend
cd backend
cargo check
cargo test
cargo build --release

# Frontend
cd frontend
bun run build    # type-check + production build into frontend/dist
bun run lint
```
