cp .env.example .env
cargo run -p posctl -- migrate
cargo run -p posctl -- outlet-init --name "Nasi Kandar Line Q"
cargo run -p posctl -- seed-demo
cargo run -p posctl -- setup-code
cargo run -p server