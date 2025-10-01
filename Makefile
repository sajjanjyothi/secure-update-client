build:
	cargo build --release
build-raspberry-pi:
	cross build --features openwrt --target armv7-unknown-linux-gnueabihf --release