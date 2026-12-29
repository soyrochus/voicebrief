.PHONY: check check-cli check-desktop build package package-cli
check:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked

check-cli:
	cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings
	cargo test --workspace --locked --no-default-features

check-desktop:
	cargo test --locked --bin voicebrief-rs -- --ignored --test-threads=1

build:
	cargo build --workspace --release --locked

package:
	./packaging/package.sh

package-cli:
	./packaging/package.sh --cli
