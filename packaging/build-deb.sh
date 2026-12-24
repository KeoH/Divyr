#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IDE_DIR="${ROOT_DIR}/ide"
ENGINE_DIR="${ROOT_DIR}/engine"
DIST_DIR="${ROOT_DIR}/dist"

# Extract version from ide/Cargo.toml
VERSION="$(grep -m1 '^version' "${IDE_DIR}/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="$(dpkg --print-architecture)"
PKG_NAME="divyr-studio"
DEB_PATH="${DIST_DIR}/${PKG_NAME}_${VERSION}_${ARCH}.deb"

echo "==> Building ${PKG_NAME} v${VERSION} (${ARCH})..."
(cd "${IDE_DIR}" && cargo build --release)

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT
chmod 0755 "${STAGE_DIR}"

mkdir -p \
  "${STAGE_DIR}/DEBIAN" \
  "${STAGE_DIR}/usr/bin" \
  "${STAGE_DIR}/usr/share/applications" \
  "${STAGE_DIR}/usr/share/icons/hicolor/256x256/apps" \
  "${STAGE_DIR}/usr/share/icons/hicolor/scalable/apps" \
  "${STAGE_DIR}/usr/share/divyr-studio/engine"

# Binary
install -m 0755 "${IDE_DIR}/target/release/divyr-studio" "${STAGE_DIR}/usr/bin/divyr-studio"

# Desktop entry
cat > "${STAGE_DIR}/usr/share/applications/divyr-studio.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=Divyr Studio
GenericName=2D/3D Game IDE
Comment=Modern integrated 2D/2.5D/3D game development IDE inspired by DIV Games Studio
Exec=/usr/bin/divyr-studio
Icon=divyr-studio
Terminal=false
Categories=Development;IDE;Game;
StartupWMClass=divyr-studio
EOF
chmod 0644 "${STAGE_DIR}/usr/share/applications/divyr-studio.desktop"

# Icons
install -m 0644 "${IDE_DIR}/assets/icon-256.png" "${STAGE_DIR}/usr/share/icons/hicolor/256x256/apps/divyr-studio.png"
install -m 0644 "${IDE_DIR}/assets/icon.svg" "${STAGE_DIR}/usr/share/icons/hicolor/scalable/apps/divyr-studio.svg"

# Bundled Python engine (pyproject.toml + README.md + uv.lock + divyr/ package, excluding dev/cache dirs)
install -m 0644 "${ENGINE_DIR}/pyproject.toml" "${STAGE_DIR}/usr/share/divyr-studio/engine/pyproject.toml"
if [ -f "${ENGINE_DIR}/README.md" ]; then
  install -m 0644 "${ENGINE_DIR}/README.md" "${STAGE_DIR}/usr/share/divyr-studio/engine/README.md"
fi
if [ -f "${ENGINE_DIR}/uv.lock" ]; then
  install -m 0644 "${ENGINE_DIR}/uv.lock" "${STAGE_DIR}/usr/share/divyr-studio/engine/uv.lock"
fi
cp -a "${ENGINE_DIR}/divyr" "${STAGE_DIR}/usr/share/divyr-studio/engine/divyr"
find "${STAGE_DIR}/usr/share/divyr-studio/engine" -type d \( -name "__pycache__" -o -name ".pytest_cache" -o -name ".venv" -o -name "tests" \) -prune -exec rm -rf {} +
find "${STAGE_DIR}/usr/share/divyr-studio/engine" -type f -name "*.pyc" -delete
find "${STAGE_DIR}/usr" -type d -exec chmod 0755 {} +

INSTALLED_SIZE="$(du -sk "${STAGE_DIR}/usr" | awk '{print $1}')"

cat > "${STAGE_DIR}/DEBIAN/control" << EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_SIZE}
Maintainer: Divyr Contributors <dev@divyr.dev>
Depends: libc6, libgl1, libx11-6, libxrandr2, libxi6, libxcursor1, libxinerama1, libwayland-client0, libasound2 | libasound2t64, python3 (>= 3.12)
Recommends: uv
Description: Modern 2D/2.5D/3D game development IDE for Divyr
 Divyr Studio is a native Rust IDE inspired by DIV Games Studio, powered by a
 Python/Raylib coroutine runtime and featuring a Python & GLSL shader editor,
 hardware-accelerated 3D/2.5D scene composer and model inspector, FPG sprite
 and control-point editor, integrated pixel art editor, multi-layer tilemap
 editor, visual UI builder, retro SFX synthesizer, live JSON-RPC debugger, and
 standalone game exporter.
EOF
chmod 0644 "${STAGE_DIR}/DEBIAN/control"

mkdir -p "${DIST_DIR}"
if dpkg-deb --help 2>&1 | grep -q -- '--root-owner-group'; then
  dpkg-deb --build --root-owner-group "${STAGE_DIR}" "${DEB_PATH}"
else
  dpkg-deb --build "${STAGE_DIR}" "${DEB_PATH}"
fi

echo "==> Package created: ${DEB_PATH}"
dpkg-deb --info "${DEB_PATH}"
