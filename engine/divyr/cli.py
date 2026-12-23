"""Command-line interface for the Divyr 2D/2.5D/3D engine (`divyr run ...`)."""

from __future__ import annotations

import argparse
import os
import runpy
import sys
from pathlib import Path

from .ipc import DEFAULT_DEBUG_PORT
from .runtime import (
    ENGINE_VERSION,
    clear_cli_overrides,
    load_project_config,
    set_cli_overrides,
)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="divyr",
        description="Divyr 2D/2.5D/3D Game Engine CLI",
    )
    parser.add_argument(
        "--version",
        action="version",
        version=f"divyr {ENGINE_VERSION}",
    )

    sub = parser.add_subparsers(dest="command")
    run_cmd = sub.add_parser("run", help="Run a Divyr project directory or Python script")
    run_cmd.add_argument(
        "target",
        help="Path to a Divyr project directory (containing divyr.toml) or a Python entry script",
    )
    run_cmd.add_argument(
        "--debug-port",
        nargs="?",
        const=DEFAULT_DEBUG_PORT,
        default=None,
        type=int,
        help=f"Enable TCP JSON-RPC debug server on localhost (default port: {DEFAULT_DEBUG_PORT})",
    )
    run_cmd.add_argument(
        "--headless",
        action="store_true",
        help="Run without a visible window using the CPU headless backend",
    )
    run_cmd.add_argument(
        "--backend",
        choices=("auto", "raylib", "headless"),
        default=None,
        help="Override rendering backend (default: auto)",
    )
    run_cmd.add_argument(
        "--max-frames",
        type=int,
        default=None,
        help="Stop automatically after executing N logical frames",
    )
    run_cmd.add_argument(
        "--scale",
        type=int,
        default=None,
        help="Override integer window display scale",
    )
    run_cmd.add_argument(
        "--fps",
        type=int,
        default=None,
        help="Override target logical FPS",
    )
    return parser


def run_target(
    target: str | Path,
    *,
    debug_port: int | None = None,
    headless: bool = False,
    backend: str | None = None,
    max_frames: int | None = None,
    scale: int | None = None,
    fps: int | None = None,
) -> int:
    target_path = Path(target).resolve()
    if not target_path.exists():
        print(f"divyr: error: target not found: {target_path}", file=sys.stderr)
        return 1

    overrides: dict[str, object] = {}

    if target_path.is_dir():
        project_dir = target_path
        toml_file = project_dir / "divyr.toml"
        if toml_file.is_file():
            cfg = load_project_config(toml_file)
            entry_script = (project_dir / cfg.entry_point).resolve()
            overrides["width"] = cfg.resolution[0]
            overrides["height"] = cfg.resolution[1]
            overrides["fps"] = cfg.fps
            overrides["scale"] = cfg.scale
            overrides["title"] = cfg.window_title
            overrides["mode"] = cfg.mode
            overrides["backend"] = cfg.backend
            overrides["msaa"] = cfg.render3d.msaa
            overrides["vsync"] = cfg.render3d.vsync
        else:
            entry_script = (project_dir / "main.py").resolve()
    else:
        entry_script = target_path
        project_dir = entry_script.parent
        toml_file = project_dir / "divyr.toml"
        if toml_file.is_file():
            cfg = load_project_config(toml_file)
            overrides["width"] = cfg.resolution[0]
            overrides["height"] = cfg.resolution[1]
            overrides["fps"] = cfg.fps
            overrides["scale"] = cfg.scale
            overrides["title"] = cfg.window_title
            overrides["mode"] = cfg.mode
            overrides["backend"] = cfg.backend
            overrides["msaa"] = cfg.render3d.msaa
            overrides["vsync"] = cfg.render3d.vsync

    if not entry_script.is_file():
        print(f"divyr: error: entry script not found: {entry_script}", file=sys.stderr)
        return 1

    if debug_port is not None:
        overrides["debug_port"] = debug_port
    if headless:
        overrides["headless"] = True
        overrides["backend"] = "headless"
    elif backend is not None:
        overrides["backend"] = backend
    if max_frames is not None:
        overrides["max_frames"] = max_frames
    if scale is not None:
        overrides["scale"] = scale
    if fps is not None:
        overrides["fps"] = fps

    prev_cwd = os.getcwd()
    proj_str = str(project_dir)
    added_sys_path = False

    set_cli_overrides(**overrides)
    try:
        os.chdir(project_dir)
        if proj_str not in sys.path:
            sys.path.insert(0, proj_str)
            added_sys_path = True
        runpy.run_path(str(entry_script), run_name="__main__")
        return 0
    finally:
        clear_cli_overrides()
        os.chdir(prev_cwd)
        if added_sys_path and proj_str in sys.path:
            sys.path.remove(proj_str)


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command == "run":
        return run_target(
            args.target,
            debug_port=args.debug_port,
            headless=args.headless,
            backend=args.backend,
            max_frames=args.max_frames,
            scale=args.scale,
            fps=args.fps,
        )

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
