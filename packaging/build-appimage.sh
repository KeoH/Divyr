#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IDE_DIR="${ROOT_DIR}/ide"
ENGINE_DIR="${ROOT_DIR}/engine"
DIST_DIR="${ROOT_DIR}/dist"

SKIP_BUILD=false
REQUIRE_APPIMAGE=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-build)
      SKIP_BUILD=true
      shift
      ;;
    --require-appimage)
      REQUIRE_APPIMAGE=true
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

APPIMAGETOOL="$(command -v appimagetool 2>/dev/null || true)"
if [[ -z "${APPIMAGETOOL}" ]]; then
  if [[ "${REQUIRE_APPIMAGE}" == "true" ]]; then
    echo "Error: appimagetool is required (--require-appimage) but not found on PATH" >&2
    exit 1
  fi
  echo "==> Skipping .AppImage build (appimagetool not found on PATH)."
  exit 0
fi

# Extract version from ide/Cargo.toml
VERSION="$(grep -m1 '^version' "${IDE_DIR}/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
UNAME_ARCH="$(uname -m)"
case "${UNAME_ARCH}" in
  x86_64)
    DEB_ARCH="amd64"
    APPIMAGE_ARCH="x86_64"
    ;;
  aarch64|arm64)
    DEB_ARCH="arm64"
    APPIMAGE_ARCH="aarch64"
    ;;
  *)
    DEB_ARCH="$(dpkg --print-architecture 2>/dev/null || echo "${UNAME_ARCH}")"
    APPIMAGE_ARCH="${UNAME_ARCH}"
    ;;
esac

PKG_NAME="divyr-studio"
APPIMAGE_PATH="${DIST_DIR}/${PKG_NAME}_${VERSION}_${DEB_ARCH}.AppImage"
BIN_PATH="${IDE_DIR}/target/release/divyr-studio"

if [[ "${SKIP_BUILD}" == "false" ]]; then
  echo "==> Building ${PKG_NAME} v${VERSION} (${APPIMAGE_ARCH})..."
  (cd "${IDE_DIR}" && cargo build --release)
elif [[ ! -f "${BIN_PATH}" ]]; then
  echo "Error: --skip-build was passed, but ${BIN_PATH} does not exist." >&2
  exit 1
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT
APPDIR="${STAGE_DIR}/DivyrStudio.AppDir"

mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/icons/hicolor/256x256/apps" \
  "${APPDIR}/usr/share/icons/hicolor/scalable/apps" \
  "${APPDIR}/usr/share/divyr-studio/engine"

# Binary
install -m 0755 "${BIN_PATH}" "${APPDIR}/usr/bin/divyr-studio"

# Desktop entry (inside usr/share/applications and AppDir root)
cat > "${APPDIR}/usr/share/applications/divyr-studio.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=Divyr Studio
GenericName=2D/3D Game IDE
Comment=Modern integrated 2D/2.5D/3D game development IDE inspired by DIV Games Studio
Exec=divyr-studio
Icon=divyr-studio
Terminal=false
Categories=Development;IDE;Game;
StartupWMClass=divyr-studio
EOF
chmod 0644 "${APPDIR}/usr/share/applications/divyr-studio.desktop"
install -m 0644 "${APPDIR}/usr/share/applications/divyr-studio.desktop" "${APPDIR}/divyr-studio.desktop"

# Icons
install -m 0644 "${IDE_DIR}/assets/icon-256.png" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/divyr-studio.png"
install -m 0644 "${IDE_DIR}/assets/icon.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/divyr-studio.svg"
install -m 0644 "${IDE_DIR}/assets/icon-256.png" "${APPDIR}/divyr-studio.png"
ln -sf divyr-studio.png "${APPDIR}/.DirIcon"

# Bundled Python engine (pyproject.toml + README.md + uv.lock + divyr/ package, excluding dev/cache dirs)
install -m 0644 "${ENGINE_DIR}/pyproject.toml" "${APPDIR}/usr/share/divyr-studio/engine/pyproject.toml"
if [[ -f "${ENGINE_DIR}/README.md" ]]; then
  install -m 0644 "${ENGINE_DIR}/README.md" "${APPDIR}/usr/share/divyr-studio/engine/README.md"
fi
if [[ -f "${ENGINE_DIR}/uv.lock" ]]; then
  install -m 0644 "${ENGINE_DIR}/uv.lock" "${APPDIR}/usr/share/divyr-studio/engine/uv.lock"
fi
cp -a "${ENGINE_DIR}/divyr" "${APPDIR}/usr/share/divyr-studio/engine/divyr"
find "${APPDIR}/usr/share/divyr-studio/engine" -type d \( -name "__pycache__" -o -name ".pytest_cache" -o -name ".venv" -o -name "tests" \) -prune -exec rm -rf {} +
find "${APPDIR}/usr/share/divyr-studio/engine" -type f -name "*.pyc" -delete
find "${APPDIR}/usr" -type d -exec chmod 0755 {} +

# AppRun entry point
cat > "${APPDIR}/AppRun" << 'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export DIVYR_ENGINE_DIR="${HERE}/usr/share/divyr-studio/engine"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/divyr-studio" "$@"
EOF
chmod 0755 "${APPDIR}/AppRun"

mkdir -p "${DIST_DIR}"
echo "==> Packaging AppImage: ${APPIMAGE_PATH}"
ARCH="${APPIMAGE_ARCH}" "${APPIMAGETOOL}" --appimage-extract-and-run "${APPDIR}" "${APPIMAGE_PATH}"
chmod 0755 "${APPIMAGE_PATH}"
echo "==> AppImage created: ${APPIMAGE_PATH}"
ls -lh "${APPIMAGE_PATH}"
