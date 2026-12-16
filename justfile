name := 'cosmic-ext-applet-theme-gen'
appid := 'com.darkfox.CosmicThemeGen'
prefix := env('PREFIX', env('HOME') / '.local')

bin-dst := prefix / 'bin' / name
desktop-dst := prefix / 'share' / 'applications' / appid + '.desktop'
icon-dst := prefix / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'

default: build-release

# Debian build dependencies for the dev distrobox
deps:
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
        build-essential pkg-config just curl ca-certificates git \
        libwayland-dev libxkbcommon-dev libssl-dev libdbus-1-dev libclang-dev

build-debug *args:
    cargo build {{args}}

build-release *args:
    cargo build --release {{args}}

check:
    cargo check

test:
    cargo test

run *args:
    cargo run --release {{args}}

install: build-release
    install -Dm0755 target/release/{{name}} {{bin-dst}}
    install -Dm0644 resources/{{appid}}.desktop {{desktop-dst}}
    install -Dm0644 resources/{{appid}}.svg {{icon-dst}}

uninstall:
    rm -f {{bin-dst}} {{desktop-dst}} {{icon-dst}}
