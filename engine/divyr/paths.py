"""Resource path resolution supporting both development runs and frozen bundles (PyInstaller/Nuitka)."""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Iterable


def is_frozen() -> bool:
    """Return True when running inside a frozen executable (e.g. PyInstaller or Nuitka)."""
    return bool(getattr(sys, "frozen", False))


def bundle_dir() -> Path | None:
    """Return the bundle root directory when frozen (`sys._MEIPASS` or executable dir), else None."""
    meipass = getattr(sys, "_MEIPASS", None)
    if meipass:
        return Path(meipass)
    if is_frozen():
        return Path(sys.executable).resolve().parent
    return None


def resource_search_dirs(extra_bases: Iterable[str | Path] = ()) -> list[Path]:
    """Return an ordered, deduplicated list of base directories to search for game resources."""
    candidates: list[Path] = []

    def _add(p: Path | None) -> None:
        if p is None:
            return
        try:
            resolved = p.resolve()
        except OSError:
            resolved = p
        if resolved not in candidates:
            candidates.append(resolved)

    try:
        _add(Path.cwd())
    except OSError:
        pass

    for base in extra_bases:
        if base is not None:
            _add(Path(base))

    meipass = getattr(sys, "_MEIPASS", None)
    if meipass:
        _add(Path(meipass))

    if is_frozen():
        _add(Path(sys.executable).resolve().parent)

    if sys.argv and sys.argv[0]:
        try:
            argv0 = Path(sys.argv[0])
            if argv0.exists():
                _add(argv0.resolve().parent)
        except OSError:
            pass

    return candidates


def resolve_resource_path(
    path: str | Path,
    *,
    extra_bases: Iterable[str | Path] = (),
) -> Path:
    """Resolve a resource path across CWD, caller bases, script dir, and PyInstaller `sys._MEIPASS`.

    If the resource cannot be found in any search directory, returns `Path(path)` unchanged.
    """
    p = Path(path)
    if p.exists():
        return p

    bases = resource_search_dirs(extra_bases)

    if not p.is_absolute():
        for base in bases:
            cand = base / p
            if cand.exists():
                return cand
        return p

    # Absolute path that doesn't exist: when frozen, try matching relative subpaths
    # (e.g. ".../assets/sprites.dfpg" -> "<_MEIPASS>/assets/sprites.dfpg")
    if is_frozen() or getattr(sys, "_MEIPASS", None):
        parts = p.parts
        for anchor in ("assets", "maps", "audio", "fonts", "models", "textures", "shaders", "scenes", "materials"):
            if anchor in parts:
                idx = parts.index(anchor)
                rel = Path(*parts[idx:])
                for base in bases:
                    cand = base / rel
                    if cand.exists():
                        return cand
        # Final fallback: filename directly under search dirs (e.g. divyr.toml)
        for base in bases:
            cand = base / p.name
            if cand.exists():
                return cand

    return p
